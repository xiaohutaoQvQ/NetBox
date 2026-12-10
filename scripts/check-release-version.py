#!/usr/bin/env python3
"""校验发布标签与 NetBox 各组件版本号是否一致。"""
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def read(path: str) -> str:
    return (ROOT / path).read_text(encoding="utf-8")


def find(pattern: str, text: str, label: str) -> str:
    match = re.search(pattern, text, re.MULTILINE)
    if not match:
        raise ValueError(f"无法在 {label} 中找到版本号")
    return match.group(1)


def main() -> None:
    if len(sys.argv) != 2 or not re.fullmatch(
        r"v(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)(?:-[0-9A-Za-z.-]+)?",
        sys.argv[1],
    ):
        raise ValueError("请使用合法的版本标签，例如 v0.4.0")
    expected = sys.argv[1][1:]
    package = json.loads(read("package.json"))
    web = json.loads(read("web/package.json"))
    lock = json.loads(read("package-lock.json"))
    tauri = json.loads(read("src-tauri/tauri.conf.json"))
    versions = {
        "package.json": package["version"],
        "web/package.json": web["version"],
        "package-lock.json": lock["version"],
        "package-lock.json (root)": lock["packages"][""]["version"],
        "package-lock.json (web)": lock["packages"]["web"]["version"],
        "src-tauri/tauri.conf.json": tauri["version"],
        "src-tauri/Cargo.toml": find(
            r'^version\s*=\s*"([^"]+)"', read("src-tauri/Cargo.toml"), "Cargo.toml"
        ),
        "src-tauri/Cargo.lock": find(
            r'^name = "netbox"\nversion = "([^"]+)"',
            read("src-tauri/Cargo.lock"),
            "Cargo.lock",
        ),
    }
    mismatches = [(path, value) for path, value in versions.items() if value != expected]
    if mismatches:
        raise ValueError(
            "版本号不一致: " + ", ".join(f"{path}={value}" for path, value in mismatches)
        )
    print(f"全部 {len(versions)} 处组件版本均与 {sys.argv[1]} 一致。")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, KeyError) as exc:
        print(exc, file=sys.stderr)
        sys.exit(1)

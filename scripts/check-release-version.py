#!/usr/bin/env python3
"""Check that a release tag agrees with ProbeDock's versioned components."""
import json
import re
import sys
from pathlib import Path
from xml.etree import ElementTree

ROOT = Path(__file__).resolve().parents[1]


def read(path):
    return (ROOT / path).read_text(encoding="utf-8")


def find(pattern, text, label):
    match = re.search(pattern, text, re.MULTILINE)
    if not match:
        raise ValueError(f"Cannot find version in {label}")
    return match.group(1)


def main():
    if len(sys.argv) != 2 or not re.fullmatch(r"v(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)", sys.argv[1]):
        raise ValueError("Use a stable release tag such as v0.2.1")
    expected = sys.argv[1][1:]
    package = json.loads(read("package.json"))
    web = json.loads(read("web/package.json"))
    lock = json.loads(read("package-lock.json"))
    tauri = json.loads(read("src-tauri/tauri.conf.json"))
    pom = ElementTree.fromstring(read("desktop-backend/pom.xml"))
    versions = {
        "package.json": package["version"],
        "web/package.json": web["version"],
        "package-lock.json": lock["version"],
        "package-lock.json (root)": lock["packages"][""]["version"],
        "package-lock.json (web)": lock["packages"]["web"]["version"],
        "src-tauri/tauri.conf.json": tauri["version"],
        "src-tauri/Cargo.toml": find(r'^version\s*=\s*"([^"]+)"', read("src-tauri/Cargo.toml"), "Cargo.toml"),
        "src-tauri/Cargo.lock": find(r'^name = "probedock"\nversion = "([^"]+)"', read("src-tauri/Cargo.lock"), "Cargo.lock"),
        "desktop-backend/pom.xml": pom.findtext("{http://maven.apache.org/POM/4.0.0}version"),
        "backend hello message": find(r'\.put\("version",\s*"([^"]+)"\)', read("desktop-backend/src/main/java/com/commprobe/Main.java"), "backend hello"),
    }
    mismatches = [(path, value) for path, value in versions.items() if value != expected]
    if mismatches:
        raise ValueError("Version mismatch: " + ", ".join(f"{path}={value}" for path, value in mismatches))
    print(f"All {len(versions)} component versions match {sys.argv[1]}.")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, KeyError, ElementTree.ParseError) as exc:
        print(exc, file=sys.stderr)
        sys.exit(1)

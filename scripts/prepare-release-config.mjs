#!/usr/bin/env node
/**
 * CI 发版前动态生成 src-tauri/tauri.ci.conf.json：
 * 1. 按当前触发构建的 GITHUB_REPOSITORY 自动注入在线更新 endpoints（多仓库各自检查自身仓库）；
 * 2. 若配置了 TAURI_SIGNING_PUBLIC_KEY 则自动覆盖 updater.pubkey；
 * 3. 若配置了 TAURI_SIGNING_PRIVATE_KEY 则启用 createUpdaterArtifacts，
 *    并通过一次临时签名校验公私钥 KeyID 是否 100% 匹配，杜绝错配发坏包。
 */
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const BASE_CONF_PATH = path.join(ROOT, "src-tauri", "tauri.conf.json");
const OUT_CONF_PATH = path.join(ROOT, "src-tauri", "tauri.ci.conf.json");

/** 从 Base64 编码的 Minisign 公钥或 .sig 签名中提取 8 字节 KeyID（十六进制） */
function extractMinisignKeyId(rawText, label) {
  const trimmed = rawText.trim();
  const decoded = trimmed.startsWith("untrusted comment:")
    ? trimmed
    : Buffer.from(trimmed, "base64").toString("utf8");
  const lines = decoded
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter(Boolean);
  if (lines.length < 2) {
    throw new Error(`${label} 格式无效，缺少 Minisign 数据行`);
  }
  const payload = Buffer.from(lines[1], "base64");
  if (payload.length < 10) {
    throw new Error(`${label} 数据长度不足，无法提取 KeyID`);
  }
  return payload.subarray(2, 10).toString("hex").toUpperCase();
}

/** 用 tauri signer 对临时探测文件签名并提取私钥对应的 KeyID */
function probePrivateKeyId(privateKey, password) {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "netbox-sign-check-"));
  const probeFile = path.join(tmpDir, "probe.bin");
  try {
    fs.writeFileSync(probeFile, "netbox-signing-key-verify");
    const isWin = process.platform === "win32";
    const tauriBin = path.join(ROOT, "node_modules", ".bin", isWin ? "tauri.cmd" : "tauri");
    const env = {
      ...process.env,
      TAURI_SIGNING_PRIVATE_KEY: privateKey,
      TAURI_SIGNING_PRIVATE_KEY_PASSWORD: password,
    };
    const args = ["signer", "sign", "-k", privateKey, "-p", password, probeFile];
    if (isWin) {
      execFileSync("cmd.exe", ["/c", tauriBin, ...args], { env, stdio: "pipe" });
    } else {
      execFileSync(tauriBin, args, { env, stdio: "pipe" });
    }
    const sigRaw = fs.readFileSync(`${probeFile}.sig`, "utf8");
    return extractMinisignKeyId(sigRaw, "签名测试结果");
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
}

function main() {
  const baseConf = JSON.parse(fs.readFileSync(BASE_CONF_PATH, "utf8"));
  const repo = (process.env.GITHUB_REPOSITORY || "").trim();
  if (!repo || !repo.includes("/")) {
    throw new Error("缺少有效的 GITHUB_REPOSITORY 环境变量（期望格式：owner/repo）");
  }

  const privateKey = (process.env.TAURI_SIGNING_PRIVATE_KEY || "").trim();
  const privateKeyPassword = process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD || "";
  const overridePubKey = (process.env.TAURI_SIGNING_PUBLIC_KEY || "").trim();
  const effectivePubKey = overridePubKey || baseConf?.plugins?.updater?.pubkey || "";

  const overlay = {
    plugins: {
      updater: {
        endpoints: [`https://github.com/${repo}/releases/latest/download/latest.json`],
      },
    },
  };

  if (overridePubKey) {
    overlay.plugins.updater.pubkey = overridePubKey;
  }

  let includeUpdaterJson = false;
  if (privateKey) {
    if (!effectivePubKey) {
      throw new Error("已配置 TAURI_SIGNING_PRIVATE_KEY，但未找到可用的更新公钥（TAURI_SIGNING_PUBLIC_KEY 或 tauri.conf.json）");
    }
    const pubKeyId = extractMinisignKeyId(effectivePubKey, "更新公钥");
    const sigKeyId = probePrivateKeyId(privateKey, privateKeyPassword);
    if (pubKeyId !== sigKeyId) {
      throw new Error(
        `更新公私钥不匹配！当前构建内置公钥 KeyID=${pubKeyId}，但 TAURI_SIGNING_PRIVATE_KEY 对应 KeyID=${sigKeyId}。请在仓库 Variables/Secrets 中配置对应的 TAURI_SIGNING_PUBLIC_KEY，或更新 src-tauri/tauri.conf.json 中的 pubkey。`,
      );
    }
    overlay.bundle = { createUpdaterArtifacts: true };
    includeUpdaterJson = true;
    console.log(`[release-config] 仓库=${repo}，公私钥校验通过（KeyID=${pubKeyId}），已启用签名在线更新产物。`);
  } else {
    console.log(`[release-config] 仓库=${repo}，未配置 TAURI_SIGNING_PRIVATE_KEY，跳过签名更新清单生成。`);
  }

  fs.writeFileSync(OUT_CONF_PATH, `${JSON.stringify(overlay, null, 2)}\n`, "utf8");

  const outputPath = process.env.GITHUB_OUTPUT;
  if (outputPath) {
    fs.appendFileSync(outputPath, `include_updater_json=${includeUpdaterJson ? "true" : "false"}\n`);
  }
}

try {
  main();
} catch (err) {
  console.error(`[release-config] 错误：${err instanceof Error ? err.message : String(err)}`);
  process.exit(1);
}

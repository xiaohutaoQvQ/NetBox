import type {
  DataOverview,
  UpdateCheckResult,
  UpdateInstallResult,
  UpdateProgressEvent,
} from "../types";
import { PROTOCOL_VERSION } from "../types";
import {
  getDataOverviewCmd,
  openDataDirCmd,
  openExternalUrlCmd,
} from "../services/systemService";
import { isTauriEnv } from "../services/tauriClient";
import {
  checkUpdateCmd,
  downloadAndInstallUpdateCmd,
  relaunchAfterUpdateCmd,
} from "../services/updaterService";
import { state } from "./state";

const GITHUB_REPO =
  (import.meta.env.VITE_GITHUB_REPO as string | undefined)?.trim() || "xiaohutaoQvQ/NetBox";
export const RELEASES_URL = `https://github.com/${GITHUB_REPO}/releases`;

export async function fetchDataOverview(): Promise<DataOverview | null> {
  if (!isTauriEnv()) return null;
  try {
    return await getDataOverviewCmd();
  } catch (err) {
    state.lastError = `读取数据目录信息失败：${String(err)}`;
    return null;
  }
}

export async function openDataDir(): Promise<void> {
  if (!isTauriEnv()) return;
  try {
    await openDataDirCmd();
  } catch (err) {
    state.lastError = `打开数据目录失败：${String(err)}`;
  }
}

export async function openExternalUrl(url: string): Promise<void> {
  if (!isTauriEnv()) {
    window.open(url, "_blank", "noopener,noreferrer");
    return;
  }
  try {
    await openExternalUrlCmd(url);
  } catch (err) {
    state.lastError = String(err);
  }
}

/** 基于 Tauri 官方签名清单检查最新版本 */
export async function checkForUpdate(): Promise<UpdateCheckResult> {
  if (!isTauriEnv()) {
    return {
      currentVersion: state.serverVersion || PROTOCOL_VERSION,
      latestVersion: null,
      hasUpdate: false,
      releaseUrl: RELEASES_URL,
      canAutoInstall: false,
      message: "请在桌面应用中检查更新",
    };
  }
  return checkUpdateCmd();
}

/** 下载、自动验证 Ed25519 签名并安装更新包 */
export async function downloadAndInstallUpdate(
  onProgress: (event: UpdateProgressEvent) => void,
): Promise<UpdateInstallResult> {
  if (!isTauriEnv()) {
    throw new Error("请在桌面应用中执行在线自动更新");
  }
  return downloadAndInstallUpdateCmd(onProgress);
}

/** 更新安装完成后优雅重启桌面应用 */
export async function relaunchAfterUpdate(): Promise<void> {
  if (!isTauriEnv()) return;
  await relaunchAfterUpdateCmd();
}

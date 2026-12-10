import type { UpdateCheckResult, UpdateInstallResult, UpdateProgressEvent } from "../types";
import { invokeCommand, invokeWithChannel } from "./tauriClient";

/** 基于 Tauri 官方签名清单检查最新版本 */
export function checkUpdateCmd(): Promise<UpdateCheckResult> {
  return invokeCommand<UpdateCheckResult>("updater_check");
}

/** 下载、自动验签并安装挂起的新版本更新包 */
export function downloadAndInstallUpdateCmd(
  onProgress: (event: UpdateProgressEvent) => void,
): Promise<UpdateInstallResult> {
  return invokeWithChannel<UpdateProgressEvent, UpdateInstallResult>(
    "updater_download_and_install",
    "onProgress",
    onProgress,
  );
}

/** 更新安装完成后优雅重启桌面应用 */
export function relaunchAfterUpdateCmd(): Promise<void> {
  return invokeCommand<void>("updater_relaunch");
}

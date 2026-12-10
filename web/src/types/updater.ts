/** 数据目录与大小概览 */
export interface DataOverview {
  dataDir: string;
  dbPath: string;
  totalBytes: number;
  dbBytes: number;
}

/** 版本更新检查结果（基于 Tauri 官方签名更新清单） */
export interface UpdateCheckResult {
  currentVersion: string;
  latestVersion: string | null;
  hasUpdate: boolean;
  releaseUrl: string;
  releaseNotes?: string | null;
  pubDate?: string | null;
  canAutoInstall: boolean;
  message: string;
}

/** 在线更新实时下载与签名校验安装进度 */
export interface UpdateProgressEvent {
  stage: "downloading" | "verifying" | "installing" | "ready";
  downloaded: number;
  total: number;
  percent: number;
  message: string;
}

/** 在线更新安装完成结果 */
export interface UpdateInstallResult {
  version: string;
  installed: boolean;
  needsRestart: boolean;
  message: string;
}

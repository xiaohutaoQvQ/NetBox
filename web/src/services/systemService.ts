import type { DataOverview } from "../types";
import { invokeCommand } from "./tauriClient";

/** 获取本地数据目录与空间占用概览 */
export function getDataOverviewCmd(): Promise<DataOverview> {
  return invokeCommand<DataOverview>("app_data_overview");
}

/** 在系统文件管理器中打开本地数据目录 */
export function openDataDirCmd(): Promise<void> {
  return invokeCommand<void>("app_open_data_dir");
}

/** 使用系统默认浏览器打开官方外部链接 */
export function openExternalUrlCmd(url: string): Promise<void> {
  return invokeCommand<void>("app_open_url", { url });
}

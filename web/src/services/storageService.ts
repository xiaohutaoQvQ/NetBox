import type {
  AppStorageSnapshot,
  ExportBundle,
  FrameRecord,
  ImportFileResult,
  SessionSummary,
  StoredProfile,
  StoredSendItem,
} from "../types";
import { invokeCommand } from "./tauriClient";

/** 读取启动时的本地配置与会话快照 */
export function bootstrapStorageCmd(): Promise<AppStorageSnapshot> {
  return invokeCommand<AppStorageSnapshot>("storage_bootstrap");
}

/** 查询是否已完成旧版浏览器存储自动迁移 */
export function hasMigratedLegacyCmd(): Promise<boolean> {
  return invokeCommand<boolean>("storage_has_migrated");
}

/** 新增或更新单条连接配置 */
export function upsertProfileCmd(profile: StoredProfile): Promise<void> {
  return invokeCommand<void>("storage_upsert_profile", { profile });
}

/** 删除单条连接配置 */
export function deleteProfileCmd(id: string): Promise<void> {
  return invokeCommand<void>("storage_delete_profile", { id });
}

/** 批量保存常用报文列表 */
export function saveSendItemsCmd(items: StoredSendItem[]): Promise<void> {
  return invokeCommand<void>("storage_save_send_items", { items });
}

/** 保存单项界面偏好设置 */
export function setPreferenceCmd(key: string, value: unknown): Promise<void> {
  return invokeCommand<void>("storage_set_preference", { key, value });
}

/** 导出配置与常用报文数据结构 */
export function exportBundleCmd(): Promise<ExportBundle> {
  return invokeCommand<ExportBundle>("storage_export_bundle");
}

/** 导入配置与常用报文数据结构 */
export function importBundleCmd(bundle: ExportBundle): Promise<AppStorageSnapshot> {
  return invokeCommand<AppStorageSnapshot>("storage_import_bundle", { bundle });
}

/** 弹出系统保存对话框并导出 JSON 配置文件 */
export function exportBundleToFileCmd(): Promise<string | null> {
  return invokeCommand<string | null>("storage_export_bundle_to_file");
}

/** 弹出系统打开对话框并导入 JSON 配置文件 */
export function importBundleFromFileCmd(): Promise<ImportFileResult | null> {
  return invokeCommand<ImportFileResult | null>("storage_import_bundle_from_file");
}

/** 列出历史通信会话摘要 */
export function listSessionsCmd(limit: number): Promise<SessionSummary[]> {
  return invokeCommand<SessionSummary[]>("storage_list_sessions", { limit });
}

/** 读取指定会话的历史通信帧 */
export function listSessionFramesCmd(sessionId: string, limit: number): Promise<FrameRecord[]> {
  return invokeCommand<FrameRecord[]>("storage_list_session_frames", { sessionId, limit });
}

/** 导出指定会话为 JSONL 文本 */
export function exportSessionJsonlCmd(sessionId: string | null): Promise<string> {
  return invokeCommand<string>("storage_export_session_jsonl", { sessionId });
}

/** 弹出系统保存对话框并导出会话日志为 JSONL 文件 */
export function exportSessionToFileCmd(sessionId: string | null): Promise<string | null> {
  return invokeCommand<string | null>("storage_export_session_to_file", { sessionId });
}

/** 删除指定历史会话 */
export function deleteSessionCmd(sessionId: string): Promise<void> {
  return invokeCommand<void>("storage_delete_session", { sessionId });
}

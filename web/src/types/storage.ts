import type { CustomMacroVar } from "./automation";
import type { TextEncoding, TransportKind } from "./transport";

/** 本地存储的连接配置 */
export interface StoredProfile {
  id: string;
  kind: TransportKind;
  name: string;
  config: Record<string, unknown>;
  sortOrder?: number;
}

/** 本地存储的常用报文 */
export interface StoredSendItem {
  id: string;
  label: string;
  category: string;
  mode: "hex" | "text";
  content: string;
  encoding: TextEncoding;
  loopMs: number;
  sortOrder?: number;
}

/** 历史会话摘要 */
export interface SessionSummary {
  id: string;
  startedAt: number;
  frameCount: number;
}

/** 本地存储启动快照 */
export interface AppStorageSnapshot {
  profiles: StoredProfile[];
  sendItems: StoredSendItem[];
  customMacros?: CustomMacroVar[];
  preferences: Record<string, unknown>;
  currentSessionId: string;
  dbPath: string;
}

/** 导出/导入 JSON 配置包 */
export interface ExportBundle {
  version: string;
  exportedAt: number;
  profiles: StoredProfile[];
  sendItems: StoredSendItem[];
  customMacros?: CustomMacroVar[];
  preferences: Record<string, unknown>;
}

/** 从本地文件导入配置的结果摘要 */
export interface ImportFileResult {
  snapshot: AppStorageSnapshot;
  profilesCount: number;
  sendItemsCount: number;
  path: string;
}

import { reactive } from "vue";

import type {
  AppStorageSnapshot,
  AutoReplyRule,
  ConnectionState,
  CustomMacroVar,
  FrameRecord,
  PeerClientInfo,
  PortInfo,
  StoredProfile,
  StoredSendItem,
  TransportKind,
} from "../types";

export type LogEntry = FrameRecord;

export interface ConnectionInfo {
  id: string;
  kind: TransportKind;
  label: string;
  state: ConnectionState;
  detail?: string;
  clients: PeerClientInfo[];
}

export const MAX_LOGS = 5000;

export const state = reactive({
  wsReady: false,
  storageReady: false,
  serverVersion: "",
  currentSessionId: "",
  viewingSessionId: "",
  dbPath: "",
  logs: [] as LogEntry[],
  connections: new Map<string, ConnectionInfo>(),
  serialPorts: [] as PortInfo[],
  activeTasks: new Set<string>(),
  profiles: [] as StoredProfile[],
  sendItems: [] as StoredSendItem[],
  autoReplyRules: [] as AutoReplyRule[],
  customMacros: [] as CustomMacroVar[],
  preferences: {} as Record<string, unknown>,
  rxFrames: 0,
  rxBytes: 0,
  txFrames: 0,
  txBytes: 0,
  activeTargetId: "",
  activeClientId: "",
  pendingFill: null as { hex: string; nonce: number } | null,
  lastNotice: "",
  lastError: "",
});

/** 默认示例报文（仅全新安装且无旧数据时初始化） */
export function defaultSendItems(): StoredSendItem[] {
  return [
    {
      id: crypto.randomUUID(),
      label: "示例：Modbus 读保持寄存器",
      category: "Modbus",
      mode: "hex",
      content: "01 03 00 00 00 02 C4 0B",
      encoding: "utf-8",
      loopMs: 0,
      sortOrder: 0,
    },
  ];
}

/** 将后端快照写入响应式状态 */
export function applySnapshot(snapshot: AppStorageSnapshot): void {
  state.profiles = snapshot.profiles;
  state.sendItems = snapshot.sendItems;
  state.preferences = snapshot.preferences ?? {};
  const savedRules = state.preferences.autoReplyRules;
  if (Array.isArray(savedRules)) {
    state.autoReplyRules = (savedRules as AutoReplyRule[]).map((r) => ({
      ...r,
      scope: r.scope ?? "server",
    }));
  }
  if (Array.isArray(snapshot.customMacros)) {
    state.customMacros = snapshot.customMacros;
  }
  state.currentSessionId = snapshot.currentSessionId;
  if (!state.viewingSessionId) state.viewingSessionId = snapshot.currentSessionId;
  state.dbPath = snapshot.dbPath;
  state.storageReady = true;
}

/** 归零实时收发字节与帧计数 */
export function resetTrafficCounters(): void {
  state.rxFrames = 0;
  state.rxBytes = 0;
  state.txFrames = 0;
  state.txBytes = 0;
}

/** 将一条报文 HEX 填入右侧发送区 */
export function fillSendEditor(hex: string): void {
  state.pendingFill = { hex, nonce: Date.now() };
}

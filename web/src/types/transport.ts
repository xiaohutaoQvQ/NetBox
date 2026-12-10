import type { AutoReplyRule } from "./automation";

export const PROTOCOL_VERSION = "0.4.0";

/** 默认空闲切帧间隔（ms）：连续接收静默超过该时长即认为一帧结束 */
export const DEFAULT_IDLE_MS = 300;

export type TransportKind = "tcp-client" | "tcp-server" | "udp" | "serial";
export type ConnectionState = "connecting" | "open" | "closed" | "error";
export type TextEncoding = "utf-8" | "gbk" | "gb18030";

/** 可插拔分帧策略 */
export type FrameStrategy =
  | { mode: "idle"; idleMs: number }
  | { mode: "delimiter"; delimiterHex: string }
  | { mode: "fixed-length"; length: number };

export interface TcpClientParams {
  host: string;
  port: number;
  idleMs?: number;
  framing?: FrameStrategy;
}

export interface TcpServerParams {
  port: number;
  idleMs?: number;
  framing?: FrameStrategy;
}

export interface UdpParams {
  localPort: number;
  remoteHost?: string;
  remotePort?: number;
  idleMs?: number;
  framing?: FrameStrategy;
}

export interface SerialParams {
  path: string;
  baudRate: number;
  dataBits?: 5 | 6 | 7 | 8;
  stopBits?: 1 | 2;
  parity?: "none" | "even" | "odd";
  flowControl?: boolean;
  idleMs?: number;
  framing?: FrameStrategy;
}

export type TransportParams = TcpClientParams | TcpServerParams | UdpParams | SerialParams;

export interface PortInfo {
  path: string;
  manufacturer?: string;
}

/** TCP 服务端在线客户端信息 */
export interface PeerClientInfo {
  clientId: string;
  addr: string;
  connectedAt: number;
}

/** 报文帧记录 */
export interface FrameRecord {
  id: string;
  kind: TransportKind;
  dir: "in" | "out";
  hex: string;
  ts: number;
  peer?: string;
}

/** 打开连接请求 */
export interface OpenConnectionRequest {
  id: string;
  kind: TransportKind;
  params: TransportParams;
}

/** 发送数据请求 */
export interface SendPayloadRequest {
  id: string;
  hex?: string;
  text?: string;
  encoding?: TextEncoding;
  /** TCP 服务端可选定向发送客户端 ID；省略时广播 */
  clientId?: string;
  /** 是否展开文本中的动态变量宏（如 {{DATE}}、{{COUNTER}}） */
  expandMacros?: boolean;
}

/** 后端循环发送任务请求 */
export interface LoopTaskRequest {
  taskId: string;
  targetId: string;
  clientId?: string;
  mode: "hex" | "text";
  content: string;
  encoding: TextEncoding;
  intervalMs: number;
  expandMacros?: boolean;
}

/** 顺序发送单步 */
export interface SequenceStep {
  mode: "hex" | "text";
  content: string;
  encoding: TextEncoding;
  expandMacros?: boolean;
}

/** 后端顺序发送任务请求 */
export interface SequenceTaskRequest {
  taskId: string;
  targetId: string;
  clientId?: string;
  gapMs: number;
  items: SequenceStep[];
}

/** 内核 → 界面实时事件（经由 Tauri v2 Channel 推送） */
export type KernelEvent =
  | { t: "hello"; version: string; sessionId: string }
  | { t: "status"; id: string; kind: TransportKind; state: ConnectionState; detail?: string }
  | { t: "clients"; id: string; clients: PeerClientInfo[] }
  | {
      t: "frame";
      id: string;
      kind: TransportKind;
      dir: "in" | "out";
      hex: string;
      ts: number;
      peer?: string;
    }
  | { t: "frame-batch"; frames: FrameRecord[] }
  | { t: "task-state"; taskId: string; running: boolean }
  | { t: "auto-reply-rules"; rules: AutoReplyRule[] }
  | { t: "error"; message: string };

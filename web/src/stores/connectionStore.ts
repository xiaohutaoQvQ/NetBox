import type {
  LoopTaskRequest,
  OpenConnectionRequest,
  SendPayloadRequest,
  SequenceTaskRequest,
} from "../types";
import { bootstrapStorageCmd } from "../services/storageService";
import { isTauriEnv } from "../services/tauriClient";
import {
  closeConnectionCmd,
  kickClientCmd,
  listSerialPortsCmd,
  openConnectionCmd,
  sendPayloadCmd,
  startLoopTaskCmd,
  startSequenceTaskCmd,
  stopTaskCmd,
  subscribeKernelEvents,
} from "../services/transportService";
import { handleKernelEvent } from "./eventHandler";
import { migrateLegacyLocalStorage } from "./migration";
import { applySnapshot, defaultSendItems, state } from "./state";

let started = false;

/** 初始化本地持久化数据并订阅 Rust 内核实时事件流 */
export async function connectBackend(): Promise<void> {
  if (started) return;
  started = true;

  if (!isTauriEnv()) {
    state.sendItems = defaultSendItems();
    state.storageReady = true;
    state.lastError = "当前在浏览器预览模式，通信能力需在桌面应用中运行";
    return;
  }

  // 1. 先订阅内核实时事件流，确保通信能力不受旧配置迁移影响
  try {
    await subscribeKernelEvents(handleKernelEvent);
  } catch (err) {
    state.wsReady = false;
    state.lastError = `连接通信内核失败：${String(err)}`;
  }

  // 2. 加载本地持久化快照，旧版迁移单独兜底不阻断启动
  try {
    let snapshot = await bootstrapStorageCmd();
    try {
      snapshot = await migrateLegacyLocalStorage(snapshot);
    } catch (migrateErr) {
      state.lastError = `旧版配置自动迁移跳过：${String(migrateErr)}`;
    }
    applySnapshot(snapshot);
  } catch (err) {
    state.lastError = `加载本地配置失败：${String(err)}`;
  }
}

export async function openConnection(req: OpenConnectionRequest): Promise<boolean> {
  if (!state.wsReady) {
    state.lastError = "通信内核尚未就绪，请稍候重试";
    return false;
  }
  try {
    await openConnectionCmd(req);
    return true;
  } catch (err) {
    state.connections.delete(req.id);
    state.lastError = `打开连接失败：${String(err)}`;
    return false;
  }
}

export async function closeConnection(id: string): Promise<void> {
  try {
    await closeConnectionCmd(id);
  } catch (err) {
    state.lastError = `关闭连接失败：${String(err)}`;
  } finally {
    state.connections.delete(id);
  }
}

export async function sendPayload(req: SendPayloadRequest): Promise<void> {
  if (!state.wsReady) {
    state.lastError = "通信内核尚未就绪";
    return;
  }
  try {
    await sendPayloadCmd(req);
  } catch (err) {
    state.lastError = `发送失败：${String(err)}`;
  }
}

export async function kickClient(id: string, clientId: string): Promise<void> {
  try {
    await kickClientCmd(id, clientId);
  } catch (err) {
    state.lastError = `断开客户端失败：${String(err)}`;
  }
}

export async function refreshSerialPorts(): Promise<void> {
  if (!state.wsReady) return;
  try {
    state.serialPorts = await listSerialPortsCmd();
  } catch (err) {
    state.lastError = `枚举串口失败：${String(err)}`;
  }
}

export async function startLoopTask(req: LoopTaskRequest): Promise<boolean> {
  try {
    await startLoopTaskCmd(req);
    return true;
  } catch (err) {
    state.lastError = String(err);
    return false;
  }
}

export async function startSequenceTask(req: SequenceTaskRequest): Promise<boolean> {
  try {
    await startSequenceTaskCmd(req);
    return true;
  } catch (err) {
    state.lastError = String(err);
    return false;
  }
}

export async function stopTask(taskId: string): Promise<void> {
  try {
    await stopTaskCmd(taskId);
  } catch (err) {
    state.lastError = String(err);
  }
}

/** 直接重发一条报文 HEX 到当前活跃目标连接 */
export async function resendFrameHex(hex: string): Promise<boolean> {
  const targetId =
    state.activeTargetId ||
    [...state.connections.values()].find((c) => c.state === "open")?.id ||
    "";
  if (!targetId) {
    state.lastError = "当前没有已建立的连接，请先连接后再重发";
    return false;
  }
  const conn = state.connections.get(targetId);
  if (!conn || conn.state !== "open") {
    state.lastError = "当前选中的连接未就绪";
    return false;
  }
  if (conn.kind === "tcp-server" && conn.clients.length === 0) {
    state.lastError = "TCP 服务端尚无客户端连入，无法重发";
    return false;
  }
  await sendPayload({
    id: targetId,
    hex,
    clientId: state.activeClientId || undefined,
  });
  return true;
}

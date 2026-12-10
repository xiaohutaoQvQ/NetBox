import type { FrameRecord, KernelEvent } from "../types";
import { MAX_LOGS, state } from "./state";

function appendFrames(frames: FrameRecord[]): void {
  if (frames.length === 0) return;
  for (const frame of frames) {
    const byteLen = frame.hex === "" ? 0 : frame.hex.split(" ").length;
    if (frame.dir === "in") {
      state.rxFrames += 1;
      state.rxBytes += byteLen;
    } else {
      state.txFrames += 1;
      state.txBytes += byteLen;
    }
  }
  // 若正在回放历史会话，实时帧依然写入本地记录与统计，但暂不覆盖当前历史视图
  if (state.viewingSessionId && state.viewingSessionId !== state.currentSessionId) return;
  state.logs.push(...frames);
  if (state.logs.length > MAX_LOGS) {
    state.logs.splice(0, state.logs.length - MAX_LOGS);
  }
  state.lastError = "";
}

/** 处理 Rust 内核通过 Channel 推送的实时事件 */
export function handleKernelEvent(msg: KernelEvent): void {
  switch (msg.t) {
    case "hello":
      state.serverVersion = msg.version;
      state.currentSessionId = msg.sessionId;
      if (!state.viewingSessionId) state.viewingSessionId = msg.sessionId;
      state.wsReady = true;
      return;
    case "error":
      state.lastError = msg.message;
      return;
    case "status": {
      if (msg.state === "error") {
        state.lastError = msg.detail || "连接发生错误";
      }
      if (msg.state === "closed") {
        state.connections.delete(msg.id);
        return;
      }
      const existing = state.connections.get(msg.id);
      if (existing) {
        existing.state = msg.state;
        existing.detail = msg.detail;
      } else {
        state.connections.set(msg.id, {
          id: msg.id,
          kind: msg.kind,
          label: msg.detail ?? msg.kind,
          state: msg.state,
          detail: msg.detail,
          clients: [],
        });
      }
      return;
    }
    case "clients": {
      const existing = state.connections.get(msg.id);
      if (existing) existing.clients = msg.clients;
      return;
    }
    case "frame":
      appendFrames([
        {
          id: msg.id,
          kind: msg.kind,
          dir: msg.dir,
          hex: msg.hex,
          ts: msg.ts,
          peer: msg.peer,
        },
      ]);
      return;
    case "frame-batch":
      appendFrames(msg.frames);
      return;
    case "task-state":
      if (msg.running) state.activeTasks.add(msg.taskId);
      else state.activeTasks.delete(msg.taskId);
      return;
    case "auto-reply-rules":
      state.autoReplyRules = msg.rules.map((r) => ({
        ...r,
        scope: r.scope ?? "server",
      }));
      return;
  }
}

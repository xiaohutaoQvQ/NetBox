import type {
  ExportBundle,
  ImportFileResult,
  SessionSummary,
  StoredProfile,
  StoredSendItem,
} from "../types";
import {
  deleteProfileCmd,
  deleteSessionCmd,
  exportBundleCmd,
  exportBundleToFileCmd,
  exportSessionJsonlCmd,
  exportSessionToFileCmd,
  importBundleCmd,
  importBundleFromFileCmd,
  listSessionFramesCmd,
  listSessionsCmd,
  saveSendItemsCmd,
  setPreferenceCmd,
  upsertProfileCmd,
} from "../services/storageService";
import { isTauriEnv } from "../services/tauriClient";
import { applySnapshot, MAX_LOGS, state } from "./state";

export async function upsertProfile(profile: StoredProfile): Promise<boolean> {
  try {
    if (isTauriEnv()) {
      await upsertProfileCmd(profile);
    }
    const idx = state.profiles.findIndex((p) => p.id === profile.id);
    if (idx >= 0) state.profiles[idx] = profile;
    else state.profiles.push(profile);
    return true;
  } catch (err) {
    state.lastError = `保存配置失败：${String(err)}`;
    return false;
  }
}

export async function deleteProfileById(id: string): Promise<boolean> {
  try {
    if (isTauriEnv()) {
      await deleteProfileCmd(id);
    }
    state.profiles = state.profiles.filter((p) => p.id !== id);
    return true;
  } catch (err) {
    state.lastError = `删除配置失败：${String(err)}`;
    return false;
  }
}

export async function persistSendItems(items: StoredSendItem[]): Promise<boolean> {
  const ordered = items.map((item, idx) => ({ ...item, sortOrder: idx }));
  state.sendItems = ordered;
  if (!isTauriEnv()) return true;
  try {
    await saveSendItemsCmd(ordered);
    return true;
  } catch (err) {
    state.lastError = `保存常用报文失败：${String(err)}`;
    return false;
  }
}

export async function setPreference(key: string, value: unknown): Promise<void> {
  state.preferences[key] = value;
  if (!isTauriEnv()) return;
  try {
    await setPreferenceCmd(key, value);
  } catch {
    /* 静默降级，不打断用户操作 */
  }
}

export async function exportConfigToFile(): Promise<string | null> {
  if (!isTauriEnv()) return null;
  try {
    return await exportBundleToFileCmd();
  } catch (err) {
    state.lastError = `导出配置失败：${String(err)}`;
    return null;
  }
}

export async function importConfigFromFile(): Promise<ImportFileResult | null> {
  if (!isTauriEnv()) return null;
  try {
    const res = await importBundleFromFileCmd();
    if (res) applySnapshot(res.snapshot);
    return res;
  } catch (err) {
    state.lastError = `导入配置失败：${String(err)}`;
    return null;
  }
}

export async function exportSessionToFile(sessionId?: string): Promise<string | null> {
  if (!isTauriEnv()) return null;
  try {
    return await exportSessionToFileCmd(sessionId ?? state.viewingSessionId ?? null);
  } catch (err) {
    state.lastError = `导出日志失败：${String(err)}`;
    return null;
  }
}

export async function exportConfigBundle(): Promise<ExportBundle | null> {
  if (!isTauriEnv()) return null;
  try {
    return await exportBundleCmd();
  } catch (err) {
    state.lastError = `导出配置失败：${String(err)}`;
    return null;
  }
}

export async function importConfigBundle(bundle: ExportBundle): Promise<boolean> {
  if (!isTauriEnv()) return false;
  try {
    const next = await importBundleCmd(bundle);
    applySnapshot(next);
    return true;
  } catch (err) {
    state.lastError = `导入配置失败：${String(err)}`;
    return false;
  }
}

export async function listSessions(limit = 30): Promise<SessionSummary[]> {
  if (!isTauriEnv()) return [];
  try {
    return await listSessionsCmd(limit);
  } catch (err) {
    state.lastError = `读取历史会话失败：${String(err)}`;
    return [];
  }
}

export async function switchSessionView(sessionId: string): Promise<void> {
  if (!isTauriEnv()) return;
  try {
    const frames = await listSessionFramesCmd(sessionId, MAX_LOGS);
    state.viewingSessionId = sessionId;
    state.logs.splice(0, state.logs.length, ...frames);
  } catch (err) {
    state.lastError = `加载会话记录失败：${String(err)}`;
  }
}

export async function exportSessionJsonl(sessionId?: string): Promise<string | null> {
  if (!isTauriEnv()) return null;
  try {
    return await exportSessionJsonlCmd(sessionId ?? state.viewingSessionId ?? null);
  } catch (err) {
    state.lastError = `导出日志失败：${String(err)}`;
    return null;
  }
}

export async function removeSession(sessionId: string): Promise<boolean> {
  if (!isTauriEnv()) return false;
  try {
    await deleteSessionCmd(sessionId);
    if (state.viewingSessionId === sessionId) {
      await switchSessionView(state.currentSessionId);
    }
    return true;
  } catch (err) {
    state.lastError = `删除会话失败：${String(err)}`;
    return false;
  }
}

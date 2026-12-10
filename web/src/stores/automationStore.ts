import type { AutoReplyRule, CustomMacroVar, LocalAddressInfo } from "../types";
import {
  listLocalAddressesCmd,
  resetMacroCounterCmd,
  sendWolPacketCmd,
  setAutoReplyRulesCmd,
  setCustomMacrosCmd,
} from "../services/automationService";
import { isTauriEnv } from "../services/tauriClient";
import { state } from "./state";

export async function saveAutoReplyRules(rules: AutoReplyRule[]): Promise<boolean> {
  state.autoReplyRules = rules;
  if (!isTauriEnv()) return true;
  try {
    await setAutoReplyRulesCmd(rules);
    return true;
  } catch (err) {
    state.lastError = `保存自动回复规则失败：${String(err)}`;
    return false;
  }
}

export async function resetMacroCounter(): Promise<void> {
  if (!isTauriEnv()) return;
  try {
    await resetMacroCounterCmd();
    state.lastNotice = "动态宏计数器已归零";
  } catch (err) {
    state.lastError = String(err);
  }
}

export async function saveCustomMacros(vars: CustomMacroVar[]): Promise<boolean> {
  state.customMacros = vars;
  if (!isTauriEnv()) return true;
  try {
    await setCustomMacrosCmd(vars);
    return true;
  } catch (err) {
    state.lastError = `保存自定义宏失败：${String(err)}`;
    return false;
  }
}

export async function listLocalAddresses(): Promise<LocalAddressInfo[]> {
  if (!isTauriEnv()) return [{ ip: "127.0.0.1", family: "IPv4", label: "本机回环" }];
  try {
    return await listLocalAddressesCmd();
  } catch (err) {
    state.lastError = `读取本机 IP 失败：${String(err)}`;
    return [];
  }
}

export async function sendWolPacket(
  mac: string,
  broadcastAddr?: string,
  port?: number,
): Promise<string | null> {
  if (!isTauriEnv()) return null;
  try {
    return await sendWolPacketCmd(mac, broadcastAddr, port);
  } catch (err) {
    state.lastError = String(err);
    return null;
  }
}

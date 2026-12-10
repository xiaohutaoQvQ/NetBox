import type { AutoReplyRule, CustomMacroVar, LocalAddressInfo } from "../types";
import { invokeCommand } from "./tauriClient";

/** 保存并热更新智能自动回复规则 */
export function setAutoReplyRulesCmd(rules: AutoReplyRule[]): Promise<void> {
  return invokeCommand<void>("auto_reply_set_rules", { rules });
}

/** 重置动态宏递增计数器 */
export function resetMacroCounterCmd(): Promise<void> {
  return invokeCommand<void>("macro_reset_counter");
}

/** 保存并热更新自定义宏变量表 */
export function setCustomMacrosCmd(vars: CustomMacroVar[]): Promise<void> {
  return invokeCommand<void>("macro_set_custom_vars", { vars });
}

/** 获取本机活跃网络地址列表 */
export function listLocalAddressesCmd(): Promise<LocalAddressInfo[]> {
  return invokeCommand<LocalAddressInfo[]>("net_list_local_addresses");
}

/** 发送 Wake-on-LAN 局域网唤醒包 */
export function sendWolPacketCmd(
  mac: string,
  broadcastAddr?: string,
  port?: number,
): Promise<string> {
  return invokeCommand<string>("net_send_wol", {
    mac,
    broadcastAddr: broadcastAddr || null,
    port: port || null,
  });
}

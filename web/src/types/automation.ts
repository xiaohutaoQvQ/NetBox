import type { TextEncoding } from "./transport";

/** 智能自动回复作用范围 */
export type ReplyScope = "server" | "client" | "serial" | "all";

/** 智能自动回复规则 */
export interface AutoReplyRule {
  id: string;
  name: string;
  enabled: boolean;
  scope?: ReplyScope;
  matchMode: "contains" | "exact" | "any";
  matchFormat: "hex" | "text";
  matchPattern: string;
  replyFormat: "hex" | "text";
  replyContent: string;
  replyEncoding: TextEncoding;
  delayMs: number;
}

/** 本机网络地址信息 */
export interface LocalAddressInfo {
  ip: string;
  family: string;
  label: string;
}

/** 用户自定义宏变量 */
export interface CustomMacroVar {
  id: string;
  key: string;
  value: string;
  description: string;
}

/** 全部内置动态宏定义 */
export const BUILTIN_MACROS = [
  { token: "{{DATE}}", desc: "当前日期 (YYYY-MM-DD)" },
  { token: "{{TIME}}", desc: "当前时间 (HH:MM:SS)" },
  { token: "{{DATETIME}}", desc: "当前日期时间" },
  { token: "{{UNIXTIME}}", desc: "秒级时间戳" },
  { token: "{{UNIXMS}}", desc: "毫秒级时间戳" },
  { token: "{{COUNTER}}", desc: "递增计数器 (1, 2, 3...)" },
  { token: "{{RANDOM}}", desc: "随机 4 位数字" },
  { token: "{{UUID}}", desc: "唯一 UUID" },
] as const;

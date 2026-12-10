/**
 * Tauri 2 桌面端 IPC 通信底层封装。
 * 集中管理运行环境检测、命令调用与流式 Channel 订阅。
 */

/** 判断当前是否运行在 Tauri 桌面环境中 */
export function isTauriEnv(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/** 调用 Rust 后端 Tauri 命令 */
export async function invokeCommand<T>(
  command: string,
  args?: Record<string, unknown>,
): Promise<T> {
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(command, args);
}

/** 通过 Tauri v2 Channel 订阅流式事件并调用后端命令 */
export async function invokeWithChannel<TEvent, TResult>(
  command: string,
  channelKey: string,
  onMessage: (event: TEvent) => void,
  extraArgs?: Record<string, unknown>,
): Promise<TResult> {
  const { Channel, invoke } = await import("@tauri-apps/api/core");
  const channel = new Channel<TEvent>();
  channel.onmessage = onMessage;
  return invoke<TResult>(command, {
    ...extraArgs,
    [channelKey]: channel,
  });
}

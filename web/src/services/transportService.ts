import type {
  KernelEvent,
  LoopTaskRequest,
  OpenConnectionRequest,
  PortInfo,
  SendPayloadRequest,
  SequenceTaskRequest,
} from "../types";
import { invokeCommand, invokeWithChannel } from "./tauriClient";

/** 订阅 Rust 通信内核实时事件流 */
export function subscribeKernelEvents(onEvent: (event: KernelEvent) => void): Promise<void> {
  return invokeWithChannel<KernelEvent, void>("subscribe_events", "onEvent", onEvent);
}

/** 打开 TCP / UDP / 串口连接 */
export function openConnectionCmd(req: OpenConnectionRequest): Promise<void> {
  return invokeCommand<void>("conn_open", { req });
}

/** 关闭指定连接并停止关联发送任务 */
export function closeConnectionCmd(id: string): Promise<void> {
  return invokeCommand<void>("conn_close", { id });
}

/** 向指定连接发送单条报文 */
export function sendPayloadCmd(req: SendPayloadRequest): Promise<void> {
  return invokeCommand<void>("conn_send", { req });
}

/** 踢出 TCP 服务端指定在线客户端 */
export function kickClientCmd(id: string, clientId: string): Promise<void> {
  return invokeCommand<void>("conn_kick_client", { id, clientId });
}

/** 枚举本机可用串口设备 */
export function listSerialPortsCmd(): Promise<PortInfo[]> {
  return invokeCommand<PortInfo[]>("serial_list_ports");
}

/** 启动后端高精度循环发送任务 */
export function startLoopTaskCmd(req: LoopTaskRequest): Promise<void> {
  return invokeCommand<void>("task_start_loop", { req });
}

/** 启动后端顺序发送任务 */
export function startSequenceTaskCmd(req: SequenceTaskRequest): Promise<void> {
  return invokeCommand<void>("task_start_sequence", { req });
}

/** 停止指定发送任务 */
export function stopTaskCmd(taskId: string): Promise<void> {
  return invokeCommand<void>("task_stop", { taskId });
}

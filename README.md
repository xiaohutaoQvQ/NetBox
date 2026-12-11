# NetBox

跨平台开源桌面通信调试工具，基于 **Tauri 2 + Rust + Vue 3 + SQLite** 构建，原生支持 **macOS（Apple Silicon / Intel）与 Windows（x64）**，零外部运行时依赖。

NetBox 将 TCP 客户端、TCP 服务端、UDP 和串口通信集中在一个轻量级工作台中，方便嵌入式设备联调、网络协议测试、查看报文日志与管理常用指令。

**[下载最新版本](https://github.com/xiaohutaoQvQ/NetBox/releases/latest)** · [所有版本](https://github.com/xiaohutaoQvQ/NetBox/releases)

![NetBox 工作台，显示通信日志和报文发送区域](docs/images/netbox-workspace.png)

## 核心特性

- **多协议连接管理**：支持 TCP 客户端、TCP 服务端、UDP（含局域网广播）与跨平台串口（同时兼容硬件 USB 串口与 Unix `socat`/PTY 虚拟串口），支持多连接并行工作。
- **精细化 TCP 服务端**：支持查看所有在线客户端列表、**定向单发给指定客户端**、全员广播以及单独踢出客户端。
- **智能自动回复与动态宏**：支持多条可热更新的自动应答规则（包含 / 精确 / 任意匹配，HEX 或文本，可设延迟毫秒），并支持 `{{DATE}}`、`{{TIME}}`、`{{UNIXTIME}}`、`{{COUNTER}}`、`{{RANDOM}}`、`{{UUID}}` 动态变量宏实时展开。
- **可插拔分帧策略**：支持按空闲时间切帧（`idleMs`）、按十六进制分隔符切帧（如 `0D 0A`）以及按固定字节长度切帧。
- **高精度报文收发**：支持 HEX 与文本收发（UTF-8 / GBK / GB18030）、文本行尾符自动附加（`\r\n` / `\n` / `\r`）、按需开启 Modbus CRC16 校验与一键修正；循环发送与顺序发送由 Rust 后端异步定时器精确调度。
- **高性能日志、流量统计与离线存储**：
  - 使用内嵌 SQLite（WAL 模式）统一持久化连接配置、常用报文、自动回复规则、界面偏好与全部通信会话日志，后台异步批量落盘不阻塞收发。
  - 支持日志搜索（HEX/文本/对端地址）、方向筛选、重复帧折叠、窗口化渲染、实时 RX/TX 字节与帧数统计、历史会话回放与一键重发，以及导出 JSONL 与导入/导出 JSON 配置包。
- **内置工具箱**：集成校验计算器（CRC16-Modbus / CCITT-FALSE / XMODEM / SUM8 / XOR8）、本机活跃 IP 查看、IPv4 子网计算器与 Wake-on-LAN（局域网唤醒）。

- **官方签名在线更新**：基于 Tauri 2 官方 `tauri-plugin-updater` + `tauri-plugin-process` 构建，采用 Minisign Ed25519 公私钥签名校验与静态 `latest.json` 清单（不受 GitHub API 匿名限流影响，兼容系统 HTTP/SOCKS5 代理，并在 macOS 下使用 LaunchServices 优雅重启）。

## 架构说明

NetBox 采用清晰分层的纯原生 Rust 内核 + Vue 3 展示层架构：

```text
web/                         # Vue 3 + TypeScript + Element Plus 界面层
├── src/types/               # 按领域拆分的协议、存储、自动化与更新类型契约
├── src/services/            # 纯 Tauri IPC 命令与 Channel 通信服务层
├── src/stores/              # 按领域拆分的响应式状态与业务编排（连接/存储/自动化/系统更新）
├── src/shared/              # 纯函数校验、HEX 解析、重复帧折叠与子网计算库
└── src/components/          # 工作台、日志、发送、设置与工具箱视图组件

src-tauri/                   # Rust 通信内核与桌面应用
├── src/error.rs             # 统一 AppError / AppResult 中文错误模型
├── src/models/              # 领域数据模型（transport / storage / automation / updater）
├── src/commands/            # 纯薄 Tauri IPC 命令控制器（按领域拆分）
├── src/modules/             # 核心业务引擎
│   ├── transport/           # 异步传输层（tcp_client / tcp_server / udp / serial）与 16ms 批量合帧
│   ├── framer.rs            # 可插拔分帧器（空闲超时 / 分隔符 / 固定长度）
│   ├── encoding.rs          # UTF-8 / GBK / GB18030 严格编解码与 HEX 工具
│   ├── scheduler.rs         # 后端高精度循环发送 / 顺序发送调度器
│   ├── storage.rs           # 内嵌 SQLite 存储引擎（WAL + 异步批量帧落盘）
│   ├── auto_reply.rs        # 智能自动回复与防风暴熔断引擎
│   ├── macros.rs            # 动态变量宏与自定义宏变量引擎
│   ├── net_tools.rs         # 本机 IP 枚举与 Wake-on-LAN
│   ├── system.rs            # 本地数据目录概览与安全外链打开
│   └── updater.rs           # 官方签名更新服务与跨平台优雅重启
└── tests/                   # Rust 端到端集成测试（回环 TCP/UDP、PTY 伪终端、调度器与落盘）
```

## 开发环境

开发与本地构建仅需 **Node.js 20+** 与 **Rust（stable）**。

安装依赖并启动开发模式：

```bash
npm ci
npm run desktop:dev
```

## 测试与构建

```bash
npm run lint           # ESLint 代码检查
npm run typecheck      # Vue + TypeScript 类型检查
npm run test:web       # 前端纯函数单元测试
npm run test:rust      # Rust 单元与端到端通信集成测试
npm run clippy         # Rust Clippy 静态检查
npm test               # 依次执行前端与 Rust 全部测试
npm run desktop:build  # 构建当前平台的安装包
```

## 数据目录

应用离线数据（连接配置、常用报文、偏好设置与历史会话日志）统一保存在用户主目录下的 `~/.netbox/netbox.db`：

- **macOS**：`~/.netbox/netbox.db`
- **Windows**：`%USERPROFILE%\.netbox\netbox.db`

## License

本项目采用 [MIT License](LICENSE)。

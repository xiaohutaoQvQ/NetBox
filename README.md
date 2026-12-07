# ProbeDock

面向 **Apple 芯片 Mac** 的开源桌面通信调试工具。ProbeDock 将 TCP 客户端、TCP 服务端、UDP 和串口通信集中在一个工作台中，方便调试设备、查看报文和复用常用指令。

**[下载最新版本 / Download latest release](https://github.com/xiaohutaoQvQ/ProbeDock/releases/latest)** · [所有版本 / All releases](https://github.com/xiaohutaoQvQ/ProbeDock/releases)

适用于 Apple 芯片 Mac。下载 `macos-arm64.zip`，应用已包含 Java 运行时，使用者无需单独安装 Java。

**ProbeDock** is an open-source communication debugging tool for **macOS on Apple Silicon**. It brings TCP client and server, UDP, and serial connections into one desktop workspace. The packaged app includes its Java runtime; end users do not need to install Java separately.

![ProbeDock 工作台，显示通信日志和报文发送区域](docs/images/probedock-workspace.png)

*工作台界面预览：截图使用隔离环境，未连接真实设备。*

### Features

- Send and inspect TCP, UDP, and serial data as text or hexadecimal bytes.
- Use UTF-8, GBK, or GB18030 for text, with configurable encoding for sending and display.
- Save common messages, schedule repeated or sequential sends, and calculate CRC16, SUM8, and XOR8 checksums.
- Filter and fold communication logs, record sessions as JSONL, and restore connection settings and workspace preferences.

For development, macOS on Apple Silicon, Node.js 20+, Java 17 JDK, Maven, Rust, and Xcode Command Line Tools are required; backend integration tests also require Python 3. Run `npm ci` and `npm run desktop:dev` to start the development app. Build with `npm run desktop:build`; see the sections below for testing and packaging details.

## 功能特点

- **连接管理**：保存多组 TCP 客户端、TCP 服务端、UDP 和串口配置，在连接区按类型选择；支持同时管理多个连接。
- **报文收发**：以 HEX 或文本发送，支持多行文本、常用报文、循环发送和按顺序发送。
- **通信日志**：按空闲时间分帧，支持 HEX 和文本显示、方向与内容过滤、重复帧折叠以及 JSONL 会话记录。
- **编码与校验**：发送和日志显示可分别选择 UTF-8、GBK 或 GB18030；支持 CRC16-Modbus、CRC16-CCITT-FALSE、CRC16-XMODEM、SUM8 和 XOR8。
- **桌面体验**：支持明暗主题，记住连接配置、发送草稿和操作台宽度。重新打开应用后需要手动建立连接，循环发送不会自动启动。

文本发送会按所选编码转换为字节；HEX 发送按输入的字节原样发送。使用 GB18030 发送 ZPL 时，请将发送编码设为 GB18030，并确认打印机模板的编码设置和字体与之匹配；模板变量需在发送前替换。

## 下载与安装

1. 打开 [最新版本下载页](https://github.com/xiaohutaoQvQ/ProbeDock/releases/latest)，在 **Assets** 下下载 `ProbeDock-版本号-macos-arm64.zip`；GitHub 自动提供的 Source code 是源码，不是应用安装包。
2. 解压 ZIP，将 `ProbeDock.app` 拖入“应用程序”文件夹，然后打开。
3. 首次运行可按下方“快速使用”创建连接。应用内置 Java，无需另行安装。

当前发布版本使用 ad hoc 本地签名，未经过 Apple Developer ID 签名或公证，首次打开时 macOS 可能阻止运行或显示安全提示。请先确认下载来源；如果系统阻止打开可信的应用，可参照 [Apple 官方说明](https://support.apple.com/zh-cn/102445)在“系统设置”中处理。

本项目当前面向 Apple 芯片 Mac，其他处理器及 macOS 版本的兼容性请以实际测试为准。自动化测试不替代真实串口设备测试。

## 快速使用

1. 打开应用，点击顶部的 **连接配置**。
2. 选择 TCP 客户端、TCP 服务端、UDP 或串口，填写参数后点击 **保存并选择**。串口设备未出现时可点击 **刷新**。
3. 在连接区通过级联下拉框选择配置，按需调整空闲切帧间隔，再点击 **连接**、**监听**、**启动** 或 **打开**。
4. 在发送区选择目标和 HEX／文本格式，输入报文后点击 **发送**；常用内容可保存到 **常用报文**。收发结果显示在左侧通信日志中。

TCP 服务端会向已连接的客户端广播发送。UDP 如果同时配置了远端地址和端口，会发送到该目标；否则回复最近收到数据的对端，尚未收到数据时不能发送。

## 开发环境

开发和打包需要：

- Apple 芯片 Mac 和 macOS。
- Node.js 20 或以上、Java 17 JDK、Maven、Rust 和 Xcode Command Line Tools。
- Python 3，用于运行通信内核集成测试。

在项目根目录安装依赖并启动开发版：

```bash
npm ci
npm run desktop:dev
```

开发脚本会编译 Java 内核、准备 Java 运行时并启动桌面窗口。打包后的应用内置精简 Java 运行时，无需另外安装 Java 或单独启动后端。

## 检查与打包

```bash
npm run lint           # 代码检查
npm run typecheck      # 前端类型检查
npm run test:web       # 前端单元测试
npm run test:backend   # 通信内核集成测试
npm run desktop:build  # 构建 macOS 应用
```

也可以运行 `npm test`，依次执行前端和通信内核测试。`test:backend` 使用本机回环 TCP、UDP 和伪终端验证通信，无需实体串口；真实设备兼容性仍需连接设备实测。

构建产物：

```text
src-tauri/target/release/bundle/macos/ProbeDock.app
```

未签名和公证的构建在其他 Mac 上可能需要通过 macOS 的安全提示。

## 架构与数据

ProbeDock 使用 **Tauri + Vue 3 + Element Plus + Java**：

- `web/`：Vue 界面、连接配置、报文操作和前端共享逻辑。
- `desktop-backend/`：Java 通信内核，使用 jSerialComm 支持串口。
- `src-tauri/`：桌面窗口、Java 进程生命周期和应用资源配置。
- `tests/`：前端单元测试和通信内核集成测试。
- `third-party/`：第三方依赖许可与声明。

Tauri 自动启动 Java 内核，双方通过子进程的标准输入和输出交换消息，不开放本地后端服务端口。连接配置、常用报文、发送草稿和界面偏好保存在桌面 WebView 的本地存储中，与原浏览器版隔离；通信会话以 JSONL 文件保存在 `~/.commprobe/sessions/`。

## License

本项目采用 [MIT License](LICENSE)。第三方依赖的许可信息见 [third-party/README.md](third-party/README.md)。

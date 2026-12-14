# MonitorSwitch

**Cross-platform bidirectional shared-monitor switcher (Windows + macOS)** built with **Tauri v2**, Rust, React, TypeScript, and Tailwind CSS.

一款轻量、现代的跨平台桌面工具，用于在 **Windows** 与 **macOS (Apple Silicon)** 之间一键双向切换共用显示器：自动同步 **DDC/CI 信号源切换（VCP `0x60`）** 与 **Windows 单/双屏显示拓扑**，并通过局域网 API + mDNS 自动发现实现零阻力联动。

---

## 核心特性 / Features

- **双向一键联动 / Bidirectional Switching**
  - **切到 Mac**：Windows 通过 DDC/CI 将共用显示器切换至 Mac 信号源（如 USB-C / DP-2），随后自动将 Windows 切换为单屏（仅保留主屏），避免鼠标/窗口迷失在看不见的副屏。
  - **切回 Windows**：Mac 通知 Windows 恢复扩展双屏拓扑（带显式双路径回退，唤醒休眠/热插拔更稳定），延迟后通过 Apple Silicon 原生 `IOAVService` DDC/CI（支持自动回退 `m1ddc`）将共用屏切回 Windows 信号源（如 DP-1）。
- **轻量常驻托盘 / Menu Bar First**
  - 关闭主窗口自动隐藏到系统托盘 / macOS 菜单栏，极低内存占用；支持自定义左键托盘行为（一键切换或打开控制面板）。
- **零手动查 IP / mDNS Discovery**
  - 内置 `_monitorswitch._tcp.local.` 局域网服务广播与扫描（绝不广播 Token），一键发现对端设备并自动填入主机名/IP/端口。
- **安全与易用 / Security & Polish**
  - 首次运行自动生成高熵随机共享 Token，采用常量时间校验（支持 `X-Auth-Token` 请求头与兼容旧版 `?token=`）。
  - Windows 端内置一键配置防火墙（仅放行 LocalSubnet 入站 TCP 端口）与旧版 v0.1 配置导入。
  - 完整支持浅色 / 深色 / 跟随系统主题，以及命令行无头模式（`--toggle`、`--to-mac`、`--to-win`、`--status`）。

---

## 架构概览 / Architecture

```text
MonitorSwitch (Tauri v2)
├── src/                         # React 19 + TypeScript + Tailwind v4 UI
│   └── components/
│       ├── Header.tsx           # 角色标识、对端连接状态、刷新与主题切换
│       ├── DashboardTab.tsx     # 一键切换主控卡、实时显示器拓扑、最近动态
│       ├── SetupTab.tsx         # 显示器映射、VCP 信号源预设、mDNS 扫描与 Token 配对
│       └── SettingsTab.tsx      # 运行偏好、开机自启、防火墙助手、实时诊断日志
├── src-tauri/
│   ├── src/
│   │   ├── config.rs            # 统一配置持久化 + 随机 Token + v0.1 配置导入
│   │   ├── controller.rs        # 双向切换状态机与并发互斥协调
│   │   ├── network.rs           # Axum 局域网 API 服务、Reqwest 客户端、mDNS 广播与扫描
│   │   ├── tray.rs              # 跨平台系统托盘 / macOS 菜单栏交互
│   │   └── display/
│   │       ├── windows.rs       # Win32 QueryDisplayConfig / SetDisplayConfig + dxva2 DDC/CI
│   │       └── macos.rs         # Apple Silicon IOAVService FFI + m1ddc 自动回退
│   └── native/macos_ddc.m       # 原生 Objective-C CoreGraphics + IOKit IOAVService DDC/CI
└── prototype/                   # 归档的 v0.1 C# / Swift 原型（已脱敏）
```

---

## 快速上手 / Setup Guide

### 1. Windows 端（主机角色 `windows_host`）
1. 安装并启动 MonitorSwitch（默认以 `Windows 主机` 运行，配置保存在 `%APPDATA%\MonitorSwitch\config.json`）。
2. 在 **显示器与配对** 中选择 **共用显示器** 与 **保留主屏**，并确认 Windows / Mac 对应的 DDC/CI 输入源编码（常见：`DP-1 = 15`，`DP-2 / USB-C = 16`，`HDMI-1 = 17`，`HDMI-2 = 18`，`USB-C Alt = 27`）。
3. 复制系统自动生成的 **共享安全 Token**。
4. 在 **偏好与诊断** 中点击 **配置防火墙放行**，允许同局域网设备访问默认 TCP `18765` 端口。

### 2. macOS 端（客户端角色 `mac_client`）
1. 安装并启动 MonitorSwitch（默认以 `Mac 客户端` 运行，配置保存在 `~/.config/monitorswitch/config.json`）。
2. 首次访问局域网时请在 macOS 隐私弹窗中允许 **本地网络** 权限。
3. 在 **显示器与配对** 中点击 **扫描局域网设备** 自动填入 Windows 主机信息，粘贴 Windows 端的 **共享安全 Token**，选择共用显示器并点击 **测试对端连接**。
4. （可选）macOS 优先使用内置的原生 Apple Silicon `IOAVService` DDC/CI；如遇特定显示器兼容问题，可安装 [`m1ddc`](https://github.com/waydabber/m1ddc) (`brew install m1ddc`) 作为自动回退通道。

---

## LAN API & CLI

Windows 主机监听 `0.0.0.0:<listenPort>`（认证支持 `X-Auth-Token` 请求头或 `?token=`）：

| Endpoint | Method | Auth | Description |
| --- | --- | --- | --- |
| `/ping` | `GET` | Public | 健康检查（返回版本、主机名、角色） |
| `/status` | `GET` | Token | 当前模式（`dual`/`single`）与本机显示器状态 |
| `/monitors` | `GET` | Token | 枚举显示器详情与当前 VCP `0x60` |
| `/to-mac` | `POST` / `GET` | Token | 共用屏切到 Mac 信号源并切 Windows 单屏 |
| `/to-win` | `POST` / `GET` | Token | 恢复 Windows 双屏（支持 `?noddc=1` 跳过 Win 侧 DDC） |
| `/toggle` | `POST` / `GET` | Token | 自动在双屏与单屏间切换 |

命令行支持：

```bash
MonitorSwitch --status
MonitorSwitch --toggle
MonitorSwitch --to-mac
MonitorSwitch --to-win
```

---

## 本地开发与构建 / Development

需要 Node.js 20+ 与 Rust stable 工具链：

```bash
# 安装前端依赖
npm install

# 本地开发模式
npm run tauri dev

# 前端类型检查与构建
npm run build

# 运行 Rust 单元测试
cd src-tauri && cargo test

# 构建当前平台安装包（Windows NSIS/MSI 或 macOS DMG/App）
npm run tauri build
```

---

## License

MIT

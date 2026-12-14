# MonitorSwitch (macOS 轻量菜单栏版)

## 安装方法
1. 解压 `MonitorSwitch-macOS-Setup.zip`。
2. 双击 **`双击安装-MonitorSwitch.command`**（首次若提示“无法验证开发者”，**右键 → 打开** 一次即可）。
3. 安装脚本会自动检测/安装 `m1ddc`，在本机编译签名生成原生 Apple Silicon 菜单栏应用 `/Applications/MonitorSwitch.app` 并自动启动。

## 使用方法
点击顶部菜单栏的双屏图标即可：
- **切回 Windows（唤醒双屏 + TCL → DP）**
- **切到 Mac（拉回 TCL + Win 切单屏）**
- 检查 Windows 局域网连接状态、开关开机自启、打开配置文件 (`~/.config/monitorswitch/config.json`)。

## 卸载
双击 **`卸载-MonitorSwitch.command`** 即可。

#!/usr/bin/env bash
set -euo pipefail

echo "正在卸载 MonitorSwitch..."
pkill -x "MonitorSwitch" >/dev/null 2>&1 || true
rm -rf "/Applications/MonitorSwitch.app"
rm -f "${HOME}/Library/LaunchAgents/com.monitorswitch.app.plist"
echo "已卸载 /Applications/MonitorSwitch.app 及开机自启（配置保留在 ~/.config/monitorswitch）。"
read -n 1 -s -r -p "按任意键关闭此窗口..."

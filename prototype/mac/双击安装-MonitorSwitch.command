#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
APP_NAME="MonitorSwitch"
APP_BUNDLE="/Applications/${APP_NAME}.app"
CONFIG_DIR="${HOME}/.config/monitorswitch"
PLIST_PATH="${HOME}/Library/LaunchAgents/com.monitorswitch.app.plist"

echo "=========================================="
echo "   MonitorSwitch (macOS 轻量菜单栏版) 安装"
echo "=========================================="
echo ""

# 1. 检查并安装 m1ddc
M1DDC=""
for p in "/opt/homebrew/bin/m1ddc" "/usr/local/bin/m1ddc" "$(command -v m1ddc 2>/dev/null || true)"; do
  if [ -n "$p" ] && [ -x "$p" ]; then
    M1DDC="$p"
    break
  fi
done

if [ -z "$M1DDC" ]; then
  echo "[1/5] 未检测到 m1ddc，尝试通过 Homebrew 自动安装..."
  BREW=""
  for b in "/opt/homebrew/bin/brew" "/usr/local/bin/brew" "$(command -v brew 2>/dev/null || true)"; do
    if [ -n "$b" ] && [ -x "$b" ]; then
      BREW="$b"
      break
    fi
  done
  if [ -n "$BREW" ]; then
    "$BREW" install m1ddc
  else
    echo "错误：未找到 Homebrew，请先安装 Homebrew 后运行: brew install m1ddc"
    read -n 1 -s -r -p "按任意键退出..."
    exit 1
  fi
else
  echo "[1/5] 已检测到 m1ddc: $M1DDC"
fi

# 2. 检查 swiftc
if ! command -v swiftc >/dev/null 2>&1; then
  echo "[2/5] 未检测到 Swift 编译器，正在触发安装 Xcode Command Line Tools..."
  xcode-select --install || true
  echo "请在弹窗完成安装后，重新双击本安装程序。"
  read -n 1 -s -r -p "按任意键退出..."
  exit 1
fi
echo "[2/5] 正在本机编译原生 Apple Silicon 应用 (${APP_NAME}.app)..."

# 3. 停止旧实例
pkill -x "$APP_NAME" >/dev/null 2>&1 || true
sleep 0.3

# 4. 构建 .app Bundle
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

BUILD_APP="${TMP_DIR}/${APP_NAME}.app"
mkdir -p "${BUILD_APP}/Contents/MacOS" "${BUILD_APP}/Contents/Resources"

swiftc -O -framework Cocoa \
  "${SCRIPT_DIR}/MonitorSwitch.swift" \
  -o "${BUILD_APP}/Contents/MacOS/${APP_NAME}"

cp "${SCRIPT_DIR}/config.json" "${BUILD_APP}/Contents/Resources/config.json"

cat > "${BUILD_APP}/Contents/Info.plist" << 'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>zh_CN</string>
    <key>CFBundleExecutable</key>
    <string>MonitorSwitch</string>
    <key>CFBundleIdentifier</key>
    <string>com.monitorswitch.app</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>MonitorSwitch</string>
    <key>CFBundleDisplayName</key>
    <string>MonitorSwitch</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>1.0.0</string>
    <key>CFBundleVersion</key>
    <string>1</string>
    <key>LSMinimumSystemVersion</key>
    <string>12.0</string>
    <key>LSUIElement</key>
    <true/>
    <key>NSAppTransportSecurity</key>
    <dict>
        <key>NSAllowsLocalNetworking</key>
        <true/>
    </dict>
</dict>
</plist>
EOF

echo "[3/5] 正在安装到 /Applications/${APP_NAME}.app ..."
rm -rf "$APP_BUNDLE"
cp -R "$BUILD_APP" "$APP_BUNDLE"
xattr -cr "$APP_BUNDLE" >/dev/null 2>&1 || true
codesign --force --deep --sign - "$APP_BUNDLE" >/dev/null 2>&1 || true

# 5. 初始化用户配置（升级时保留已有配置）与开机自启
echo "[4/5] 正在写入配置与开机自启..."
mkdir -p "$CONFIG_DIR"
if [ ! -f "${CONFIG_DIR}/config.json" ]; then
  cp "${SCRIPT_DIR}/config.json" "${CONFIG_DIR}/config.json"
fi

mkdir -p "${HOME}/Library/LaunchAgents"
cat > "$PLIST_PATH" << EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>com.monitorswitch.app</string>
    <key>ProgramArguments</key>
    <array>
        <string>${APP_BUNDLE}/Contents/MacOS/${APP_NAME}</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
</dict>
</plist>
EOF

echo "[5/5] 正在启动 MonitorSwitch..."
open "$APP_BUNDLE"

echo ""
echo "=========================================="
echo "  安装完成！请点击屏幕右上角菜单栏双屏图标操作"
echo "=========================================="
echo ""
read -n 1 -s -r -p "按任意键关闭此窗口..."

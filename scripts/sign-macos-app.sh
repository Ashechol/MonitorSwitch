#!/usr/bin/env bash
set -euo pipefail

BUNDLE_DIR="src-tauri/target/release/bundle"
APP_PATH=""
DMG_PATH=""
BUNDLE_ID="io.github.ashechol.monitorswitch"
SIGN_IDENTITY="${APPLE_SIGNING_IDENTITY:--}"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --bundle-dir)
      BUNDLE_DIR="$2"
      shift 2
      ;;
    --app)
      APP_PATH="$2"
      shift 2
      ;;
    --dmg)
      DMG_PATH="$2"
      shift 2
      ;;
    --identifier)
      BUNDLE_ID="$2"
      shift 2
      ;;
    --sign-identity)
      SIGN_IDENTITY="$2"
      shift 2
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

if [[ -z "$APP_PATH" ]]; then
  APP_PATH="${BUNDLE_DIR}/macos/MonitorSwitch.app"
fi

if [[ ! -d "$APP_PATH" ]]; then
  echo "Error: macOS app bundle not found at: $APP_PATH" >&2
  exit 1
fi

verify_bundle_signature() {
  local target_app="$1"
  local label="$2"

  echo "==> Verifying signature (${label}): ${target_app}"
  codesign --verify --deep --strict --verbose=2 "$target_app"

  local info
  info="$(codesign -dvv "$target_app" 2>&1)"
  echo "$info"

  if ! grep -q "^Identifier=${BUNDLE_ID}$" <<< "$info"; then
    echo "Error (${label}): expected Identifier=${BUNDLE_ID}" >&2
    exit 1
  fi
  if grep -q "Info.plist=not bound" <<< "$info"; then
    echo "Error (${label}): Info.plist is NOT bound!" >&2
    exit 1
  fi
  if ! grep -q "^Info.plist entries=" <<< "$info"; then
    echo "Error (${label}): expected bound Info.plist entries count" >&2
    exit 1
  fi
}

echo "==> Clearing extended attributes on ${APP_PATH}"
xattr -cr "$APP_PATH"

echo "==> Signing ${APP_PATH} (identity='${SIGN_IDENTITY}', identifier='${BUNDLE_ID}')"
codesign --force --deep --sign "$SIGN_IDENTITY" --identifier "$BUNDLE_ID" "$APP_PATH"

verify_bundle_signature "$APP_PATH" ".app bundle"

# Determine target DMG path
if [[ -z "$DMG_PATH" ]]; then
  DMG_DIR="${BUNDLE_DIR}/dmg"
  mkdir -p "$DMG_DIR"
  existing_dmg="$(find "$DMG_DIR" -maxdepth 1 -name '*.dmg' -print -quit 2>/dev/null || true)"
  if [[ -n "$existing_dmg" ]]; then
    DMG_PATH="$existing_dmg"
  else
    VERSION="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "${APP_PATH}/Contents/Info.plist" 2>/dev/null || echo '2.0.0')"
    ARCH="$(uname -m)"
    if [[ "$ARCH" == "arm64" ]]; then
      ARCH="aarch64"
    fi
    DMG_PATH="${DMG_DIR}/MonitorSwitch_${VERSION}_${ARCH}.dmg"
  fi
fi

WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/monitorswitch-dmg.XXXXXX")"
STAGE_DIR="${WORK_DIR}/stage"
MOUNT_DIR="${WORK_DIR}/mount"
MOUNTED=0

cleanup() {
  if [[ "$MOUNTED" -eq 1 ]]; then
    hdiutil detach "$MOUNT_DIR" -force >/dev/null 2>&1 || true
  fi
  rm -rf "$WORK_DIR"
}
trap cleanup EXIT

mkdir -p "$STAGE_DIR" "$MOUNT_DIR"
echo "==> Staging signed .app for DMG rebuild: ${DMG_PATH}"
ditto "$APP_PATH" "${STAGE_DIR}/MonitorSwitch.app"
ln -s /Applications "${STAGE_DIR}/Applications"

rm -f "$DMG_PATH"
hdiutil create \
  -volname "MonitorSwitch" \
  -srcfolder "$STAGE_DIR" \
  -ov \
  -format UDZO \
  "$DMG_PATH"

echo "==> Mounting rebuilt DMG to verify embedded .app signature"
hdiutil attach -readonly -nobrowse -mountpoint "$MOUNT_DIR" "$DMG_PATH" >/dev/null
MOUNTED=1

verify_bundle_signature "${MOUNT_DIR}/MonitorSwitch.app" "DMG embedded .app"

hdiutil detach "$MOUNT_DIR" >/dev/null
MOUNTED=0

echo "==> Done! Signed .app and verified .dmg are ready:"
echo "    APP: ${APP_PATH}"
echo "    DMG: ${DMG_PATH}"

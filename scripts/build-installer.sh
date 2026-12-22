#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
"$ROOT/scripts/build-app.sh"
swift build --package-path "$ROOT/macos" -c release --product EasySmartInputInstaller
STAGING="$(mktemp -d "$ROOT/dist/.easysmartinput-installer.XXXXXX")"
trap 'rm -rf "$STAGING"' EXIT
INSTALLER="$STAGING/安裝 EasySmartInput.app"
PAYLOAD="$INSTALLER/Contents/Resources/Payload/EasySmartInput.app"
mkdir -p "$INSTALLER/Contents/MacOS" "$INSTALLER/Contents/Resources/Payload"
cp "$ROOT/macos/.build/release/EasySmartInputInstaller" "$INSTALLER/Contents/MacOS/"
ditto "$ROOT/dist/EasySmartInput.app" "$PAYLOAD"
cp "$ROOT/dist/EasySmartInput.app/Contents/Resources/EasySmartInput.icns" "$INSTALLER/Contents/Resources/"
cp "$ROOT/macos/Resources/DMG-安裝說明.txt" "$INSTALLER/Contents/Resources/安裝說明.txt"
cp "$ROOT/THIRD_PARTY_NOTICES.md" "$INSTALLER/Contents/Resources/THIRD_PARTY_NOTICES.txt"
cp "$ROOT/LICENSE" "$ROOT/version.json" "$INSTALLER/Contents/Resources/"
python3 - "$PAYLOAD/Contents/Info.plist" "$INSTALLER/Contents/Info.plist" <<'PLIST'
import plistlib, sys
with open(sys.argv[1], 'rb') as f:
    payload = plistlib.load(f)
info = {
    'CFBundleIdentifier': 'dev.easysmartinput.installer',
    'CFBundleExecutable': 'EasySmartInputInstaller',
    'CFBundleName': '安裝 EasySmartInput',
    'CFBundleDisplayName': '安裝 EasySmartInput',
    'CFBundlePackageType': 'APPL',
    'CFBundleIconFile': 'EasySmartInput.icns',
    'CFBundleShortVersionString': payload['CFBundleShortVersionString'],
    'CFBundleVersion': payload['CFBundleVersion'],
    'LSMinimumSystemVersion': payload['LSMinimumSystemVersion'],
    'NSHighResolutionCapable': True,
    'NSPrincipalClass': 'NSApplication',
}
with open(sys.argv[2], 'wb') as f:
    plistlib.dump(info, f)
PLIST
plutil -lint "$INSTALLER/Contents/Info.plist"
codesign --verify --deep --strict "$PAYLOAD"
codesign --force --sign - "$INSTALLER"
codesign --verify --deep --strict "$INSTALLER"
rm -rf "$ROOT/dist/安裝 EasySmartInput.app"
mv "$INSTALLER" "$ROOT/dist/安裝 EasySmartInput.app"
printf 'Built %s\n' "$ROOT/dist/安裝 EasySmartInput.app"

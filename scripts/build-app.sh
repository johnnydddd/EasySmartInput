#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
"$ROOT/scripts/prepare-dictionaries.sh"
"$ROOT/scripts/build-core.sh"
swift build --package-path "$ROOT/macos" -c release --product EasySmartInputIME
mkdir -p "$ROOT/dist"
STAGING="$(mktemp -d "$ROOT/dist/.easysmartinput-build.XXXXXX")"
trap 'rm -rf "$STAGING"' EXIT
APP="$STAGING/EasySmartInput.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/dictionaries"
cp "$ROOT/macos/.build/release/EasySmartInputIME" "$APP/Contents/MacOS/"
cp "$ROOT/macos/Resources/Info.plist" "$APP/Contents/"
for localization in "$ROOT/macos/Resources/"*.lproj; do
    ditto "$localization" "$APP/Contents/Resources/$(basename "$localization")"
done
cp "$ROOT/resources/english-terms.txt" "$ROOT/THIRD_PARTY_NOTICES.md" "$APP/Contents/Resources/"
cp "$ROOT/resources/dictionaries/manifest.json" "$ROOT/resources/dictionaries/compiler.Cargo.lock" "$APP/Contents/Resources/dictionaries/"
ditto "$ROOT/resources/dictionaries/generated" "$APP/Contents/Resources/dictionaries/generated"
swift "$ROOT/scripts/make-icons.swift" "$STAGING/icons"
iconutil -c icns "$STAGING/icons/EasySmartInput.iconset" -o "$APP/Contents/Resources/EasySmartInput.icns"
cp "$STAGING/icons/EasySmartInput.pdf" "$APP/Contents/Resources/"
plutil -lint "$APP/Contents/Info.plist"
codesign --force --sign - "$APP"
codesign --verify --deep --strict "$APP"
rm -rf "$ROOT/dist/EasySmartInput.app"
mv "$APP" "$ROOT/dist/EasySmartInput.app"
PREVIEW="$ROOT/dist/EasySmartInput Preview.app"
rm -rf "$PREVIEW"
ditto "$ROOT/dist/EasySmartInput.app" "$PREVIEW"
python3 - "$PREVIEW/Contents/Info.plist" <<'PY'
import plistlib, sys
path = sys.argv[1]
with open(path, 'rb') as f:
    info = plistlib.load(f)
info['CFBundleIdentifier'] = 'dev.easysmartinput.preview'
info['CFBundleDisplayName'] = 'EasySmartInput 本機測試'
info['CFBundleName'] = 'EasySmartInput Preview'
info['LSUIElement'] = False
for key in list(info):
    if key.startswith(('InputMethod', 'TIS', 'tsInputMethod')) or key == 'ComponentInputModeDict':
        del info[key]
with open(path, 'wb') as f:
    plistlib.dump(info, f)
PY
codesign --force --sign - "$PREVIEW"
codesign --verify --deep --strict "$PREVIEW"
printf 'Built %s\n' "$ROOT/dist/EasySmartInput.app"

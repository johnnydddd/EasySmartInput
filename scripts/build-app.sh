#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
"$ROOT/scripts/prepare-dictionaries.sh"
"$ROOT/scripts/build-core.sh"
if [[ "${EASYSMARTINPUT_BUILD_AI:-1}" == 1 ]]; then
    "$ROOT/scripts/build-ai.sh" --helper-only
fi
# Embed the archive hash in the Mach-O. A different marker path forces a
# relink even when SwiftPM can reuse all optimized Swift object files.
IFS= read -r LINK_MARKER < "$ROOT/target/release/easysmartinput-link-path"
swift build --package-path "$ROOT/macos" -c release --product EasySmartInputIME \
    -Xlinker -sectcreate -Xlinker __TEXT -Xlinker __es_rust -Xlinker "$LINK_MARKER"
mkdir -p "$ROOT/dist"
STAGING="$(mktemp -d "$ROOT/dist/.easysmartinput-build.XXXXXX")"
trap 'rm -rf "$STAGING"' EXIT
APP="$STAGING/EasySmartInput.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/dictionaries"
cp "$ROOT/macos/.build/release/EasySmartInputIME" "$APP/Contents/MacOS/"
cp "$ROOT/macos/Resources/Info.plist" "$APP/Contents/"
python3 - "$ROOT/version.json" "$APP/Contents/Info.plist" <<'VERSION'
import json
import plistlib
import re
import sys

with open(sys.argv[1], encoding="utf-8") as f:
    release = json.load(f)
version = release.get("version")
build = release.get("build")
if not isinstance(version, str) or not re.fullmatch(r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)", version):
    raise SystemExit("version.json: expected a numeric major.minor.patch version")
if type(build) is not int or build < 1:
    raise SystemExit("version.json: build must be a positive integer")
with open(sys.argv[2], "rb") as f:
    info = plistlib.load(f)
info["CFBundleShortVersionString"] = version
info["CFBundleVersion"] = str(build)
with open(sys.argv[2], "wb") as f:
    plistlib.dump(info, f, sort_keys=False)
VERSION
cp "$ROOT/version.json" "$ROOT/LICENSE" "$APP/Contents/Resources/"
for localization in "$ROOT/macos/Resources/"*.lproj; do
    ditto "$localization" "$APP/Contents/Resources/$(basename "$localization")"
done
if [[ "${EASYSMARTINPUT_BUILD_AI:-1}" == 1 ]]; then
    mkdir -p "$APP/Contents/Resources/LocalAI"
    mkdir -p "$APP/Contents/Resources/LocalAI/EasySmartInputAI"
    cp "$ROOT/.cache/ai/coreml-runtime/EasySmartInputAI/EasySmartInputAI" "$APP/Contents/Resources/LocalAI/EasySmartInputAI/"
fi
cp "$ROOT/resources/english-terms.txt" "$ROOT/THIRD_PARTY_NOTICES.md" "$APP/Contents/Resources/"
cp "$ROOT/resources/dictionaries/domains.json" "$ROOT/target/release/domains.bin" "$APP/Contents/Resources/dictionaries/"
cp "$ROOT/resources/dictionaries/manifest.json" "$ROOT/resources/dictionaries/compiler.Cargo.lock" "$ROOT/resources/dictionaries/developer.csv" "$APP/Contents/Resources/dictionaries/"
ditto "$ROOT/resources/dictionaries/generated" "$APP/Contents/Resources/dictionaries/generated"
mkdir -p "$APP/Contents/Resources/dictionaries/opencc"
cp "$ROOT/resources/dictionaries/opencc/LICENSE" "$APP/Contents/Resources/dictionaries/opencc/"
swift "$ROOT/scripts/make-icons.swift" "$STAGING/icons"
iconutil -c icns "$STAGING/icons/InputSource.iconset" -o "$APP/Contents/Resources/InputSource.icns"
iconutil -c icns "$STAGING/icons/EasySmartInput.iconset" -o "$APP/Contents/Resources/EasySmartInput.icns"
cp "$STAGING/icons/EasySmartInput-menu-template-v2.pdf" "$APP/Contents/Resources/"
plutil -lint "$APP/Contents/Info.plist"
codesign --force --sign - "$APP"
codesign --verify --deep --strict "$APP"
python3 - "$APP/Contents/MacOS/EasySmartInputIME" "$LINK_MARKER" <<'SMOKE'
import pathlib
import subprocess
import sys
output = subprocess.check_output(["otool", "-s", "__TEXT", "__es_rust", sys.argv[1]], text=True)
words = [word for line in output.splitlines() if line.split() and len(line.split()[0]) == 16 for word in line.split()[1:]]
# otool displays 32-bit words in host byte order on little-endian macOS.
embedded = b"".join(bytes.fromhex(word)[::-1] for word in words)
if embedded != pathlib.Path(sys.argv[2]).read_bytes():
    raise SystemExit("Packaged executable has the wrong Rust archive fingerprint")
subprocess.run([sys.argv[1], "--verify-mixed-input"], check=True, timeout=20)
SMOKE
if [[ "${EASYSMARTINPUT_BUILD_AI:-1}" == 1 && "${EASYSMARTINPUT_VERIFY_AI:-0}" == 1 ]]; then
    "$APP/Contents/MacOS/EasySmartInputIME" --verify-ai-live
fi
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
from pathlib import Path
for strings in Path(path).parent.glob('Resources/*.lproj/InfoPlist.strings'):
    strings.unlink()
PY
codesign --force --sign - "$PREVIEW"
codesign --verify --deep --strict "$PREVIEW"
printf 'Built %s\n' "$ROOT/dist/EasySmartInput.app"

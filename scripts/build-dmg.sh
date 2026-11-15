#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PROJECT_ROOT="$ROOT"
# Deliver packages to the main project even when building in a linked worktree.
if TASK_COMMON_GIT="$(git -C "$ROOT" rev-parse --path-format=absolute --git-common-dir 2>/dev/null)" &&
   [[ "${TASK_COMMON_GIT##*/}" == ".git" ]]; then
    PROJECT_ROOT="$(dirname "$TASK_COMMON_GIT")"
fi
OUTPUT_DIR="$PROJECT_ROOT/dist/dmg"
"$ROOT/scripts/build-installer.sh"
APP="$ROOT/dist/EasySmartInput.app"
VERSION="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$APP/Contents/Info.plist")"
ARCH="$(lipo -archs "$APP/Contents/MacOS/EasySmartInputIME" | tr ' ' '-')"
NAME="EasySmartInput-$VERSION-$ARCH-dev.dmg"
mkdir -p "$OUTPUT_DIR"
STAGING="$(mktemp -d "$ROOT/dist/.easysmartinput-dmg.XXXXXX")"
trap 'rm -rf "$STAGING"' EXIT
mkdir -p "$STAGING/contents"
ditto "$ROOT/dist/安裝 EasySmartInput.app" "$STAGING/contents/安裝 EasySmartInput.app"
cp "$ROOT/macos/Resources/DMG-安裝說明.txt" "$STAGING/contents/安裝說明.txt"
cp "$ROOT/THIRD_PARTY_NOTICES.md" "$STAGING/contents/THIRD_PARTY_NOTICES.md"
codesign --verify --deep --strict "$STAGING/contents/安裝 EasySmartInput.app"
codesign --verify --deep --strict "$STAGING/contents/安裝 EasySmartInput.app/Contents/Resources/Payload/EasySmartInput.app"
hdiutil create -volname "EasySmartInput" -srcfolder "$STAGING/contents" \
    -fs HFS+ -format UDZO "$STAGING/$NAME"
hdiutil verify "$STAGING/$NAME"
mv -f "$STAGING/$NAME" "$OUTPUT_DIR/$NAME"
(
    cd "$OUTPUT_DIR"
    shasum -a 256 "$NAME" > "$NAME.sha256"
)
printf '已製作：%s\nSHA-256：%s\n' "$OUTPUT_DIR/$NAME" "$OUTPUT_DIR/$NAME.sha256"

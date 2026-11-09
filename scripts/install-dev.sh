#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SOURCE="$ROOT/dist/EasySmartInput.app"
DEST_ROOT="${EASYSMARTINPUT_INSTALL_DIR:-${QUICKINPUT_INSTALL_DIR:-$HOME/Library/Input Methods}}"
DEST="$DEST_ROOT/EasySmartInput.app"
if [[ ! -d "$SOURCE" ]]; then
    printf 'Run ./scripts/build-app.sh first.\n' >&2
    exit 1
fi
codesign --verify --deep --strict "$SOURCE"
mkdir -p "$DEST_ROOT"
BACKUP=""
if [[ -e "$DEST" ]]; then
    BACKUP="$DEST_ROOT/EasySmartInput.app.backup-$(date +%Y%m%d-%H%M%S)-$$"
    mv "$DEST" "$BACKUP"
fi
if ! ditto "$SOURCE" "$DEST"; then
    rm -rf "$DEST"
    [[ -z "$BACKUP" ]] || mv "$BACKUP" "$DEST"
    exit 1
fi
codesign --verify --deep --strict "$DEST"
printf '已安裝：%s\n' "$DEST"
[[ -z "$BACKUP" ]] || printf '舊版備份：%s\n' "$BACKUP"
printf '請在「系統設定 → 鍵盤 → 文字輸入 → 編輯 → ＋」加入 EasySmartInput。\n'
printf '若未出現，請先登出再登入。此指令不會切換輸入來源或變更預設鍵盤。\n'

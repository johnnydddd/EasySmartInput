#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SOURCE="$ROOT/dist/EasySmartInput.app"
DEST_ROOT="${EASYSMARTINPUT_INSTALL_DIR:-${QUICKINPUT_INSTALL_DIR:-$HOME/Library/Input Methods}}"
if [[ ! -d "$SOURCE" ]]; then
    printf 'Run ./scripts/build-app.sh first.\n' >&2
    exit 1
fi
swift run --package-path "$ROOT/macos" EasySmartInputInstallCLI "$SOURCE" "$DEST_ROOT"
printf '請在「系統設定 → 鍵盤 → 文字輸入 → 編輯 → ＋」加入 EasySmartInput。\n'
printf '若未出現，請先登出再登入。此指令不會切換輸入來源或變更預設鍵盤。\n'

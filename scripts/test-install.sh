#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TEST_DIR="$(mktemp -d)"
trap 'rm -rf "$TEST_DIR"' EXIT
EASYSMARTINPUT_INSTALL_DIR="$TEST_DIR" "$ROOT/scripts/install-dev.sh" >/dev/null
touch "$TEST_DIR/EasySmartInput.app/old-version-marker"
EASYSMARTINPUT_INSTALL_DIR="$TEST_DIR" "$ROOT/scripts/install-dev.sh" >/dev/null
python3 - "$TEST_DIR" <<'PY'
from pathlib import Path
import sys
root = Path(sys.argv[1])
backups = list(root.glob('EasySmartInput.app.backup-*'))
assert not backups, 'Upgrade retained old-version backup'
assert not list(root.glob('.EasySmartInput-install-*')), 'Upgrade leaked staging files'
assert not (root / 'EasySmartInput.app/old-version-marker').exists(), 'New install merged with old files'
print('Install checks: sandbox copy, clean replacement without retained backups passed.')
PY
codesign --verify --deep --strict "$TEST_DIR/EasySmartInput.app"

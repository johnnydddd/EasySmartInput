#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TEST_DIR="$(mktemp -d)"
trap 'rm -rf "$TEST_DIR"' EXIT
QUICKINPUT_INSTALL_DIR="$TEST_DIR" "$ROOT/scripts/install-dev.sh" >/dev/null
touch "$TEST_DIR/QuickInput.app/old-version-marker"
QUICKINPUT_INSTALL_DIR="$TEST_DIR" "$ROOT/scripts/install-dev.sh" >/dev/null
python3 - "$TEST_DIR" <<'PY'
from pathlib import Path
import sys
root = Path(sys.argv[1])
backups = list(root.glob('QuickInput.app.backup-*'))
assert len(backups) == 1, 'Existing install was not backed up exactly once'
assert (backups[0] / 'old-version-marker').is_file(), 'Backup lost existing contents'
assert not (root / 'QuickInput.app/old-version-marker').exists(), 'New install merged with old files'
print('Install checks: sandbox copy, backup preservation and clean replacement passed.')
PY
codesign --verify --deep --strict "$TEST_DIR/QuickInput.app"

#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CARGO="${CARGO:-$HOME/.cargo/bin/cargo}"
export MACOSX_DEPLOYMENT_TARGET=13.0
cd "$ROOT"
"$CARGO" build --release -p easysmartinput-ffi --locked
python3 - "$ROOT" <<'PY'
import hashlib
from pathlib import Path
import sys
root = Path(sys.argv[1])
digest = hashlib.sha256()
with (root / 'target/release/libeasysmartinput_ffi.a').open('rb') as archive:
    for chunk in iter(lambda: archive.read(1024 * 1024), b''):
        digest.update(chunk)
# The archive hash is part of the linker command itself, so SwiftPM cannot
# reuse an executable linked against older Rust code.
fingerprint = digest.hexdigest()
directory = root / 'target/release'
marker = directory / ('easysmartinput-link-' + fingerprint + '.txt')
if not marker.exists() or marker.read_text() != fingerprint:
    marker.write_text(fingerprint)
(directory / 'easysmartinput-link-path').write_text(str(marker) + '\n')
PY

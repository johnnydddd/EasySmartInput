#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
"$ROOT/scripts/build-core.sh"
IFS= read -r LINK_MARKER < "$ROOT/target/release/easysmartinput-link-path"
swift run --package-path "$ROOT/macos" \
    -Xlinker -sectcreate -Xlinker __TEXT -Xlinker __es_rust -Xlinker "$LINK_MARKER" EasySmartInputChecks

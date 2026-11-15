#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PAYLOAD="${1:-$ROOT/dist/EasySmartInput.app}"
swift run --package-path "$ROOT/macos" InstallerChecks "$PAYLOAD"

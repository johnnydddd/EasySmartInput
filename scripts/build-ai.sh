#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CARGO="${CARGO:-$HOME/.cargo/bin/cargo}"
HELPER="$ROOT/.cache/ai/helper-mlm/EasySmartInputAI"
mkdir -p "$HELPER"
if [[ "$(uname -m)" != arm64 ]]; then
    echo "Candle Metal inference requires Apple Silicon." >&2
    exit 1
fi
MACOSX_DEPLOYMENT_TARGET=13.0 "$CARGO" build --manifest-path "$ROOT/Cargo.toml" --release --locked -p easysmartinput-ai
cp "$ROOT/target/release/EasySmartInputAI" "$HELPER/"
codesign --force --sign - "$HELPER/EasySmartInputAI"
cp "$ROOT/resources/ai/"*.txt "$HELPER/"
echo "CKIP BERT MLM Metal inference helper built (checkpoint downloaded on demand)."

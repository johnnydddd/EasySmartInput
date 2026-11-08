#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CARGO="${CARGO:-$HOME/.cargo/bin/cargo}"
export MACOSX_DEPLOYMENT_TARGET=13.0
cd "$ROOT"
"$CARGO" build --release -p quickinput-ffi --locked

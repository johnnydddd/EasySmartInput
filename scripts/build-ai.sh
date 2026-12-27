#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CACHE="$ROOT/.cache/ai/coreml-runtime"
HELPER="$CACHE/EasySmartInputAI"
CONVERTER="$ROOT/scripts/ai/coreml-comparison/convert.py"
PREPARE="$ROOT/scripts/ai/prepare-coreml-checkpoint.py"

if [[ "$(uname -m)" != arm64 ]]; then
    echo "Core ML inference requires Apple Silicon." >&2
    exit 1
fi

mkdir -p "$HELPER"
swiftc -O -target arm64-apple-macos13 "$ROOT"/macos/Sources/EasySmartInputCoreML/*.swift -o "$HELPER/EasySmartInputAI"
codesign --force --sign - "$HELPER/EasySmartInputAI"

# Cache the reproducible model by checkpoint, conversion source and toolchain.
FINGERPRINT="$(/usr/bin/shasum -a 256 "$CONVERTER" "$PREPARE" "$ROOT/scripts/ai/coreml-comparison/worker.py" | /usr/bin/shasum -a 256 | cut -d ' ' -f 1)-$(sw_vers -buildVersion)"
if [[ ! -d "$HELPER/CKIP.mlmodelc" || ! -f "$HELPER/vocab.txt" || ! -f "$CACHE/fingerprint" || "$(<"$CACHE/fingerprint")" != "$FINGERPRINT" ]]; then
    UV="$(command -v uv || true)"
    if [[ -z "$UV" && -x "$HOME/.local/bin/uv" ]]; then UV="$HOME/.local/bin/uv"; fi
    if [[ -z "$UV" ]]; then
        echo "Install uv to build the Core ML model, or set EASYSMARTINPUT_BUILD_AI=0." >&2
        exit 1
    fi
    STAGING="$(mktemp -d "$CACHE/.model-build.XXXXXX")"
    trap 'rm -rf "$STAGING"' EXIT
    python3 "$PREPARE" "$CACHE/checkpoint" \
        "$HOME/Library/Application Support/EasySmartInput/Models/ckip-bert-base-chinese-mlm"
    "$UV" venv --allow-existing --python 3.11 "$CACHE/venv"
    "$UV" pip install --python "$CACHE/venv/bin/python" \
        coremltools==9.0 torch==2.7.0 transformers==4.52.4 tokenizers==0.21.4 numpy==2.2.6
    "$CACHE/venv/bin/python" "$CONVERTER" "$CACHE/checkpoint" "$STAGING/CKIP.mlpackage"
    "$HELPER/EasySmartInputAI" --compile "$STAGING/CKIP.mlpackage" "$STAGING/CKIP.mlmodelc"
    rm -rf "$HELPER/CKIP.mlmodelc"
    mv "$STAGING/CKIP.mlmodelc" "$HELPER/"
    cp "$CACHE/checkpoint/vocab.txt" "$HELPER/"
    printf '%s\n' "$FINGERPRINT" > "$CACHE/fingerprint"
fi
cp "$ROOT/resources/ai/CKIP-GPL-3.0.txt" "$HELPER/"
echo "CKIP BERT Core ML inference helper built."

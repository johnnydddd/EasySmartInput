#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CACHE="$ROOT/.cache/ai/coreml-runtime"
HELPER="$CACHE/EasySmartInputAI"
CONVERTER="$ROOT/scripts/ai/coreml-comparison/convert.py"
BUILDER="$ROOT/scripts/ai/build-coreml-model.py"
PREPARE="$ROOT/scripts/ai/prepare-coreml-checkpoint.py"

if [[ "$(uname -m)" != arm64 ]]; then
    echo "Core ML inference requires Apple Silicon." >&2
    exit 1
fi

mkdir -p "$HELPER"
swiftc -swift-version 6 -O -target arm64-apple-macos13 "$ROOT"/macos/Sources/EasySmartInputCoreML/*.swift -o "$HELPER/EasySmartInputAI"
codesign --force --sign - "$HELPER/EasySmartInputAI"

if [[ "${1:-}" == --helper-only ]]; then exit 0; fi

TIER="standard"
INSTALL_LOCAL=0
CORPUS_ARGS=()
while [[ $# -gt 0 ]]; do
    case "$1" in
        --tier)
            TIER="${2:-}"
            shift 2
            ;;
        --install)
            INSTALL_LOCAL=1
            shift
            ;;
        --corpus)
            CORPUS_ARGS=(--corpus "${2:-}")
            shift 2
            ;;
        *)
            echo "Usage: $0 [--helper-only] [--tier standard|advanced] [--corpus FILE] [--install]" >&2
            exit 1
            ;;
    esac
done

UV="$(command -v uv || true)"
if [[ -z "$UV" && -x "$HOME/.local/bin/uv" ]]; then UV="$HOME/.local/bin/uv"; fi
if [[ -z "$UV" ]]; then
    echo "Install uv to build the Core ML model, or set EASYSMARTINPUT_BUILD_AI=0." >&2
    exit 1
fi

"$UV" venv --allow-existing --python 3.11 "$CACHE/venv"
"$UV" pip install --python "$CACHE/venv/bin/python" \
    coremltools==9.0 torch==2.7.0 transformers==4.52.4 tokenizers==0.21.4 numpy==2.2.6

mkdir -p "$ROOT/dist/models"

if [[ "$TIER" == "advanced" ]]; then
    ADV_OUT="$CACHE/macbert-large-coreml-v1"
    ADV_ZIP="$ROOT/dist/models/MacBERT-Large-CoreML-v1.zip"
    "$UV" run --python "$CACHE/venv/bin/python" python "$BUILDER" \
        --tier advanced \
        --steps 240 \
        --helper "$HELPER/EasySmartInputAI" \
        --output-dir "$ADV_OUT" \
        --archive "$ADV_ZIP" \
        --license-file "$ROOT/LICENSE" \
        "${CORPUS_ARGS[@]+"${CORPUS_ARGS[@]}"}"
    if [[ "$INSTALL_LOCAL" == 1 ]]; then
        DEST="$HOME/Library/Application Support/EasySmartInput/Models/macbert-large-coreml-v1"
        mkdir -p "$(dirname "$DEST")"
        rm -rf "$DEST"
        ditto "$ADV_OUT" "$DEST"
        echo "已安裝進階版 325M 雙任務模型至：$DEST"
    fi
    exit 0
fi

# 標準版 102M：快取可重現的 CKIP Core ML 模型
FINGERPRINT="$(/usr/bin/shasum -a 256 "$CONVERTER" "$PREPARE" "$ROOT/scripts/ai/coreml-comparison/worker.py" | /usr/bin/shasum -a 256 | cut -d ' ' -f 1)-$(sw_vers -buildVersion)"
if [[ ! -d "$HELPER/CKIP.mlmodelc" || ! -f "$HELPER/vocab.txt" || ! -f "$CACHE/fingerprint" || "$(<"$CACHE/fingerprint")" != "$FINGERPRINT" ]]; then
    STAGING="$(mktemp -d "$CACHE/.model-build.XXXXXX")"
    trap 'rm -rf "$STAGING"' EXIT
    "$UV" run --python "$CACHE/venv/bin/python" python "$PREPARE" "$CACHE/checkpoint" \
        "$HOME/Library/Application Support/EasySmartInput/Models/ckip-bert-base-chinese-mlm"
    "$UV" run --python "$CACHE/venv/bin/python" python "$CONVERTER" "$CACHE/checkpoint" "$STAGING/CKIP.mlpackage"
    "$HELPER/EasySmartInputAI" --compile "$STAGING/CKIP.mlpackage" "$STAGING/CKIP.mlmodelc"
    rm -rf "$HELPER/CKIP.mlmodelc"
    mv "$STAGING/CKIP.mlmodelc" "$HELPER/"
    cp "$CACHE/checkpoint/vocab.txt" "$HELPER/"
    printf '%s\n' "$FINGERPRINT" > "$CACHE/fingerprint"
fi
cp "$ROOT/resources/ai/CKIP-GPL-3.0.txt" "$HELPER/"
echo "CKIP BERT Core ML inference helper built."

"$UV" run --python "$CACHE/venv/bin/python" python - "$HELPER" "$ROOT/dist/models/CKIP-CoreML-v1.zip" <<'PYTHON'
from pathlib import Path
import shutil
import sys
import zipfile

root = Path(sys.argv[1])
files = [root / "vocab.txt", root / "CKIP-GPL-3.0.txt"]
files.extend(path for path in (root / "CKIP.mlmodelc").rglob("*") if path.is_file())
with zipfile.ZipFile(sys.argv[2], "w") as archive:
    for path in sorted(files):
        entry = zipfile.ZipInfo(path.relative_to(root).as_posix())
        entry.compress_type = zipfile.ZIP_DEFLATED
        with path.open("rb") as source, archive.open(entry, "w") as target:
            shutil.copyfileobj(source, target)
PYTHON
shasum -a 256 "$ROOT/dist/models/CKIP-CoreML-v1.zip"

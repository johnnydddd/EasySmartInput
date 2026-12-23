#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CACHE="$ROOT/.cache/ai"
MODEL="$CACHE/laya-int8"
REVISION="d271d5625fc09acfb6e28398584275fdbec9134f"
# The application uses a native Rust helper and the pinned ORT dynamic
# library. Python/uv is only needed for the optional developer model export.
CARGO="${CARGO:-$HOME/.cargo/bin/cargo}"
ORT_VERSION="1.32.0"
ORT_SHA256="8ddca23f532b9d4fbb279ba9b08dab6c0ac94fdc9aec2eb44a1db7049216c043"
ORT_NAME="onnxruntime-osx-arm64-$ORT_VERSION"
ORT_CACHE="$CACHE/ort"
HELPER="$CACHE/helper-rust/EasySmartInputAI"
mkdir -p "$ORT_CACHE" "$HELPER"
if [[ "$(uname -m)" != arm64 ]]; then
    echo "The bundled native AI runtime currently supports Apple Silicon." >&2
    exit 1
fi
ARCHIVE="$ORT_CACHE/$ORT_NAME.tgz"
if [[ ! -f "$ARCHIVE" ]]; then
    curl --proto '=https' --tlsv1.2 --fail --location --retry 2 \
        "https://github.com/microsoft/onnxruntime/releases/download/v$ORT_VERSION/$ORT_NAME.tgz" \
        -o "$ARCHIVE.part"
    mv "$ARCHIVE.part" "$ARCHIVE"
fi
printf '%s  %s\n' "$ORT_SHA256" "$ARCHIVE" | shasum -a 256 -c -
if [[ ! -f "$ORT_CACHE/$ORT_NAME/lib/libonnxruntime.$ORT_VERSION.dylib" ]]; then
    tar -xzf "$ARCHIVE" -C "$ORT_CACHE"
fi
MACOSX_DEPLOYMENT_TARGET=13.0 "$CARGO" build --manifest-path "$ROOT/Cargo.toml" --release --locked -p easysmartinput-ai
cp "$ROOT/target/release/EasySmartInputAI" "$HELPER/"
cp "$ORT_CACHE/$ORT_NAME/lib/libonnxruntime.$ORT_VERSION.dylib" "$HELPER/libonnxruntime.dylib"
# Strip non-exported symbols from the distributable library and ad hoc sign.
strip -x "$HELPER/libonnxruntime.dylib"
codesign --force --sign - "$HELPER/libonnxruntime.dylib"
codesign --force --sign - "$HELPER/EasySmartInputAI"
cp "$ORT_CACHE/$ORT_NAME/LICENSE" "$HELPER/ONNXRuntime-LICENSE.txt"
cp "$ORT_CACHE/$ORT_NAME/ThirdPartyNotices.txt" "$HELPER/ONNXRuntime-ThirdPartyNotices.txt"
cp "$ROOT/resources/ai/"*.txt "$HELPER/"
if [[ "${1:-}" == "--helper-only" ]]; then
    echo "Native Rust CPU inference helper built (model downloaded on demand)."
    exit 0
fi
UV="$(command -v uv || true)"
if [[ -z "$UV" && -x "$HOME/.local/bin/uv" ]]; then UV="$HOME/.local/bin/uv"; fi
if [[ -z "$UV" ]]; then
    echo "Install uv to run the optional developer model export." >&2
    exit 1
fi
export EDGEJEV_PROVIDER=cpu
export HF_HUB_DISABLE_XET=1
if ! python3 - "$MODEL" "$REVISION" <<'VERIFY'
import hashlib,json,pathlib,sys
try:
    model=pathlib.Path(sys.argv[1])
    manifest=json.loads((model/"manifest.json").read_text())
    assert manifest["revision"] == sys.argv[2] and manifest["precision"] == "int8"
    assert set(manifest["files"]) == {"model.onnx","tokenizer.json","edgejev.json"}
    for name, expected in manifest["files"].items():
        digest=hashlib.sha256()
        with (model/name).open("rb") as stream:
            for chunk in iter(lambda:stream.read(1024*1024),b""): digest.update(chunk)
        assert digest.hexdigest() == expected
except Exception:
    sys.exit(1)
VERIFY
then
    SNAPSHOT="$("$UV" run --no-project --with huggingface-hub python -c 'from huggingface_hub import snapshot_download; import sys; print(snapshot_download("convaiinnovations/laya-multilingual", revision=sys.argv[1], allow_patterns=["model.safetensors","rl_agent_config.json","encoder/*","tokenizer/*"]))' "$REVISION")"
    "$UV" --version
    STAGING="$(mktemp -d "$CACHE/model.XXXXXX")"
    trap 'rm -rf "$STAGING"' EXIT
    "$UV" tool run --from 'edgejev[build]==0.3.2' --with onnxscript edgejev build --backend laya --model "$SNAPSHOT" --precision int8 --out "$STAGING"
    rm -rf "$MODEL"
    mv "$STAGING" "$MODEL"
fi
python3 - "$MODEL" "$HELPER/EasySmartInputAI" "$REVISION" <<'PY'
import hashlib,json,pathlib,subprocess,sys
model=pathlib.Path(sys.argv[1])
config_path=model/"edgejev.json"
config=json.loads(config_path.read_text())
config["source_model"]="convaiinnovations/laya-multilingual"
config_path.write_text(json.dumps(config,indent=2)+"\n")
request={"revision":1,"left":"我","right":"試一次","options":["在","再"]}
result=subprocess.run([sys.argv[2],str(model)],input=json.dumps(request)+"\n",capture_output=True,text=True,check=True,timeout=30)
ready,answer=map(json.loads,result.stdout.splitlines())
assert ready["provider"]=="CPUExecutionProvider",ready
assert answer["choice"]==1,answer
manifest={"source":"convaiinnovations/laya-multilingual","revision":sys.argv[3],"precision":"int8","provider":"CPUExecutionProvider","files":{}}
for name in ["model.onnx","tokenizer.json","edgejev.json"]:
    with (model/name).open("rb") as stream:
        digest=hashlib.sha256()
        for chunk in iter(lambda:stream.read(1024*1024),b""):digest.update(chunk)
    manifest["files"][name]=digest.hexdigest()
(model/"manifest.json").write_text(json.dumps(manifest,indent=2)+"\n")
print("CPU model verified:",answer)
PY

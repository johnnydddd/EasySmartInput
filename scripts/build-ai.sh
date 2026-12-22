#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CACHE="$ROOT/.cache/ai"
MODEL="$CACHE/laya-int8"
REVISION="d271d5625fc09acfb6e28398584275fdbec9134f"
UV="$(command -v uv || true)"
if [[ -z "$UV" && -x "$HOME/.local/bin/uv" ]]; then UV="$HOME/.local/bin/uv"; fi
if [[ -z "$UV" ]]; then
    echo "Install uv to build the optional local AI model (or set EASYSMARTINPUT_BUILD_AI=0)." >&2
    exit 1
fi
mkdir -p "$CACHE"
export EDGEJEV_PROVIDER=cpu
export HF_HUB_DISABLE_XET=1
# The frozen helper avoids any dependency on Python or uv at runtime.
STAMP="$CACHE/helper-worker.sha256"
EXPECTED="$(shasum -a 256 "$ROOT/scripts/ai/worker.py" | cut -d' ' -f1)"
if [[ ! -x "$CACHE/helper-dist/EasySmartInputAI/EasySmartInputAI" || ! -f "$STAMP" || "$(cat "$STAMP")" != "$EXPECTED" ]]; then
    "$UV" tool run --from pyinstaller --with 'edgejev==0.3.2' --with 'tokenizers==0.22.2' pyinstaller \
        --noconfirm --onedir --name EasySmartInputAI --collect-all edgejev --collect-all onnxruntime \
        --collect-all tokenizers --distpath "$CACHE/helper-dist" --workpath "$CACHE/helper-build" \
        --specpath "$CACHE" "$ROOT/scripts/ai/worker.py"
    printf '%s\n' "$EXPECTED" > "$STAMP"
fi
if [[ "${1:-}" == "--helper-only" ]]; then
    echo "CPU inference helper built (model downloaded on demand by the app)."
    exit 0
fi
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
python3 - "$MODEL" "$CACHE/helper-dist/EasySmartInputAI/EasySmartInputAI" "$REVISION" <<'PY'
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

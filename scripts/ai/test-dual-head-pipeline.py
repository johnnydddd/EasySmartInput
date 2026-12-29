"""驗證雙任務（MLM 選字＋6 類標點分類頭）Core ML INT8 轉換、manifest 封裝與 EasySmartInputAI 實際推論。"""

from pathlib import Path
import json
import subprocess
import sys
import tempfile
import zipfile


def main() -> None:
    root = Path(__file__).resolve().parents[2]
    builder = root / "scripts" / "ai" / "build-coreml-model.py"
    helper = root / ".cache" / "ai" / "coreml-runtime" / "EasySmartInputAI" / "EasySmartInputAI"
    if not builder.is_file():
        raise FileNotFoundError(f"找不到模型建置腳本：{builder}")
    if not helper.is_file():
        raise FileNotFoundError(f"找不到 Core ML 推論執行檔：{helper}")

    with tempfile.TemporaryDirectory(prefix="esi-dualhead-test-") as tmp:
        tmp_path = Path(tmp)
        out_dir = tmp_path / "macbert-large-coreml-v1"
        archive_path = tmp_path / "MacBERT-Large-CoreML-v1.zip"

        subprocess.run(
            [
                sys.executable,
                str(builder),
                "--tier",
                "advanced",
                "--synthetic-smoke",
                "--helper",
                str(helper),
                "--output-dir",
                str(out_dir),
                "--archive",
                str(archive_path),
            ],
            check=True,
        )

        assert archive_path.is_file(), "未產生模型 zip 壓縮包"
        manifest_path = out_dir / "model-manifest.json"
        assert manifest_path.is_file(), "未產生 model-manifest.json"
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
        assert manifest["format"] == "EasySmartInputCoreMLModel"
        assert manifest["tier"] == "advanced"
        assert manifest["has_punctuation_head"] is True
        assert manifest["compiled_model"] == "MacBERTLarge.mlmodelc"
        assert "vocab.txt" in manifest["files"]

        with zipfile.ZipFile(archive_path) as zf:
            names = set(zf.namelist())
            assert "model-manifest.json" in names
            assert "vocab.txt" in names

        # 啟動實際 Swift Core ML 推論程序，驗證雙任務輸出
        proc = subprocess.Popen(
            [str(helper), str(out_dir)],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            text=True,
            bufsize=1,
        )
        try:
            assert proc.stdin is not None and proc.stdout is not None
            ready = json.loads(proc.stdout.readline())
            assert ready["ready"] is True
            assert ready["provider"] == "CoreML"
            assert ready["tier"] == "advanced"
            assert ready["dualHead"] is True

            proc.stdin.write(
                json.dumps({"revision": 7, "left": "我", "right": "試", "options": ["在", "再"]}, ensure_ascii=False)
                + "\n"
            )
            proc.stdin.flush()
            rank_reply = json.loads(proc.stdout.readline())
            assert rank_reply["revision"] == 7
            assert rank_reply["choice"] in (0, 1)

            proc.stdin.write(
                json.dumps({"task": "punctuate", "revision": 8, "text": "我今天很忙晚點再回你"}, ensure_ascii=False)
                + "\n"
            )
            proc.stdin.flush()
            punct_reply = json.loads(proc.stdout.readline())
            assert punct_reply["revision"] == 8, punct_reply
            assert punct_reply["changed"] is True, punct_reply
            assert punct_reply["punctuated"] == "我今天很忙，晚點再回你。", punct_reply

            proc.stdin.write(
                json.dumps({"task": "punctuate", "revision": 9, "text": "系統測試計畫"}, ensure_ascii=False)
                + "\n"
            )
            proc.stdin.flush()
            noun_reply = json.loads(proc.stdout.readline())
            assert noun_reply["revision"] == 9, noun_reply
            assert noun_reply["changed"] is False, noun_reply
            assert noun_reply["punctuated"] == "系統測試計畫", noun_reply
        finally:
            if proc.stdin:
                proc.stdin.close()
            proc.wait(timeout=10)

    print("PASS dual-head INT8 Core ML build, manifest, and Swift worker inference")


if __name__ == "__main__":
    main()

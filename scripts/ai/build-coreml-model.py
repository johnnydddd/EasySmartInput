"""建置 EasySmartInput 分級 Core ML 模型（標準版 102M／進階版 325M 雙任務 INT8 量化）。

支援兩項共用骨幹的推論任務：
1. MLM 候選字詞重排：`logits` 輸出維度 `[1, 4, vocab_size]`
2. 逐 token 6 類智慧標點恢復：`punctuation_logits` 輸出維度 `[1, seq_len, 6]`
   類別定義：`0=無, 1=，, 2=。, 3=？, 4=！, 5=、`
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
from urllib.request import urlopen
import zipfile

import coremltools as ct
import coremltools.optimize.coreml as cto
import numpy as np
import torch
from torch import nn
from transformers import BertConfig, BertForMaskedLM, BertTokenizer

from punctuation_training import (
    DualHeadBert, MAX_MASKS, SEQUENCE_LENGTHS, train_punctuation_head,
)

ADVANCED_REPO = "hfl/chinese-macbert-large"
ADVANCED_REVISION = "1cf2677c782975600ce58e2961656b1b29eddbae"

def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def download_hf_checkpoint(repo: str, revision: str, stage: Path) -> None:
    """從固定 commit revision 下載 Hugging Face 模型權重與詞表至暫存目錄。"""
    stage.mkdir(parents=True, exist_ok=True)
    base = f"https://huggingface.co/{repo}/resolve/{revision}"
    for name in ("config.json", "vocab.txt", "tokenizer_config.json", "special_tokens_map.json", "pytorch_model.bin"):
        dest = stage / name
        if dest.is_file() and dest.stat().st_size > 0:
            continue
        tmp = stage / (name + ".partial")
        try:
            print(f"正在下載 {repo}@{revision[:8]} -> {name}", flush=True)
            with urlopen(f"{base}/{name}", timeout=120) as resp, tmp.open("wb") as out:
                while chunk := resp.read(1024 * 1024):
                    out.write(chunk)
            tmp.replace(dest)
        finally:
            tmp.unlink(missing_ok=True)


def create_synthetic_checkpoint(stage: Path) -> None:
    """建立極輕量 2 層測試用 BERT 權重與詞表，用於無須下載 1.3 GB 權重的端到端雙任務 INT8 測試。"""
    stage.mkdir(parents=True, exist_ok=True)
    tokens = [
        "[PAD]", "[UNK]", "[CLS]", "[SEP]", "[MASK]",
        "，", "。", "？", "！", "、", ",", ".", "?", "!",
        "的", "是", "在", "再", "我", "你", "他", "今", "天", "很", "忙",
        "晚", "點", "回", "去", "買", "咖", "啡", "寫", "程", "式", "試",
        "系", "統", "測", "計", "畫", "會", "議", "紀", "錄", "檔", "案",
        "放", "哪", "裡", "太", "棒", "了", "python", "api",
    ]
    while len(tokens) < 64:
        tokens.append(f"[unused{len(tokens)}]")
    (stage / "vocab.txt").write_text("\n".join(tokens) + "\n", encoding="utf-8")
    torch.manual_seed(42)
    config = BertConfig(
        vocab_size=len(tokens),
        hidden_size=32,
        num_hidden_layers=2,
        num_attention_heads=4,
        intermediate_size=64,
        max_position_embeddings=128,
        pad_token_id=0,
    )
    model = BertForMaskedLM(config).eval()
    model.save_pretrained(stage, safe_serialization=False)


def sanitize_zero_channels_for_int8(module: nn.Module) -> None:
    """避免全零權重列或欄在轉為 FP16 後下溢為零，進而在 Core ML per-channel INT8 量化觸發 0/0。"""
    with torch.no_grad():
        for param in module.parameters():
            if param.ndim == 2:
                zero_rows = param.abs().amax(dim=1) < 1e-4
                if zero_rows.any():
                    param[zero_rows, 0] = 1e-3
                zero_cols = param.abs().amax(dim=0) < 1e-4
                if zero_cols.any():
                    param[0, zero_cols] = 1e-3


def convert_and_package(
    checkpoint: Path,
    output_dir: Path,
    archive_path: Path | None,
    helper_binary: Path,
    tier: str,
    model_id: str,
    compiled_name: str,
    dual_head: bool,
    quantize_int8: bool,
    corpus: Path | None,
    steps: int,
    license_file: Path | None,
    unfreeze_all: bool = False,
    use_checkpoint_punct: bool = False,
) -> None:
    """執行雙任務微調（或直接沿用已訓練之標點頭）、TorchScript 追蹤、Core ML 轉換、INT8 權重量化、編譯與 SHA-256 清單封裝。"""
    torch.set_num_threads(2)
    tokenizer = BertTokenizer(vocab_file=str(checkpoint / "vocab.txt"), do_lower_case=True)
    base_model = BertForMaskedLM.from_pretrained(
        checkpoint, local_files_only=True, attn_implementation="eager"
    ).eval()
    if base_model.config.pad_token_id != 0:
        raise ValueError("預期詞表的 [PAD] token ID 必須為 0")

    module = DualHeadBert(base_model, include_punctuation_head=dual_head).eval()
    if dual_head:
        punct_ckpt = checkpoint / "punctuation_head.pt"
        if use_checkpoint_punct and punct_ckpt.is_file():
            assert module.punctuation_head is not None
            module.punctuation_head.load_state_dict(torch.load(punct_ckpt, map_location="cpu"))
            print(f"已直接載入聯合訓練標點頭權重：{punct_ckpt}", flush=True)
        else:
            module.init_punctuation_from_mlm(tokenizer)
            train_punctuation_head(
                module,
                tokenizer,
                extra_corpus=corpus,
                steps=steps,
                unfreeze_all=unfreeze_all,
            )
    if quantize_int8:
        sanitize_zero_channels_for_int8(module)

    sequence = torch.ones((1, 32), dtype=torch.int32)
    positions = torch.arange(1, MAX_MASKS + 1, dtype=torch.int32)
    with torch.no_grad():
        traced = torch.jit.trace(module, (sequence, positions))

    outputs = [ct.TensorType(name="logits", dtype=np.float32)]
    if dual_head:
        outputs.append(ct.TensorType(name="punctuation_logits", dtype=np.float32))

    converted = ct.convert(
        traced,
        convert_to="mlprogram",
        minimum_deployment_target=ct.target.macOS13,
        compute_precision=ct.precision.FLOAT16,
        inputs=[
            ct.TensorType(
                name="input_ids",
                shape=ct.EnumeratedShapes([(1, size) for size in SEQUENCE_LENGTHS], default=(1, 32)),
                dtype=np.int32,
            ),
            ct.TensorType(name="mask_positions", shape=(MAX_MASKS,), dtype=np.int32),
        ],
        outputs=outputs,
        skip_model_load=True,
    )

    if quantize_int8:
        qconfig = cto.OptimizationConfig(
            global_config=cto.OpLinearQuantizerConfig(
                mode="linear_symmetric",
                weight_threshold=2048,
            )
        )
        converted = cto.linear_quantize_weights(converted, config=qconfig)

    output_dir.mkdir(parents=True, exist_ok=True)
    mlpackage_path = output_dir.parent / (compiled_name.removesuffix(".mlmodelc") + ".mlpackage")
    if mlpackage_path.exists():
        shutil.rmtree(mlpackage_path)
    try:
        converted.save(str(mlpackage_path))
        compiled_dest = output_dir / compiled_name
        if compiled_dest.exists():
            shutil.rmtree(compiled_dest)
        subprocess.run(
            [str(helper_binary), "--compile", str(mlpackage_path), str(compiled_dest)],
            check=True,
        )
    finally:
        if mlpackage_path.exists():
            shutil.rmtree(mlpackage_path)

    shutil.copyfile(checkpoint / "vocab.txt", output_dir / "vocab.txt")
    if license_file is not None and license_file.is_file():
        shutil.copyfile(license_file, output_dir / license_file.name)

    tracked_files: list[Path] = [output_dir / "vocab.txt"]
    if license_file is not None and (output_dir / license_file.name).is_file():
        tracked_files.append(output_dir / license_file.name)
    tracked_files.extend(sorted(p for p in (output_dir / compiled_name).rglob("*") if p.is_file()))

    files_manifest = {}
    for file_path in tracked_files:
        rel = file_path.relative_to(output_dir).as_posix()
        files_manifest[rel] = {
            "size": file_path.stat().st_size,
            "sha256": sha256_file(file_path),
        }

    manifest_obj = {
        "compiled_model": compiled_name,
        "files": files_manifest,
        "format": "EasySmartInputCoreMLModel",
        "has_punctuation_head": dual_head,
        "model": model_id,
        "tier": tier,
        "version": 1,
    }
    manifest_bytes = json.dumps(manifest_obj, ensure_ascii=False, indent=2, sort_keys=True).encode("utf-8")
    manifest_path = output_dir / "model-manifest.json"
    manifest_path.write_bytes(manifest_bytes)
    manifest_digest = hashlib.sha256(manifest_bytes).hexdigest()
    (output_dir / ".verified").write_text(f"manifest:{manifest_digest}", encoding="utf-8")

    if archive_path is not None:
        archive_path.parent.mkdir(parents=True, exist_ok=True)
        archive_members = [manifest_path, *tracked_files]
        with zipfile.ZipFile(archive_path, "w") as archive:
            for path in sorted(archive_members):
                entry = zipfile.ZipInfo(path.relative_to(output_dir).as_posix())
                entry.compress_type = zipfile.ZIP_DEFLATED
                with path.open("rb") as src, archive.open(entry, "w") as dst:
                    shutil.copyfileobj(src, dst)
        print(
            f"已封裝 {archive_path.name} ({archive_path.stat().st_size} bytes) "
            f"SHA-256: {sha256_file(archive_path)}",
            flush=True,
        )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tier", choices=("standard", "advanced"), default="advanced")
    parser.add_argument("--checkpoint", type=Path, default=None, help="已下載的 Hugging Face 權重目錄")
    parser.add_argument("--helper", type=Path, required=True, help="EasySmartInputAI 執行檔路徑")
    parser.add_argument("--output-dir", type=Path, required=True, help="輸出的 Core ML 模型目錄")
    parser.add_argument("--archive", type=Path, default=None, help="選用的 .zip 模型發行包輸出路徑")
    parser.add_argument("--corpus", type=Path, default=None, help="選用的額外繁中標點微調語料檔（每行一句）")
    parser.add_argument("--steps", type=int, default=120, help="標點分類頭校準微調步數")
    parser.add_argument("--no-dual-head", action="store_true", help="停用 6 類標點分類頭（僅輸出 MLM logits）")
    parser.add_argument("--no-int8", action="store_true", help="停用 INT8 權重量化（維持 FP16）")
    parser.add_argument("--quantize-int8", action="store_true", help="強制啟用 INT8 權重量化（標準版亦可啟用）")
    parser.add_argument("--model-id", default=None, help="覆寫 manifest 內的模型識別名稱（例如 easysmartinput/macbert-base-zh-tw）")
    parser.add_argument("--compiled-name", default=None, help="覆寫 .mlmodelc 名稱")
    parser.add_argument("--use-checkpoint-punct", action="store_true", help="直接沿用 checkpoint 內的 punctuation_head.pt 而不重訓")
    parser.add_argument("--license-file", type=Path, default=None, help="隨附於模型包內的授權條款檔案")
    parser.add_argument("--synthetic-smoke", action="store_true", help="使用極輕量合成權重進行端到端雙任務驗證")
    args = parser.parse_args()

    if args.synthetic_smoke:
        synth_dir = args.output_dir.parent / ".synthetic-ckpt"
        create_synthetic_checkpoint(synth_dir)
        try:
            convert_and_package(
                checkpoint=synth_dir,
                output_dir=args.output_dir,
                archive_path=args.archive,
                helper_binary=args.helper,
                tier=args.tier,
                model_id=ADVANCED_REPO if args.tier == "advanced" else "ckiplab/bert-base-chinese",
                compiled_name="MacBERTLarge.mlmodelc" if args.tier == "advanced" else "CKIP.mlmodelc",
                dual_head=not args.no_dual_head,
                quantize_int8=not args.no_int8,
                corpus=args.corpus,
                steps=max(args.steps, 200),
                license_file=args.license_file,
                unfreeze_all=True,
            )
        finally:
            shutil.rmtree(synth_dir, ignore_errors=True)
        return

    if args.tier == "advanced":
        ckpt = args.checkpoint or (args.output_dir.parent / "macbert-large-checkpoint")
        if args.checkpoint is None:
            download_hf_checkpoint(ADVANCED_REPO, ADVANCED_REVISION, ckpt)
        convert_and_package(
            checkpoint=ckpt,
            output_dir=args.output_dir,
            archive_path=args.archive,
            helper_binary=args.helper,
            tier="advanced",
            model_id=args.model_id or ADVANCED_REPO,
            compiled_name=args.compiled_name or "MacBERTLarge.mlmodelc",
            dual_head=not args.no_dual_head,
            quantize_int8=not args.no_int8,
            corpus=args.corpus,
            steps=args.steps,
            license_file=args.license_file,
            use_checkpoint_punct=args.use_checkpoint_punct,
        )
    else:
        if args.checkpoint is None:
            raise ValueError("標準版請透過 --checkpoint 指定已驗證的權重目錄")
        convert_and_package(
            checkpoint=args.checkpoint,
            output_dir=args.output_dir,
            archive_path=args.archive,
            helper_binary=args.helper,
            tier="standard",
            model_id=args.model_id or "ckiplab/bert-base-chinese",
            compiled_name=args.compiled_name or "CKIP.mlmodelc",
            dual_head=not args.no_dual_head,
            quantize_int8=False if args.no_int8 else (args.quantize_int8 or args.tier == "advanced"),
            corpus=args.corpus,
            steps=args.steps,
            license_file=args.license_file,
            use_checkpoint_punct=args.use_checkpoint_punct,
        )


if __name__ == "__main__":
    main()

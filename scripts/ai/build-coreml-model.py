"""建置 EasySmartInput 分級 Core ML 模型（標準版 102M／進階版 325M 雙任務 INT8 量化）。

支援兩項共用骨幹的推論任務：
1. MLM 候選字詞重排：`logits` 輸出維度 `[1, 4, vocab_size]`
2. 逐 token 6 類智慧標點恢復：`punctuation_logits` 輸出維度 `[1, seq_len, 6]`
   類別定義：`0=無, 1=，, 2=。, 3=？, 4=！, 5=、`
"""

from __future__ import annotations

import argparse
import copy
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

MAX_MASKS = 4
SEQUENCE_LENGTHS = (16, 32, 64, 128)
PUNCT_LABELS = ("", "，", "。", "？", "！", "、")
PUNCT_TO_ID = {mark: idx for idx, mark in enumerate(PUNCT_LABELS) if mark}

ADVANCED_REPO = "hfl/chinese-macbert-large"
ADVANCED_REVISION = "1cf2677c782975600ce58e2961656b1b29eddbae"

# 內建台灣繁體中文與中英混打標點校準語料（涵蓋陳述、疑問、驚嘆、無連接詞複句、頓號與不應加標點的名詞標題）
CALIBRATION_CORPUS: tuple[str, ...] = (
    # 一般日常與工作陳述句
    "我明天去買咖啡。",
    "今天天氣真好。",
    "這份報告寫得很清楚。",
    "新版介面看起來很乾淨。",
    "大家都很喜歡這個設計。",
    "晚餐想吃牛肉麵。",
    "剛剛開會討論了很久。",
    "我把測試資料整理好了。",
    "真沒想到會這麼快。",
    "使用 Python 開發後端 API 非常方便。",
    "我們已經把程式碼推上去了。",
    "這個功能在本機執行非常順暢。",
    "伺服器重啟之後已經恢復正常。",
    "明早十點會在會議室討論新版規格。",
    "這段程式主要負責處理網路逾時。",
    "輸入法會依前後文自動挑選同音字。",
    "目前看起來沒有其他異常狀況。",
    "我剛剛把設定檔調整成預設值。",
    "這個版本的記憶體用量明顯下降。",
    "下午會先把安裝檔打包出來測試。",
    # 無連接詞與關聯複句（句中逗號＋句末標點）
    "我今天很忙，晚點再回你。",
    "程式碼先推上去，明天再測試。",
    "你先看一下，有問題再跟我說。",
    "檔案已經上傳完成，你可以直接下載。",
    "如果測試通過，我就合併分支。",
    "因為今天行程很滿，所以我晚點回覆。",
    "雖然有點複雜，但整體架構很清楚。",
    "設定改完之後，記得重新載入輸入法。",
    "我先確認一下紀錄，稍後再通知你。",
    "這份簡報先存起來，明天開會直接用。",
    "模型下載完成，現在可以離線使用。",
    "如果還有遇到閃退，再把日誌傳給我。",
    "這台電腦效能不錯，編譯速度很快。",
    "我剛到公司，等一下馬上處理。",
    "先跑一次完整測試，確認沒問題再發布。",
    # 並列頓號句
    "請準備好帳號、密碼、驗證碼。",
    "這套輸入法支援注音、英文、數字混打。",
    "設定頁包含候選字、標點符號、專業詞庫。",
    "我們支援句號、問號、驚嘆號自動補齊。",
    # 疑問句
    "檔案放在哪裡？",
    "你今天吃飽沒？",
    "下班後要去哪裡吃飯？",
    "這個參數代表什麼意思？",
    "帳號密碼忘記了怎麼處理？",
    "這件事你覺得怎麼樣？",
    "新版模型大概需要多少空間？",
    "明天下午兩點方不方便開會？",
    "請問這個錯誤訊息要怎麼排除？",
    "你現在有空幫我確認一下嗎？",
    "這個功能在舊版系統能不能跑？",
    "剛才那份文件你收到沒？",
    "這段邏輯為什麼會卡住？",
    "我們什麼時候要發布下一個版本？",
    # 驚嘆句
    "太不可思議了！",
    "真是太感謝你了！",
    "這個速度也太快了吧！",
    "終於把這個問題修好了！",
    "太棒了！",
    "辛苦了！",
    # 名詞片語、標題與片段負樣本（每個字後方標籤皆為 0=無）
    "會議紀錄",
    "文件名稱",
    "系統測試計畫",
    "程式修改紀錄",
    "伺服器設定介面",
    "使用者操作手冊",
    "年度財務報告",
    "資料庫連線設定",
    "專案進度清單",
    "產品需求規格",
    "後端開發指南",
    "錯誤處理流程",
    "繁體中文注音輸入法",
    "本機智慧選字模型",
    "系統架構設計文件",
    "版本更新說明",
    "個人詞庫備份檔案",
    "安全性評估報告",
    "介面設計原則",
    "效能基準測試結果",
    "智慧標點功能",
    "軟體開發詞庫",
    "電子工程專有名詞",
    "金融投資分析報告",
    "如果下雨了",
    "因為今天很忙",
    "雖然有點慢",
    "為了更新資料",
    "會自動判斷的輸入法",
    "系統測試計畫與程式修改紀錄",
)


class DualHeadBert(nn.Module):
    """共用 BERT Encoder 骨幹，單次前向同時輸出遮罩選字 logits 與逐位置 6 類標點 logits。"""

    def __init__(self, model: BertForMaskedLM, include_punctuation_head: bool = True) -> None:
        super().__init__()
        self.bert = model.bert
        self.head = model.cls
        self.include_punctuation_head = include_punctuation_head
        if include_punctuation_head:
            hidden_size = model.config.hidden_size
            transform = copy.deepcopy(model.cls.predictions.transform)
            classifier = nn.Linear(hidden_size, len(PUNCT_LABELS))
            self.punctuation_head: nn.Module | None = nn.Sequential(transform, classifier)
        else:
            self.punctuation_head = None

    def init_punctuation_from_mlm(self, tokenizer: BertTokenizer) -> None:
        """從預訓練 MLM 解碼層對應標點列初始化 6 類標點分類器，保留既有語意起點。"""
        if self.punctuation_head is None:
            return
        classifier = self.punctuation_head[1]
        assert isinstance(classifier, nn.Linear)
        decoder = self.head.predictions.decoder
        with torch.no_grad():
            nn.init.zeros_(classifier.weight)
            nn.init.zeros_(classifier.bias)
            # 第 0 類（無標點）取常用漢字平均向量作為非標點基準
            filler_tokens = [t for t in ("的", "是", "在", "我", "你", "了") if t in tokenizer.vocab]
            if filler_tokens:
                ids = [tokenizer.convert_tokens_to_ids(t) for t in filler_tokens]
                classifier.weight[0].copy_(decoder.weight[ids].mean(dim=0))
                if decoder.bias is not None:
                    classifier.bias[0] = decoder.bias[ids].mean()
            for label_idx, mark in enumerate(PUNCT_LABELS[1:], start=1):
                if mark in tokenizer.vocab:
                    tid = tokenizer.convert_tokens_to_ids(mark)
                    classifier.weight[label_idx].copy_(decoder.weight[tid])
                    if decoder.bias is not None:
                        classifier.bias[label_idx] = decoder.bias[tid]

    def forward(self, input_ids: torch.Tensor, mask_positions: torch.Tensor):
        hidden = self.bert.embeddings(input_ids)
        # 僅在右側補零；利用注意力偏置排除 PAD token 對 softmax 的影響
        attention_bias = (input_ids == 0).to(hidden.dtype)[:, None, None, :] * -10000.0
        encoded = self.bert.encoder(hidden, attention_mask=attention_bias, return_dict=False)[0]
        mlm_logits = self.head(torch.index_select(encoded, 1, mask_positions))
        if not self.include_punctuation_head or self.punctuation_head is None:
            return mlm_logits
        punct_logits = self.punctuation_head(encoded)
        return mlm_logits, punct_logits


def build_labeled_example(sentence: str, tokenizer: BertTokenizer) -> tuple[list[int], list[int]] | None:
    """將含標點繁中句子拆解為「無標點輸入 token 序列」與「每個 token 後方的 6 類標點標籤」。"""
    clean_units: list[tuple[str, int]] = []
    for ch in sentence.strip():
        if ch in PUNCT_TO_ID:
            if clean_units:
                prev_text, _ = clean_units[-1]
                clean_units[-1] = (prev_text, PUNCT_TO_ID[ch])
            continue
        clean_units.append((ch, 0))
    if not clean_units:
        return None

    token_ids: list[int] = [tokenizer.cls_token_id]
    labels: list[int] = [-100]
    ascii_buf = ""
    pending_label = 0

    def flush_ascii(trailing_label: int) -> None:
        nonlocal ascii_buf
        if not ascii_buf:
            return
        pieces = tokenizer.encode(ascii_buf, add_special_tokens=False)
        ascii_buf = ""
        if not pieces:
            return
        for piece in pieces[:-1]:
            token_ids.append(piece)
            labels.append(0)
        token_ids.append(pieces[-1])
        labels.append(trailing_label)

    for ch, mark_id in clean_units:
        if ch == " ":
            flush_ascii(pending_label)
            pending_label = 0
            continue
        if ch.isascii() and ch.isalnum():
            if not ascii_buf:
                pending_label = mark_id
            else:
                pending_label = mark_id
            ascii_buf += ch
        else:
            flush_ascii(pending_label)
            pending_label = 0
            pieces = tokenizer.encode(ch, add_special_tokens=False)
            if not pieces:
                continue
            for piece in pieces[:-1]:
                token_ids.append(piece)
                labels.append(0)
            token_ids.append(pieces[-1])
            labels.append(mark_id)
    flush_ascii(pending_label)
    token_ids.append(tokenizer.sep_token_id)
    labels.append(-100)
    if len(token_ids) > 128:
        return None
    return token_ids, labels


def train_punctuation_head(
    module: DualHeadBert,
    tokenizer: BertTokenizer,
    extra_corpus: Path | None,
    steps: int,
    unfreeze_top_layer: bool = False,
    unfreeze_all: bool = False,
) -> None:
    """在繁體中文與中英混打語料上微調 6 類標點分類頭（可選一併微調頂層 Encoder 適應繁中語境）。"""
    if module.punctuation_head is None or steps <= 0:
        return
    sentences = list(CALIBRATION_CORPUS)
    if extra_corpus is not None and extra_corpus.is_file():
        for line in extra_corpus.read_text(encoding="utf-8").splitlines():
            stripped = line.strip()
            if len(stripped) >= 2:
                sentences.append(stripped)

    dataset = [item for s in sentences if (item := build_labeled_example(s, tokenizer)) is not None]
    if not dataset:
        return

    for param in module.parameters():
        param.requires_grad = unfreeze_all
    for param in module.punctuation_head.parameters():
        param.requires_grad = True
    if unfreeze_top_layer and len(module.bert.encoder.layer) > 0:
        for param in module.bert.encoder.layer[-1].parameters():
            param.requires_grad = True

    trainable = [p for p in module.parameters() if p.requires_grad]
    lr = 5e-3 if unfreeze_all else (2e-3 if not unfreeze_top_layer else 2e-4)
    optimizer = torch.optim.AdamW(trainable, lr=lr, weight_decay=1e-2)
    # 平衡無標點防誤補與句中逗號／頓號召回率
    class_weights = torch.tensor([1.2, 2.5, 1.0, 1.2, 1.1, 2.2], dtype=torch.float32)
    loss_fn = nn.CrossEntropyLoss(weight=class_weights, ignore_index=-100)
    dummy_masks = torch.ones((MAX_MASKS,), dtype=torch.int32)

    # 若骨幹凍結，先單次前向快取隱藏狀態，大幅加速 325M 模型標點頭微調
    if not unfreeze_all and not unfreeze_top_layer:
        module.eval()
        cached_batches: list[tuple[torch.Tensor, torch.Tensor]] = []
        chunk_size = 16
        with torch.no_grad():
            for start in range(0, len(dataset), chunk_size):
                chunk = dataset[start : start + chunk_size]
                max_len = max(len(ids) for ids, _ in chunk)
                size = next(s for s in SEQUENCE_LENGTHS if s >= max_len)
                x = torch.zeros((len(chunk), size), dtype=torch.int32)
                y = torch.full((len(chunk), size), -100, dtype=torch.long)
                for row_idx, (ids, lbls) in enumerate(chunk):
                    x[row_idx, : len(ids)] = torch.tensor(ids, dtype=torch.int32)
                    y[row_idx, : len(lbls)] = torch.tensor(lbls, dtype=torch.long)
                hidden = module.bert.embeddings(x)
                bias = (x == 0).to(hidden.dtype)[:, None, None, :] * -10000.0
                encoded = module.bert.encoder(hidden, attention_mask=bias, return_dict=False)[0].detach()
                cached_batches.append((encoded, y))

        module.punctuation_head.train()
        for step in range(steps):
            encoded, y = cached_batches[step % len(cached_batches)]
            optimizer.zero_grad()
            punct_logits = module.punctuation_head(encoded)
            loss = loss_fn(punct_logits.reshape(-1, len(PUNCT_LABELS)), y.reshape(-1))
            loss.backward()
            optimizer.step()
        module.eval()
        return

    module.train()
    for step in range(steps):
        batch = dataset if len(dataset) <= 32 else [dataset[(step * 16 + i) % len(dataset)] for i in range(16)]
        max_len = max(len(ids) for ids, _ in batch)
        size = next(s for s in SEQUENCE_LENGTHS if s >= max_len)
        x = torch.zeros((len(batch), size), dtype=torch.int32)
        y = torch.full((len(batch), size), -100, dtype=torch.long)
        for row_idx, (ids, lbls) in enumerate(batch):
            x[row_idx, : len(ids)] = torch.tensor(ids, dtype=torch.int32)
            y[row_idx, : len(lbls)] = torch.tensor(lbls, dtype=torch.long)

        optimizer.zero_grad()
        _, punct_logits = module(x, dummy_masks)
        loss = loss_fn(punct_logits.reshape(-1, len(PUNCT_LABELS)), y.reshape(-1))
        loss.backward()
        optimizer.step()
    module.eval()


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
) -> None:
    """執行雙任務微調、TorchScript 追蹤、Core ML 轉換、INT8 權重量化、編譯與 SHA-256 清單封裝。"""
    torch.set_num_threads(2)
    tokenizer = BertTokenizer(vocab_file=str(checkpoint / "vocab.txt"), do_lower_case=True)
    base_model = BertForMaskedLM.from_pretrained(
        checkpoint, local_files_only=True, attn_implementation="eager"
    ).eval()
    if base_model.config.pad_token_id != 0:
        raise ValueError("預期詞表的 [PAD] token ID 必須為 0")

    module = DualHeadBert(base_model, include_punctuation_head=dual_head).eval()
    if dual_head:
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
            model_id=ADVANCED_REPO,
            compiled_name="MacBERTLarge.mlmodelc",
            dual_head=not args.no_dual_head,
            quantize_int8=not args.no_int8,
            corpus=args.corpus,
            steps=args.steps,
            license_file=args.license_file,
        )
    else:
        if args.checkpoint is None:
            raise ValueError("標準版請透過 --checkpoint 指定已驗證的 CKIP 權重目錄")
        convert_and_package(
            checkpoint=args.checkpoint,
            output_dir=args.output_dir,
            archive_path=args.archive,
            helper_binary=args.helper,
            tier="standard",
            model_id="ckiplab/bert-base-chinese",
            compiled_name="CKIP.mlmodelc",
            dual_head=not args.no_dual_head,
            quantize_int8=False if args.no_int8 else (args.tier == "advanced"),
            corpus=args.corpus,
            steps=args.steps,
            license_file=args.license_file,
        )


if __name__ == "__main__":
    main()

"""EasySmartInput 台灣繁體中文 MacBERT 雙任務續訓腳本（支援 Apple M4 MPS 與 CUDA）。

核心訓練策略：
1. 可選嚴格一對一繁簡向量暖啟動（Warm-Start，預設關閉 alpha=0.0）。
2. 預設 1～3 字、可選 1～4 字連續 `[MASK]` MLM ＋ Chewing 注音同音字 Hard-Negative 對比損失：
   直接將訓練目標與輸入法線上同音候選子集 Softmax 評分完全對齊。
3. 雙任務 6 類智慧標點聯合訓練（無 / ， / 。 / ？ / ！ / 、），搭配無標點短語負樣本防過度補點。
4. 支援中途定期評測存檔（`--eval-every`）、`--resume` 斷點無縫續訓與 Ctrl-C 安全存檔，
   並輸出標準 Hugging Face `BertForMaskedLM` checkpoint 與 `punctuation_head.pt`。
"""

from __future__ import annotations

import argparse
import csv
import json
import math
import random
import subprocess
import sys
import time
from collections import defaultdict
from pathlib import Path

import torch
import torch.nn.functional as F
from torch.utils.data import DataLoader, Dataset, Sampler
from transformers import BertForMaskedLM, BertTokenizer, get_cosine_schedule_with_warmup

SCRIPT_DIR = Path(__file__).resolve().parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

from eval_zh_tw import evaluate_model, pick_device  # noqa: E402
from punctuation_training import DualHeadBert, PUNCT_LABELS, build_labeled_example  # noqa: E402

# 繁體一對多易混淆對（強化同音對比負樣本，避免模型無法分辨台灣繁體區分）
EXTRA_CONFUSABLE_GROUPS: tuple[tuple[str, ...], ...] = (
    ("裡", "里"),
    ("後", "后"),
    ("髮", "發"),
    ("乾", "幹", "干"),
    ("麵", "面"),
    ("臺", "台"),
    ("隻", "只"),
    ("在", "再"),
    ("的", "得", "地"),
    ("已", "以"),
    ("做", "作"),
    ("像", "向"),
    ("須", "需"),
    ("署", "屬"),
    ("入", "錄"),
)


def is_cjk_char(ch: str) -> bool:
    if len(ch) != 1:
        return False
    code = ord(ch)
    return (0x3400 <= code <= 0x4DBF) or (0x4E00 <= code <= 0x9FFF) or (0xF900 <= code <= 0xFAFF)


def build_strict_one_to_one_t2s_map(vocab: dict[str, int]) -> list[tuple[int, int, str, str]]:
    """建立詞表內嚴格一對一的繁簡異形字映射 `(trad_id, simp_id, trad_char, simp_char)`。"""
    han_chars = [tok for tok in vocab if is_cjk_char(tok)]
    if not han_chars:
        return []

    t2s: dict[str, str] = {}
    s2t: dict[str, str] = {}

    try:
        import opencc  # type: ignore

        conv_t2s = opencc.OpenCC("t2s")
        conv_s2t = opencc.OpenCC("s2t")
        for ch in han_chars:
            t2s[ch] = conv_t2s.convert(ch)
            s2t[ch] = conv_s2t.convert(ch)
    except ImportError:
        swift_code = r"""
import Foundation
let input = String(data: FileHandle.standardInput.readDataToEndOfFile(), encoding: .utf8) ?? ""
let chars = input.split(separator: "\n")
func xform(_ s: String, _ id: String) -> String {
    let m = NSMutableString(string: s)
    CFStringTransform(m, nil, id as CFString, false)
    return m as String
}
var out = [String]()
out.reserveCapacity(chars.count)
for c in chars {
    let s = String(c)
    out.append("\(s)\t\(xform(s, "Traditional-Simplified"))\t\(xform(s, "Simplified-Traditional"))")
}
FileHandle.standardOutput.write(Data((out.joined(separator: "\n") + "\n").utf8))
"""
        proc = subprocess.run(
            ["/usr/bin/swift", "-e", swift_code],
            input="\n".join(han_chars) + "\n",
            text=True,
            capture_output=True,
            check=True,
        )
        for line in proc.stdout.splitlines():
            parts = line.split("\t")
            if len(parts) == 3:
                t2s[parts[0]] = parts[1]
                s2t[parts[0]] = parts[2]

    simp_to_trads: dict[str, list[str]] = defaultdict(list)
    for ch in han_chars:
        s = t2s.get(ch, ch)
        if s != ch and len(s) == 1 and s in vocab:
            simp_to_trads[s].append(ch)

    pairs: list[tuple[int, int, str, str]] = []
    for simp, trads in simp_to_trads.items():
        if len(trads) != 1:
            continue
        trad = trads[0]
        if s2t.get(simp) == trad and t2s.get(simp, simp) == simp:
            pairs.append((vocab[trad], vocab[simp], trad, simp))
    return pairs


def warm_start_traditional_weights(
    model: BertForMaskedLM,
    tokenizer: BertTokenizer,
    alpha: float,
) -> int:
    """以溫和混合係數 `alpha` 將一對一簡體表徵暖啟動至對應繁體字向量與 MLM 解碼頭。"""
    if alpha <= 0.0:
        return 0
    pairs = build_strict_one_to_one_t2s_map(tokenizer.vocab)
    if not pairs:
        return 0
    emb = model.bert.embeddings.word_embeddings.weight
    dec_w = model.cls.predictions.decoder.weight
    dec_b = model.cls.predictions.decoder.bias
    tied = emb.data_ptr() == dec_w.data_ptr()

    with torch.no_grad():
        for trad_id, simp_id, _, _ in pairs:
            emb[trad_id].mul_(1.0 - alpha).add_(emb[simp_id], alpha=alpha)
            if not tied:
                dec_w[trad_id].mul_(1.0 - alpha).add_(dec_w[simp_id], alpha=alpha)
            if dec_b is not None:
                dec_b[trad_id] = (1.0 - alpha) * dec_b[trad_id] + alpha * dec_b[simp_id]
    return len(pairs)


def build_homophone_table(
    tokenizer: BertTokenizer,
    word_csv: Path | None,
    phrase_chars_file: Path | None,
    max_negatives: int = 12,
) -> dict[int, list[int]]:
    """從 Chewing `word.csv` 建立「漢字 token ID → 同注音高頻異字 token ID 清單」。"""
    allowed_chars: set[str] | None = None
    if phrase_chars_file is not None and phrase_chars_file.is_file():
        allowed_chars = set(phrase_chars_file.read_text(encoding="utf-8").strip())

    vocab = tokenizer.vocab
    reading_to_chars: dict[str, list[tuple[int, str]]] = defaultdict(list)
    if word_csv is not None and word_csv.is_file():
        with word_csv.open(encoding="utf-8", newline="") as handle:
            for row in csv.reader(handle):
                if len(row) < 3 or row[0].startswith("#"):
                    continue
                ch, freq_s, reading = row[0].strip(), row[1].strip(), row[2].strip()
                if not is_cjk_char(ch) or ch not in vocab:
                    continue
                if allowed_chars is not None and ch not in allowed_chars:
                    continue
                try:
                    freq = int(freq_s)
                except ValueError:
                    freq = 0
                reading_to_chars[reading].append((freq, ch))

    tid_to_negs: dict[int, list[int]] = defaultdict(list)
    for entries in reading_to_chars.values():
        if len(entries) < 2:
            continue
        entries.sort(key=lambda x: x[0], reverse=True)
        unique_tids: list[int] = []
        seen: set[int] = set()
        for _, ch in entries:
            tid = vocab[ch]
            if tid not in seen:
                seen.add(tid)
                unique_tids.append(tid)
        for tid in unique_tids:
            negs = [other for other in unique_tids if other != tid][:max_negatives]
            if negs:
                existing = set(tid_to_negs[tid])
                for n in negs:
                    if n not in existing and len(tid_to_negs[tid]) < max_negatives:
                        tid_to_negs[tid].append(n)
                        existing.add(n)

    for group in EXTRA_CONFUSABLE_GROUPS:
        tids = [vocab[c] for c in group if c in vocab]
        for tid in tids:
            existing = set(tid_to_negs[tid])
            for other in tids:
                if other != tid and other not in existing:
                    tid_to_negs[tid].insert(0, other)
                    existing.add(other)
            tid_to_negs[tid] = tid_to_negs[tid][:max_negatives]

    return dict(tid_to_negs)


class CorpusDataset(Dataset):
    """預先編碼成無標點 token 序列與逐位置 6 類標點標籤的輕量資料集。"""

    def __init__(self, path: Path, tokenizer: BertTokenizer, max_samples: int = 0) -> None:
        self.samples: list[tuple[list[int], list[int]]] = []
        with path.open(encoding="utf-8") as handle:
            for line in handle:
                text = line.strip()
                if not text:
                    continue
                item = build_labeled_example(text, tokenizer)
                if item is not None and len(item[0]) >= 6:
                    self.samples.append(item)
                    if max_samples > 0 and len(self.samples) >= max_samples:
                        break

    def __len__(self) -> int:
        return len(self.samples)

    def __getitem__(self, idx: int) -> tuple[list[int], list[int]]:
        return self.samples[idx]


class ResumableEpochSampler(Sampler[int]):
    """以固定隨機種子產生每個 Epoch 的洗牌索引，支援從任意已訓練樣本偏移量無縫續訓。"""

    def __init__(self, total: int, seed: int, epoch: int, start_sample: int = 0) -> None:
        rng = random.Random(seed + epoch * 10007)
        indices = list(range(total))
        rng.shuffle(indices)
        self.indices = indices[start_sample:]

    def __iter__(self):
        return iter(self.indices)

    def __len__(self) -> int:
        return len(self.indices)


def make_collate_fn(
    tokenizer: BertTokenizer,
    homophones: dict[int, list[int]],
    mask_prob: float = 0.18,
    max_negatives: int = 12,
    phrase_neg_prob: float = 0.10,
    max_mask_span: int = 3,
):
    pad_id = tokenizer.pad_token_id
    mask_id = tokenizer.mask_token_id
    cls_id = tokenizer.cls_token_id
    sep_id = tokenizer.sep_token_id
    vocab_size = len(tokenizer)

    def collate(batch: list[tuple[list[int], list[int]]]) -> dict[str, torch.Tensor]:
        bsz = len(batch)
        max_len = max(len(ids) for ids, _ in batch)
        padded_len = min(128, ((max_len + 7) // 8) * 8)

        masked_ids = torch.full((bsz, padded_len), pad_id, dtype=torch.long)
        mlm_labels = torch.full((bsz, padded_len), -100, dtype=torch.long)
        punct_ids = torch.full((bsz, padded_len), pad_id, dtype=torch.long)
        punct_labels = torch.full((bsz, padded_len), -100, dtype=torch.long)

        homo_batch_idx: list[int] = []
        homo_pos_idx: list[int] = []
        homo_cands: list[list[int]] = []
        homo_valid_mask: list[list[bool]] = []

        for row, (ids, plbls) in enumerate(batch):
            seq_len = min(len(ids), padded_len)
            seq = ids[:seq_len]
            lbl = plbls[:seq_len]

            # 標點任務：以一定機率將句末截斷成無標點名詞片語負樣本，防止過度補句號
            if seq_len >= 9 and random.random() < phrase_neg_prob:
                cut = random.randint(4, min(10, seq_len - 3))
                trunc = seq[:cut] + [sep_id]
                punct_ids[row, : len(trunc)] = torch.tensor(trunc, dtype=torch.long)
                punct_labels[row, 1 : len(trunc) - 1] = 0
            else:
                punct_ids[row, :seq_len] = torch.tensor(seq, dtype=torch.long)
                punct_labels[row, :seq_len] = torch.tensor(lbl, dtype=torch.long)

            # 連續遮罩依同音字表取樣，不依詞界切分。
            m_seq = list(seq)
            masked_positions: set[int] = set()
            pos = 1
            while pos < seq_len - 1:
                tid = seq[pos]
                if tid in (cls_id, sep_id, pad_id):
                    pos += 1
                    continue
                prob = mask_prob * (1.20 if tid in homophones else 0.70)
                if random.random() < prob:
                    # 計算從 pos 起連續具同音字的漢字長度
                    avail = 0
                    while avail < max_mask_span and (pos + avail) < seq_len - 1 and seq[pos + avail] in homophones:
                        avail += 1
                    span_roll = random.random()
                    # 四字模式將原三字的 22% 拆成三字 12%、四字 10%。
                    if avail >= 4 and span_roll < 0.10:
                        span = 4
                    elif avail >= 3 and span_roll < 0.22:
                        span = 3
                    elif avail >= 2 and span_roll < 0.58:
                        span = 2
                    else:
                        span = 1

                    r = random.random()
                    for offset in range(span):
                        p = pos + offset
                        orig = seq[p]
                        mlm_labels[row, p] = orig
                        masked_positions.add(p)
                        if r < 0.80:
                            m_seq[p] = mask_id
                        elif r < 0.90:
                            negs = homophones.get(orig)
                            m_seq[p] = random.choice(negs) if negs else random.randint(100, vocab_size - 1)
                    pos += span
                else:
                    pos += 1

            if not masked_positions and seq_len > 2:
                candidates = [p for p in range(1, seq_len - 1) if seq[p] in homophones]
                p = random.choice(candidates) if candidates else random.randint(1, seq_len - 2)
                mlm_labels[row, p] = seq[p]
                m_seq[p] = mask_id
                masked_positions.add(p)

            masked_ids[row, :seq_len] = torch.tensor(m_seq, dtype=torch.long)

            for p in sorted(masked_positions):
                orig = seq[p]
                negs = homophones.get(orig)
                if not negs:
                    continue
                cand_row = [orig] + negs[:max_negatives]
                valid_row = [True] * len(cand_row)
                while len(cand_row) < 1 + max_negatives:
                    cand_row.append(0)
                    valid_row.append(False)
                homo_batch_idx.append(row)
                homo_pos_idx.append(p)
                homo_cands.append(cand_row)
                homo_valid_mask.append(valid_row)

        out = {
            "masked_ids": masked_ids,
            "mlm_labels": mlm_labels,
            "punct_ids": punct_ids,
            "punct_labels": punct_labels,
        }
        if homo_batch_idx:
            out["homo_batch_idx"] = torch.tensor(homo_batch_idx, dtype=torch.long)
            out["homo_pos_idx"] = torch.tensor(homo_pos_idx, dtype=torch.long)
            out["homo_cands"] = torch.tensor(homo_cands, dtype=torch.long)
            out["homo_valid_mask"] = torch.tensor(homo_valid_mask, dtype=torch.bool)
        return out

    return collate


class _NullContext:
    def __enter__(self):
        return None

    def __exit__(self, *_):
        return False


def compute_dual_loss(
    dual_model: DualHeadBert,
    batch: dict[str, torch.Tensor],
    punct_weights: torch.Tensor,
    homo_weight: float,
    punct_weight: float,
    amp_device_type: str | None,
) -> tuple[torch.Tensor, float, float, float]:
    masked_ids = batch["masked_ids"]
    mlm_labels = batch["mlm_labels"]
    punct_ids = batch["punct_ids"]
    punct_labels = batch["punct_labels"]

    autocast_ctx = (
        torch.amp.autocast(device_type=amp_device_type, dtype=torch.bfloat16)
        if amp_device_type is not None
        else _NullContext()
    )
    with autocast_ctx:
        hidden = dual_model.bert.embeddings(masked_ids)
        bias = (masked_ids == 0).to(hidden.dtype)[:, None, None, :] * -10000.0
        encoded = dual_model.bert.encoder(hidden, attention_mask=bias, return_dict=False)[0]
        mlm_logits = dual_model.head(encoded)
        l_mlm = F.cross_entropy(
            mlm_logits.reshape(-1, mlm_logits.size(-1)).float(),
            mlm_labels.reshape(-1),
            ignore_index=-100,
        )

        if homo_weight > 0.0 and "homo_batch_idx" in batch:
            sel = mlm_logits[batch["homo_batch_idx"], batch["homo_pos_idx"]].float()
            cand_logits = torch.gather(sel, 1, batch["homo_cands"])
            cand_logits = cand_logits.masked_fill(~batch["homo_valid_mask"], -1e4)
            targets = torch.zeros(cand_logits.size(0), dtype=torch.long, device=cand_logits.device)
            l_homo = F.cross_entropy(cand_logits, targets)
        else:
            l_homo = torch.zeros((), device=masked_ids.device)

        if punct_weight > 0.0 and dual_model.punctuation_head is not None:
            p_hidden = dual_model.bert.embeddings(punct_ids)
            p_bias = (punct_ids == 0).to(p_hidden.dtype)[:, None, None, :] * -10000.0
            p_encoded = dual_model.bert.encoder(p_hidden, attention_mask=p_bias, return_dict=False)[0]
            p_logits = dual_model.punctuation_head(p_encoded).float()
            l_punct = F.cross_entropy(
                p_logits.reshape(-1, len(PUNCT_LABELS)),
                punct_labels.reshape(-1),
                weight=punct_weights,
                ignore_index=-100,
            )
        else:
            l_punct = torch.zeros((), device=masked_ids.device)

        total = l_mlm + homo_weight * l_homo + punct_weight * l_punct

    return total, float(l_mlm.item()), float(l_homo.item()), float(l_punct.item())


def save_model_artifacts(
    base_model: BertForMaskedLM,
    dual_model: DualHeadBert,
    tokenizer: BertTokenizer,
    dest: Path,
    meta: dict,
) -> None:
    dest.mkdir(parents=True, exist_ok=True)
    base_model.save_pretrained(dest, safe_serialization=False)
    tokenizer.save_pretrained(dest)
    if dual_model.punctuation_head is not None:
        torch.save(dual_model.punctuation_head.state_dict(), dest / "punctuation_head.pt")
    (dest / "training_meta.json").write_text(json.dumps(meta, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def save_resumable_state(
    output_dir: Path,
    base_model: BertForMaskedLM,
    dual_model: DualHeadBert,
    tokenizer: BertTokenizer,
    optimizer: torch.optim.Optimizer,
    scheduler,
    state_dict: dict,
    history: list[dict],
) -> None:
    latest_dir = output_dir / "latest"
    save_model_artifacts(base_model, dual_model, tokenizer, latest_dir, state_dict)
    torch.save(
        {
            "optimizer": optimizer.state_dict(),
            "scheduler": scheduler.state_dict(),
            "state": state_dict,
        },
        latest_dir / "trainer_state.pt",
    )
    (output_dir / "training_history.json").write_text(
        json.dumps(history, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )


def format_eval_summary(tag: str, ev: dict, extra: str = "") -> str:
    mlm = ev["eval_zh_tw_mlm"]
    punct = ev["eval_zh_tw_by_category"]["smart_punctuation"]
    hp = ev["eval_zh_tw_by_category"]["high_freq_false_positive"]
    o2m = ev["eval_zh_tw_by_category"]["traditional_one_to_many"]
    dev = ev["eval_zh_tw_by_category"]["developer_code_switching"]
    x28 = ev["xiangxi_28_stress"]["ok"]
    b_orig = ev["legacy_benchmark"]["original"]["model_ok"]
    b_val = ev["legacy_benchmark"]["validation"]["model_ok"]
    return (
        f"[{tag}] MLM={mlm['ok']}/{mlm['total']} ({mlm['accuracy']*100:.1f}%) "
        f"[防誤改={hp['ok']}/{hp['total']} 混打={dev['ok']}/{dev['total']} 一對多={o2m['ok']}/{o2m['total']}] "
        f"標點={punct['ok']}/{punct['total']} ({punct['accuracy']*100:.1f}%) "
        f"詳細28={x28}/28 bench66={b_orig}/30+{b_val}/36{extra}"
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base-model", default="hfl/chinese-macbert-base", help="起始預訓練模型")
    parser.add_argument("--train-file", type=Path, required=True, help="訓練語料 train.txt")
    parser.add_argument("--eval-jsonl", type=Path, required=True, help="獨立評測集 eval_zh_tw.jsonl")
    parser.add_argument("--output-dir", type=Path, required=True, help="輸出 checkpoint 目錄")
    parser.add_argument(
        "--word-csv",
        type=Path,
        default=Path(".cache/chewing/libchewing-data/dict/chewing/word.csv"),
        help="Chewing word.csv（建立注音同音字負樣本表）",
    )
    parser.add_argument(
        "--phrase-chars",
        type=Path,
        default=Path("resources/dictionaries/generated/ai-phrase-characters.txt"),
        help="台灣多字詞漢字白名單",
    )
    parser.add_argument("--max-mask-span", type=int, choices=(3, 4), default=3, help="單次連續遮罩的最大字數")
    parser.add_argument("--epochs", type=int, default=2)
    parser.add_argument("--batch-size", type=int, default=16)
    parser.add_argument("--grad-accum", type=int, default=2)
    parser.add_argument("--lr", type=float, default=5e-5)
    parser.add_argument("--punct-lr-mult", type=float, default=10.0)
    parser.add_argument("--warm-start-alpha", type=float, default=0.0)
    parser.add_argument("--homo-weight", type=float, default=0.5)
    parser.add_argument("--punct-weight", type=float, default=0.35)
    parser.add_argument("--max-samples", type=int, default=0, help="限制訓練樣本數（0=全部）")
    parser.add_argument("--keep-checkpoints", action="store_true", help="每次評測另存模型權重")
    parser.add_argument("--eval-every", type=int, default=2000, help="每幾個 optimizer step 進行中途評測與存檔（0=僅每 epoch 結束）")
    parser.add_argument("--resume", action="store_true", help="從 output-dir/latest 無縫續訓")
    parser.add_argument("--device", default="auto", choices=("auto", "cpu", "mps", "cuda"))
    parser.add_argument("--bf16", action="store_true", help="啟用 bfloat16 混合精度（僅 CUDA）")
    parser.add_argument("--seed", type=int, default=42)
    parser.add_argument("--log-every", type=int, default=200, help="每幾個 micro-batch 印出一次進度")
    args = parser.parse_args()

    random.seed(args.seed)
    torch.manual_seed(args.seed)
    device = pick_device(args.device)
    amp_device_type = "cuda" if (args.bf16 and device.type == "cuda") else None
    if args.bf16 and device.type == "mps":
        print("[提示] MPS 目前回退為 FP32 訓練以確保 backward 數值穩定", flush=True)

    latest_dir = args.output_dir / "latest"
    resuming = args.resume and (latest_dir / "trainer_state.pt").is_file()
    load_source = str(latest_dir) if resuming else args.base_model
    print(
        f"[設定] source={load_source} resume={resuming} device={device} bf16={amp_device_type is not None} "
        f"max_mask_span={args.max_mask_span} epochs={args.epochs} bs={args.batch_size}x{args.grad_accum} lr={args.lr} eval_every={args.eval_every}",
        flush=True,
    )

    tokenizer = BertTokenizer.from_pretrained(load_source, local_files_only=resuming)
    base_model = BertForMaskedLM.from_pretrained(load_source, local_files_only=resuming, attn_implementation="eager")

    warm_count = 0
    if not resuming:
        warm_count = warm_start_traditional_weights(base_model, tokenizer, args.warm_start_alpha)
        print(f"[暖啟動] 已完成 {warm_count} 個嚴格一對一繁簡漢字向量暖啟動（alpha={args.warm_start_alpha}）", flush=True)

    dual_model = DualHeadBert(base_model, include_punctuation_head=True)
    if resuming and (latest_dir / "punctuation_head.pt").is_file():
        dual_model.punctuation_head.load_state_dict(torch.load(latest_dir / "punctuation_head.pt", map_location="cpu"))
    else:
        dual_model.init_punctuation_from_mlm(tokenizer)
    dual_model.to(device)

    homophones = build_homophone_table(tokenizer, args.word_csv, args.phrase_chars)
    print(f"[同音表] 已建立 {len(homophones)} 個漢字的 Chewing 同注音對比群組", flush=True)

    t0 = time.perf_counter()
    dataset = CorpusDataset(args.train_file, tokenizer, max_samples=args.max_samples)
    print(f"[語料] 載入完成 {len(dataset)} 句訓練樣本（{time.perf_counter() - t0:.1f}s）", flush=True)

    batches_per_epoch = math.ceil(len(dataset) / args.batch_size)
    opt_steps_per_epoch = math.ceil(batches_per_epoch / args.grad_accum)
    total_opt_steps = max(1, opt_steps_per_epoch * args.epochs)

    backbone_params = [p for n, p in dual_model.named_parameters() if not n.startswith("punctuation_head.")]
    punct_params = [p for n, p in dual_model.named_parameters() if n.startswith("punctuation_head.")]
    optimizer = torch.optim.AdamW(
        [
            {"params": backbone_params, "lr": args.lr},
            {"params": punct_params, "lr": args.lr * args.punct_lr_mult},
        ],
        weight_decay=0.01,
    )
    scheduler = get_cosine_schedule_with_warmup(
        optimizer,
        num_warmup_steps=max(10, int(total_opt_steps * 0.06)),
        num_training_steps=total_opt_steps,
    )
    punct_weights = torch.tensor([1.0, 2.2, 1.0, 1.4, 1.4, 2.2], dtype=torch.float32, device=device)

    start_epoch = 1
    resume_sample_offset = 0
    global_opt_step = 0
    best_score = -1.0
    history: list[dict] = []

    if resuming:
        ckpt = torch.load(latest_dir / "trainer_state.pt", map_location="cpu")
        optimizer.load_state_dict(ckpt["optimizer"])
        scheduler.load_state_dict(ckpt["scheduler"])
        st = ckpt["state"]
        start_epoch = int(st["next_epoch"])
        resume_sample_offset = int(st["next_sample_offset"])
        global_opt_step = int(st["global_opt_step"])
        best_score = float(st["best_score"])
        hist_file = args.output_dir / "training_history.json"
        if hist_file.is_file():
            history = json.loads(hist_file.read_text(encoding="utf-8"))
        print(
            f"[續訓] 已還原進度：epoch={start_epoch} sample_offset={resume_sample_offset}/{len(dataset)} "
            f"global_opt_step={global_opt_step}/{total_opt_steps} best_score={best_score*100:.2f}%",
            flush=True,
        )
    else:
        step0_eval = evaluate_model(base_model, tokenizer, device, args.eval_jsonl, punct_head=dual_model.punctuation_head)
        print(format_eval_summary("Step 0 起始基準", step0_eval), flush=True)
        history.append({"epoch": 0, "global_opt_step": 0, "eval": step0_eval})

    collate = make_collate_fn(tokenizer, homophones, max_mask_span=args.max_mask_span)
    args.output_dir.mkdir(parents=True, exist_ok=True)

    def run_eval_and_checkpoint(tag: str, epoch: int, next_epoch: int, next_offset: int, extra: str = "") -> None:
        nonlocal best_score
        ev = evaluate_model(base_model, tokenizer, device, args.eval_jsonl, punct_head=dual_model.punctuation_head)
        mlm_acc = ev["eval_zh_tw_mlm"]["accuracy"]
        punct_acc = ev["eval_zh_tw_by_category"]["smart_punctuation"]["accuracy"]
        composite = 0.75 * mlm_acc + 0.25 * punct_acc
        print(format_eval_summary(tag, ev, extra), flush=True)
        history.append({"epoch": epoch, "global_opt_step": global_opt_step, "sample_offset": next_offset, "eval": ev})

        meta = {
            "base_model": args.base_model,
            "max_mask_span": args.max_mask_span,
            "epoch": epoch,
            "next_epoch": next_epoch,
            "next_sample_offset": next_offset,
            "global_opt_step": global_opt_step,
            "total_opt_steps": total_opt_steps,
            "train_samples": len(dataset),
            "best_score": max(best_score, composite),
            "eval": ev,
        }
        if args.keep_checkpoints:
            seen = (epoch - 1) * len(dataset) + current_offset
            meta["samples_seen"] = seen
            dest = args.output_dir / f"samples-{seen}"
            save_model_artifacts(base_model, dual_model, tokenizer, dest, meta)
            print(f"[保留權重] {dest}（綜合分 {composite*100:.2f}%）", flush=True)
        if composite > best_score:
            best_score = composite
            meta["best_score"] = best_score
            save_model_artifacts(base_model, dual_model, tokenizer, args.output_dir / "best", meta)
            print(f"[儲存最佳] 已更新 {args.output_dir / 'best'}（綜合分 {best_score*100:.2f}%）", flush=True)

        save_resumable_state(args.output_dir, base_model, dual_model, tokenizer, optimizer, scheduler, meta, history)
        print(f"[存檔完成] 已寫入斷點 {args.output_dir / 'latest'}（opt_step={global_opt_step}/{total_opt_steps}）", flush=True)
        if device.type == "mps":
            torch.mps.empty_cache()
        dual_model.train()

    current_epoch = start_epoch
    current_offset = resume_sample_offset
    try:
        for epoch in range(start_epoch, args.epochs + 1):
            current_epoch = epoch
            sample_offset = resume_sample_offset if epoch == start_epoch else 0
            current_offset = sample_offset
            sampler = ResumableEpochSampler(len(dataset), args.seed, epoch, start_sample=sample_offset)
            loader = DataLoader(dataset, batch_size=args.batch_size, sampler=sampler, collate_fn=collate, drop_last=False)

            dual_model.train()
            optimizer.zero_grad(set_to_none=True)
            ep_start = time.perf_counter()
            acc_mlm = acc_homo = acc_punct = 0.0
            steps_in_window = 0
            samples_seen_in_run = 0

            for micro_step, batch in enumerate(loader, start=1):
                bsz_now = batch["masked_ids"].size(0)
                batch = {k: v.to(device) for k, v in batch.items()}
                loss, l_mlm, l_homo, l_punct = compute_dual_loss(
                    dual_model, batch, punct_weights, args.homo_weight, args.punct_weight, amp_device_type
                )
                (loss / args.grad_accum).backward()
                acc_mlm += l_mlm
                acc_homo += l_homo
                acc_punct += l_punct
                steps_in_window += 1
                samples_seen_in_run += bsz_now
                current_offset = sample_offset + samples_seen_in_run

                did_opt_step = False
                if micro_step % args.grad_accum == 0 or micro_step == len(loader):
                    torch.nn.utils.clip_grad_norm_(dual_model.parameters(), 1.0)
                    optimizer.step()
                    scheduler.step()
                    optimizer.zero_grad(set_to_none=True)
                    global_opt_step += 1
                    did_opt_step = True

                if micro_step % args.log_every == 0 or micro_step == len(loader):
                    elapsed = time.perf_counter() - ep_start
                    sps = samples_seen_in_run / max(elapsed, 1e-6)
                    lr_now = scheduler.get_last_lr()[0]
                    pct = (current_offset / len(dataset)) * 100.0
                    print(
                        f"[Epoch {epoch}/{args.epochs} {current_offset}/{len(dataset)} ({pct:.1f}%) "
                        f"opt {global_opt_step}/{total_opt_steps}] "
                        f"mlm={acc_mlm/steps_in_window:.3f} homo={acc_homo/steps_in_window:.3f} "
                        f"punct={acc_punct/steps_in_window:.3f} lr={lr_now:.2e} speed={sps:.1f} sent/s",
                        flush=True,
                    )
                    acc_mlm = acc_homo = acc_punct = 0.0
                    steps_in_window = 0
                    if device.type == "mps":
                        torch.mps.empty_cache()

                if (
                    did_opt_step
                    and args.eval_every > 0
                    and global_opt_step % args.eval_every == 0
                    and micro_step < len(loader)
                ):
                    run_eval_and_checkpoint(
                        f"中途評測 Ep{epoch} opt={global_opt_step}",
                        epoch=epoch,
                        next_epoch=epoch,
                        next_offset=current_offset,
                    )

            run_eval_and_checkpoint(
                f"Epoch {epoch} 完成評測",
                epoch=epoch,
                next_epoch=epoch + 1,
                next_offset=0,
                extra=f" (本輪耗時 {time.perf_counter() - ep_start:.1f}s)",
            )
    except KeyboardInterrupt:
        print("\n[中斷] 偵測到中斷訊號，正在儲存目前斷點以便後續 --resume 續訓…", flush=True)
        save_resumable_state(
            args.output_dir,
            base_model,
            dual_model,
            tokenizer,
            optimizer,
            scheduler,
            {
                "base_model": args.base_model,
                "epoch": current_epoch,
                "next_epoch": current_epoch,
                "next_sample_offset": current_offset,
                "global_opt_step": global_opt_step,
                "total_opt_steps": total_opt_steps,
                "train_samples": len(dataset),
                "best_score": best_score,
            },
            history,
        )
        print(f"[已安全存檔] 可使用相同指令加上 --resume 從 epoch={current_epoch}, sample={current_offset} 續訓", flush=True)
        sys.exit(130)

    print(f"[全部完成] 最佳模型位於 {args.output_dir / 'best'}，歷程位於 {args.output_dir / 'training_history.json'}", flush=True)


if __name__ == "__main__":
    main()

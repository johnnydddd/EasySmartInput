"""台灣繁體中文輸入法模型評測腳本（支援 eval_zh_tw.jsonl、benchmark.py 與詳細資訊頁壓力測試）。

可直接對任意 Hugging Face `BertForMaskedLM` 目錄（含 `DualHeadBert` 標點頭權重）跑完整評測，
並輸出訓練前後的分類準確率、誤改率與標點 F1／準確率報告。
"""

from __future__ import annotations

import argparse
import json
import sys
from collections import defaultdict
from pathlib import Path

import torch
from transformers import BertForMaskedLM, BertTokenizer

SCRIPT_DIR = Path(__file__).resolve().parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

import benchmark as legacy_benchmark  # noqa: E402
from punctuation_training import DualHeadBert, PUNCT_LABELS  # noqa: E402


def pick_device(requested: str) -> torch.device:
    if requested != "auto":
        return torch.device(requested)
    if torch.cuda.is_available():
        return torch.device("cuda")
    if torch.backends.mps.is_available():
        return torch.device("mps")
    return torch.device("cpu")


@torch.no_grad()
def score_mlm_options(
    model: BertForMaskedLM,
    tokenizer: BertTokenizer,
    device: torch.device,
    left: str,
    right: str,
    options: list[str],
) -> tuple[int, float, float, list[float]]:
    """對等長候選詞執行單次遮罩前向評分，與線上 Core ML / ONNX Worker 數學公式完全一致。"""
    length = len(options[0])
    left_ids = tokenizer.encode(left, add_special_tokens=False)
    right_ids = tokenizer.encode(right, add_special_tokens=False)
    ids = [tokenizer.cls_token_id] + left_ids + [tokenizer.mask_token_id] * length + right_ids + [tokenizer.sep_token_id]
    if len(ids) > 128:
        ids = ids[:127] + [tokenizer.sep_token_id]
    start = 1 + len(left_ids)

    input_ids = torch.tensor([ids], dtype=torch.long, device=device)
    attention_mask = torch.ones_like(input_ids)
    logits = model(input_ids=input_ids, attention_mask=attention_mask).logits[0, start : start + length]
    log_probs = torch.log_softmax(logits.float(), dim=-1) if length > 1 else logits.float()

    unk = tokenizer.unk_token_id
    scores: list[float] = []
    for opt in options:
        if len(opt) != length:
            scores.append(float("-inf"))
            continue
        total = 0.0
        valid = True
        for pos, ch in enumerate(opt):
            tid = tokenizer.convert_tokens_to_ids(ch)
            if tid is None or tid == unk:
                valid = False
                break
            total += float(log_probs[pos, tid].item())
        scores.append(total if valid else float("-inf"))

    finite = [s for s in scores if s > float("-inf")]
    if not finite:
        return 0, 0.0, 0.0, [0.0] * len(options)
    peak = max(finite)
    weights = [0.0 if s == float("-inf") else float(torch.exp(torch.tensor(s - peak)).item()) for s in scores]
    denom = sum(weights)
    probs = [w / denom for w in weights]
    best = max(range(len(probs)), key=lambda i: probs[i])
    margin = max(0.0, probs[best] - probs[0])
    return best, probs[best], margin, probs


@torch.no_grad()
def evaluate_punctuation_item(
    model: BertForMaskedLM,
    punct_head: torch.nn.Module | None,
    tokenizer: BertTokenizer,
    device: torch.device,
    left: str,
    right: str,
) -> str:
    """評估單題 6 類標點預測：有標點頭時走雙任務頭，否則以 MLM 單一遮罩回退估算。"""
    if punct_head is not None:
        left_ids = tokenizer.encode(left, add_special_tokens=False)
        right_ids = tokenizer.encode(right, add_special_tokens=False)
        if not left_ids:
            return "無"
        ids = [tokenizer.cls_token_id] + left_ids + right_ids + [tokenizer.sep_token_id]
        if len(ids) > 128:
            return "無"
        input_ids = torch.tensor([ids], dtype=torch.long, device=device)
        hidden = model.bert.embeddings(input_ids)
        bias = (input_ids == 0).to(hidden.dtype)[:, None, None, :] * -10000.0
        encoded = model.bert.encoder(hidden, attention_mask=bias, return_dict=False)[0]
        target_pos = len(left_ids)  # left 最後一個 token 的位置（索引 0 為 [CLS]）
        logits = punct_head(encoded[:, target_pos : target_pos + 1, :])[0, 0].float()
        pred_id = int(torch.argmax(logits).item())
        return "無" if pred_id == 0 else PUNCT_LABELS[pred_id]

    # 無標點頭時以 MLM 在切點插入 [MASK] 比較 5 種標點與無標點的平均分數
    left_ids = tokenizer.encode(left, add_special_tokens=False)
    right_ids = tokenizer.encode(right, add_special_tokens=False)
    ids = [tokenizer.cls_token_id] + left_ids + [tokenizer.mask_token_id] + right_ids + [tokenizer.sep_token_id]
    if len(ids) > 128:
        return "無"
    input_ids = torch.tensor([ids], dtype=torch.long, device=device)
    logits = model(input_ids=input_ids, attention_mask=torch.ones_like(input_ids)).logits[0, 1 + len(left_ids)].float()
    probs = torch.softmax(logits, dim=-1)
    mark_scores = {
        mark: float(probs[tokenizer.convert_tokens_to_ids(mark)].item())
        for mark in ("，", "。", "？", "！", "、")
    }
    best_mark = max(mark_scores, key=lambda k: mark_scores[k])
    return best_mark if mark_scores[best_mark] >= 0.25 else "無"


def evaluate_model(
    model: BertForMaskedLM,
    tokenizer: BertTokenizer,
    device: torch.device,
    eval_jsonl: Path,
    punct_head: torch.nn.Module | None = None,
    verbose_errors: int = 8,
) -> dict:
    model.eval()
    if punct_head is not None:
        punct_head.eval()

    items = [json.loads(line) for line in eval_jsonl.read_text(encoding="utf-8").splitlines() if line.strip()]
    cat_stats: dict[str, dict[str, int]] = defaultdict(lambda: {"ok": 0, "total": 0})
    sample_errors: list[str] = []

    for item in items:
        cat = item["category"]
        expected = item["expected"]
        if cat == "smart_punctuation":
            pred = evaluate_punctuation_item(model, punct_head, tokenizer, device, item["left"], item["right"])
            cat_stats[cat]["total"] += 1
            if pred == expected:
                cat_stats[cat]["ok"] += 1
            elif len(sample_errors) < verbose_errors:
                sample_errors.append(f"[{cat}] {item['left']}|{item['right']} pred={pred} exp={expected}")
            continue

        # 過濾出與正解等長的候選詞（與線上固定遮罩長度的 MLM 評分一致）
        same_len_opts = [o for o in item["options"] if len(o) == len(expected)]
        if expected not in same_len_opts or len(same_len_opts) < 2:
            continue
        best, prob, _margin, _probs = score_mlm_options(
            model, tokenizer, device, item["left"], item["right"], same_len_opts
        )
        pred = same_len_opts[best]
        cat_stats[cat]["total"] += 1
        if pred == expected:
            cat_stats[cat]["ok"] += 1
        elif len(sample_errors) < verbose_errors:
            sample_errors.append(
                f"[{cat}] [{item['left']}]{same_len_opts}[{item['right']}] pred={pred}({prob:.3f}) exp={expected}"
            )

    mlm_ok = sum(v["ok"] for k, v in cat_stats.items() if k != "smart_punctuation")
    mlm_total = sum(v["total"] for k, v in cat_stats.items() if k != "smart_punctuation")

    # 同步評估專案內建 66 題 benchmark.py（original 30 + validation 36）
    legacy_stats: dict[str, dict[str, int]] = {}
    for ds_name, cases in (("original", legacy_benchmark.CASES), ("validation", legacy_benchmark.VALIDATION_CASES)):
        ok = gated_ok = wrong_changes = 0
        for idx, (left, right, options, expected) in enumerate(cases):
            opts = list(reversed(options)) if (idx % 2 and (ds_name != "original" or idx < 20)) else list(options)
            best, prob, margin, _ = score_mlm_options(model, tokenizer, device, left, right, opts)
            cand = opts[best]
            applied = cand if legacy_benchmark.accepts(len(cand), left, right, prob, margin, True) else opts[0]
            ok += cand == expected
            gated_ok += applied == expected
            wrong_changes += applied != expected and opts[0] == expected
        legacy_stats[ds_name] = {
            "model_ok": ok,
            "after_gate": gated_ok,
            "wrong_changes": wrong_changes,
            "total": len(cases),
        }

    # 專案專屬「詳細資訊頁」28 組前文壓力測試
    xiangxi_prefixes = [
        "", "我", "用戶", "可以", "點擊", "進入", "查看", "顯示", "打開",
        "API ", "user ", "product ", "item ", "order ", "page ",
        "進入商品", "點擊查看", "我可以看", "在系統中", "前端的", "後端的", "修改一下",
        "寫一個", "做一個", "新增一個", "建立一個", "這是我的", "我們需要",
    ]
    xiangxi_ok = 0
    for pfx in xiangxi_prefixes:
        best, _, _, _ = score_mlm_options(model, tokenizer, device, pfx, "細", ["詳", "祥", "翔", "降", "庠", "羊"])
        xiangxi_ok += best == 0

    return {
        "eval_zh_tw_mlm": {
            "ok": mlm_ok,
            "total": mlm_total,
            "accuracy": round(mlm_ok / max(1, mlm_total), 4),
        },
        "eval_zh_tw_by_category": {
            k: {"ok": v["ok"], "total": v["total"], "accuracy": round(v["ok"] / max(1, v["total"]), 4)}
            for k, v in sorted(cat_stats.items())
        },
        "legacy_benchmark": legacy_stats,
        "xiangxi_28_stress": {
            "ok": xiangxi_ok,
            "total": len(xiangxi_prefixes),
            "accuracy": round(xiangxi_ok / len(xiangxi_prefixes), 4),
        },
        "sample_errors": sample_errors,
    }


def load_model_and_punct(checkpoint: str, device: torch.device):
    path = Path(checkpoint)
    local_only = path.is_dir()
    tokenizer = BertTokenizer.from_pretrained(checkpoint, local_files_only=local_only)
    model = BertForMaskedLM.from_pretrained(checkpoint, local_files_only=local_only, attn_implementation="eager")
    model.to(device).eval()

    punct_head = None
    punct_file = path / "punctuation_head.pt" if local_only else None
    if punct_file is not None and punct_file.is_file():
        dual = DualHeadBert(model, include_punctuation_head=True)
        dual.punctuation_head.load_state_dict(torch.load(punct_file, map_location="cpu"))
        punct_head = dual.punctuation_head.to(device).eval()
    return model, punct_head, tokenizer


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--model", required=True, help="Hugging Face 模型 ID 或本機 checkpoint 目錄")
    parser.add_argument(
        "--eval-jsonl",
        type=Path,
        default=Path(".cache/ai/zh-tw-corpus/smoke/eval_zh_tw.jsonl"),
        help="eval_zh_tw.jsonl 路徑",
    )
    parser.add_argument("--device", default="auto", choices=("auto", "cpu", "mps", "cuda"))
    parser.add_argument("--output-json", type=Path, default=None)
    args = parser.parse_args()

    device = pick_device(args.device)
    model, punct_head, tokenizer = load_model_and_punct(args.model, device)
    report = evaluate_model(model, tokenizer, device, args.eval_jsonl, punct_head=punct_head)
    report["model"] = args.model
    report["device"] = str(device)
    report["has_punctuation_head"] = punct_head is not None
    text = json.dumps(report, ensure_ascii=False, indent=2)
    print(text)
    if args.output_json is not None:
        args.output_json.parent.mkdir(parents=True, exist_ok=True)
        args.output_json.write_text(text + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()

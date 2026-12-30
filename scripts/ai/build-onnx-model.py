"""Convert the verified CKIP checkpoint to the Windows masked-token model."""

import argparse
import hashlib
from pathlib import Path
import shutil
import tempfile
from urllib.request import urlopen
import zipfile

import onnx
import torch
from onnxruntime.quantization import QuantType, quantize_dynamic
from transformers import BertForMaskedLM, BertTokenizer

from punctuation_training import DualHeadBert, train_punctuation_head

LICENSE_URL = "https://raw.githubusercontent.com/spdx/license-list-data/v3.26.0/text/GPL-3.0-only.txt"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("checkpoint", type=Path, help="Checkpoint staged by prepare-coreml-checkpoint.py")
    parser.add_argument("output", type=Path, help="Output ZIP")
    parser.add_argument("--fp32", action="store_true", help="Keep floating-point weights for GPU benchmarking")
    parser.add_argument("--steps", type=int, default=240, help="Frozen-encoder punctuation training steps")
    args = parser.parse_args()
    args.output.parent.mkdir(parents=True, exist_ok=True)
    torch.set_num_threads(2)
    with tempfile.TemporaryDirectory(prefix="esi-onnx-") as working:
        work = Path(working)
        model = BertForMaskedLM.from_pretrained(
            args.checkpoint, local_files_only=True, attn_implementation="eager"
        ).eval()
        if model.config.pad_token_id != 0:
            raise ValueError("Expected CKIP padding ID zero")
        torch.manual_seed(42)
        tokenizer = BertTokenizer(vocab_file=str(args.checkpoint / "vocab.txt"), do_lower_case=True)
        module = DualHeadBert(model, include_punctuation_head=True).eval()
        module.init_punctuation_from_mlm(tokenizer)
        train_punctuation_head(module, tokenizer, None, args.steps)
        source = work / "float.onnx"
        torch.onnx.export(
            module,
            (torch.ones((1, 32), dtype=torch.int64), torch.arange(1, 5, dtype=torch.int64)),
            str(source),
            dynamo=False,
            opset_version=17,
            input_names=["input_ids", "mask_positions"],
            output_names=["logits", "punctuation_logits"],
            dynamic_axes={"input_ids": {1: "sequence"}, "punctuation_logits": {1: "sequence"}},
        )
        target = work / "model.onnx"
        if args.fp32:
            source.rename(target)
        else:
            quantize_dynamic(source, target, weight_type=QuantType.QInt8, op_types_to_quantize=["MatMul"])
        onnx.checker.check_model(str(target))
        shutil.copyfile(args.checkpoint / "vocab.txt", work / "vocab.txt")
        with urlopen(LICENSE_URL, timeout=30) as license_file:
            (work / "COPYING.GPL-3.0").write_bytes(license_file.read())
        (work / "MODEL-SOURCE.txt").write_text(
            "CKIP BERT, GPL-3.0, converted to ONNX by EasySmartInput.\n"
            "https://huggingface.co/ckiplab/bert-base-chinese/tree/efe27bb4a9373384e0120ffe1cf327714ceb61bf\n"
            "Conversion: scripts/ai/prepare-coreml-checkpoint.py and scripts/ai/build-onnx-model.py, and scripts/ai/punctuation_training.py.\n",
            encoding="utf-8",
        )
        with zipfile.ZipFile(args.output, "w", compression=zipfile.ZIP_DEFLATED) as archive:
            for name in ("model.onnx", "vocab.txt", "COPYING.GPL-3.0", "MODEL-SOURCE.txt"):
                archive.write(work / name, name)
    with args.output.open("rb") as archive:
        digest = hashlib.file_digest(archive, "sha256").hexdigest()
    args.output.with_suffix(".zip.sha256").write_text(f"{digest}  {args.output.name}\n", encoding="ascii")
    print(args.output, args.output.stat().st_size, digest)


if __name__ == "__main__":
    main()

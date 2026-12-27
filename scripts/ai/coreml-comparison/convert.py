"""Convert the installed CKIP checkpoint for the standalone comparison."""

import argparse
from pathlib import Path

import coremltools as ct
import numpy as np
import torch
from transformers import BertForMaskedLM

from worker import MAX_MASKS, SEQUENCE_LENGTHS


class MaskedBert(torch.nn.Module):
    def __init__(self, model):
        super().__init__()
        self.bert = model.bert
        self.head = model.cls

    def forward(self, input_ids, mask_positions):
        hidden = self.bert.embeddings(input_ids)
        # Pad only on the right. The real tokens keep their original positions
        # and the attention bias excludes padding from the softmax.
        attention_bias = (input_ids == 0).to(hidden.dtype)[:, None, None, :] * -10000
        encoded = self.bert.encoder(
            hidden, attention_mask=attention_bias, return_dict=False
        )[0]
        return self.head(torch.index_select(encoded, 1, mask_positions))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("checkpoint", type=Path)
    parser.add_argument("package", type=Path)
    args = parser.parse_args()

    torch.set_num_threads(2)
    model = BertForMaskedLM.from_pretrained(
        args.checkpoint, local_files_only=True, attn_implementation="eager"
    ).eval()
    if model.config.pad_token_id != 0:
        raise ValueError("This benchmark expects CKIP's pad token at index zero")

    module = MaskedBert(model).eval()
    sequence = torch.ones((1, 32), dtype=torch.int32)
    positions = torch.arange(1, MAX_MASKS + 1, dtype=torch.int32)
    with torch.no_grad():
        traced = torch.jit.trace(module, (sequence, positions))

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
        outputs=[ct.TensorType(name="logits", dtype=np.float32)],
        skip_model_load=True,
    )
    args.package.parent.mkdir(parents=True, exist_ok=True)
    converted.save(str(args.package))


if __name__ == "__main__":
    main()

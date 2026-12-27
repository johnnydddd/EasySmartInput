"""Test-only worker that speaks the production helper's JSON Lines protocol."""

import argparse
import json
import sys

SEQUENCE_LENGTHS = (16, 32, 64, 128)
MAX_MASKS = 4


class CoreMLRanker:
    def __init__(self, checkpoint, package, units):
        import coremltools as ct
        import numpy as np
        from tokenizers import BertWordPieceTokenizer

        self.np = np
        self.tokenizer = BertWordPieceTokenizer(str(checkpoint / "vocab.txt"), lowercase=True)
        self.cls = self.tokenizer.token_to_id("[CLS]")
        self.sep = self.tokenizer.token_to_id("[SEP]")
        self.mask = self.tokenizer.token_to_id("[MASK]")
        self.unk = self.tokenizer.token_to_id("[UNK]")
        self.model = ct.models.MLModel(str(package), compute_units=ct.ComputeUnit[units])

    def rank(self, request):
        np = self.np
        options = request["options"]
        length = len(options[0])
        if not 1 <= length <= MAX_MASKS or any(len(option) != length for option in options):
            raise ValueError("Unexpected candidate length")
        option_ids = [[self.tokenizer.token_to_id(char) for char in option] for option in options]
        valid = [all(value is not None and value != self.unk for value in row) for row in option_ids]
        if not valid[0]:
            raise ValueError("Original candidate not in vocabulary")

        left, right = (
            self.tokenizer.encode(request[side], add_special_tokens=False).ids
            for side in ("left", "right")
        )
        ids = [self.cls, *left, *([self.mask] * length), *right, self.sep]
        size = next(size for size in SEQUENCE_LENGTHS if size >= len(ids))
        input_ids = np.zeros((1, size), dtype=np.int32)
        input_ids[0, : len(ids)] = ids
        start = len(left) + 1
        positions = np.full(MAX_MASKS, start, dtype=np.int32)
        positions[:length] = np.arange(start, start + length)
        logits = self.model.predict({"input_ids": input_ids, "mask_positions": positions})["logits"][0]

        # The log-softmax normalization at each position is identical for all
        # candidates and cancels in the final candidate-only softmax.
        scores = np.full(len(options), -np.inf, dtype=np.float64)
        for index, candidate in enumerate(option_ids):
            if valid[index]:
                scores[index] = np.sum(logits[np.arange(length), candidate], dtype=np.float64)
        weights = np.exp(scores - scores.max())
        probabilities = weights / weights.sum()
        choice = int(probabilities.argmax())
        probability = float(probabilities[choice])
        return {
            "revision": request["revision"],
            "choice": choice,
            "probability": probability,
            "margin": max(0.0, probability - probabilities[0]),
            "probabilities": probabilities.tolist(),
        }


def unranked(request):
    return {
        "revision": request["revision"],
        "choice": 0,
        "probability": 1.0,
        "margin": 0.0,
        "probabilities": [1.0] + [0.0] * (len(request["options"]) - 1),
    }


def main():
    from pathlib import Path

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--checkpoint", type=Path)
    parser.add_argument("--package", type=Path)
    parser.add_argument("--units", choices=["ALL", "CPU_AND_NE"])
    args = parser.parse_args()

    rank = unranked
    provider = "NoInference"
    if args.units:
        rank = CoreMLRanker(args.checkpoint, args.package, args.units).rank
        provider = "CoreML-" + args.units

    print(json.dumps({"ready": True, "provider": provider}), flush=True)
    for line in sys.stdin:
        print(json.dumps(rank(json.loads(line))), flush=True)


if __name__ == "__main__":
    main()

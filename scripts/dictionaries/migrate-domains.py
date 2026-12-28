#!/usr/bin/env python3
"""Migrate the legacy Dachen domains.tsv and add curated reading aliases."""
import argparse
from collections import defaultdict
from itertools import product
import json
import os
from pathlib import Path
import re
import tempfile


ROOT = Path(__file__).resolve().parents[2] / "resources" / "dictionaries"
KEYS = "1qaz2wsxedcrfv5tgbyhnujm8ik,9ol.0p;/-6347"
ZHUYIN = "ㄅㄆㄇㄈㄉㄊㄋㄌㄍㄎㄏㄐㄑㄒㄓㄔㄕㄖㄗㄘㄙㄧㄨㄩㄚㄛㄜㄝㄞㄟㄠㄡㄢㄣㄤㄥㄦˊˇˋ˙"
TRANSLATION = str.maketrans(KEYS, ZHUYIN)
DACHEN_SYLLABLE = re.compile(r"([^3467 ]+)([3467 ])")
SYLLABLE = re.compile(r"[ㄅ-ㄙ]?[ㄧ-ㄩ]?[ㄚ-ㄦ]?[ˊˇˋ˙]?")
LIMIT = 115


def canonical(reading):
    if reading.isascii():
        parts = DACHEN_SYLLABLE.findall(reading)
        if "".join(body + tone for body, tone in parts) != reading:
            raise ValueError(f"Invalid Dachen reading {reading!r}")
        reading = " ".join((body + tone).rstrip().translate(TRANSLATION) for body, tone in parts)
    for syllable in reading.split(" "):
        if (
            not SYLLABLE.fullmatch(syllable)
            or not syllable
            or syllable[0] in "ˊˇˋ˙"
        ):
            raise ValueError(f"Invalid Zhuyin reading {reading!r}")
    return reading


def checked_rules(path):
    rules = defaultdict(list)
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line or line.startswith("#"):
            continue
        word, offset, readings = line.split("\t")
        offset = int(offset)
        if not 0 <= offset < len(word):
            raise ValueError(f"Out-of-range syllable in override: {line!r}")
        aliases = canonical(readings).split()
        rules[word[0]].append((word, offset, aliases))
    return rules


def variants(word, reading, rules):
    syllables = reading.split()
    replacements = defaultdict(set)
    for index, char in enumerate(word):
        for needle, offset, aliases in rules.get(char, ()):
            if word.startswith(needle, index):
                target = index + offset
                replacements[target].update(aliases)
                replacements[target].add(syllables[target])
    if replacements:
        positions = sorted(replacements)
        for combination in product(*(sorted(replacements[i]) for i in positions)):
            for offset, syllable in zip(positions, combination):
                syllables[offset] = syllable
            yield " ".join(syllables)


def read_rows(path):
    rows = {}
    masks = {}
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        try:
            reading, mask, word = line.split("\t")
            reading = canonical(reading)
            bits = int(mask)
            if not 0 < bits < 2**64 or len(reading.split()) != len(word):
                raise ValueError("Invalid bitmask or reading length")
            if masks.setdefault(word, bits) != bits:
                raise ValueError(f"Inconsistent domain masks for {word}")
            rows[reading, word] = bits
        except ValueError as error:
            raise ValueError(f"{path}:{number}: {error}") from error
    return rows, masks


def verify_catalog(masks, catalog):
    counts = [0] * 64
    for bits in masks.values():
        while bits:
            low = bits & -bits
            counts[low.bit_length() - 1] += 1
            bits ^= low
    for item in catalog:
        index = item["id"]
        if counts[index] != item["count"]:
            raise ValueError(f'{item["name"]}: expected {item["count"]} unique words, got {counts[index]}')
        counts[index] = 0
    if any(counts):
        raise ValueError("Dictionary contains domains missing from domains.json")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, default=ROOT / "domains.tsv", nargs="?")
    parser.add_argument("--output", type=Path, help="defaults to rewriting the source atomically")
    parser.add_argument("--overrides", type=Path, default=ROOT / "polyphone-overrides.tsv")
    parser.add_argument("--catalog", type=Path, default=ROOT / "domains.json")
    parser.add_argument("--check", action="store_true", help="verify the existing dictionary without writing")
    args = parser.parse_args()
    output = args.output or args.source
    rows, masks = read_rows(args.source)
    rules = checked_rules(args.overrides)
    aliases = {}
    for reading, word in rows:
        for alias in variants(word, reading, rules):
            if (alias, word) not in rows:
                aliases[alias, word] = masks[word]
    rows.update(sorted(aliases.items()))
    verify_catalog(masks, json.loads(args.catalog.read_text(encoding="utf-8")))
    if len(rows) * 100 >= len(masks) * LIMIT:
        raise ValueError(f"Reading aliases must increase the row count by less than {LIMIT - 100}%")
    contents = "".join(f"{reading}\t{mask}\t{word}\n" for (reading, word), mask in rows.items())
    if args.check:
        if output.read_text(encoding="utf-8") != contents:
            raise SystemExit("Dictionary is not canonical: run migrate-domains.py")
    else:
        with tempfile.NamedTemporaryFile(
            dir=output.parent, mode="w", encoding="utf-8", newline="\n", delete=False
        ) as temporary:
            path = Path(temporary.name)
            try:
                temporary.write(contents)
                temporary.close()
                path.chmod(0o644)
                os.replace(path, output)
            finally:
                path.unlink(missing_ok=True)
    print(f"{len(masks):,} unique terms with {len(rows):,} readings")


if __name__ == "__main__":
    main()

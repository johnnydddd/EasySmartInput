#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CACHE="$ROOT/.cache/chewing"
OUT="$ROOT/resources/dictionaries/generated"
CARGO="${CARGO:-$HOME/.cargo/bin/cargo}"
EXTRA="$ROOT/resources/dictionaries/developer.csv"
COMMON="$ROOT/resources/dictionaries/common-phrases.csv"
EXTRA_HASH="$(cat "$EXTRA" "$COMMON" | shasum -a 256 | cut -d ' ' -f 1)"
mkdir -p "$CACHE" "$OUT"
if [[ -s "$OUT/ai-phrase-characters.txt" && -f "$OUT/checksums.sha256" && -f "$OUT/developer.sha256" && "$(<"$OUT/developer.sha256")" == "$EXTRA_HASH" ]] && (cd "$OUT" && shasum -a 256 -c checksums.sha256 >/dev/null 2>&1); then
    printf 'Verified bundled dictionaries.\n'
    exit 0
fi
download() {
    local url="$1" file="$2" hash="$3"
    [[ -f "$file" ]] || curl --proto '=https' --tlsv1.2 --fail --location --retry 2 "$url" -o "$file"
    printf '%s  %s\n' "$hash" "$file" | shasum -a 256 -c -
}
download "https://codeberg.org/chewing/libchewing/archive/v0.13.1.tar.gz" "$CACHE/libchewing-v0.13.1.tar.gz" "a7c8c197c6d1a4cd715d7e7c6de97d975813840219e47dc539805fd5911aa7ee"
download "https://codeberg.org/chewing/libchewing-data/archive/bfba418ea8a4bd2fe10b9bf80b4bf81ec01af5f4.tar.gz" "$CACHE/libchewing-data.tar.gz" "79a3597d8b53fd86188ccef08763618d63b8e0ebca06f5a15a409ec5aff70688"
tar -xzf "$CACHE/libchewing-v0.13.1.tar.gz" -C "$CACHE"
tar -xzf "$CACHE/libchewing-data.tar.gz" -C "$CACHE"
cp "$ROOT/resources/dictionaries/compiler.Cargo.lock" "$CACHE/libchewing/Cargo.lock"
"$CARGO" build --manifest-path "$CACHE/libchewing/Cargo.toml" -p chewing-cli --release --locked
CLI="$CACHE/libchewing/target/release/chewing-cli"
BASE="$CACHE/libchewing-data/dict/chewing"
"$CLI" init-database --csv -t trie "$BASE/word.csv" "$OUT/word.dat"
# Keep the pinned upstream data intact, including its license header.
awk '1' "$BASE/tsi.csv" "$EXTRA" "$COMMON" > "$CACHE/combined-tsi.csv"
"$CLI" init-database --csv -t trie "$CACHE/combined-tsi.csv" "$OUT/tsi.dat"
cp "$CACHE/libchewing-data/misc/swkb.dat" "$CACHE/libchewing-data/misc/symbols.dat" "$OUT/"
cp "$CACHE/libchewing/COPYING" "$OUT/COPYING.LGPL-2.1"
# AI may propose characters that actually occur in a multi-character word
# in the pinned Taiwanese phrase corpus. Singleton-only dictionary entries
# remain available for manual selection.
python3 - "$CACHE/combined-tsi.csv" "$OUT/ai-phrase-characters.txt" <<'PYDATA'
import csv
import sys
characters = set()
with open(sys.argv[1], encoding="utf-8", newline="") as source:
    for row in csv.reader(source):
        if len(row) >= 3 and not row[0].startswith("#") and len(row[0]) >= 2:
            characters.update(c for c in row[0] if
                0x3400 <= ord(c) <= 0x4DBF or 0x4E00 <= ord(c) <= 0x9FFF
                or 0xF900 <= ord(c) <= 0xFAFF or 0x20000 <= ord(c) <= 0x323AF)
with open(sys.argv[2], "w", encoding="utf-8") as output:
    output.write("".join(sorted(characters)) + "\n")
PYDATA
echo "$EXTRA_HASH" > "$OUT/developer.sha256"
(cd "$OUT" && shasum -a 256 developer.sha256 word.dat tsi.dat swkb.dat symbols.dat ai-phrase-characters.txt > checksums.sha256)
printf 'Prepared chewing dictionaries with developer vocabulary.\n'

#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CACHE="$ROOT/.cache/chewing"
OUT="$ROOT/resources/dictionaries/generated"
CARGO="${CARGO:-$HOME/.cargo/bin/cargo}"
mkdir -p "$CACHE" "$OUT"
if [[ -f "$OUT/checksums.sha256" ]] && (cd "$OUT" && shasum -a 256 -c checksums.sha256 >/dev/null 2>&1); then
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
for name in word tsi; do
    "$CLI" init-database --csv -t trie "$CACHE/libchewing-data/dict/chewing/$name.csv" "$OUT/$name.dat"
done
cp "$CACHE/libchewing-data/misc/swkb.dat" "$CACHE/libchewing-data/misc/symbols.dat" "$OUT/"
cp "$CACHE/libchewing/COPYING" "$OUT/COPYING.LGPL-2.1"
(cd "$OUT" && shasum -a 256 word.dat tsi.dat swkb.dat symbols.dat > checksums.sha256)
printf 'Prepared official chewing dictionaries.\n'

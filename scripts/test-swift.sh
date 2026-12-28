#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
"$ROOT/scripts/build-core.sh"
IFS= read -r LINK_MARKER < "$ROOT/target/release/easysmartinput-link-path"
ARGS=(--package-path "$ROOT/macos" -Xlinker -sectcreate -Xlinker __TEXT -Xlinker __es_rust -Xlinker "$LINK_MARKER")
DEVELOPER="$(xcode-select -p)"
FRAMEWORKS="$DEVELOPER/Library/Developer/Frameworks"
# Standalone Command Line Tools ship Swift Testing outside SwiftPM's
# search paths and lack the Foundation cross-import module and XCTest.
if [[ -d "$FRAMEWORKS/Testing.framework" && ! -d "$DEVELOPER/Platforms" ]]; then
    ARGS+=(--disable-xctest --enable-swift-testing -Xswiftc "-F$FRAMEWORKS"
           -Xswiftc -Xfrontend -Xswiftc -disable-cross-import-overlays
           -Xlinker -rpath -Xlinker "$FRAMEWORKS")
fi
TEST_RESOURCES="$(mktemp -d)"
trap 'rm -rf "$TEST_RESOURCES"' EXIT
mkdir -p "$TEST_RESOURCES/dictionaries"
ln -s "$ROOT/resources/english-terms.txt" "$TEST_RESOURCES/english-terms.txt"
for resource in developer.csv domains.json generated; do
    ln -s "$ROOT/resources/dictionaries/$resource" "$TEST_RESOURCES/dictionaries/$resource"
done
ln -s "$ROOT/target/release/domains.bin" "$TEST_RESOURCES/dictionaries/domains.bin"
export EASYSMARTINPUT_TEST_RESOURCES="$TEST_RESOURCES"
swift test "${ARGS[@]}"

#!/usr/bin/env bash
# Builds the detection engine, installs it into the plugin and zips the plugin.
set -euo pipefail
cd "$(dirname "$0")/.."

PLUGIN=AutoCrop.lrplugin
mkdir -p "$PLUGIN/bin/mac" dist

if [[ "$(uname)" == "Darwin" ]]; then
  rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null
  (cd engine && cargo build --release --target aarch64-apple-darwin && cargo build --release --target x86_64-apple-darwin)
  lipo -create -output "$PLUGIN/bin/mac/autocrop" \
    engine/target/aarch64-apple-darwin/release/autocrop \
    engine/target/x86_64-apple-darwin/release/autocrop
  chmod +x "$PLUGIN/bin/mac/autocrop"
  codesign -s - --force "$PLUGIN/bin/mac/autocrop"   # Apple silicon refuses unsigned binaries
  echo "Built universal macOS binary:"; file "$PLUGIN/bin/mac/autocrop"
fi

python3 scripts/third_party.py
rm -f dist/AutoCrop.lrplugin.zip
zip -qr dist/AutoCrop.lrplugin.zip "$PLUGIN" -x '*.DS_Store'
echo "Wrote dist/AutoCrop.lrplugin.zip"

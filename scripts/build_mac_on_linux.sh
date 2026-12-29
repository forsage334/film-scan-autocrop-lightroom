#!/usr/bin/env bash
# Builds the macOS engine for both kinds of Mac on Linux:
#   scripts/build_mac_on_linux.sh <output file>
# Rust brings a linker for Mac programs. All it lacks on Linux is Apple's list of system functions
# (libSystem.tbd), a text file that comes with the zig package. Needs rustup, python3 with pip, unzip
# and llvm-lipo (package llvm). On a Mac use scripts/build.sh.
set -euo pipefail
OUT="$(realpath -m "$1")"
cd "$(dirname "$0")/.."

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
export SDKROOT="$TMP/sdk"
mkdir -p "$SDKROOT/usr/lib"
python3 -m pip -q download --no-deps --only-binary :all: -d "$TMP" ziglang==0.17.1
unzip -p "$TMP"/ziglang-*.whl ziglang/lib/libc/darwin/libSystem.tbd > "$SDKROOT/usr/lib/libSystem.tbd"
ln -s libSystem.tbd "$SDKROOT/usr/lib/libc.tbd"   # on macOS both are names for libSystem, too
ln -s libSystem.tbd "$SDKROOT/usr/lib/libm.tbd"

export RUSTFLAGS="-C linker=rust-lld -C linker-flavor=ld64.lld -C link-arg=-adhoc_codesign"
for t in x86_64-apple-darwin aarch64-apple-darwin; do
  rustup target add "$t" >/dev/null
  (cd engine && cargo build --release --locked --target "$t")
done
llvm-lipo -create -output "$OUT" \
  engine/target/x86_64-apple-darwin/release/autocrop \
  engine/target/aarch64-apple-darwin/release/autocrop
chmod +x "$OUT"
python3 scripts/check_mac.py "$OUT"

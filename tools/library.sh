#!/bin/sh
# Builds the engine for a Rust target as the crate builds it for release, and puts the library in OUT/NAME, NAME being Blood's for the target:
#   tools/library.sh x86_64-unknown-linux-gnu lib
# With lib/ beside rust/, the crate links what is there and needs neither Blood nor Clang. .github/workflows/rust-package.yml ships it so.
# These go to other people's computers, so they run on any x86-64 processor and from macOS 13 on.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
target=${1:?usage: tools/library.sh RUST_TARGET OUT}
mkdir -p "${2:?usage: tools/library.sh RUST_TARGET OUT}"
out=$(cd "$2" && pwd)
case $target in
x86_64-unknown-linux-gnu) name=linux-x64 ;;
aarch64-unknown-linux-gnu) name=linux-arm64 ;;
aarch64-apple-darwin) name=macos-arm64 ;;
x86_64-apple-darwin) name=macos-x64 ;;
x86_64-pc-windows-msvc) name=windows-x64 ;;
*) echo "no library for $target" >&2; exit 1 ;;
esac
# On Apple silicon this setting breaks the link, and every such Mac has the same instructions anyway.
case $target in x86_64-*) export BLOOD_CPU=generic ;; esac
case $target in *-apple-*) export MACOSX_DEPLOYMENT_TARGET=13.0 ;; esac
# Blood knows a Clang only by the script it was given, and would take objects that another one made.
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export BLOOD_OBJ_CACHE="$work/objects" CARGO_TARGET_DIR="$work/target"
(cd "$root/rust" && cargo build --release --lib --target "$target")
made=$(find "$work/target" \( -name libpdfrender.a -o -name pdfrender.lib \) | head -n 1)
mkdir -p "$out/$name"
cp "${made:?the crate made no static library}" "$out/$name/"
ls -l "$out/$name"

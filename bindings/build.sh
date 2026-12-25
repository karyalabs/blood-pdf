#!/bin/sh
# Builds the engine for one platform into bindings/lib/TARGET, and regenerates the bindings from its C header.
#   bindings/build.sh TARGET     linux-x64 linux-arm64 macos-arm64 macos-x64 windows-x64 android-arm64 wasm32
#                                ios-arm64 ios-sim-arm64 maccatalyst-arm64 tvos-* visionos-* watchos-*
# docs/platforms.md says what each needs. BLOOD names the compiler, BLOOD_CC the Clang.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
target=${1:?usage: bindings/build.sh TARGET}
out=$root/bindings/lib/$target
blood=${BLOOD:-blood}
kind=cdylib
mkdir -p "$out"
case $target in
linux-*) file=libpdfrender.so ;;
android-*) file=libpdfrender.so ;;
macos-arm64) file=libpdfrender.dylib ;;
macos-x64)
    file=libpdfrender.dylib
    BLOOD_CC=$root/tools/platforms/macos-x64-cc.sh
    export BLOOD_CC
    ;;
windows-*)
    file=pdfrender.dll
    # Anywhere but on Windows, mingw-w64's import libraries and windows_start.c stand in for Visual Studio's.
    if [ -z "${LIB:-}" ] && [ "${OS:-}" != Windows_NT ]; then
        [ "$target" = windows-x64 ] || { echo "$target links only on Windows, or with LIB set" >&2; exit 1; }
        LIB=$("$root/tools/platforms/windows-libs.sh")
        export LIB
    fi
    ;;
wasm32) file=pdfrender.wasm ;;
ios-* | maccatalyst-* | tvos-* | visionos-* | watchos-*) file=libpdfrender.a kind=staticlib ;;
*) echo "unknown target $target" >&2; exit 1 ;;
esac
cd "$root"
"$blood" build pdfrender --release --target "$target" --emit "$kind" --strip-blame --emit-header "$out/pdfr.h" -o "$out/$file"
python3 bindings/generate.py "$out/pdfr.h"
[ "$target" != wasm32 ] || cp "$out/$file" bindings/node/
ls -l "$out/$file"

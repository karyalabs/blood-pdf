#!/bin/sh
# Makes the folder of libraries that lld-link needs to link a Windows DLL on another system, and prints its path.
# Needs mingw-w64 and LLVM: apt install mingw-w64 clang-19 lld-19 llvm-19
set -eu
here=$(cd "$(dirname "$0")" && pwd)
mingw=${MINGW_LIB:-/usr/x86_64-w64-mingw32/lib}
clang=${BLOOD_CC:-clang}
out=$here/../../target/windows-libs
mkdir -p "$out"
for lib in kernel32 synchronization bcrypt ws2_32 ucrt; do cp "$mingw/lib$lib.a" "$out/$lib.lib"; done
"$clang" --target=x86_64-pc-windows-msvc -O2 -c "$here/windows_start.c" -o "$out/msvcrt.obj"
for ar in "llvm-ar${clang##*clang}" llvm-ar; do command -v "$ar" >/dev/null && break; done
rm -f "$out/msvcrt.lib"
"$ar" rcs "$out/msvcrt.lib" "$out/msvcrt.obj"
# Named by the compiler, but nothing in them is used.
for lib in vcruntime legacy_stdio_definitions oldnames; do printf '!<arch>\n' > "$out/$lib.lib"; done
cd "$out" && pwd

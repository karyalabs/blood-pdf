#!/bin/sh
# Lets Blood make static libraries for targets where it only makes shared ones (Windows, Android, Intel Macs):
#   BLOOD_CC=$PWD/tools/platforms/archive-cc.sh blood build pdfrender --release --target windows-x64 --emit cdylib -o pdfrender.lib
# It compiles as usual with ARCHIVE_CC (clang), and where Blood asks it to link, puts the objects in an archive instead.
set -eu
clang=${ARCHIVE_CC:-clang}
apple=
case " $* " in *" -dynamiclib "*) apple=yes ;; *" -shared "*) ;; *) exec "$clang" "$@" ;; esac
out=
list=$(mktemp)
trap 'rm -f "$list"' EXIT
while [ $# -gt 0 ]; do
    case $1 in
    -o) out=$2; shift ;;
    @rpath*) ;;
    @*) tr ' ' '\n' < "${1#@}" | tr -d "\"'" | grep -E '\.(o|obj)$' >> "$list" || true ;;
    *.o | *.obj) echo "$1" >> "$list" ;;
    esac
    shift
done
[ -s "$list" ] || { echo "archive-cc.sh: no objects to archive" >&2; exit 1; }
rm -f "$out"
for ar in ${ARCHIVE_AR:-} "$(dirname "$clang")/llvm-ar" "llvm-ar${clang##*clang}" llvm-ar llvm-ar-19 llvm-ar-18; do
    if command -v "$ar" >/dev/null 2>&1; then "$ar" rcs "$out" "@$list"; exit; fi
done
# Apple's libtool leaves out objects for other systems with only a warning.
[ -n "$apple" ] && [ "$(uname)" = Darwin ] || { echo "archive-cc.sh: llvm-ar not found; set ARCHIVE_AR" >&2; exit 1; }
libtool -static -o "$out" -filelist "$list" # Xcode has no llvm-ar

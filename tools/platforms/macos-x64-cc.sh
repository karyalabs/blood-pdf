#!/bin/sh
# Compiler for the macos-x64 target, which Blood 0.0.22 cannot build on its own:
#   BLOOD_CC=$PWD/tools/platforms/macos-x64-cc.sh blood build pdfrender --release --target macos-x64 --emit cdylib -o libpdfrender.dylib
# Blood's trap records store the distance to a function name that lives in another object, and x86-64
# Mach-O has no relocation for that. This gives every object its own name, "?", so a trap message
# no longer says which function trapped.
for file in "$@"; do
    case "$file" in
    *.ll) [ -f "$file" ] && sed -i '' -E 's/^(@\.fn_[0-9a-f]+) = external hidden constant i8$/\1 = private unnamed_addr constant [2 x i8] c"?\\00"/' "$file" ;;
    esac
done
exec clang "$@"

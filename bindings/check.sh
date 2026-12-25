#!/bin/bash
# Runs the example of each language on each file, and prints where one differs from Python's.
#   bindings/check.sh TARGET FILE.pdf ...     after bindings/build.sh TARGET and bindings/build.sh wasm32
# Languages whose tools are missing are skipped. Swift is checked on a Mac only.
set -u
here=$(cd "$(dirname "$0")" && pwd)
target=$1; shift
lib=$here/lib/$target
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
export LD_LIBRARY_PATH=$lib DYLD_LIBRARY_PATH=$lib BLOOD_PDF_LIB; BLOOD_PDF_LIB=$(ls "$lib"/libpdfrender.{so,dylib} 2>/dev/null | head -1)
run=()
command -v node >/dev/null && [ -f "$here/node/pdfrender.wasm" ] && run+=("node $here/node/example.mjs")
command -v go >/dev/null && (cd "$here/go" && go build -o "$work/go-example" ./example) && run+=("$work/go-example")
if command -v kotlinc >/dev/null && [ -d "${JAVA_HOME:-}/include" ]; then
    cc -O2 -fPIC -shared -I"$JAVA_HOME/include" -I"$JAVA_HOME/include/linux" -I"$JAVA_HOME/include/darwin" -I"$here/go" "$here/kotlin/native.c" -o "$work/jni.so" -L"$lib" -lpdfrender &&
        kotlinc "$here"/kotlin/src/*.kt "$here/kotlin/Example.kt" -include-runtime -d "$work/example.jar" 2>/dev/null &&
        run+=("java -Dstdout.encoding=UTF-8 -cp $work/example.jar ExampleKt $work/jni.so")
fi
if command -v swift >/dev/null && [ "$(uname)" = Darwin ]; then
    (cd "$here/swift" && swift build -q -c release -Xlinker "-L$lib") && run+=("$here/swift/.build/release/example")
fi
[ ${#run[@]} -gt 0 ] || { echo "no language to compare with Python" >&2; exit 1; }
echo "Python against: ${run[*]}"
same=0 differ=0
for file in "$@"; do
    # A file Python refuses must be refused by all.
    want=$(python3 "$here/python/example.py" "$file" 2>/dev/null)
    for command in "${run[@]}"; do
        if got=$($command "$file" 2>/dev/null); [ "$got" = "$want" ]; then same=$((same + 1)); else
            differ=$((differ + 1)); echo "DIFFERS: $command $file"; diff <(echo "$want") <(echo "$got")
        fi
    done
done
echo "$same the same, $differ different"
[ $differ = 0 ]

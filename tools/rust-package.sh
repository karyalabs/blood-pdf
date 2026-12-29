#!/bin/sh
# Packs the Rust crates with the libraries in LIB (tools/library.sh), and the engine in Rust with the hayro crates it changes, into OUT/blood-pdf-rust-VERSION.tar.xz:
#   tools/rust-package.sh VERSION LIB OUT
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
version=${1:?usage: tools/rust-package.sh VERSION LIB OUT}
lib=$(cd "${2:?usage: tools/rust-package.sh VERSION LIB OUT}" && pwd)
out=$(cd "${3:?usage: tools/rust-package.sh VERSION LIB OUT}" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
to=$work/blood-pdf-$version
mkdir -p "$to/pdf" "$to/font" "$to/render"
(cd "$root" && git archive HEAD rust native LICENSE NOTICE.md pdf/NOTICE.md font/NOTICE.md render/NOTICE.md) | tar -x -C "$to"
cp -R "$lib" "$to/lib"
# Fetches them, checks them and applies our patches.
python3 "$to/native/prepare.py"
(cd "$root" && git rev-parse HEAD) > "$to/COMMIT"
# The same files give the same archive.
tar --sort=name --owner=0 --group=0 --numeric-owner --mtime=@"$(cd "$root" && git log -1 --format=%ct)" -C "$work" -cf - "blood-pdf-$version" | xz -9 > "$out/blood-pdf-rust-$version.tar.xz"
ls -l "$out/blood-pdf-rust-$version.tar.xz"

#!/bin/sh
# Builds the viewer on Linux: tools/linux-viewer.sh BLOOD_CHECKOUT OUT
#
# Blood 0.0.22 compiles dependencies with inline assembly turned off, and the Linux half of its `ui`
# package needs it. Packages of the workspace itself may use it, so this builds from a throwaway
# workspace that holds copies of `ui` and of ours. BLOOD_CHECKOUT is a clone of Blood at the tag of the
# installed compiler. Elsewhere, use `blood build viewer.main`.
set -eu
[ $# = 2 ] || { echo "usage: $0 BLOOD_CHECKOUT OUT" >&2; exit 2; }
root=$(cd "$(dirname "$0")/.." && pwd)
blood=$(cd "$1" && pwd)
case $2 in /*) out=$2 ;; *) out=$PWD/$2 ;; esac
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp -R "$root/pdf" "$root/font" "$root/render" "$root/script" "$root/sign" "$root/hosttrust" "$root/hostfonts" "$root/viewer" "$work"
cp -R "$blood/pkg" "$work"
# Ours takes the place of Blood's.
rm -rf "$work/pkg/pdf"
# Dependencies on Blood's own packages now mean the copies.
find "$work/pdf" "$work/render" "$work/script" "$work/sign" "$work/hosttrust" "$work/hostfonts" "$work/viewer" -name package.blood -exec \
    sed -i -E 's/, source: \.Blood//; s/, allow_callbacks: \[[^]]*\]//' {} +
echo 'Workspace { members: ["pdf", "font", "render", "script", "sign", "hosttrust", "hostfonts", "viewer", "viewer/layout", "pkg/**"] }' > "$work/workspace.blood"
cd "$work"
BLOOD_CC=${BLOOD_CC:-clang} blood build viewer.main --strip-blame -o "$out"

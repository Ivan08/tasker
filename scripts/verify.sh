#!/bin/sh
set -eu
export LC_ALL=C
binary=${1:?pass the path to tasker}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
readelf -hW "$binary" > "$tmp/header"
readelf -lW "$binary" > "$tmp/segments"
readelf -dW "$binary" > "$tmp/dynamic"
grep -Eq 'Class: +ELF64' "$tmp/header"
grep -Eq 'Machine: +Advanced Micro Devices X86-64' "$tmp/header"
if grep -E 'INTERP|NEEDED' "$tmp/segments" "$tmp/dynamic"; then
    echo "Expected a static executable without a dynamic loader" >&2
    exit 1
fi
"$binary" --version
"$binary" --licenses > "$tmp/licenses"
grep -q 'Third-party components' "$tmp/licenses"
env -i "$binary" --snapshot > "$tmp/snapshot"
grep -q 'CPU .*RAM ' "$tmp/snapshot"
printf 'ELF64 x86-64, no INTERP/NEEDED, %s bytes\n' "$(stat -c %s "$binary")"

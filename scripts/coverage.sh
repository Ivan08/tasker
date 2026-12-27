#!/bin/sh
# One set of profiles for Rust tests, CLI subprocesses and the optional GUI run.
set -eu
cargo=$1
target=$2
root=${CARGO_TARGET_DIR:-target}
case "$root" in /*) ;; *) root=$PWD/$root ;; esac
export CARGO_LLVM_COV_TARGET_DIR="$root/llvm-cov-target"
reports="$root/reports"
mkdir -p "$reports"
"$cargo" llvm-cov clean --workspace --locked
"$cargo" llvm-cov --locked --target "$target" --lib --bins --tests --no-report
if [ "${GUI:-1}" != 0 ]; then
    # Match the workspace name used by cargo-llvm-cov when it merges profiles.
    export LLVM_PROFILE_FILE="$CARGO_LLVM_COV_TARGET_DIR/${PWD##*/}-%p-%m.profraw"
    exe="$CARGO_LLVM_COV_TARGET_DIR/$target/debug/tasker"
    timeout 90s sh scripts/gui-check.sh "$exe" 1 1
    XVFB_EXTRA='-extension MIT-SHM' timeout 90s sh scripts/gui-check.sh "$exe" 1 1
    if [ "${WESTON:-0}" = 1 ]; then
        BACKEND=wayland timeout 90s sh scripts/gui-check.sh "$exe" 1 1
    fi
    unset LLVM_PROFILE_FILE
fi
report() {
    "$cargo" llvm-cov report --target "$target" --ignore-filename-regex '(^|/)tests(/|\.rs$)' "$@"
}
report > "$reports/coverage.txt"
cat "$reports/coverage.txt"
report --lcov --output-path "$reports/lcov.info"
report --html --output-dir "$reports"
printf 'HTML: %s/html/index.html\n' "$reports"

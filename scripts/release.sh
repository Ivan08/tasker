#!/bin/sh
# Avoid embedding absolute checkout and Cargo registry paths in the executable.
# Explicit compiler flags always take precedence.
set -eu
if [ -z "${RUSTFLAGS:-}${CARGO_ENCODED_RUSTFLAGS:-}" ]; then
    CARGO_ENCODED_RUSTFLAGS=$(printf '%s\037%s\037%s' \
        "--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo" \
        "--remap-path-prefix=$PWD=/tasker" \
        "--remap-path-prefix=$("${RUSTC:-rustc}" --print sysroot)=/rust")
    export CARGO_ENCODED_RUSTFLAGS
fi
exec "$@"

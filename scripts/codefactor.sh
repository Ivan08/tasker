#!/bin/sh
# Standalone development tool. Keep Cargo.lock and the portable binary independent.
set -eu
version=0.1.5
sha256=cc9d2c2bc42ddc9fc7601ab12ba180832a0530d4566cfdb753ee301e6e6b5ccc
target=${CARGO_TARGET_DIR:-target}
tool="$target/codefactor/codefactor-$version"
report="$target/reports/codefactor.json"
mkdir -p "$target/codefactor" "$target/reports"
rm -f "$report"

verify() {
    printf '%s  %s\n' "$sha256" "$1" | sha256sum --check --status -
}

if ! test -x "$tool" || ! verify "$tool"; then
    tmp=$(mktemp "$tool.XXXXXX")
    trap 'rm -f "$tmp"' EXIT
    curl --proto '=https' --proto-redir '=https' -fsSL --retry 3 --max-time 120 \
        "https://github.com/codefactor-app/core/releases/download/v$version/codefactor-linux-x64" -o "$tmp"
    verify "$tmp" || { echo "Invalid Codefactor SHA-256" >&2; exit 1; }
    chmod 755 "$tmp"
    mv -f "$tmp" "$tool"
fi

status=0
"$tool" scan . --config analyzer.yaml --strict-config --no-baseline \
    --fail-on-warn --fail-on-parse-errors --only-violations \
    --format json --out "$report" || status=$?
test -s "$report" || { echo "Missing Codefactor report" >&2; exit 1; }
jq -r '.summary,
  (.parse_errors[] | "\(.range.file):\(.range.start_line):\(.range.start_column) \(.message)"),
  (.violations[] | "\(.file):\(.line) \(.severity) \(.rule) \(.entity) " +
    (.architecture.fact // "\(.value) (limit \(.limit))"))' "$report"
if [ "$status" -ne 0 ]; then exit "$status"; fi

# The CLI treats architectural findings as advisory even with --fail-on-warn.
jq -e '.summary.files > 0 and .summary.errors == 0 and .summary.warnings == 0
    and .summary.architecture_warnings == 0 and .summary.baseline_suppressed == 0
    and .summary.parse_errors == 0 and .violations == []' "$report" >/dev/null

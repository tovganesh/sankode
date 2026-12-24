#!/usr/bin/env bash
# Runs every Sankode example in the interpreter and as a native binary, and
# requires the same output from both. Fails if there is no C compiler.
# Usage (from the repository root): scripts/check-examples.sh [path to sankode]
set -euo pipefail

sankode=${1:-target/release/sankode}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
count=0
failed=0

for example in examples/*.सङ्; do
    count=$((count + 1))
    if ! "$sankode" run "$example" > "$work/interpreter.txt"; then
        echo "FAILED (interpreter): $example"
        failed=1
    elif ! "$sankode" run --native "$example" > "$work/native.txt"; then
        echo "FAILED (native): $example"
        failed=1
    # Native programs on Windows may end lines with CRLF.
    elif ! diff <(tr -d '\r' < "$work/interpreter.txt") <(tr -d '\r' < "$work/native.txt"); then
        echo "FAILED (outputs differ): $example"
        failed=1
    else
        echo "ok: $example"
    fi
done

if [ "$count" -eq 0 ]; then
    echo "No examples found; run this from the repository root."
    exit 1
fi
exit "$failed"

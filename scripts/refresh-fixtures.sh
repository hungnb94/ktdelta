#!/bin/sh
# Rewrites every tests/fixtures/*/*/expected.kt with the output of `ktlint -F`.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
ktlint=${KTLINT:-$HOME/bin/ktlint}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

printf 'root = true\n' >"$work/.editorconfig"
for sample in "$root"/tests/fixtures/*/*/; do
    name=${sample#"$root"/tests/fixtures/}
    mkdir -p "$work/$name"
    cp "$sample.editorconfig" "$sample/input.kt" "$work/$name"
done

# Exit status 1 only says that findings ktlint cannot correct remain.
status=0
(cd "$work" && "$ktlint" -F "**/*.kt") || status=$?
[ "$status" -le 1 ] || exit "$status"

for sample in "$root"/tests/fixtures/*/*/; do
    name=${sample#"$root"/tests/fixtures/}
    cp "$work/$name/input.kt" "$sample/expected.kt"
done

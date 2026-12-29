#!/bin/sh
# Compares `ktdelta format --all` with `ktlint -F` on copies of nowinandroid,
# with its own .editorconfig and with the ktlint_official defaults, and checks
# that a second run changes nothing. The repository itself is only read.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
repo=${NIA_REPO:-$HOME/code/android/nowinandroid}
ktlint=${KTLINT:-$HOME/bin/ktlint}
ktdelta=${KTDELTA:-$root/target/release/ktdelta}
commit=2982e63cb691ad49cd009aab43dc206fee6699c2
expected_files=310

case $ktdelta in
    /*) ;;
    *) ktdelta=$PWD/$ktdelta ;;
esac

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
printf 'root = true\n' >"$work/.editorconfig"
git -C "$repo" archive --format=tar -o "$work/source.tar" "$commit"

export_to() {
    mkdir "$1"
    tar -xf "$work/source.tar" -C "$1"
}

status=0
for config in own official; do
    for copy in ktlint ktdelta; do
        export_to "$work/$config-$copy"
        if [ "$config" = official ]; then
            rm -f "$work/$config-$copy/.editorconfig"
        fi
    done
    reference=$work/$config-ktlint
    actual=$work/$config-ktdelta
    second=$work/$config-again

    count=$(cd "$reference" && find . -name '*.kt' -type f | wc -l | tr -d ' ')
    if [ "$count" -ne "$expected_files" ]; then
        echo "expected $expected_files .kt files, found $count" >&2
        exit 2
    fi

    # Exit 1 means that findings ktlint cannot correct remain.
    code=0
    (cd "$reference" && "$ktlint" -F "**/*.kt" >"$work/$config-ktlint.log" 2>&1) || code=$?
    if [ "$code" -gt 1 ]; then
        cat "$work/$config-ktlint.log" >&2
        exit 2
    fi
    (cd "$actual" && "$ktdelta" format --all .) || status=1

    (cd "$reference" && find . -name '*.kt' -type f | sort) >"$work/files"
    differing=0
    while IFS= read -r file; do
        if ! cmp -s "$reference/$file" "$actual/$file"; then
            echo "$config: differs from ktlint: ${file#./}"
            differing=$((differing + 1))
        fi
    done <"$work/files"

    rm -rf "$second"
    cp -R "$actual" "$second"
    (cd "$second" && "$ktdelta" format --all .) || status=1
    while IFS= read -r file; do
        if ! cmp -s "$actual/$file" "$second/$file"; then
            echo "$config: changed by a second run: ${file#./}"
            differing=$((differing + 1))
        fi
    done <"$work/files"

    echo "$config: $differing differences in $count files"
    if [ "$differing" -ne 0 ]; then
        status=1
    fi
done
exit $status

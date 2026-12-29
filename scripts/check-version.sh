#!/bin/sh
# Checks the title of a pull request, and that its version is the next one for that title.
#   check-version.sh TITLE VERSION_ON_MAIN VERSION
set -eu

title=$1
current=$2
proposed=$3
types='feat|fix|perf|refactor|docs|test|ci|build|style|chore|revert'

fail() {
    echo "version check: $*" >&2
    exit 1
}

printf '%s\n' "$title" | grep -Eqx "($types)(\([^():]+\))?!?: [^ ].*" ||
    fail "the title must look like 'type: description', 'type(scope): description' or
'type!: description' for a breaking change, with a type of $types"

major=${current%%.*}
minor=${current#*.}
minor=${minor%.*}
patch=${current##*.}

change=${title%%:*}
case $change in
    *!)
        if [ "$major" -eq 0 ]; then
            expected="0.$((minor + 1)).0 1.0.0"
        else
            expected="$((major + 1)).0.0"
        fi
        ;;
    feat | feat\(*) expected="$major.$((minor + 1)).0" ;;
    *) expected="$major.$minor.$((patch + 1))" ;;
esac

for version in $expected; do
    [ "$proposed" != "$version" ] || exit 0
done
fail "main has version $current and this pull request has $proposed, but '$change' needs
one of: $expected. Set it in Cargo.toml and Cargo.lock"

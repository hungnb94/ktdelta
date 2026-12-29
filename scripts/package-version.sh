#!/bin/sh
# Prints the package version of the Cargo.toml on stdin.
set -eu

version=$(sed -n 's/^version = "\(.*\)"$/\1/p' | head -n 1)
printf '%s\n' "$version" | grep -Eqx '[0-9]+\.[0-9]+\.[0-9]+' || {
    echo "package version: '$version' is not major.minor.patch" >&2
    exit 1
}
echo "$version"

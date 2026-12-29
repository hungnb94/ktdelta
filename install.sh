#!/bin/sh
# Installs ktdelta, or replaces the installed one.
#   KTDELTA_VERSION   release to install, like v0.1.1
#   KTDELTA_DIR       folder of the program, by default ~/.local/bin
#   KTDELTA_RELEASES  address of the releases, by default those on GitHub
set -eu

repository=https://github.com/hungnb94/ktdelta
releases=${KTDELTA_RELEASES:-$repository/releases}

fail() {
    echo "ktdelta install: $*" >&2
    exit 1
}

fail_unsupported() {
    fail "there is no build for $1. With a Rust toolchain, build it from source:
  cargo install --git $repository"
}

release_version() {
    # The release workflow replaces the placeholder with its tag.
    version=${KTDELTA_VERSION:-@TAG@}
    case $version in
        @*) fail "this copy is not from a release, set KTDELTA_VERSION" ;;
    esac
    echo "$version"
}

build_target() {
    system="$(uname -s) $(uname -m)"
    case $system in
        "Darwin arm64") echo aarch64-apple-darwin ;;
        "Darwin x86_64") echo x86_64-apple-darwin ;;
        "Linux x86_64")
            if ldd --version 2>&1 | grep -qi musl; then
                fail_unsupported "$system with musl"
            fi
            echo x86_64-unknown-linux-gnu
            ;;
        *) fail_unsupported "$system" ;;
    esac
}

download() {
    curl -fsSL -o "$2" "$1" || fail "cannot download $1"
}

sha256() {
    if command -v sha256sum >/dev/null; then
        sha256sum "$1"
    else
        shasum -a 256 "$1"
    fi | cut -d ' ' -f 1
}

verify() {
    expected=$(cut -d ' ' -f 1 "$1.sha256")
    actual=$(sha256 "$1")
    [ "$actual" = "$expected" ] ||
        fail "wrong checksum of ${1##*/}: expected $expected, got $actual"
}

absolute_folder() {
    CDPATH='' cd -- "$1" && pwd
}

advise_on_path() {
    found=$(command -v ktdelta) || found=
    if [ -n "$found" ]; then
        found_folder=$(absolute_folder "$(dirname "$found")") || found_folder=
        [ "$found_folder" != "$1" ] || return 0
        echo "warning: the command ktdelta runs another copy: $found" >&2
    fi
    case :$PATH: in
        *":$1:"*) ;;
        *)
            echo "$1 is not on your PATH. Add this line to your shell profile:"
            echo "  export PATH=\"$1:\$PATH\""
            ;;
    esac
}

main() {
    version=$(release_version)
    target=$(build_target)
    name=ktdelta-$version-$target
    folder=${KTDELTA_DIR:-$HOME/.local/bin}
    mkdir -p "$folder" || fail "cannot create $folder"
    folder=$(absolute_folder "$folder") || fail "cannot open $folder"

    # Next to the program, so that the final mv replaces it in one step.
    work=$(mktemp -d "$folder/.ktdelta.XXXXXX") || fail "cannot write to $folder"
    trap 'rm -rf "$work"' EXIT
    trap 'exit 1' HUP INT TERM

    archive=$work/$name.tar.gz
    url=$releases/download/$version/$name.tar.gz
    download "$url" "$archive"
    download "$url.sha256" "$archive.sha256"
    verify "$archive"
    tar -xzof "$archive" -C "$work" || fail "cannot unpack $name.tar.gz"
    installed=$("$work/$name/ktdelta" --version) ||
        fail_unsupported "this system, the $target one does not run"
    mv -f "$work/$name/ktdelta" "$folder/ktdelta" || fail "cannot write $folder/ktdelta"

    echo "installed $installed in $folder"
    advise_on_path "$folder"
}

# Last, so that a script cut off while downloading runs nothing.
main

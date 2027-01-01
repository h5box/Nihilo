#!/bin/sh
# Puts `nihilo` on a computer with Linux or macOS, for the person who runs this and without rights of an administrator:
#
#     curl -fsSL https://raw.githubusercontent.com/h5box/nihilo/main/install.sh | sh
#
# It takes the archive of this system from the releases of the project, holds it against its sum, and unpacks it. Again, it replaces what it
# put there. Settings:
#
#     NIHILO_VERSION   a version, such as 0.1.0; without it the newest
#     NIHILO_INTO      where the program and its licences go; without it ~/.local/share/nihilo
#     NIHILO_BIN       where the link to it goes; without it ~/.local/bin
#     NIHILO_FROM      a directory with the archives and SHA256SUMS, in place of the releases

set -eu

fail() {
    echo "install.sh: $1" >&2
    exit 1
}

# All of it is read before any of it runs: a line that breaks off half-way does nothing.
main() {
    case "$(uname -s) $(uname -m)" in
        "Linux x86_64" | "Linux amd64") target=x86_64-unknown-linux-gnu ;;
        "Linux aarch64" | "Linux arm64") target=aarch64-unknown-linux-gnu ;;
        "Darwin arm64") target=aarch64-apple-darwin ;;
        *) fail "there is no archive for $(uname -s) on $(uname -m); the readme says how to compile it" ;;
    esac
    name=nihilo-$target
    into=${NIHILO_INTO:-$HOME/.local/share/nihilo}
    bin=${NIHILO_BIN:-$HOME/.local/bin}
    releases=https://github.com/h5box/nihilo/releases
    if [ -n "${NIHILO_VERSION:-}" ]; then
        releases=$releases/download/v${NIHILO_VERSION#v}
    else
        releases=$releases/latest/download
    fi

    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    for file in "$name.tar.gz" SHA256SUMS; do
        if [ -n "${NIHILO_FROM:-}" ]; then
            cp "$NIHILO_FROM/$file" "$work/$file" || fail "$NIHILO_FROM has no $file"
        elif command -v curl >/dev/null; then
            curl -fsSL --retry 3 -o "$work/$file" "$releases/$file" || fail "$releases/$file cannot be fetched"
        elif command -v wget >/dev/null; then
            wget -q -O "$work/$file" "$releases/$file" || fail "$releases/$file cannot be fetched"
        else
            fail "neither curl nor wget is here"
        fi
    done

    wanted=$(sed -n "s/^\([0-9a-f]\{64\}\) [ *]$name\.tar\.gz\$/\1/p" "$work/SHA256SUMS")
    if command -v sha256sum >/dev/null; then
        found=$(sha256sum "$work/$name.tar.gz")
    else
        found=$(shasum -a 256 "$work/$name.tar.gz")
    fi
    [ -n "$wanted" ] || fail "SHA256SUMS does not name $name.tar.gz"
    [ "$wanted" = "${found%% *}" ] || fail "$name.tar.gz is not the file that SHA256SUMS names"

    tar xzf "$work/$name.tar.gz" -C "$work"
    version=$("$work/$name/nihilo" --version) || fail "the program does not run on this system; the readme says how to compile it"
    mkdir -p "$into" "$bin"
    # Moved, not copied: one that is running goes on with what it has.
    mv -f "$work/$name"/* "$into/"
    ln -sf "$into/nihilo" "$bin/nihilo"
    echo "$version lies in $into"

    case ":$PATH:" in
        *":$bin:"*) ;;
        *)
            echo
            echo "The shell does not look into $bin yet. Add this line to the file that it reads when it starts, such as ~/.profile or ~/.zshrc:"
            echo "    export PATH=\"$bin:\$PATH\""
            ;;
    esac
    if [ "$(uname -s)" = Darwin ]; then
        clang=$(ls /opt/homebrew/opt/llvm/bin/clang 2>/dev/null || true)
        how="brew install llvm lld"
    else
        clang=$(command -v clang || true)
        how="sudo apt install clang lld        # Ubuntu 24.04, Debian 13; elsewhere the packages clang and lld, 18 or later"
    fi
    if [ -z "${NIHILO_CLANG:-$clang}" ]; then
        echo
        echo "It compiles firmware and simulator with clang, which is not here yet:"
        echo "    $how"
    fi
    echo
    echo "Begin with a device that works:"
    echo "    nihilo init monitor --from sentinel"
    echo "    nihilo -C monitor dev"
}

main

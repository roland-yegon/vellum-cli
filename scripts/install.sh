#!/bin/sh
# User-local Vellum installer. Defaults to the latest tagged release archive
# verified against its published SHA-256 checksum. A local archive or binary
# can be supplied with --source.

set -eu

VERSION="0.2.0"
REPO="roland-yegon/vellum-cli"
ASSET="vellum-${VERSION}-x86_64-unknown-linux-gnu.tar.gz"
PREFIX="${PREFIX:-${HOME}/.local}"
SOURCE=""
TMP=""

usage() {
    cat <<'EOF'
Usage: install.sh [--prefix DIR] [--source ARCHIVE|BINARY] [--version]

Options:
  --prefix DIR     Install root (default: $HOME/.local)
  --source PATH    Install from a local release archive or binary
  -h, --help       Show this help
  -V, --version    Show the installer version
EOF
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --prefix)
            [ "$#" -ge 2 ] || { echo "install.sh: --prefix needs a directory" >&2; exit 1; }
            PREFIX="$2"
            shift 2
            ;;
        --source)
            [ "$#" -ge 2 ] || { echo "install.sh: --source needs a path" >&2; exit 1; }
            SOURCE="$2"
            shift 2
            ;;
        -h | --help)
            usage
            exit 0
            ;;
        -V | --version)
            echo "Vellum installer ${VERSION}"
            exit 0
            ;;
        *)
            echo "install.sh: unknown option '$1' (try --help)" >&2
            exit 1
            ;;
    esac
done

case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) ;;
    *)
        echo "install.sh: Vellum ${VERSION} supports Linux x86_64 only" >&2
        exit 1
        ;;
esac

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT HUP INT TERM

if [ -n "$SOURCE" ]; then
    [ -f "$SOURCE" ] || { echo "install.sh: source '$SOURCE' is not a file" >&2; exit 1; }
    case "$SOURCE" in
        *.tar.gz | *.tgz)
            tar -xzf "$SOURCE" -C "$TMP"
            BINARY="$(find "$TMP" -type f -name vellum -perm -u+x | head -n 1)"
            ;;
        *)
            BINARY="$SOURCE"
            ;;
    esac
else
    command -v curl >/dev/null 2>&1 || {
        echo "install.sh: curl is required to download the release" >&2
        exit 1
    }
    URL="https://github.com/${REPO}/releases/download/v${VERSION}"
    curl -fsSL "${URL}/${ASSET}" -o "${TMP}/${ASSET}"
    curl -fsSL "${URL}/${ASSET}.sha256" -o "${TMP}/${ASSET}.sha256"
    (cd "$TMP" && sha256sum -c "${ASSET}.sha256")
    tar -xzf "${TMP}/${ASSET}" -C "$TMP"
    BINARY="$(find "$TMP" -type f -name vellum -perm -u+x | head -n 1)"
fi

[ -n "$BINARY" ] && [ -x "$BINARY" ] || {
    echo "install.sh: no executable 'vellum' found in the source" >&2
    exit 1
}

mkdir -p "${PREFIX}/bin"
install -m 755 "$BINARY" "${PREFIX}/bin/vellum"
echo "Installed ${PREFIX}/bin/vellum"
case ":${PATH}:" in
    *":${PREFIX}/bin:"*) ;;
    *) echo "Add ${PREFIX}/bin to your PATH to use vellum." ;;
esac

#!/bin/sh
# Install the MX002 driver. Usage: ./install.sh [--uninstall | --purge]
# This finds or builds the binary, which does the rest (mx002 --install).
set -eu

SRC=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
ACTION="${1:---install}"

die() { echo "error: $*" >&2; exit 1; }

case "$ACTION" in
    --install | --uninstall | --purge) ;;
    *) die "unknown option: $ACTION" ;;
esac

# Release archives ship the binary next to this script.
BINARY="$SRC/mx002"
if [ ! -x "$BINARY" ]; then
    # Build as the user who called sudo, never as root.
    BINARY="$SRC/target/release/mx002"
    BUILDER="${SUDO_USER:-$(id -un)}"
    command -v cargo >/dev/null 2>&1 || su - "$BUILDER" -c 'command -v cargo' >/dev/null 2>&1 ||
        die "cargo not found. Install Rust: https://rustup.rs"

    echo "==> Building (as $BUILDER)"
    if [ "$BUILDER" = "$(id -un)" ]; then
        ( cd "$SRC" && cargo build --release )
    else
        su - "$BUILDER" -c "cd '$SRC' && cargo build --release"
    fi
    [ -x "$BINARY" ] || die "binary was not produced"
fi

exec "$BINARY" "$ACTION"

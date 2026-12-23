#!/bin/sh
# Install the MX002 driver. Usage: sudo ./install.sh [--uninstall | --purge]
set -eu

PREFIX="${PREFIX:-/usr/local}"
BINDIR="$PREFIX/bin"
UDEV_RULE=/etc/udev/rules.d/99-mx002.rules
MODULES_CONF=/etc/modules-load.d/mx002.conf
UNIT=/etc/systemd/user/mx002.service
CONFIG=/etc/mx002.conf
GROUP=mx002
SRC=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)

die() { echo "error: $*" >&2; exit 1; }

[ "$(id -u)" -eq 0 ] || die "run as root: sudo $0 $*"

if [ "${1:-}" = "--uninstall" ] || [ "${1:-}" = "--purge" ]; then
    if [ -n "${SUDO_USER:-}" ]; then
        # su clears the variable that systemctl --user needs to find the session.
        RUNTIME="XDG_RUNTIME_DIR=/run/user/$(id -u "$SUDO_USER")"
        su - "$SUDO_USER" -c "$RUNTIME systemctl --user disable --now mx002.service" 2>/dev/null ||
            echo "Could not stop the service. If it is running: systemctl --user stop mx002"
    fi
    rm -f "$BINDIR/mx002" "$UDEV_RULE" "$MODULES_CONF" "$UNIT"
    systemctl daemon-reload 2>/dev/null || true
    udevadm control --reload-rules || true
    udevadm trigger || true
    if [ "$1" = "--uninstall" ]; then
        echo "Removed. The configuration and the $GROUP group were kept (--purge removes them)."
        exit 0
    fi
    rm -f "$CONFIG"
    if [ -n "${SUDO_USER:-}" ]; then
        # shellcheck disable=SC2016 # expanded by the shell of the user
        su - "$SUDO_USER" -c 'rm -f "$HOME/.config/mx002.conf"'
    fi
    if getent group "$GROUP" >/dev/null; then
        groupdel "$GROUP"
    fi
    echo "Removed, along with the configuration and the $GROUP group."
    exit 0
fi

[ -z "${1:-}" ] || die "unknown option: $1"

# Release archives ship the binary next to this script.
BINARY="$SRC/mx002"
if [ ! -x "$BINARY" ]; then
    # Build as the user who called sudo, never as root.
    BINARY="$SRC/target/release/mx002"
    BUILDER="${SUDO_USER:-root}"
    command -v cargo >/dev/null 2>&1 || su - "$BUILDER" -c 'command -v cargo' >/dev/null 2>&1 ||
        die "cargo not found. Install Rust: https://rustup.rs"

    echo "==> Building (as $BUILDER)"
    if [ "$BUILDER" = root ]; then
        ( cd "$SRC" && cargo build --release )
    else
        su - "$BUILDER" -c "cd '$SRC' && cargo build --release"
    fi
    [ -x "$BINARY" ] || die "binary was not produced"
fi

echo "==> Installing the binary into $BINDIR"
install -Dm755 "$BINARY" "$BINDIR/mx002"

echo "==> Creating the $GROUP group"
getent group "$GROUP" >/dev/null || groupadd --system "$GROUP"
if [ -n "${SUDO_USER:-}" ] && ! id -nG "$SUDO_USER" | tr ' ' '\n' | grep -qx "$GROUP"; then
    usermod -aG "$GROUP" "$SUDO_USER"
    NEEDS_RELOGIN=1
fi

echo "==> Installing the udev rules"
install -Dm644 "$SRC/packaging/99-mx002.rules" "$UDEV_RULE"
install -Dm644 "$SRC/packaging/mx002-uinput.conf" "$MODULES_CONF"
modprobe uinput 2>/dev/null || true
udevadm control --reload-rules
udevadm trigger --subsystem-match=usb --attr-match=idVendor=08f2 || true
udevadm trigger --subsystem-match=misc || true

if [ -e "$CONFIG" ]; then
    echo "==> Keeping $CONFIG"
else
    echo "==> Installing the example configuration at $CONFIG"
    install -Dm644 -o root -g root "$SRC/packaging/mx002.conf" "$CONFIG"
fi

echo "==> Installing the user service"
sed "s|/usr/local/bin/mx002|$BINDIR/mx002|" "$SRC/packaging/mx002.service" > "$UNIT"
chmod 644 "$UNIT"
systemctl daemon-reload 2>/dev/null || true

cat <<EOF

Installed.

  Start now:         systemctl --user start mx002
  Start at login:    systemctl --user enable --now mx002
  Follow the logs:   journalctl --user -u mx002 -f
  Change key binds:  sudoedit $CONFIG
  Uninstall:         sudo $0 --uninstall
EOF

[ -z "${NEEDS_RELOGIN:-}" ] ||
    echo "Log out and back in to join the $GROUP group (or run: newgrp $GROUP)."

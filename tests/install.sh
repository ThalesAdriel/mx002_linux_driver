#!/bin/sh
# Install and remove a release archive and its AppImage in a throwaway Debian container.
# Usage: tests/install.sh [unpacked archive [AppImage]]. Needs Docker.
set -eu

if [ "${1:-}" != "--inside" ]; then
    DIR=$(cd "${1:-$(ls -d "$(dirname "$0")"/../target/dist/mx002-*-linux)}" && pwd)
    IMAGE=${2:-$(ls "$(dirname "$0")"/../target/dist/mx002-*.AppImage)}
    IMAGE=$(cd "$(dirname "$IMAGE")" && pwd)/$(basename "$IMAGE")
    SELF=$(cd "$(dirname "$0")" && pwd)/install.sh
    exec docker run --rm --network none -v "$DIR:/release:ro" -v "$SELF:/test.sh:ro" \
        -v "$IMAGE:/mx002.AppImage:ro" \
        debian:bullseye-slim sh /test.sh --inside
fi

fail() { echo "FAILED: $*" >&2; exit 1; }
FILES="/usr/local/bin/mx002 /etc/udev/rules.d/99-mx002.rules /etc/modules-load.d/mx002.conf
/etc/systemd/user/mx002.service /usr/local/share/applications/mx002.desktop
/usr/local/share/icons/hicolor/scalable/apps/mx002.svg"
CONFIGS="/etc/mx002.conf /home/ana/.config/mx002.conf"
present() { for f in "$@"; do [ -e "$f" ] || fail "missing $f"; done; }
absent() { for f in "$@"; do [ ! -e "$f" ] || fail "left behind $f"; done; }
image() { /mx002.AppImage --appimage-extract-and-run "$@"; }
setup() {
    "$@" >/dev/null
    su ana -c 'mkdir -p ~/.config && touch ~/.config/mx002.conf ~/.config/other'
    # shellcheck disable=SC2086
    present $FILES $CONFIGS
    getent group mx002 >/dev/null || fail "no group"
}

useradd -m ana
for tool in udevadm modprobe; do
    printf '#!/bin/sh\n' > "/usr/bin/$tool"
    chmod +x "/usr/bin/$tool"
done
cat > /usr/bin/systemctl <<'STUB'
#!/bin/sh
echo "$(id -un) ${XDG_RUNTIME_DIR:-} $*" >> /tmp/calls
[ ! -e /tmp/broken ]
STUB
chmod +x /usr/bin/systemctl
touch /tmp/calls && chmod 666 /tmp/calls
SUDO_UID=$(id -u ana)
export SUDO_USER=ana SUDO_UID

setup /release/install.sh
grep -q -- "--user enable mx002.service" /tmp/calls || fail "the service was not enabled"
! grep -q restart /tmp/calls || fail "started before the user could join the group"
id -nG ana | grep -qw mx002 || fail "the user did not join the group"
mx002 --version
mx002 --install >/dev/null || fail "the installed binary cannot install over itself"
grep -qx "ana /run/user/$(id -u ana) --user restart mx002.service" /tmp/calls ||
    fail "an update did not restart the service"
: > /tmp/calls
/release/install.sh --uninstall
grep -qx "ana /run/user/$(id -u ana) --user disable --now mx002.service" /tmp/calls ||
    fail "the service was not stopped in the session of the user"
# shellcheck disable=SC2086
absent $FILES
# shellcheck disable=SC2086
present $CONFIGS
getent group mx002 >/dev/null || fail "--uninstall removed the group"

for state in working broken; do
    setup image --install
    [ "$state" = working ] || touch /tmp/broken
    mx002 --purge
    # shellcheck disable=SC2086
    absent $FILES $CONFIGS
    present /home/ana/.config/other
    ! getent group mx002 >/dev/null || fail "--purge kept the group"
done
image --purge >/dev/null || fail "a second purge should be harmless"
! /release/install.sh --nope 2>/dev/null || fail "accepted an unknown option"

# From a normal account, the program asks sudo or pkexec to run a readable copy.
cat > /usr/bin/pkexec <<'STUB'
#!/bin/sh
echo "$*" > /tmp/elevated
cp "$1" /tmp/copy
STUB
chmod +x /usr/bin/pkexec
su ana -c '/mx002.AppImage --appimage-extract-and-run --install' </dev/null
grep -q '^/tmp/mx002-.*/mx002 --install$' /tmp/elevated || fail "did not elevate a copy"
cmp /tmp/copy /release/mx002 || fail "the copy differs"
[ -z "$(ls -d /tmp/mx002-* 2>/dev/null)" ] || fail "the copy was left behind"
echo "all passed"

#!/bin/sh
# Install and remove a release archive in a throwaway Debian container.
# Usage: tests/install.sh [unpacked archive]. Needs Docker.
set -eu

if [ "${1:-}" != "--inside" ]; then
    DIR=$(cd "${1:-$(ls -d "$(dirname "$0")"/../target/dist/mx002-*-linux)}" && pwd)
    SELF=$(cd "$(dirname "$0")" && pwd)/install.sh
    exec docker run --rm --network none -v "$DIR:/release:ro" -v "$SELF:/test.sh:ro" \
        debian:bullseye-slim sh /test.sh --inside
fi

fail() { echo "FAILED: $*" >&2; exit 1; }
FILES="/usr/local/bin/mx002 /etc/udev/rules.d/99-mx002.rules /etc/modules-load.d/mx002.conf
/etc/systemd/user/mx002.service"
CONFIGS="/etc/mx002.conf /home/ana/.config/mx002.conf"
present() { for f in "$@"; do [ -e "$f" ] || fail "missing $f"; done; }
absent() { for f in "$@"; do [ ! -e "$f" ] || fail "left behind $f"; done; }
setup() {
    /release/install.sh >/dev/null
    su ana -c 'mkdir -p ~/.config && touch ~/.config/mx002.conf ~/.config/other'
    # shellcheck disable=SC2086
    present $FILES $CONFIGS
    getent group mx002 >/dev/null || fail "no group"
}

useradd -m ana
mkdir -p /etc/systemd/user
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
export SUDO_USER=ana

setup
id -nG ana | grep -qw mx002 || fail "the user did not join the group"
mx002 --version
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
    setup
    [ "$state" = working ] || touch /tmp/broken
    /release/install.sh --purge
    # shellcheck disable=SC2086
    absent $FILES $CONFIGS
    present /home/ana/.config/other
    ! getent group mx002 >/dev/null || fail "--purge kept the group"
done
/release/install.sh --purge >/dev/null || fail "a second purge should be harmless"
! /release/install.sh --nope 2>/dev/null || fail "accepted an unknown option"
echo "all passed"

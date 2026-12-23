#!/bin/sh
# Build the release archive into target/dist. Needs Docker: an old Debian keeps
# the binary working on distributions with glibc 2.31 or newer.
set -eu
cd "$(dirname "$0")/.."

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
NAME="mx002-$VERSION-x86_64-linux"
DIST=target/dist
mkdir -p "$DIST"

docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/src" -w /src \
    -e CARGO_HOME=/tmp/cargo rust:1-bullseye \
    cargo build --release --locked --features vendored --target-dir target/portable

rm -rf "${DIST:?}/$NAME"
mkdir -p "$DIST/$NAME"
cp target/portable/release/mx002 install.sh README.md README.pt-BR.md "$DIST/$NAME/"
cp -R packaging "$DIST/$NAME/"
rm "$DIST/$NAME/packaging/release.sh" "$DIST/$NAME/packaging/release-notes.md"
tar -C "$DIST" --owner=0 --group=0 -czf "$DIST/$NAME.tar.gz" "$NAME"
( cd "$DIST" && sha256sum "$NAME.tar.gz" > "$NAME.tar.gz.sha256" )
echo "$DIST/$NAME.tar.gz"

#!/bin/sh
# Build the release archive and the AppImage into target/dist. Needs Docker: an old Debian keeps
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
rm "$DIST/$NAME/packaging/release.sh" "$DIST/$NAME/packaging/release-notes.md" \
    "$DIST/$NAME/packaging/AppRun"
tar -C "$DIST" --owner=0 --group=0 -czf "$DIST/$NAME.tar.gz" "$NAME"
( cd "$DIST" && sha256sum "$NAME.tar.gz" > "$NAME.tar.gz.sha256" )
echo "$DIST/$NAME.tar.gz"

# fetch NAME SHA256 URL: download a pinned tool once and always check it.
TOOLS=target/tools
fetch() {
    [ -e "$TOOLS/$1" ] || curl -fsSL --create-dirs -o "$TOOLS/$1" "$3"
    echo "$2  $TOOLS/$1" | sha256sum -c --quiet
}
GITHUB=https://github.com/AppImage
fetch appimagetool ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0 \
    "$GITHUB/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage"
fetch runtime 2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d \
    "$GITHUB/type2-runtime/releases/download/20251108/runtime-x86_64"
chmod +x "$TOOLS/appimagetool"

APPDIR=target/AppDir
IMAGE="mx002-$VERSION-x86_64.AppImage"
rm -rf "$APPDIR"
install -Dm755 target/portable/release/mx002 "$APPDIR/usr/bin/mx002"
install -m755 packaging/AppRun "$APPDIR/AppRun"
install -m644 packaging/mx002.desktop "$APPDIR/mx002.desktop"
install -m644 src/ui/icon.svg "$APPDIR/mx002.svg"
ln -s mx002.svg "$APPDIR/.DirIcon"
# Extracting instead of mounting works on machines without FUSE.
ARCH=x86_64 "$TOOLS/appimagetool" --appimage-extract-and-run --no-appstream \
    --runtime-file "$TOOLS/runtime" "$APPDIR" "$DIST/$IMAGE"
( cd "$DIST" && sha256sum "$IMAGE" > "$IMAGE.sha256" )
echo "$DIST/$IMAGE"

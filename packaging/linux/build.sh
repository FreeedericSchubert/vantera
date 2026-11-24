#!/usr/bin/env bash
# Build Vantera as a standalone Linux app.
#
# Makes, in dist/:
#   vantera-<version>-linux-<arch>.tar.gz   unpack anywhere, run ./vantera or ./install.sh
#   vantera_<version>_<debarch>.deb          when dpkg-deb is installed (Debian, Ubuntu, Mint)
#   Vantera-<version>-<arch>.AppImage        when appimagetool is installed
#
# The program only links against libc; OpenGL/Vulkan, X11/Wayland and the keyboard library are
# loaded at run time from the desktop the app runs on. File dialogs use the desktop portal
# (xdg-desktop-portal), which every mainstream desktop ships.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
cd "$root"

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)"
arch="$(uname -m)"
case "$arch" in
    x86_64) debarch=amd64 ;;
    aarch64) debarch=arm64 ;;
    *) debarch="$arch" ;;
esac

echo "==> Building Vantera $version for Linux ($arch)"
cargo build --release
bin="$root/target/release/vantera"
strip "$bin" 2>/dev/null || true

dist="$root/dist"
name="vantera-$version-linux-$arch"
stage="$dist/$name"
mkdir -p "$dist"
rm -rf "$stage"
mkdir -p "$stage/share/applications" "$stage/share/mime/packages"

install -m 755 "$bin" "$stage/vantera"
for s in 32 48 64 128 256 512; do
    d="$stage/share/icons/hicolor/${s}x${s}/apps"
    mkdir -p "$d"
    "$bin" --write-icon "$d/vantera.png" "$s"
done
install -m 644 "$here/vantera.desktop" "$stage/share/applications/vantera.desktop"
install -m 644 "$here/vantera-mime.xml" "$stage/share/mime/packages/vantera.xml"
install -m 755 "$here/install.sh" "$stage/install.sh"
install -m 755 "$here/uninstall.sh" "$stage/uninstall.sh"
install -m 644 "$here/README.txt" "$stage/README.txt"
install -m 644 "$root/LICENSE" "$stage/LICENSE"

echo "==> Packing $name.tar.gz"
tar -C "$dist" -czf "$dist/$name.tar.gz" "$name"

if command -v dpkg-deb >/dev/null; then
    echo "==> Packing the .deb"
    deb="$dist/deb"
    rm -rf "$deb"
    mkdir -p "$deb/DEBIAN" "$deb/usr/bin" "$deb/usr/share"
    install -m 755 "$bin" "$deb/usr/bin/vantera"
    cp -r "$stage/share/." "$deb/usr/share/"
    install -D -m 644 "$root/LICENSE" "$deb/usr/share/doc/vantera/copyright"
    size="$(du -sk "$deb/usr" | cut -f1)"
    sed -e "s/@VERSION@/$version/" -e "s/@ARCH@/$debarch/" -e "s/@SIZE@/$size/" \
        "$here/deb-control" > "$deb/DEBIAN/control"
    dpkg-deb --root-owner-group --build "$deb" "$dist/vantera_${version}_${debarch}.deb" >/dev/null
    rm -rf "$deb"
fi

if command -v appimagetool >/dev/null; then
    echo "==> Packing the AppImage"
    appdir="$dist/Vantera.AppDir"
    rm -rf "$appdir"
    mkdir -p "$appdir/usr/bin"
    install -m 755 "$bin" "$appdir/usr/bin/vantera"
    cp -r "$stage/share" "$appdir/usr/"
    cp "$here/vantera.desktop" "$appdir/vantera.desktop"
    "$bin" --write-icon "$appdir/vantera.png" 256
    printf '#!/bin/sh\nexec "$(dirname "$(readlink -f "$0")")/usr/bin/vantera" "$@"\n' > "$appdir/AppRun"
    chmod 755 "$appdir/AppRun"
    ARCH="$arch" appimagetool "$appdir" "$dist/Vantera-$version-$arch.AppImage" >/dev/null
    rm -rf "$appdir"
else
    echo "    (appimagetool not found: no AppImage made; the .tar.gz works the same way)"
fi

echo "==> Done:"
ls -1 "$dist" | grep -v "^$name\$" | sed 's/^/    dist\//'

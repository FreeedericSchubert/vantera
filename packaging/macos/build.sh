#!/usr/bin/env bash
# Build Vantera.app and Vantera-<version>.dmg. Run this on a Mac with Rust (rustup) and the
# Xcode command line tools (xcode-select --install).
#
#   packaging/macos/build.sh              universal app (Apple silicon + Intel)
#   ARCHS=aarch64 packaging/macos/build.sh  Apple silicon only (faster)
#   SIGN_ID="Developer ID Application: ..." packaging/macos/build.sh
#                                         sign with your certificate instead of ad hoc
#
# Without SIGN_ID the app is signed ad hoc: it runs on the Mac that built it; on other Macs
# open it once with right-click ▸ Open (or allow it in System Settings ▸ Privacy & Security).
set -euo pipefail

if [ "$(uname -s)" != Darwin ]; then
    echo "This script must run on macOS (it needs lipo, iconutil, codesign and hdiutil)." >&2
    exit 1
fi

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
cd "$root"

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)"
archs="${ARCHS:-aarch64 x86_64}"
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-11.0}"

bins=()
for a in $archs; do
    t="$a-apple-darwin"
    echo "==> Building for $t"
    rustup target add "$t" >/dev/null
    cargo build --release --target "$t"
    bins+=("$root/target/$t/release/vantera")
done

dist="$root/dist"
app="$dist/Vantera.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"

echo "==> Assembling Vantera.app"
if [ "${#bins[@]}" -gt 1 ]; then
    lipo -create -output "$app/Contents/MacOS/vantera" "${bins[@]}"
else
    cp "${bins[0]}" "$app/Contents/MacOS/vantera"
fi
chmod 755 "$app/Contents/MacOS/vantera"
sed -e "s/@VERSION@/$version/g" -e "s/@MINOS@/$MACOSX_DEPLOYMENT_TARGET/g" \
    "$here/Info.plist" > "$app/Contents/Info.plist"
printf 'APPL????' > "$app/Contents/PkgInfo"
cp "$root/LICENSE" "$app/Contents/Resources/LICENSE"

# icon: the program draws it; iconutil turns the sizes into an .icns
iconset="$(mktemp -d)/Vantera.iconset"
mkdir -p "$iconset"
for s in 16 32 128 256 512; do
    "$app/Contents/MacOS/vantera" --write-icon "$iconset/icon_${s}x${s}.png" "$s"
    "$app/Contents/MacOS/vantera" --write-icon "$iconset/icon_${s}x${s}@2x.png" "$((s * 2))"
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/Vantera.icns"
rm -rf "$(dirname "$iconset")"

echo "==> Signing (${SIGN_ID:-ad hoc})"
if [ -n "${SIGN_ID:-}" ]; then
    codesign --force --options runtime --timestamp --sign "$SIGN_ID" "$app"
else
    codesign --force --sign - "$app"
fi
codesign --verify --strict "$app"

echo "==> Making the disk image"
dmg="$dist/Vantera-$version.dmg"
src="$(mktemp -d)"
cp -R "$app" "$src/"
ln -s /Applications "$src/Applications"
cp "$root/LICENSE" "$src/LICENSE.txt"
rm -f "$dmg"
hdiutil create -quiet -volname "Vantera $version" -srcfolder "$src" -fs HFS+ -format UDZO "$dmg"
rm -rf "$src"

echo "==> Done:"
echo "    dist/Vantera.app"
echo "    dist/Vantera-$version.dmg   (open it and drag Vantera to Applications)"
if [ -n "${SIGN_ID:-}" ]; then
    echo "    To notarize: xcrun notarytool submit \"$dmg\" --keychain-profile <profile> --wait"
    echo "                 xcrun stapler staple \"$dmg\""
fi

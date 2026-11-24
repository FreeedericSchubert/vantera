#!/usr/bin/env bash
# Install Vantera from this folder. By default for you alone (~/.local, no password needed);
# run with sudo, or PREFIX=/usr/local, to install it for everyone.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
if [ -z "${PREFIX:-}" ]; then
    if [ "$(id -u)" = 0 ]; then PREFIX=/usr/local; else PREFIX="$HOME/.local"; fi
fi

install -Dm 755 "$here/vantera" "$PREFIX/bin/vantera"
for f in $(cd "$here/share" && find . -type f); do
    install -Dm 644 "$here/share/$f" "$PREFIX/share/$f"
done
# a desktop that can't find "vantera" on PATH still starts it
sed -i "s|^Exec=vantera |Exec=\"$PREFIX/bin/vantera\" |" "$PREFIX/share/applications/vantera.desktop"

command -v update-desktop-database >/dev/null && update-desktop-database -q "$PREFIX/share/applications" || true
command -v update-mime-database >/dev/null && update-mime-database "$PREFIX/share/mime" >/dev/null 2>&1 || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t "$PREFIX/share/icons/hicolor" || true

echo "Vantera is installed in $PREFIX. Start it from your applications menu, or run: $PREFIX/bin/vantera"

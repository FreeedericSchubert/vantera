#!/usr/bin/env bash
# Remove what install.sh put in place (same PREFIX rules). Your projects and settings stay.
set -euo pipefail
if [ -z "${PREFIX:-}" ]; then
    if [ "$(id -u)" = 0 ]; then PREFIX=/usr/local; else PREFIX="$HOME/.local"; fi
fi
rm -f "$PREFIX/bin/vantera" \
      "$PREFIX/share/applications/vantera.desktop" \
      "$PREFIX/share/mime/packages/vantera.xml"
rm -f "$PREFIX"/share/icons/hicolor/*/apps/vantera.png
command -v update-desktop-database >/dev/null && update-desktop-database -q "$PREFIX/share/applications" || true
command -v update-mime-database >/dev/null && update-mime-database "$PREFIX/share/mime" >/dev/null 2>&1 || true
echo "Vantera was removed from $PREFIX."

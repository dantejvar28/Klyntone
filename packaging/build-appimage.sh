#!/usr/bin/env bash
# Builds an AppDir and an AppImage when appimagetool is available.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APPDIR="$ROOT/packaging/Klyntone.AppDir"
ARCH="${ARCH:-x86_64}"

cd "$ROOT"
cargo build --release --locked

rm -rf "$APPDIR"
install -Dm755 target/release/klyntone "$APPDIR/usr/bin/klyntone"
install -Dm644 packaging/klyntone.desktop "$APPDIR/usr/share/applications/klyntone.desktop"
install -Dm644 packaging/klyntone.svg "$APPDIR/usr/share/icons/hicolor/scalable/apps/klyntone.svg"
for size in 16 22 24 32 48 64 96 128 256 512; do
  install -Dm644 "packaging/icons/hicolor/${size}x${size}/apps/klyntone.png" \
    "$APPDIR/usr/share/icons/hicolor/${size}x${size}/apps/klyntone.png"
done
install -Dm644 packaging/icons/hicolor/256x256/apps/klyntone.png "$APPDIR/klyntone.png"
ln -s klyntone.png "$APPDIR/.DirIcon"
ln -s usr/share/icons/hicolor/scalable/apps/klyntone.svg "$APPDIR/klyntone.svg"
ln -s usr/bin/klyntone "$APPDIR/AppRun"
install -Dm644 LICENSE "$APPDIR/LICENSE"

if command -v appimagetool >/dev/null 2>&1; then
  appimagetool --appimage-extract-and-run "$APPDIR" "$ROOT/packaging/Klyntone-${ARCH}.AppImage"
  echo "AppImage listo en packaging/"
else
  echo "AppDir listo en $APPDIR"
  echo "Instalá appimagetool para generar el AppImage:"
  echo "  https://github.com/AppImage/appimagetool/releases"
fi

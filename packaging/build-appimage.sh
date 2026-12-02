#!/usr/bin/env bash
# Builds an AppDir and an AppImage when appimagetool is available.
#
# The AppDir also carries the Klyntone Orchestra VST3 bundle. A host does not
# load plugins from inside an AppImage, so the bundle is installed on demand:
#
#   ./usr/lib/klyntone/plugins/install-vst3.sh
#
# which copies it to ~/.vst3. That helper is also listed in the app README.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APPDIR="$ROOT/packaging/Klyntone.AppDir"
ARCH="${ARCH:-x86_64}"
PLUGIN_DIR="$ROOT/plugins/klyntone-orchestra"
PLUGIN_BUNDLE="Klyntone Orchestra.vst3"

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

# --- Klyntone Orchestra VST3 -------------------------------------------------
if [ -f "$PLUGIN_DIR/Cargo.toml" ] && pkg-config --exists sfizz 2>/dev/null; then
  "$PLUGIN_DIR/scripts/bundle-linux.sh"
  plugin_dest="$APPDIR/usr/lib/klyntone/plugins"
  install -d "$plugin_dest"
  cp -a "$PLUGIN_DIR/target/bundles/${PLUGIN_BUNDLE}" "$plugin_dest/"

  cat > "$plugin_dest/install-vst3.sh" <<'EOF'
#!/usr/bin/env bash
# Instala el VST3 de Klyntone Orchestra incluido en este AppImage en ~/.vst3.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
dest="$HOME/.vst3"
mkdir -p "$dest"
rm -rf "$dest/Klyntone Orchestra.vst3"
cp -a "$here/Klyntone Orchestra.vst3" "$dest/"
command -v kbuildsycoca6 >/dev/null && kbuildsycoca6 --noincremental >/dev/null 2>&1 || true
echo "Plugin VST3 instalado en $dest/Klyntone Orchestra.vst3"
EOF
  chmod 755 "$plugin_dest/install-vst3.sh"
  echo "Plugin VST3 incluido en $plugin_dest/${PLUGIN_BUNDLE}"
else
  echo "Aviso: se omite Klyntone Orchestra (falta libsfizz / sfizz-lib)." >&2
fi

if command -v appimagetool >/dev/null 2>&1; then
  appimagetool --appimage-extract-and-run "$APPDIR" "$ROOT/packaging/Klyntone-${ARCH}.AppImage"
  echo "AppImage listo en packaging/"
else
  echo "AppDir listo en $APPDIR"
  echo "VST3: usr/lib/klyntone/plugins/install-vst3.sh (copia el bundle a ~/.vst3)"
  echo "Instalá appimagetool para generar el AppImage:"
  echo "  https://github.com/AppImage/appimagetool/releases"
fi

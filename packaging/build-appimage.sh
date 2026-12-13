#!/usr/bin/env bash
# Builds an AppDir and an AppImage when appimagetool is available.
#
# The AppDir also carries the Klyntone Orchestra, Klyntone Percussion,
# Klyntone NOCTYRA and Klyntone Fracture VST3 bundles. A host does not load
# plugins from inside an AppImage, so the bundles are installed on demand:
#
#   ./usr/lib/klyntone/plugins/install-vst3.sh
#
# which copies them to ~/.vst3. That helper is also listed in the app README.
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
install -Dm644 packaging/klyntone.desktop "$APPDIR/klyntone.desktop"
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
install -Dm644 THIRD_PARTY_LICENSES.md "$APPDIR/THIRD_PARTY_LICENSES.md"
install -Dm644 plugins/klyntone-orchestra/THIRD_PARTY_LICENSES.md \
  "$APPDIR/usr/share/licenses/klyntone/Klyntone-Orchestra-THIRD_PARTY_LICENSES.md"
install -Dm644 plugins/klyntone-noctyra/THIRD_PARTY_LICENSES.md \
  "$APPDIR/usr/share/licenses/klyntone/Klyntone-Noctyra-THIRD_PARTY_LICENSES.md"
install -Dm644 plugins/klyntone-fracture/THIRD_PARTY_LICENSES.md \
  "$APPDIR/usr/share/licenses/klyntone/Klyntone-Fracture-THIRD_PARTY_LICENSES.md"
install -Dm644 plugins/klyntone-percussion/THIRD_PARTY_LICENSES.md \
  "$APPDIR/usr/share/licenses/klyntone/Klyntone-Percussion-THIRD_PARTY_LICENSES.md"

# --- Klyntone VST3 bundles ---------------------------------------------------
plugin_dest="$APPDIR/usr/lib/klyntone/plugins"
install -d "$plugin_dest"
installed_plugins=()

# Klyntone Orchestra (enlaza libsfizz; se omite si falta el sistema).
if [ -f "$PLUGIN_DIR/Cargo.toml" ] && pkg-config --exists sfizz 2>/dev/null; then
  "$PLUGIN_DIR/scripts/bundle-linux.sh"
  cp -a "$PLUGIN_DIR/target/bundles/${PLUGIN_BUNDLE}" "$plugin_dest/"
  installed_plugins+=("$PLUGIN_BUNDLE")
else
  echo "Aviso: se omite Klyntone Orchestra (falta libsfizz / sfizz-lib)." >&2
fi

# Klyntone NOCTYRA (DSP propio, sin dependencias de audio externas).
NOCTYRA_DIR="$ROOT/plugins/klyntone-noctyra"
NOCTYRA_BUNDLE="Klyntone Noctyra.vst3"
if [ -f "$NOCTYRA_DIR/Cargo.toml" ]; then
  "$NOCTYRA_DIR/scripts/bundle-linux.sh"
  cp -a "$NOCTYRA_DIR/target/bundles/${NOCTYRA_BUNDLE}" "$plugin_dest/"
  installed_plugins+=("$NOCTYRA_BUNDLE")
else
  echo "Aviso: se omite Klyntone NOCTYRA (no se encontró el checkout)." >&2
fi

# Klyntone Fracture (DSP propio, sin dependencias de audio externas).
FRACTURE_DIR="$ROOT/plugins/klyntone-fracture"
FRACTURE_BUNDLE="Klyntone Fracture.vst3"
if [ -f "$FRACTURE_DIR/Cargo.toml" ]; then
  "$FRACTURE_DIR/scripts/bundle-linux.sh"
  cp -a "$FRACTURE_DIR/target/bundles/${FRACTURE_BUNDLE}" "$plugin_dest/"
  installed_plugins+=("$FRACTURE_BUNDLE")
else
  echo "Aviso: se omite Klyntone Fracture (no se encontró el checkout)." >&2
fi

# Klyntone Percussion (enlaza libsfizz y empaqueta samples CC0; se omite si falta el sistema).
PERCUSSION_DIR="$ROOT/plugins/klyntone-percussion"
PERCUSSION_BUNDLE="Klyntone Percussion.vst3"
if [ -f "$PERCUSSION_DIR/Cargo.toml" ] && pkg-config --exists sfizz 2>/dev/null; then
  "$PERCUSSION_DIR/scripts/bundle-linux.sh"
  cp -a "$PERCUSSION_DIR/target/bundles/${PERCUSSION_BUNDLE}" "$plugin_dest/"
  installed_plugins+=("$PERCUSSION_BUNDLE")
else
  echo "Aviso: se omite Klyntone Percussion (falta libsfizz / sfizz-lib)." >&2
fi

if [ "${#installed_plugins[@]}" -gt 0 ]; then
  cat > "$plugin_dest/install-vst3.sh" <<'EOF'
#!/usr/bin/env bash
# Instala los VST3 de Klyntone incluidos en este AppImage en ~/.vst3.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
dest="$HOME/.vst3"
mkdir -p "$dest"
installed=0
for bundle in "$here"/*.vst3; do
  [ -d "$bundle" ] || continue
  name="$(basename "$bundle")"
  rm -rf "$dest/$name"
  cp -a "$bundle" "$dest/"
  echo "Plugin VST3 instalado en $dest/$name"
  installed=1
done
if [ "$installed" -eq 0 ]; then
  echo "No hay bundles VST3 en $here." >&2
  exit 1
fi
command -v kbuildsycoca6 >/dev/null && kbuildsycoca6 --noincremental >/dev/null 2>&1 || true
EOF
  chmod 755 "$plugin_dest/install-vst3.sh"
  echo "Plugins VST3 incluidos en $plugin_dest: ${installed_plugins[*]}"
else
  echo "Aviso: no se incluyó ningún bundle VST3." >&2
fi

if command -v appimagetool >/dev/null 2>&1; then
  appimagetool --appimage-extract-and-run "$APPDIR" "$ROOT/packaging/Klyntone-${ARCH}.AppImage"
  echo "AppImage listo en packaging/"
else
  echo "AppDir listo en $APPDIR"
  echo "VST3: usr/lib/klyntone/plugins/install-vst3.sh (copia los bundles a ~/.vst3)"
  echo "Instalá appimagetool para generar el AppImage:"
  echo "  https://github.com/AppImage/appimagetool/releases"
fi

#!/usr/bin/env bash
# Instala Klyntone en el perfil del usuario para que aparezca en los lanzadores
# y deja los plugins Klyntone Orchestra, Klyntone NOCTYRA y Klyntone Fracture en
# ~/.vst3. No requiere sudo. Uso: ./scripts/install-user.sh
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
bin_dir="$HOME/.local/bin"
apps_dir="$HOME/.local/share/applications"
icon_root="$HOME/.local/share/icons/hicolor"
vst3_dir="$HOME/.vst3"

cd "$root"
cargo build --release --locked

install -Dm755 target/release/klyntone "$bin_dir/klyntone"
install -Dm755 target/release/klyntone-mcp "$bin_dir/klyntone-mcp"
mkdir -p "$apps_dir"
sed "s|^Exec=klyntone %f|Exec=$bin_dir/klyntone %f|; s|^TryExec=klyntone|TryExec=$bin_dir/klyntone|" \
    packaging/klyntone.desktop > "$apps_dir/klyntone.desktop"
install -Dm644 packaging/klyntone.svg "$icon_root/scalable/apps/klyntone.svg"
for size in 16 22 24 32 48 64 96 128 256 512; do
    install -Dm644 "packaging/icons/hicolor/${size}x${size}/apps/klyntone.png" \
        "$icon_root/${size}x${size}/apps/klyntone.png"
done

# --- Plugins VST3: Klyntone Orchestra + Klyntone NOCTYRA + Klyntone Fracture --
# Cada plugin es un workspace Cargo independiente. Si existe el checkout se
# compila y se empaqueta; si no, se reutiliza el bundle que dejó el AppDir.
install_vst3_bundle() {
    local slug="$1" name="$2"
    local plugin_dir="$root/plugins/$slug"
    local appdir_bundle="$root/packaging/Klyntone.AppDir/usr/lib/klyntone/plugins/$name.vst3"
    local bundle=""

    if [ -f "$plugin_dir/Cargo.toml" ]; then
        "$plugin_dir/scripts/bundle-linux.sh"
        bundle="$plugin_dir/target/bundles/$name.vst3"
    elif [ -d "$appdir_bundle" ]; then
        bundle="$appdir_bundle"
    fi

    if [ -n "$bundle" ] && [ -d "$bundle" ]; then
        mkdir -p "$vst3_dir"
        rm -rf "$vst3_dir/$name.vst3"
        cp -a "$bundle" "$vst3_dir/"
        echo "Plugin VST3: $vst3_dir/$name.vst3"
    else
        echo "Aviso: no se encontró el bundle de $name; se omite el VST3." >&2
    fi
}

install_vst3_bundle klyntone-orchestra "Klyntone Orchestra"
install_vst3_bundle klyntone-noctyra "Klyntone Noctyra"
install_vst3_bundle klyntone-fracture "Klyntone Fracture"

# --- Librería de samples: Sonatina ------------------------------------------
sonatina="${XDG_DATA_HOME:-$HOME/.local/share}/klyntone/orchestra/sonatina"
if [ -n "${KLYNTONE_ORCHESTRA_ROOT:-}" ]; then
    echo "Sonatina: usando KLYNTONE_ORCHESTRA_ROOT=$KLYNTONE_ORCHESTRA_ROOT"
elif [ -d "$sonatina" ] && [ -n "$(find "$sonatina" -mindepth 1 -maxdepth 1 2>/dev/null | head -n 1)" ]; then
    echo "Sonatina: instalada en $sonatina"
else
    echo "Sonatina no instalada. El plugin arrancará en silencio."
    echo "  Instalala desde el catálogo de Klyntone (Ajustes → Catálogo) o con:"
    echo "  $root/scripts/install_orchestra.sh sonatina"
fi

if [ "${KLYNTONE_BUILD_YABRIDGE:-0}" = "1" ]; then
    "$root/scripts/build-yabridge-bridge.sh"
else
    echo "Puente de Windows: si usás plugins VST de Windows, ejecutá una vez"
    echo "  $root/scripts/build-yabridge-bridge.sh"
fi

command -v update-desktop-database >/dev/null && update-desktop-database "$apps_dir" || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -f -t "$icon_root" >/dev/null 2>&1 || true
command -v kbuildsycoca6 >/dev/null && kbuildsycoca6 --noincremental >/dev/null 2>&1 || true

echo "Instalado en $bin_dir/klyntone y $bin_dir/klyntone-mcp"
echo "Lanzador: $apps_dir/klyntone.desktop"

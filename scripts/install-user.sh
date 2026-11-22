#!/usr/bin/env bash
# Instala Klyntone en el perfil del usuario para que aparezca en los lanzadores.
# No requiere sudo. Uso: ./scripts/install-user.sh
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
bin_dir="$HOME/.local/bin"
apps_dir="$HOME/.local/share/applications"
icon_dir="$HOME/.local/share/icons/hicolor/scalable/apps"

cd "$root"
cargo build --release --locked

install -Dm755 target/release/klyntone "$bin_dir/klyntone"
mkdir -p "$apps_dir" "$icon_dir"
sed "s|^Exec=klyntone %f|Exec=$bin_dir/klyntone %f|; s|^TryExec=klyntone|TryExec=$bin_dir/klyntone|" \
    packaging/klyntone.desktop > "$apps_dir/klyntone.desktop"
install -Dm644 packaging/klyntone.svg "$icon_dir/klyntone.svg"

command -v update-desktop-database >/dev/null && update-desktop-database "$apps_dir" || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" >/dev/null 2>&1 || true

echo "Instalado en $bin_dir/klyntone"
echo "Lanzador: $apps_dir/klyntone.desktop"

#!/usr/bin/env bash
# Instala Klyntone en el perfil del usuario para que aparezca en los lanzadores.
# No requiere sudo. Uso: ./scripts/install-user.sh
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
bin_dir="$HOME/.local/bin"
apps_dir="$HOME/.local/share/applications"
icon_root="$HOME/.local/share/icons/hicolor"

cd "$root"
cargo build --release --locked

install -Dm755 target/release/klyntone "$bin_dir/klyntone"
mkdir -p "$apps_dir"
sed "s|^Exec=klyntone %f|Exec=$bin_dir/klyntone %f|; s|^TryExec=klyntone|TryExec=$bin_dir/klyntone|" \
    packaging/klyntone.desktop > "$apps_dir/klyntone.desktop"
install -Dm644 packaging/klyntone.svg "$icon_root/scalable/apps/klyntone.svg"
for size in 16 22 24 32 48 64 96 128 256 512; do
    install -Dm644 "packaging/icons/hicolor/${size}x${size}/apps/klyntone.png" \
        "$icon_root/${size}x${size}/apps/klyntone.png"
done

command -v update-desktop-database >/dev/null && update-desktop-database "$apps_dir" || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -f -t "$icon_root" >/dev/null 2>&1 || true
command -v kbuildsycoca6 >/dev/null && kbuildsycoca6 --noincremental >/dev/null 2>&1 || true

echo "Instalado en $bin_dir/klyntone"
echo "Lanzador: $apps_dir/klyntone.desktop"

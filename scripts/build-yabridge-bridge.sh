#!/usr/bin/env bash
# Compila el yabridge fijado que usa Klyntone y lo instala en
# ~/.local/share/klyntone/yabridge.
#
# El commit fijado es el que incluye el nuevo embebido de ventanas de yabridge
# (upstream master), que arregla los clicks en los editores de plugins con
# Wine 9.22 y posteriores. No hay release con ese arreglo todavía.
set -euo pipefail

commit=7529c2d67330f7507649e903ce90782b58153a95
dest="${XDG_DATA_HOME:-$HOME/.local/share}/klyntone/yabridge"

missing=()
for tool in git meson ninja winegcc cargo; do
    command -v "$tool" >/dev/null || missing+=("$tool")
done
if [ "${#missing[@]}" -gt 0 ]; then
    echo "Faltan herramientas: ${missing[*]}" >&2
    echo "En Arch/CachyOS:" >&2
    echo "  sudo pacman -S --needed git meson ninja cmake wine cargo libxcb \\" >&2
    echo "    asio bitsery function2 tomlplusplus ghc-filesystem clap" >&2
    exit 1
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

echo "Clonando yabridge ($commit)…"
git clone https://github.com/robbert-vdh/yabridge "$tmp/yabridge"
git -C "$tmp/yabridge" checkout --detach "$commit"

echo "Compilando yabridge…"
meson setup "$tmp/yabridge/build" "$tmp/yabridge" \
    --cross-file "$tmp/yabridge/cross-wine.conf" \
    --buildtype=release \
    -Dbitbridge=false
ninja -C "$tmp/yabridge/build"

echo "Compilando yabridgectl…"
( cd "$tmp/yabridge/tools/yabridgectl" && cargo build --release )

install -dm755 "$dest"
install -m755 "$tmp/yabridge/build/yabridge-host.exe" \
    "$tmp/yabridge/build/yabridge-host.exe.so" "$dest/"
install -m755 "$tmp/yabridge/build/libyabridge-chainloader-vst2.so" \
    "$tmp/yabridge/build/libyabridge-chainloader-vst3.so" \
    "$tmp/yabridge/build/libyabridge-chainloader-clap.so" "$dest/"
install -m755 "$tmp/yabridge/build/libyabridge-vst2.so" \
    "$tmp/yabridge/build/libyabridge-vst3.so" \
    "$tmp/yabridge/build/libyabridge-clap.so" "$dest/"
install -m755 "$tmp/yabridge/tools/yabridgectl/target/release/yabridgectl" "$dest/"

echo "yabridge instalado en $dest"
echo "Reiniciá Klyntone: lo va a anteponer al PATH y usar este build."

#!/bin/sh
# Downloads open-source orchestral sample libraries for Klyntone.
#
# Usage: install_orchestra.sh vsco2|sonatina|nbo|vpo|vcsl|all
#
# The files are installed under:
#   ${XDG_DATA_HOME:-$HOME/.local/share}/klyntone/orchestra/<id>
#
# VSCO 2 CE, Sonatina and No Budget Orchestra are downloaded directly.
# Virtual Playing Orchestra and VCSL are distributed from their own pages, so
# this script only opens them in the browser.

set -eu

id="${1:-all}"
base="${XDG_DATA_HOME:-$HOME/.local/share}/klyntone/orchestra"
mkdir -p "$base"

need() {
    command -v "$1" >/dev/null 2>&1 || {
        echo "Falta la herramienta '$1'. Instalala y reintentá." >&2
        exit 1
    }
}

download_zip() {
    lib_id="$1"
    url="$2"
    label="$3"
    destination="$base/$lib_id"

    if [ -d "$destination" ] && [ -n "$(find "$destination" -mindepth 1 -maxdepth 1 2>/dev/null | head -n 1)" ]; then
        echo "$label ya está instalada en $destination"
        return 0
    fi

    need curl
    need unzip
    tmp="$(mktemp -d)"
    trap 'rm -rf "$tmp"' EXIT INT TERM
    archive="$tmp/library.zip"
    echo "Descargando $label…"
    curl -L --fail --progress-bar "$url" -o "$archive"
    echo "Extrayendo $label…"
    mkdir -p "$tmp/unpacked"
    unzip -q "$archive" -d "$tmp/unpacked"
    top="$(find "$tmp/unpacked" -mindepth 1 -maxdepth 1 -type d | head -n 1)"
    if [ -z "$top" ]; then
        echo "El archivo de $label no contiene una carpeta válida." >&2
        exit 1
    fi
    rm -rf "$destination"
    mv "$top" "$destination"
    echo "$label instalada en $destination"
    rm -rf "$tmp"
    trap - EXIT INT TERM
}

install_vsco2() {
    download_zip \
        "vsco2" \
        "https://github.com/sgossner/VSCO-2-CE/archive/refs/tags/1.1.0.zip" \
        "VSCO 2 Community Edition (CC0)"
}

install_sonatina() {
    download_zip \
        "sonatina" \
        "https://github.com/peastman/sso/archive/refs/tags/v4.0.zip" \
        "Sonatina Symphonic Orchestra (CC Sampling Plus 1.0)"
}

install_nbo() {
    download_zip \
        "nbo" \
        "https://www.bandshed.net/sounds/sfz/nbo_2.zip" \
        "No Budget Orchestra (CC BY-SA 4.0)"
}

install_vpo() {
    echo "Virtual Playing Orchestra se descarga desde su sitio oficial:"
    echo "  https://virtualplaying.com/virtual-playing-orchestra/"
    echo "Licencias mixtas: revisá la página antes de redistribuir la librería."
    if command -v xdg-open >/dev/null 2>&1; then
        xdg-open "https://virtualplaying.com/virtual-playing-orchestra/" >/dev/null 2>&1 || true
    fi
}

install_vcsl() {
    echo "VCSL (Versilian Community Sample Library) se descarga desde su sitio oficial:"
    echo "  https://versilian-studios.com/vcsl/"
    echo "Licencia CC0 1.0 (dominio público)."
    if command -v xdg-open >/dev/null 2>&1; then
        xdg-open "https://versilian-studios.com/vcsl/" >/dev/null 2>&1 || true
    fi
}

case "$id" in
    vsco2) install_vsco2 ;;
    sonatina) install_sonatina ;;
    nbo) install_nbo ;;
    vpo) install_vpo ;;
    vcsl) install_vcsl ;;
    all)
        install_vsco2
        install_sonatina
        install_nbo
        install_vpo
        ;;
    *)
        echo "Uso: $0 vsco2|sonatina|nbo|vpo|vcsl|all" >&2
        exit 2
        ;;
esac

echo "Listo. En Klyntone abrí el catálogo y reescaneá plugins; después cargá los SFZ con sfizz."

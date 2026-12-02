#!/usr/bin/env bash
# Build the Linux VST3 bundle for Klyntone Orchestra.
#
# A Linux VST3 bundle only needs the plugin shared object at:
#   Contents/x86_64-linux/<name>.so
# with the GetPluginFactory / ModuleEntry / ModuleExit exports. That is exactly
# what `cargo build --release` produces, so cargo-nice-plug is NOT required.
# This also keeps the build working when the plugin lives inside the main
# Klyntone repository (cargo-nice-plug walks up to the outermost workspace).
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$HERE"
export PATH="$HOME/.cargo/bin:$PATH"

BUNDLE_NAME="Klyntone Orchestra"
BUNDLE="target/bundles/${BUNDLE_NAME}.vst3"
LIB="target/release/libklyntone_orchestra.so"
SO="${BUNDLE}/Contents/x86_64-linux/${BUNDLE_NAME}.so"

echo "Compilando $BUNDLE_NAME (workspace independiente)…"
cargo build --release --locked

if [ ! -f "$LIB" ]; then
    echo "No se generó $HERE/$LIB" >&2
    exit 1
fi

echo "Armando $BUNDLE…"
rm -rf "$BUNDLE"
install -d "$(dirname "$SO")"
cp "$LIB" "$SO"

for sym in GetPluginFactory ModuleEntry ModuleExit; do
    if ! nm -D --defined-only "$SO" 2>/dev/null | grep -q " $sym\$"; then
        echo "Falta el símbolo $sym en $SO" >&2
        exit 1
    fi
done

echo "Bundle: $HERE/$BUNDLE"
echo "Instalalo con: mkdir -p ~/.vst3 && cp -a \"$BUNDLE\" ~/.vst3/"

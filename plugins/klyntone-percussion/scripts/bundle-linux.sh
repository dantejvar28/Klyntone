#!/usr/bin/env bash
# Build the Linux VST3 bundle for Klyntone Percussion.
#
# A Linux VST3 bundle needs the plugin shared object at:
#   Contents/x86_64-linux/<name>.so
# with the GetPluginFactory / ModuleEntry / ModuleExit exports, plus the
# bundled third-party licenses and CC0 SFZ sample pack under Contents/Resources/.
#
# Set KLYNTONE_SKIP_SAMPLES=1 to skip running prepare-samples.sh (for offline
# smoke builds without cached samples).
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
cd "$HERE"
export PATH="$HOME/.cargo/bin:$PATH"

BUNDLE_NAME="Klyntone Percussion"
BUNDLE="target/bundles/${BUNDLE_NAME}.vst3"
LIB="target/release/libklyntone_percussion.so"
SO="${BUNDLE}/Contents/x86_64-linux/${BUNDLE_NAME}.so"
RESOURCES="${BUNDLE}/Contents/Resources"

echo "Compilando $BUNDLE_NAME (workspace independiente)…"
cargo build --release --locked

if [ ! -f "$LIB" ]; then
    echo "No se generó $HERE/$LIB" >&2
    exit 1
fi

echo "Armando $BUNDLE…"
rm -rf "$BUNDLE"
install -d "$(dirname "$SO")" "$RESOURCES"
cp "$LIB" "$SO"

for sym in GetPluginFactory ModuleEntry ModuleExit; do
    if ! nm -D --defined-only "$SO" 2>/dev/null | grep -q " $sym\$"; then
        echo "Falta el símbolo $sym en $SO" >&2
        exit 1
    fi
done

if [ ! -f "$HERE/THIRD_PARTY_LICENSES.md" ]; then
    echo "Falta $HERE/THIRD_PARTY_LICENSES.md" >&2
    exit 1
fi
install -Dm644 "$HERE/THIRD_PARTY_LICENSES.md" "${RESOURCES}/THIRD_PARTY_LICENSES.md"

if [ "${KLYNTONE_SKIP_SAMPLES:-0}" != "1" ]; then
    SAMPLES_SCRIPT="$ROOT/packaging/percussion/prepare-samples.sh"
    if [ ! -f "$SAMPLES_SCRIPT" ]; then
        echo "Falta $SAMPLES_SCRIPT" >&2
        exit 1
    fi
    "$SAMPLES_SCRIPT" --out-dir "${RESOURCES}/samples"
    if [ ! -f "${RESOURCES}/samples/kit.sfz" ]; then
        echo "No se generó ${RESOURCES}/samples/kit.sfz" >&2
        exit 1
    fi
else
    echo "Samples omitidos (KLYNTONE_SKIP_SAMPLES=1)."
fi

echo "Bundle: $HERE/$BUNDLE"
echo "Instalalo con: mkdir -p ~/.vst3 && cp -a \"$BUNDLE\" ~/.vst3/"

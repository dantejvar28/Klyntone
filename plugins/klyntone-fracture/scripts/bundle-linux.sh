#!/usr/bin/env bash
# Build the Linux VST3 bundle for Klyntone Fracture.
#
# A Linux VST3 bundle only needs the plugin shared object at:
#   Contents/x86_64-linux/<name>.so
# with the GetPluginFactory / ModuleEntry / ModuleExit exports. The wrapper
# exports them through `nice_export_vst3!`.
#
# The script verifies the bundle with the workspace VST3 probe unless
# KLYNTONE_SKIP_PROBE=1 is set (useful when the plugin is built standalone).
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$HERE"
export PATH="$HOME/.cargo/bin:$PATH"

BUNDLE_NAME="Klyntone Fracture"
BUNDLE="target/bundles/${BUNDLE_NAME}.vst3"
LIB="target/release/libklyntone_fracture.so"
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

ROOT="$(cd "$HERE/../.." && pwd)"
if [ "${KLYNTONE_SKIP_PROBE:-0}" != "1" ] && [ -f "$ROOT/Cargo.toml" ]; then
    echo "Verificando con el probe VST3…"
    PROBE_LOG="$(mktemp "${TMPDIR:-/tmp}/klyntone-fracture-probe.XXXXXX")"
    trap 'rm -f "$PROBE_LOG"' EXIT
    (cd "$ROOT" && cargo run --quiet -p klyntone-plugin \
        --bin klyntone-vst3-probe -- "$HERE/$BUNDLE") | tee "$PROBE_LOG"

    grep -q '^name        : Klyntone Fracture$' "$PROBE_LOG" || {
        echo "El probe no reportó el nombre esperado." >&2
        exit 1
    }
    grep -qF 'category    : Instrument|Synth' "$PROBE_LOG" || {
        echo "El probe no reportó Instrument|Synth." >&2
        exit 1
    }
    grep -q '^buses       : 0 audio in / 1 audio out, midi in: true, midi out: false, gui: true$' "$PROBE_LOG" || {
        echo "El probe no reportó el bus/MIDI/GUI esperados." >&2
        exit 1
    }
    grep -q '^editor size : 1280x800$' "$PROBE_LOG" || {
        echo "El probe no reportó el editor 1280x800." >&2
        exit 1
    }
    grep -q '^state save  : .* bytes$' "$PROBE_LOG" || {
        echo "El probe no pudo guardar el estado." >&2
        exit 1
    }

    # VST3 must expose the 144 frozen host parameters plus nice-plug's
    # automatically generated MIDI CC parameters (130 per channel × 16).
    PROBE_PARAMS="$(sed -n 's/^parameters  : \([0-9][0-9]*\)$/\1/p' "$PROBE_LOG")"
    EXPECTED_PARAMS=$((144 + 130 * 16))
    if [ "$PROBE_PARAMS" != "$EXPECTED_PARAMS" ]; then
        echo "El probe reportó $PROBE_PARAMS parámetros; se esperaban $EXPECTED_PARAMS (144 + 2080 MIDI CC)." >&2
        exit 1
    fi
    echo "Parámetros: 144 host + 2080 MIDI CC generados = $EXPECTED_PARAMS."
else
    echo "Probe omitido (KLYNTONE_SKIP_PROBE=1 o workspace raíz ausente)."
fi

echo "Instalalo con: mkdir -p ~/.vst3 && cp -a \"$HERE/$BUNDLE\" ~/.vst3/"

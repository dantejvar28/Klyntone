#!/usr/bin/env bash
#
# Generates the static font instances embedded by crates/klyntone-ui/src/theme.rs.
#
# Why static instances
# --------------------
# The source files available on the build machine are variable fonts:
#
#   ${KLYNTONE_FONT_SOURCE:-$HOME/.local/share/fonts/widdgyy}/Inter-Variable.ttf
#   ${KLYNTONE_FONT_SOURCE:-$HOME/.local/share/fonts/widdgyy}/JetBrainsMono-Variable.ttf
#
# egui does not apply variable-font weight axes reliably, so Klyntone embeds one
# static file per weight (docs/ui-redesign-plan.md §4). Variable fonts are never
# loaded at runtime.
#
# Output (checked into the repository, ~9.7 MB total):
#
#   assets/fonts/Inter-Regular.ttf               Inter 4.1, weight 400
#   assets/fonts/Inter-Medium.ttf                Inter 4.1, weight 500
#   assets/fonts/Inter-SemiBold.ttf              Inter 4.1, weight 600
#   assets/fonts/JetBrainsMono-Regular.ttf       JetBrains Mono 2.304, weight 400
#   assets/fonts/JetBrainsMono-Medium.ttf        JetBrains Mono 2.304, weight 500
#   assets/fonts/NotoSansSC-Regular.otf          Noto Sans SC Sans2.004, weight 400 (CJK fallback)
#   assets/fonts/Inter-OFL.txt                   SIL Open Font License 1.1
#   assets/fonts/JetBrainsMono-OFL.txt           SIL Open Font License 1.1
#   assets/fonts/NotoSansSC-OFL.txt              SIL Open Font License 1.1
#
# The licenses are mandatory: all families are distributed under the SIL Open
# Font License 1.1 and must ship next to the binaries.
#
# Usage
# -----
#   packaging/generate-fonts.sh              # instantiate from local variable fonts
#   packaging/generate-fonts.sh --download   # fetch the pinned official releases
#
# The `--download` mode uses the official static builds and verifies the SHA-256
# of each archive, so it is reproducible without fontTools:
#
#   Inter 4.1       https://github.com/rsms/inter/releases/tag/v4.1
#   JetBrains Mono 2.304
#                  https://github.com/JetBrains/JetBrainsMono/releases/tag/v2.304
#   Noto Sans SC Sans2.004
#                  https://github.com/notofonts/noto-cjk/releases/tag/Sans2.004
#
# The committed files were produced with `--download`; the default mode produces
# byte-different but metrically equivalent instances with fontTools.
#
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="$REPO_ROOT/assets/fonts"
SOURCE_DIR="${KLYNTONE_FONT_SOURCE:-$HOME/.local/share/fonts/widdgyy}"
WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/klyntone-fonts.XXXXXX")"
trap 'rm -rf "$WORK_DIR"' EXIT

INTER_VERSION="4.1"
JB_MONO_VERSION="2.304"
NOTO_SC_VERSION="Sans2.004"
INTER_ZIP_URL="https://github.com/rsms/inter/releases/download/v${INTER_VERSION}/Inter-${INTER_VERSION}.zip"
JB_MONO_ZIP_URL="https://github.com/JetBrains/JetBrainsMono/releases/download/v${JB_MONO_VERSION}/JetBrainsMono-${JB_MONO_VERSION}.zip"
NOTO_SC_ZIP_URL="https://github.com/notofonts/noto-cjk/releases/download/${NOTO_SC_VERSION}/18_NotoSansSC.zip"
INTER_ZIP_SHA256="9883fdd4a49d4fb66bd8177ba6625ef9a64aa45899767dde3d36aa425756b11e"
JB_MONO_ZIP_SHA256="6f6376c6ed2960ea8a963cd7387ec9d76e3f629125bc33d1fdcd7eb7012f7bbf"
NOTO_SC_ZIP_SHA256="4d107c09ada479d3e48b6e78c83835773cbd9214bf6e12cdb7b60f8e068292ec"

require_cmd() {
    if ! command -v "$1" >/dev/null 2>&1; then
        echo "error: required command '$1' is not installed" >&2
        exit 1
    fi
}

verify_sha256() {
    local file="$1" expected="$2"
    local actual
    actual="$(sha256sum "$file" | cut -d' ' -f1)"
    if [[ "$actual" != "$expected" ]]; then
        echo "error: checksum mismatch for $file" >&2
        echo "  expected: $expected" >&2
        echo "  actual:   $actual" >&2
        exit 1
    fi
}

download_noto_sans_sc() {
    require_cmd curl
    require_cmd unzip
    require_cmd sha256sum

    echo "Downloading Noto Sans SC ${NOTO_SC_VERSION}…"
    curl -fsSL --retry 3 -o "$WORK_DIR/noto-sc.zip" "$NOTO_SC_ZIP_URL"
    verify_sha256 "$WORK_DIR/noto-sc.zip" "$NOTO_SC_ZIP_SHA256"

    unzip -qo "$WORK_DIR/noto-sc.zip" \
        "NotoSansSC-Regular.otf" \
        "LICENSE" -d "$WORK_DIR/noto-sc"

    install -m 0644 "$WORK_DIR/noto-sc/NotoSansSC-Regular.otf" "$OUT_DIR/"
    install -m 0644 "$WORK_DIR/noto-sc/LICENSE" "$OUT_DIR/NotoSansSC-OFL.txt"
}

download_releases() {
    require_cmd curl
    require_cmd unzip
    require_cmd sha256sum

    echo "Downloading Inter ${INTER_VERSION}…"
    curl -fsSL --retry 3 -o "$WORK_DIR/inter.zip" "$INTER_ZIP_URL"
    verify_sha256 "$WORK_DIR/inter.zip" "$INTER_ZIP_SHA256"

    echo "Downloading JetBrains Mono ${JB_MONO_VERSION}…"
    curl -fsSL --retry 3 -o "$WORK_DIR/jbmono.zip" "$JB_MONO_ZIP_URL"
    verify_sha256 "$WORK_DIR/jbmono.zip" "$JB_MONO_ZIP_SHA256"

    unzip -qo "$WORK_DIR/inter.zip" \
        "extras/ttf/Inter-Regular.ttf" \
        "extras/ttf/Inter-Medium.ttf" \
        "extras/ttf/Inter-SemiBold.ttf" \
        "LICENSE.txt" -d "$WORK_DIR/inter"
    unzip -qo "$WORK_DIR/jbmono.zip" \
        "fonts/ttf/JetBrainsMono-Regular.ttf" \
        "fonts/ttf/JetBrainsMono-Medium.ttf" \
        "OFL.txt" -d "$WORK_DIR/jbmono"

    install -m 0644 "$WORK_DIR/inter/extras/ttf/Inter-Regular.ttf" "$OUT_DIR/"
    install -m 0644 "$WORK_DIR/inter/extras/ttf/Inter-Medium.ttf" "$OUT_DIR/"
    install -m 0644 "$WORK_DIR/inter/extras/ttf/Inter-SemiBold.ttf" "$OUT_DIR/"
    install -m 0644 "$WORK_DIR/jbmono/fonts/ttf/JetBrainsMono-Regular.ttf" "$OUT_DIR/"
    install -m 0644 "$WORK_DIR/jbmono/fonts/ttf/JetBrainsMono-Medium.ttf" "$OUT_DIR/"
    install -m 0644 "$WORK_DIR/inter/LICENSE.txt" "$OUT_DIR/Inter-OFL.txt"
    install -m 0644 "$WORK_DIR/jbmono/OFL.txt" "$OUT_DIR/JetBrainsMono-OFL.txt"

    download_noto_sans_sc
}

instance_from_variable_fonts() {
    require_cmd python3
    require_cmd sha256sum

    if ! python3 -c "import fontTools" >/dev/null 2>&1; then
        echo "error: fontTools is required for instancing." >&2
        echo "  Install it with: python3 -m pip install --user fonttools" >&2
        echo "  Or run: packaging/generate-fonts.sh --download" >&2
        exit 1
    fi

    local inter="$SOURCE_DIR/Inter-Variable.ttf"
    local jbmono="$SOURCE_DIR/JetBrainsMono-Variable.ttf"
    for font in "$inter" "$jbmono"; do
        if [[ ! -f "$font" ]]; then
            echo "error: source variable font not found: $font" >&2
            echo "  Override the directory with KLYNTONE_FONT_SOURCE=/path/to/fonts" >&2
            exit 1
        fi
    done

    local -a jobs=(
        "$inter:400:Inter-Regular.ttf"
        "$inter:500:Inter-Medium.ttf"
        "$inter:600:Inter-SemiBold.ttf"
        "$jbmono:400:JetBrainsMono-Regular.ttf"
        "$jbmono:500:JetBrainsMono-Medium.ttf"
    )
    for job in "${jobs[@]}"; do
        IFS=: read -r source weight output <<<"$job"
        echo "Instancing ${output} (wght=${weight})…"
        python3 -m fontTools.varLib.instancer \
            "$source" "wght=${weight}" \
            --output="$WORK_DIR/$output"
        install -m 0644 "$WORK_DIR/$output" "$OUT_DIR/$output"
    done

    if [[ ! -f "$OUT_DIR/NotoSansSC-Regular.otf" || ! -f "$OUT_DIR/NotoSansSC-OFL.txt" ]]; then
        download_noto_sans_sc
    fi

    # Licenses: prefer the copies that ship with the system fonts, fall back to
    # the canonical upstream files.
    local inter_license="$SOURCE_DIR/Inter-OFL.txt"
    local jbmono_license="$SOURCE_DIR/JetBrainsMono-OFL.txt"
    if [[ -f "$inter_license" && -f "$jbmono_license" ]]; then
        install -m 0644 "$inter_license" "$OUT_DIR/Inter-OFL.txt"
        install -m 0644 "$jbmono_license" "$OUT_DIR/JetBrainsMono-OFL.txt"
    else
        echo "warning: OFL files missing in $SOURCE_DIR; fetching official licenses" >&2
        download_licenses_only
    fi
}

download_licenses_only() {
    require_cmd curl
    curl -fsSL --retry 3 -o "$OUT_DIR/Inter-OFL.txt" \
        "https://raw.githubusercontent.com/rsms/inter/v${INTER_VERSION}/LICENSE.txt"
    curl -fsSL --retry 3 -o "$OUT_DIR/JetBrainsMono-OFL.txt" \
        "https://raw.githubusercontent.com/JetBrains/JetBrainsMono/v${JB_MONO_VERSION}/OFL.txt"
    curl -fsSL --retry 3 -o "$OUT_DIR/NotoSansSC-OFL.txt" \
        "https://raw.githubusercontent.com/notofonts/noto-cjk/${NOTO_SC_VERSION}/LICENSE"
}

main() {
    mkdir -p "$OUT_DIR"

    case "${1:-}" in
        --download)
            download_releases
            ;;
        "" )
            instance_from_variable_fonts
            ;;
        -h|--help)
            sed -n '2,52p' "$0"
            exit 0
            ;;
        *)
            echo "error: unknown argument '$1' (use --download or --help)" >&2
            exit 1
            ;;
    esac

    echo
    echo "Fonts written to $OUT_DIR:"
    ls -lh "$OUT_DIR"
}

main "$@"

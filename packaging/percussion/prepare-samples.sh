#!/usr/bin/env bash
#
# Curated CC0 1.0 sample pack downloader, verifier, and SFZ kit generator for
# Klyntone Percussion.
#
# Usage:
#   packaging/percussion/prepare-samples.sh [OPTIONS]
#
# Options:
#   --out-dir <DIR>     Output sample directory (default: packaging/windows/.cache/percussion-samples/samples)
#   --cache-dir <DIR>   Download cache directory (default: packaging/windows/.cache/percussion-samples)
#   --manifest <FILE>   Pinned CC0 manifest JSON (default: packaging/percussion/manifest.json)
#   --force             Re-verify and regenerate output even on cache hit
#   -h, --help          Show this help message
#
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

MANIFEST="$SCRIPT_DIR/manifest.json"
CACHE_DIR="$REPO_ROOT/packaging/windows/.cache/percussion-samples"
OUT_DIR=""
FORCE=0

usage() {
    sed -n '3,16p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --out-dir)
            [[ $# -ge 2 ]] || { echo "error: --out-dir requires a value" >&2; exit 1; }
            OUT_DIR="$2"
            shift 2
            ;;
        --cache-dir)
            [[ $# -ge 2 ]] || { echo "error: --cache-dir requires a value" >&2; exit 1; }
            CACHE_DIR="$2"
            shift 2
            ;;
        --manifest)
            [[ $# -ge 2 ]] || { echo "error: --manifest requires a value" >&2; exit 1; }
            MANIFEST="$2"
            shift 2
            ;;
        --force)
            FORCE=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "error: unknown option '$1'" >&2
            usage >&2
            exit 1
            ;;
    esac
done

if [[ -z "$OUT_DIR" ]]; then
    OUT_DIR="$CACHE_DIR/samples"
fi

require_cmd() {
    if ! command -v "$1" >/dev/null 2>&1; then
        echo "error: required command '$1' is not installed" >&2
        exit 1
    fi
}

require_cmd curl
require_cmd sha256sum
require_cmd python3

if [[ ! -f "$MANIFEST" ]]; then
    echo "error: manifest not found: $MANIFEST" >&2
    exit 1
fi

SCRIPT_SHA256="$(sha256sum "${BASH_SOURCE[0]}" | cut -d' ' -f1)"
RAW_MANIFEST_SHA256="$(sha256sum "$MANIFEST" | cut -d' ' -f1)"
MANIFEST_SHA256="$(printf '%s:%s' "$RAW_MANIFEST_SHA256" "$SCRIPT_SHA256" | sha256sum | cut -d' ' -f1)"

# Fast-path: skip network and re-hashing when kit.sfz, markers, and all sample
# files are already present for this exact manifest hash.
if [[ "$FORCE" -eq 0 &&
      -f "$OUT_DIR/kit.sfz" &&
      -f "$OUT_DIR/MANIFEST_SHA256" &&
      -f "$OUT_DIR/VERSION" &&
      -f "$OUT_DIR/SAMPLES_LICENSES.md" ]]; then
    CACHED_MANIFEST_SHA="$(tr -d '[:space:]' < "$OUT_DIR/MANIFEST_SHA256")"
    if [[ "$CACHED_MANIFEST_SHA" == "$MANIFEST_SHA256" ]]; then
        if python3 - "$MANIFEST" "$OUT_DIR" <<'PY'
import json, os, sys
with open(sys.argv[1], "r", encoding="utf-8") as f:
    manifest = json.load(f)
out_dir = sys.argv[2]
for pad in manifest["pads"]:
    for reg in pad["regions"]:
        p = os.path.join(out_dir, "samples", reg["sample"])
        if not os.path.isfile(p) or os.path.getsize(p) != reg["bytes"]:
            sys.exit(1)
PY
        then
            PACK_VER="$(tr -d '[:space:]' < "$OUT_DIR/VERSION")"
            echo "CACHE klyntone-percussion samples ($PACK_VER) ready in $OUT_DIR"
            exit 0
        fi
    fi
fi

DL_CACHE="$CACHE_DIR/downloads"
mkdir -p "$DL_CACHE" "$OUT_DIR/samples" "$OUT_DIR/pads"

downloaded=0
cached=0

while IFS=$'\t' read -r rel_sample url expected_sha expected_bytes; do
    cached_file="$DL_CACHE/$rel_sample"
    mkdir -p "$(dirname "$cached_file")"

    if [[ -f "$cached_file" ]]; then
        actual_sha="$(sha256sum "$cached_file" | cut -d' ' -f1)"
        if [[ "$actual_sha" == "$expected_sha" ]]; then
            cached=$((cached + 1))
        else
            echo "WARN  SHA256 mismatch in cache for $rel_sample; re-downloading." >&2
            rm -f "$cached_file"
        fi
    fi

    if [[ ! -f "$cached_file" ]]; then
        tmp_file="${cached_file}.part.$$"
        rm -f "$tmp_file"
        echo "GET   $rel_sample"
        if ! curl -fsSL --retry 3 --retry-delay 2 -o "$tmp_file" "$url"; then
            rm -f "$tmp_file"
            echo "error: failed to download $url" >&2
            exit 1
        fi
        actual_sha="$(sha256sum "$tmp_file" | cut -d' ' -f1)"
        if [[ "$actual_sha" != "$expected_sha" ]]; then
            rm -f "$tmp_file" "$cached_file"
            echo "error: SHA256 mismatch for $rel_sample" >&2
            echo "  expected: $expected_sha" >&2
            echo "  actual:   $actual_sha" >&2
            exit 1
        fi
        actual_bytes="$(wc -c < "$tmp_file" | tr -d '[:space:]')"
        if [[ "$actual_bytes" != "$expected_bytes" ]]; then
            rm -f "$tmp_file" "$cached_file"
            echo "error: size mismatch for $rel_sample (expected $expected_bytes, got $actual_bytes)" >&2
            exit 1
        fi
        mv -f "$tmp_file" "$cached_file"
        downloaded=$((downloaded + 1))
    fi

    dest_file="$OUT_DIR/samples/$rel_sample"
    mkdir -p "$(dirname "$dest_file")"
    if [[ ! -f "$dest_file" ]] || ! cmp -s "$cached_file" "$dest_file"; then
        cp -f "$cached_file" "$dest_file"
    fi
done < <(python3 - "$MANIFEST" <<'PY'
import json, sys
with open(sys.argv[1], "r", encoding="utf-8") as f:
    manifest = json.load(f)
for pad in manifest["pads"]:
    for reg in pad["regions"]:
        print(f"{reg['sample']}\t{reg['url']}\t{reg['sha256']}\t{reg['bytes']}")
PY
)

# Generate kit.sfz, per-pad SFZs, SAMPLES_LICENSES.md, and VERSION deterministically.
python3 - "$MANIFEST" "$OUT_DIR" <<'PY'
import json, os, sys

manifest_path, out_dir = sys.argv[1], sys.argv[2]
with open(manifest_path, "r", encoding="utf-8") as f:
    m = json.load(f)

def write_lf(path, text):
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)

# 1. Unified kit.sfz
lines = [
    "// Klyntone Percussion CC0 Sample Kit",
    f"// Pack: {m['name']} v{m['version']} ({m['license']})",
    "// Notes: C1 (36) through C2 (43)",
    "",
    "<control>",
    "default_path=samples/",
    "hint_ram_based=1",
    "set_cc20=64",
    "set_cc74=127",
    "",
    "<global>",
    "ampeg_attack=0.001",
    "ampeg_release=0.800",
    "volume=0",
    "transpose=-12",
    "pitch_oncc20=2381",
    "fil_type=lpf_2p",
    "cutoff=400",
    "cutoff_oncc74=17600",
]

for pad in m["pads"]:
    lines.append("")
    lines.append(f"// Pad {pad['index']}: {pad['note_name']} ({pad['midi_note']}) - {pad['label']}")
    lines.append("<group>")
    lines.append(f"lokey={pad['midi_note']}")
    lines.append(f"hikey={pad['midi_note']}")
    lines.append(f"pitch_keycenter={pad['midi_note']}")
    lines.append(f"ampeg_attack={pad['ampeg_attack']:.3f}")
    lines.append(f"ampeg_release={pad['ampeg_release']:.3f}")
    for reg in pad["regions"]:
        lines.append("")
        lines.append("<region>")
        lines.append(f"sample={reg['sample']}")
        if reg.get("offset", 0) > 0:
            lines.append(f"offset={reg['offset']}")
        lines.append(f"lovel={reg['lovel']}")
        lines.append(f"hivel={reg['hivel']}")
        lines.append(f"seq_length={reg['seq_length']}")
        lines.append(f"seq_position={reg['seq_position']}")

write_lf(os.path.join(out_dir, "kit.sfz"), "\n".join(lines) + "\n")

# 2. Per-pad SFZs under pads/
for pad in m["pads"]:
    plines = [
        f"// Klyntone Percussion Pad {pad['index']}: {pad['note_name']} ({pad['midi_note']}) - {pad['label']}",
        f"// Pack: {m['name']} v{m['version']} ({m['license']})",
        "",
        "<control>",
        "default_path=../samples/",
        "hint_ram_based=1",
        "set_cc20=64",
        "set_cc74=127",
        "",
        "<global>",
        "transpose=-12",
        "pitch_oncc20=2381",
        "fil_type=lpf_2p",
        "cutoff=400",
        "cutoff_oncc74=17600",
        "",
        "<group>",
        f"lokey={pad['midi_note']}",
        f"hikey={pad['midi_note']}",
        f"pitch_keycenter={pad['midi_note']}",
        f"ampeg_attack={pad['ampeg_attack']:.3f}",
        f"ampeg_release={pad['ampeg_release']:.3f}",
    ]
    for reg in pad["regions"]:
        plines.append("")
        plines.append("<region>")
        plines.append(f"sample={reg['sample']}")
        if reg.get("offset", 0) > 0:
            plines.append(f"offset={reg['offset']}")
        plines.append(f"lovel={reg['lovel']}")
        plines.append(f"hivel={reg['hivel']}")
        plines.append(f"seq_length={reg['seq_length']}")
        plines.append(f"seq_position={reg['seq_position']}")
    write_lf(os.path.join(out_dir, "pads", f"{pad['id']}.sfz"), "\n".join(plines) + "\n")

# 3. SAMPLES_LICENSES.md
lic_lines = [
    "# Klyntone Percussion — Sample Pack Licenses & Provenance (CC0 1.0)",
    "",
    f"Pack: `{m['name']}` v`{m['version']}`  ",
    f"License: **{m['license']}** (Creative Commons Zero v1.0 Universal — Public Domain Dedication)  ",
    f"Files: {m['total_files']} | Total bytes: {m['total_bytes']}",
    "",
    "All audio samples in this bundle are dedicated to the public domain under CC0 1.0",
    "by their respective authors and redistributed with Klyntone Percussion without",
    "additional restrictions.",
    "",
    "## Upstream Sources (Pinned Commits)",
    "",
]
for sid, src in m["sources"].items():
    lic_lines.extend([
        f"### {src['name']} (`{sid}`)",
        f"- Repository: <{src['repository']}>",
        f"- Pinned Commit: `{src['commit']}`",
        f"- License: `{src['license']}` (<{src['license_url']}>)",
        f"- Credits: {src['authors']}",
        "",
    ])

lic_lines.extend([
    "## File Inventory",
    "",
    "| Pad | MIDI | Sample Path | Source | Upstream Path | SHA256 |",
    "| --- | --- | --- | --- | --- | --- |",
])
for pad in m["pads"]:
    for reg in pad["regions"]:
        lic_lines.append(
            f"| {pad['label']} ({pad['note_name']}) | {pad['midi_note']} | "
            f"`samples/{reg['sample']}` | `{reg['source']}` | "
            f"`{reg['source_path']}` | `{reg['sha256']}` |"
        )
lic_lines.append("")
write_lf(os.path.join(out_dir, "SAMPLES_LICENSES.md"), "\n".join(lic_lines))

# 4. VERSION
write_lf(os.path.join(out_dir, "VERSION"), m["version"])
PY

# Write MANIFEST_SHA256 last so incomplete runs never trigger a false cache hit.
printf '%s' "$MANIFEST_SHA256" > "$OUT_DIR/MANIFEST_SHA256"

PACK_VER="$(tr -d '[:space:]' < "$OUT_DIR/VERSION")"
echo "OK    klyntone-percussion samples ($PACK_VER): downloaded=$downloaded cached=$cached -> $OUT_DIR"

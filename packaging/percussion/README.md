# Klyntone Percussion — Curated CC0 1.0 Sample Pack Pipeline

Reproducible, network-cached sample preparation pipeline for **Klyntone Percussion**
(`C1`–`C2`, MIDI notes `36`–`43`). All audio files are pinned by immutable GitHub
commit SHA and SHA256 digest in [`manifest.json`](./manifest.json), and are strictly
licensed under **CC0 1.0 Universal (Public Domain)**.

No large `.wav` binaries are tracked in Git. At build/packaging time, the scripts
download, SHA256-verify, cache, and assemble the SFZ kit into `Contents/Resources/samples/`
(or `packaging/windows/.cache/percussion-samples/samples/` by default, which is
gitignored by `packaging/windows/.gitignore`).

## Kit Mapping (`55 files`, `34.92 MB`)

| Pad | MIDI | Name | Acoustic Source (CC0 1.0) | Layers × RR |
| --- | --- | --- | --- | --- |
| 0 | `C1` (36) | **SUB BOOM** | VCSL Bass Drum 3 (muted low thud) | 3 vel × up to 2 RR |
| 1 | `D1` (37) | **TAIKO ENS** | VSCO 2 CE Giant Ethnic Drum (mallet & sticks) | 4 vel × up to 3 RR |
| 2 | `E1` (38) | **GRAN CASSA** | VCSL Bass Drum 1 (concert bass drum) | 4 vel × 2 RR |
| 3 | `F1` (39) | **WAR TOMS** | VCSL Tom 2 (low tom mallet & stick) | 4 vel × 2 RR |
| 4 | `G1` (40) | **ANVIL HIT** | VCSL Anvil (hammer hits) | 3 vel × 3 RR |
| 5 | `A1` (41) | **STEEL SLAM** | VCSL Brake Drum + VSCO 2 CE Metal Hit | 4 vel × 2 RR |
| 6 | `B1` (42) | **CYM SWELL** | VCSL Suspended Cymbal 1 (crescendos + hit) | 4 vel |
| 7 | `C2` (43) | **RISER HIT** | VCSL Clash Cymbals 1 (crash accents) | 3 vel × up to 2 RR |

## Pinned Upstream Sources

- **Versilian Community Sample Library (VCSL)** — `CC0-1.0`  
  Commit: `c1ea7bcc3c7309650ab0da9d15c9cd1fbc4a4c7e`  
  <https://github.com/sgossner/VCSL>
- **VSCO 2: Community Edition** — `CC0-1.0`  
  Commit: `440300901dfe9275fd84e0b7763af1f8443ae62e`  
  <https://github.com/sgossner/VSCO-2-CE>

## Usage

### Linux (`bash`)

```bash
# Default output: packaging/windows/.cache/percussion-samples/samples
./packaging/percussion/prepare-samples.sh

# Custom output and cache directories
./packaging/percussion/prepare-samples.sh \
  --cache-dir packaging/windows/.cache/percussion-samples \
  --out-dir /path/to/Klyntone\ Percussion.vst3/Contents/Resources/samples
```

Requirements: `bash`, `curl`, `sha256sum`, `python3`.

### Windows (`PowerShell 5.1 / 7`)

```powershell
# Default output: packaging/windows/.cache/percussion-samples/samples
pwsh -NoProfile -File packaging/percussion/prepare-samples.ps1

# Custom output and cache directories
pwsh -NoProfile -File packaging/percussion/prepare-samples.ps1 `
  -CacheDir packaging/windows/.cache/percussion-samples `
  -OutDir "packaging/windows/bundles/Klyntone Percussion.vst3/Contents/Resources/samples"
```

## Output Layout & Caching

```text
<OutDir>/
  kit.sfz                 # Unified SFZ kit (C1..C2, hint_ram_based=1, lovel/hivel, seq_length/seq_position)
  pads/<pad_id>.sfz       # Individual per-pad SFZ mappings
  samples/<pad_id>/*.wav  # SHA256-verified CC0 WAV files
  SAMPLES_LICENSES.md     # Full CC0 1.0 attribution and per-file SHA256 inventory
  VERSION                 # Pack version (1.0.0)
  MANIFEST_SHA256         # SHA256 of manifest.json for fast-path cache hits
```

- **Integrity check:** every download is written to a `.part` temporary file,
  verified against both `sha256` and exact byte `size`, and deleted immediately
  on mismatch.
- **Download cache:** verified files are retained under `<CacheDir>/downloads/`
  so repeated builds work offline once cached.
- **Fast-path:** if `<OutDir>/kit.sfz`, `<OutDir>/MANIFEST_SHA256`, `<OutDir>/VERSION`,
  `<OutDir>/SAMPLES_LICENSES.md`, and all manifest sample files already exist with
  matching `MANIFEST_SHA256`, the script exits immediately without network calls or
  re-hashing (pass `--force` / `-Force` to regenerate).

## Offline CI Test Fixtures

For network-free unit and integration tests, tiny deterministic CC0 WAV files and
`kit.sfz` (`hint_ram_based=1`) are checked into:

`plugins/klyntone-percussion/tests/fixtures/`

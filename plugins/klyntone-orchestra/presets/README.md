# Sonatina preset manifest

`sonatina.json` is the preset/articulation manifest for the **Sonatina Symphonic
Orchestra (SSO)** library, used by the Klyntone Orchestra plugin. It contains
only metadata parsed from the library's SFZ files: no audio samples, binaries or
absolute paths are stored here.

- Source: <https://github.com/peastman/sso>
- Tag: `v4.0` (commit `64a66eda18c5cc1039a56c902d0555df56742300`)
- Library root inside the repository: `Sonatina Symphonic Orchestra/`
- Manifest schema: `klyntone-orchestra/sonatina-presets`, version `1`

## License and attribution

Sonatina Symphonic Orchestra is distributed under the
[Creative Commons Sampling Plus 1.0](https://creativecommons.org/licenses/sampling+/1.0/)
license (see the repository `LICENSE` and the `License` section of its README).

- Original library by **Mattias Westlund** (2011).
- Ongoing maintenance and SFZ conversion by **Peter Eastman**
  ([peastman/sso](https://github.com/peastman/sso)).
- Samples were compiled from free/CC/public-domain sources, including the
  University of Iowa Musical Instrument Samples, Philharmonia Orchestra samples,
  MSLP, the OLPC project and several freesound.org contributions.

Per-instrument exceptions/additional notes are recorded in the JSON as
`instruments[].license_note` and summarized in `license.notes`:

- Horn sustain samples: CC BY-SA 3.0 (Mattias Westlund).
- Grand Piano: public-domain Splendid Grand Piano samples (Akai), script by kinwie.
- Harpsichord: public-domain Flemish Harpsichord (Versilian Community Sample Library).
- Pipe Organ: St. Stephen's Anglican organ (Nicholas Appleton), CC Sampling Plus 1.0.
- Celeste: CC0 (stamperadam).
- Crotales and Marimba: University of Iowa MIS recordings.

If you redistribute the manifest, keep this attribution. If you redistribute the
samples themselves, comply with the SSO license and the per-sample notes above.

## Schema

Top-level fields:

| Field | Meaning |
|---|---|
| `schema`, `version` | Manifest format identifier/version. |
| `generated_at` | Date the manifest was generated. |
| `source` | Repository, tag, commit, `library_root` and path convention. |
| `license` | License name/URL, attribution and extra notes. |
| `note_convention` | Note names use `C4 = 60` (SFZ convention). |
| `groups` | Groups with instrument/articulation counts. |
| `instruments` | Logical instruments and their articulations. |

All SFZ paths (`instruments[].sfz`, `articulations[].sfz[]`) are **POSIX paths
relative to `source.library_root`**, for example:

```
Strings - Notation/1st Violins KS.sfz
Strings - Notation/1st Violins Sustain.sfz
```

A consumer joins them with the local library root; no machine-specific path is
embedded.

### Instrument

| Field | Meaning |
|---|---|
| `id` | Stable slug: `<group>.<name>[.<style>]`. |
| `name` | Display name, e.g. `1st Violins`. |
| `group` | One of `strings`, `brass`, `woodwinds`, `percussion`, `keys`, `harp`, `chorus`. |
| `subgroup` | `pitched`/`unpitched` for percussion (only present there). |
| `style` | `notation`, `performance` or `null` (single-style instrument). |
| `sfz` | Primary SFZ to load (the keyswitch master when `keyswitched` is true). |
| `keyswitched` | `true` if the primary SFZ switches articulations with keys. |
| `keyswitch_range` | Union of `sw_lokey`/`sw_hikey` as MIDI numbers. |
| `controls` | `label_ccNN` metadata (e.g. organ stops, piano pedals). |
| `counterpart_id` | The same instrument in the other style, when it exists. |
| `license_note` | Extra license/attribution note, when applicable. |
| `articulation_count` | Number of entries in `articulations`. |
| `sample_refs_total` | Sum of `sample_refs` across articulations. |
| `articulations` | Available articulations/presets. |

### Articulation

| Field | Meaning |
|---|---|
| `name` | Label from `sw_label`, or the file/stem name. |
| `keyswitch` | `null` for non-keyswitched articulations; otherwise an object. |
| `sfz` | One or more SFZ files that make up this articulation (relative paths). |
| `sample_refs` | Recursive count of `sample=` references in the SFZ tree (not a sample count on disk). |
| `range` | Union of region `lokey`/`hikey`/`key` as MIDI numbers, or `null`. |

`keyswitch` object:

| Field | Meaning |
|---|---|
| `note` | Raw `sw_last` token (note name or MIDI number). |
| `note_midi` | MIDI note number (`C4 = 60`). |
| `label` | `sw_label` text. |
| `default` | `true` when `sw_default == sw_last`. |
| `range.lokey` / `range.hikey` | Raw `sw_lokey` / `sw_hikey`. |
| `range.lokey_midi` / `range.hikey_midi` | Converted MIDI values. |

Example:

```json
{
  "name": "Staccato",
  "keyswitch": {
    "note": "e2",
    "note_midi": 40,
    "label": "Staccato",
    "default": false,
    "range": { "lokey": "c2", "hikey": "a2", "lokey_midi": 36, "hikey_midi": 45 }
  },
  "sfz": ["Strings - Notation/1st Violins Staccato.sfz"],
  "sample_refs": 28,
  "range": { "lokey": 55, "hikey": 96 }
}
```

## Current contents

| Group | Instruments | Articulations |
|---|---:|---:|
| strings | 22 | 170 |
| brass | 18 | 114 |
| woodwinds | 30 | 162 |
| percussion | 13 | 14 |
| keys | 22 | 53 |
| harp | 1 | 1 |
| chorus | 4 | 4 |
| **Total** | **110** | **518** |

Of the 518 articulations, **480** carry a keyswitch. `sample_refs` totals 16,150
references across all instruments (references, not unique files).

Notation and performance variants are separate instruments with the same `name`
and different `style`, linked through `counterpart_id`. Solo instruments expose
their non-looped/looped/decay versions as separate articulations where the SFZ
keyswitch file provides them.

## Regenerating

The generator only reads `.sfz` files plus the small `.txt` data files used by
the Grand Piano. A blobless sparse checkout avoids downloading ~1.4 GB of
samples:

```bash
git clone --depth 1 --branch v4.0 \
  --filter=blob:none --sparse \
  https://github.com/peastman/sso /tmp/sso

cd /tmp/sso
git sparse-checkout set --no-cone '/*' '*.sfz' '*.md' '*.txt' 'LICENSE*'

cd /home/daniel/Documentos/Klyntone/Klyntone/plugins/klyntone-orchestra/presets
python3 tools/generate_sonatina_manifest.py \
  --source /tmp/sso \
  --output sonatina.json
```

The script walks every top-level SFZ (ignoring `includes/` fragments), expands
`#include` directives recursively to count sample references and note ranges,
and parses paired `sw_last`/`sw_label`/`sw_lokey`/`sw_hikey`/`sw_default` blocks
to build keyswitches. It preserves the order of articulations found in each
keyswitch file.

Validate with:

```bash
python3 -c "import json; m=json.load(open('sonatina.json')); \
print(len(m['groups']), len(m['instruments']), \
sum(i['articulation_count'] for i in m['instruments']), \
sum(1 for i in m['instruments'] for a in i['articulations'] if a['keyswitch']))"
# expected: 7 110 518 480
```

No build step is required by the plugin; ship `sonatina.json` alongside the
plugin presets and resolve its paths against the installed SSO library root.

#!/usr/bin/env python3
"""Generate sonatina.json from a Sonatina Symphonic Orchestra (SSO) checkout.

Only .sfz/.txt metadata is read; no samples are opened or copied.

Usage:
    python3 generate_sonatina_manifest.py --source /path/to/sso --output ../sonatina.json

The source must be a checkout of https://github.com/peastman/sso at tag v4.0,
containing the "Sonatina Symphonic Orchestra" directory.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
from datetime import date
from pathlib import Path

LIB_DIR = "Sonatina Symphonic Orchestra"
SOURCE_URL = "https://github.com/peastman/sso"
SOURCE_TAG = "v4.0"
LICENSE_NAME = "CC Sampling Plus 1.0"
LICENSE_URL = "https://creativecommons.org/licenses/sampling+/1.0/"
ATTRIBUTION = (
    "Sonatina Symphonic Orchestra (SSO) was created by Mattias Westlund and is "
    "maintained by Peter Eastman (peastman/sso). The library is distributed under "
    "the Creative Commons Sampling Plus 1.0 license. It is built from free, "
    "CC-licensed and public-domain samples, including the University of Iowa "
    "Musical Instrument Samples, Philharmonia Orchestra samples, MSLP, OLPC and "
    "several freesound.org contributions; see the repository README for the full "
    "list."
)

GROUPS = {
    "strings": "Strings",
    "brass": "Brass",
    "woodwinds": "Woodwinds",
    "percussion": "Percussion",
    "keys": "Keys",
    "harp": "Harp",
    "chorus": "Chorus",
}

PITCHED_PERCUSSION = {
    "Timpani",
    "Glockenspiel",
    "Celeste",
    "Xylophone",
    "Vibraphone",
    "Marimba",
    "Chimes",
    "Crotales",
}

LICENSE_NOTES = {
    "Horns": "Sustain samples by Mattias Westlund are CC BY-SA 3.0; see Samples/Horns/license.txt.",
    "Horn Solo": "Sustain samples by Mattias Westlund are CC BY-SA 3.0; see Samples/Horns/license.txt.",
    "Grand Piano": "Splendid Grand Piano samples are public domain (Akai), script by kinwie; see Grand Piano/README.md.",
    "Harpsichord": "Flemish Harpsichord from the Versilian Community Sample Library, public domain; see Harpsichord/README.md.",
    "Harpsichord 4'": "From the Versilian Community Sample Library, public domain.",
    "Harpsichord 8'": "From the Versilian Community Sample Library, public domain.",
    "Harpsichord Full": "From the Versilian Community Sample Library, public domain.",
    "Celeste": "Samples by stamperadam, public domain (CC0); see Samples/Celeste/README.md.",
    "Crotales": "Samples from the University of Iowa Electronic Music Studios; see Samples/Crotales/README.md.",
    "Marimba": "Samples based on University of Iowa Electronic Music Studios recordings; see Samples/Marimba/README.md.",
}
ORGAN_NOTE = (
    "Based on the St. Stephen's Anglican pipe organ recorded by Nicholas Appleton, "
    "CC Sampling Plus 1.0; see Samples/Organ/license.txt."
)
for _stop in (
    "Pipe Organ (All Stops)",
    "Pipe Organ (Single Stops)",
    "Pipe Organ (Combinations)",
    "Great - Bourdon 16ft",
    "Great - Open Diapason 8ft",
    "Great - Stopped Diapason 8ft",
    "Great - Dulciana 8ft",
    "Great - Flute 4ft",
    "Great - Principal 4ft",
    "Great - Twelfth 3ft",
    "Great - Fifteenth 2ft",
    "Swell - Gamba 8ft",
    "Swell - Gedact 8ft",
    "Swell - Oboe 8ft",
    "Swell - Octave 4ft",
    "Pedal - Bourdon 16ft",
    "Pedal - Violon 16ft",
):
    LICENSE_NOTES[_stop] = ORGAN_NOTE

NOTE_RE = re.compile(r"^([a-gA-G])([#b]?)(-?\d+)$")
INCLUDE_RE = re.compile(r'^\s*#include\s+"([^"]+)"')
KV_RE = re.compile(r"^\s*([A-Za-z0-9_$]+)\s*=\s*(.*?)\s*$")
DEFINE_RE = re.compile(r"^\s*#define\s+\$([A-Za-z0-9_]+)\s+(.*?)\s*$")
SAMPLE_RE = re.compile(r"(?:^|\s)sample\s*=\s*([^\s]+)")
CONTROL_LABEL_RE = re.compile(r"^\s*label_cc(\d+)\s*=\s*(.*?)\s*$")
SECTION_RE = re.compile(r"^\s*<([a-zA-Z0-9_]+)>")
COMMENT_RE = re.compile(r"//.*$")


def midi_from_note(value: str) -> int | None:
    """Convert an SFZ note token to MIDI, using the C4 = 60 convention."""
    value = value.strip()
    if not value:
        return None
    try:
        return int(value)
    except ValueError:
        pass
    m = NOTE_RE.match(value)
    if not m:
        return None
    letter, accidental, octave = m.group(1).lower(), m.group(2), int(m.group(3))
    semitone = {"c": 0, "d": 2, "e": 4, "f": 5, "g": 7, "a": 9, "b": 11}[letter]
    if accidental == "#":
        semitone += 1
    elif accidental == "b":
        semitone -= 1
    return (octave + 1) * 12 + semitone


def slugify(text: str) -> str:
    text = text.lower().replace("'", "")
    text = re.sub(r"[^a-z0-9]+", "-", text)
    return text.strip("-")


def rel_lib(path: Path, lib_root: Path) -> str:
    return path.relative_to(lib_root).as_posix()


def parse_sfz(path: Path, lib_root: Path) -> dict:
    """Collect metadata from one SFZ (and its includes) without loading samples."""
    samples = 0
    lo = hi = None
    seen: set[Path] = set()

    def walk(file: Path, defines: dict[str, str], depth: int) -> None:
        nonlocal samples, lo, hi
        if depth > 12:
            return
        try:
            resolved = file.resolve()
        except OSError:
            return
        if resolved in seen or not file.is_file():
            return
        seen.add(resolved)
        try:
            text = file.read_text(encoding="utf-8", errors="replace")
        except OSError:
            return
        local = dict(defines)
        for raw in text.splitlines():
            line = COMMENT_RE.sub("", raw).strip()
            if not line:
                continue
            m = DEFINE_RE.match(line)
            if m:
                local[m.group(1)] = m.group(2).strip()
                continue
            m = SAMPLE_RE.search(line)
            if m:
                samples += 1
            for attr, target in (("lokey", "lo"), ("hikey", "hi"), ("key", "key")):
                km = re.search(rf"(?:^|\s){attr}\s*=\s*([^\s]+)", line)
                if not km:
                    continue
                val = midi_from_note(km.group(1))
                if val is None:
                    continue
                if target == "key":
                    lo = val if lo is None else min(lo, val)
                    hi = val if hi is None else max(hi, val)
                elif target == "lo":
                    lo = val if lo is None else min(lo, val)
                else:
                    hi = val if hi is None else max(hi, val)
            m = INCLUDE_RE.match(line)
            if m:
                inc = m.group(1).replace("\\", "/")
                for key, value in local.items():
                    inc = inc.replace(f"${key}", value)
                if inc.startswith("/"):
                    continue
                walk(file.parent / inc, local, depth + 1)

    walk(path, {}, 0)
    return {
        "sample_refs": samples,
        "range": {"lokey": lo, "hikey": hi} if lo is not None else None,
    }


def parse_controls(path: Path) -> list[dict]:
    controls: list[dict] = []
    seen: set[str] = set()
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return controls
    for raw in text.splitlines():
        m = CONTROL_LABEL_RE.match(COMMENT_RE.sub("", raw))
        if m and m.group(1) not in seen:
            seen.add(m.group(1))
            controls.append({"cc": int(m.group(1)), "label": m.group(2).strip()})
    return controls


def parse_keyswitch_file(path: Path, lib_root: Path) -> list[dict]:
    """Parse <global> blocks that pair sw_* keyswitches with #include targets."""
    arts: list[dict] = []
    cur: dict[str, str] = {}
    block = 0
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return arts
    for raw in text.splitlines():
        line = COMMENT_RE.sub("", raw).strip()
        if not line:
            continue
        if line.startswith("<global>"):
            block += 1
            cur = {}
            continue
        m = INCLUDE_RE.match(line)
        if m:
            target = m.group(1).replace("\\", "/")
            art = None
            if arts and arts[-1].get("_block") == block:
                art = arts[-1]
            if art is None:
                art = {
                    "_block": block,
                    "name": cur.get("sw_label"),
                    "keyswitch": None,
                    "sfz": [],
                }
                arts.append(art)
            art["sfz"].append(target)
            art["sw"] = dict(cur)
            continue
        m = KV_RE.match(line)
        if m:
            cur[m.group(1)] = m.group(2)
    for block_id in {a["_block"] for a in arts}:
        block_arts = [a for a in arts if a["_block"] == block_id]
        if not any(a.get("sw", {}).get("sw_last") for a in block_arts):
            # Not a keyswitch block: drop fabricated entry.
            for a in block_arts:
                arts.remove(a)
    out = []
    for art in arts:
        sw = art.pop("sw", {})
        art.pop("_block", None)
        targets = []
        for target in art["sfz"]:
            resolved = (path.parent / target).resolve()
            targets.append(rel_lib(resolved, lib_root))
        total = 0
        lo = hi = None
        for resolved in {path.parent / t for t in art["sfz"]}:
            info = parse_sfz(resolved, lib_root)
            total += info["sample_refs"]
            r = info["range"]
            if r:
                lo = r["lokey"] if lo is None else min(lo, r["lokey"])
                hi = r["hikey"] if hi is None else max(hi, r["hikey"])
        note = sw.get("sw_last")
        note_midi = midi_from_note(note) if note else None
        keyswitch = {
            "note": note,
            "note_midi": note_midi,
            "label": sw.get("sw_label") or art["name"],
            "default": bool(note and sw.get("sw_default") == note),
            "range": {
                "lokey": sw.get("sw_lokey"),
                "hikey": sw.get("sw_hikey"),
                "lokey_midi": midi_from_note(sw.get("sw_lokey", "")),
                "hikey_midi": midi_from_note(sw.get("sw_hikey", "")),
            },
        }
        out.append(
            {
                "name": art["name"] or (targets[0].rsplit("/", 1)[-1].removesuffix(".sfz") if targets else None),
                "keyswitch": keyswitch,
                "sfz": targets,
                "sample_refs": total,
                "range": {"lokey": lo, "hikey": hi} if lo is not None else None,
            }
        )
    return out


def instrument_meta(path: Path, lib_root: Path) -> tuple[str, str, str | None, str]:
    """Return (group, style, subcategory, base_name) for a top-level SFZ."""
    rel = path.relative_to(lib_root).as_posix()
    style = None
    if " - Notation/" in rel:
        style = "notation"
    elif " - Performance/" in rel:
        style = "performance"
    stem = path.stem
    if rel.startswith("Strings - "):
        group = "strings"
    elif rel.startswith("Brass - "):
        group = "brass"
    elif rel.startswith("Woodwinds - "):
        group = "woodwinds"
    elif rel.startswith("Chorus - "):
        group = "chorus"
    elif rel.startswith("Percussion/"):
        group = "percussion"
    elif rel.startswith(("Grand Piano/", "Harpsichord/", "Organ/")):
        group = "keys"
    elif rel.startswith("Concert Harp"):
        group = "harp"
    else:
        group = "keys"
    sub = None
    if group == "percussion":
        base = stem
        if base.endswith(" Hits") or base.endswith(" Rolls"):
            base = base.rsplit(" ", 1)[0]
        sub = "pitched" if base in PITCHED_PERCUSSION else "unpitched"
        return group, style, sub, base
    if stem == "Organ Single Stops":
        return group, style, sub, "Pipe Organ (Single Stops)"
    if stem == "Organ Combinations":
        return group, style, sub, "Pipe Organ (Combinations)"
    if stem == "Large Chrous":
        return group, style, sub, "Large Chorus"
    if stem.endswith(" KS"):
        return group, style, sub, stem[:-3]
    return group, style, sub, stem


def style_order(style: str | None) -> tuple[int, str]:
    return ({"notation": 0, "performance": 1}.get(style or "", 2), style or "")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--source", required=True, help="Path to the sso checkout")
    ap.add_argument("--output", default=str(Path(__file__).resolve().parent.parent / "sonatina.json"))
    args = ap.parse_args()

    repo = Path(args.source).resolve()
    lib_root = repo / LIB_DIR
    if not lib_root.is_dir():
        print(f"error: {lib_root} not found", file=sys.stderr)
        return 2

    try:
        commit = subprocess.check_output(
            ["git", "-C", str(repo), "rev-parse", "HEAD"], text=True
        ).strip()
    except (OSError, subprocess.CalledProcessError):
        commit = None

    all_sfz = sorted(lib_root.rglob("*.sfz"))
    top = [p for p in all_sfz if "/includes/" not in p.as_posix()]
    ks_files = [p for p in top if KsHasSw(p)]

    # Files directly included by a keyswitch master of a multi-articulation
    # orchestral folder are articulations, not standalone instruments.
    articulation_files: set[Path] = set()
    for master in ks_files:
        if master.parent.name.split(" - ")[0] not in ("Strings", "Brass", "Woodwinds", "Chorus"):
            continue
        try:
            text = master.read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue
        for line in text.splitlines():
            m = INCLUDE_RE.match(line)
            if not m:
                continue
            target = m.group(1).replace("\\", "/")
            if "$" not in target:
                articulation_files.add((master.parent / target).resolve())

    instruments: dict[str, dict] = {}

    for path in top:
        group, style, sub, base = instrument_meta(path, lib_root)
        if KsHasSw(path):
            key = (group, style, base)
            if key in instruments:
                continue
            instrument = {
                "id": "",
                "name": base,
                "group": group,
                "style": style,
                "sfz": rel_lib(path, lib_root),
                "keyswitched": True,
                "keyswitch_range": None,
                "controls": parse_controls(path),
                "articulations": parse_keyswitch_file(path, lib_root),
            }
            if sub:
                instrument["subgroup"] = sub
            instruments[key] = instrument
            continue

        # Standalone SFZ that is not a keyswitch master.
        if path.resolve() in articulation_files:
            continue
        key = (group, style, base)
        articulation_name = "Default"
        stem = path.stem
        if group == "percussion" and (stem.endswith(" Hits") or stem.endswith(" Rolls")):
            articulation_name = stem.rsplit(" ", 1)[1]
        elif group == "keys" and stem in {
            "Organ All Stops",
        }:
            articulation_name = "All Stops"
        if key not in instruments:
            name = base
            if stem == "Organ All Stops":
                name = "Pipe Organ (All Stops)"
            instrument = {
                "id": "",
                "name": name,
                "group": group,
                "style": style,
                "sfz": rel_lib(path, lib_root),
                "keyswitched": False,
                "keyswitch_range": None,
                "controls": parse_controls(path),
                "articulations": [],
            }
            if sub:
                instrument["subgroup"] = sub
            instruments[key] = instrument
        info = parse_sfz(path, lib_root)
        instruments[key]["articulations"].append(
            {
                "name": articulation_name,
                "keyswitch": None,
                "sfz": [rel_lib(path, lib_root)],
                "sample_refs": info["sample_refs"],
                "range": info["range"],
            }
        )

    # Determine keyswitch ranges at instrument level.
    for inst in instruments.values():
        lo = hi = None
        for art in inst["articulations"]:
            ks = art.get("keyswitch")
            if not ks:
                continue
            rlo = midi_from_note(ks["range"]["lokey"] or "")
            rhi = midi_from_note(ks["range"]["hikey"] or "")
            if rlo is not None:
                lo = rlo if lo is None else min(lo, rlo)
            if rhi is not None:
                hi = rhi if hi is None else max(hi, rhi)
        if lo is not None:
            inst["keyswitch_range"] = {"lokey_midi": lo, "hikey_midi": hi}

    ordered = sorted(
        instruments.values(),
        key=lambda i: (
            list(GROUPS).index(i["group"]),
            i["group"] == "percussion",
            i.get("subgroup") or "",
            i["name"].lower(),
            style_order(i["style"]),
        ),
    )

    seen_ids: set[str] = set()
    for inst in ordered:
        base_id = f"{inst['group']}.{slugify(inst['name'])}"
        if inst["style"]:
            base_id += f".{inst['style']}"
        ident = base_id
        n = 2
        while ident in seen_ids:
            ident = f"{base_id}-{n}"
            n += 1
        seen_ids.add(ident)
        inst["id"] = ident
        note = LICENSE_NOTES.get(inst["name"])
        if note:
            inst["license_note"] = note
        inst["articulation_count"] = len(inst["articulations"])
        inst["sample_refs_total"] = sum(a["sample_refs"] for a in inst["articulations"])

    # Link notation/performance counterparts.
    by_name_style = {(i["group"], i["name"], i["style"]): i for i in ordered}
    for inst in ordered:
        if inst["style"] == "notation":
            other = by_name_style.get((inst["group"], inst["name"], "performance"))
        elif inst["style"] == "performance":
            other = by_name_style.get((inst["group"], inst["name"], "notation"))
        else:
            other = None
        if other:
            inst["counterpart_id"] = other["id"]

    groups_out = []
    for gid, gname in GROUPS.items():
        members = [i for i in ordered if i["group"] == gid]
        if not members:
            continue
        groups_out.append(
            {
                "id": gid,
                "name": gname,
                "instrument_count": len(members),
                "articulation_count": sum(i["articulation_count"] for i in members),
            }
        )

    manifest = {
        "schema": "klyntone-orchestra/sonatina-presets",
        "version": 1,
        "generated_at": date.today().isoformat(),
        "source": {
            "repository": SOURCE_URL,
            "tag": SOURCE_TAG,
            "commit": commit,
            "library_root": LIB_DIR,
            "path_convention": "All sfz paths are POSIX paths relative to source.library_root.",
        },
        "license": {
            "name": LICENSE_NAME,
            "url": LICENSE_URL,
            "attribution": ATTRIBUTION,
            "notes": [
                "Horns sustain samples: CC BY-SA 3.0 (Mattias Westlund).",
                "Grand Piano: public domain samples (Akai), script by kinwie.",
                "Harpsichord: public domain (Versilian Community Sample Library).",
                "Pipe Organ: St. Stephen's Anglican organ, CC Sampling Plus 1.0.",
                "Celeste: CC0 (stamperadam).",
                "Crotales and Marimba: University of Iowa MIS recordings.",
            ],
        },
        "note_convention": {
            "middle_c": "C4",
            "middle_c_midi": 60,
            "description": "SFZ note names are converted to MIDI assuming C4 = 60.",
        },
        "groups": groups_out,
        "instruments": ordered,
    }

    out = Path(args.output).resolve()
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")

    art_total = sum(i["articulation_count"] for i in ordered)
    ks_total = sum(
        1
        for i in ordered
        for a in i["articulations"]
        if a.get("keyswitch")
    )
    print(f"wrote {out}")
    print(f"groups={len(groups_out)} instruments={len(ordered)} articulations={art_total} keyswitches={ks_total}")
    return 0


def KsHasSw(path: Path) -> bool:
    try:
        return "sw_last" in path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return False


if __name__ == "__main__":
    raise SystemExit(main())

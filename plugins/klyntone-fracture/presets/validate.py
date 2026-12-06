#!/usr/bin/env python3
"""Validate the Fracture factory preset bank (WP12).

The parameter contract is parsed from ``src/params.rs`` (the frozen
``PARAM_SPECS`` manifest), not duplicated here. The validator checks the JSON
schema, the 144-ID coverage, native types and ranges, unique names and values,
factory macros, coherence rules and the absence of audio assets.

Usage:
    python3 presets/validate.py
    python3 presets/validate.py --bank presets/presets.json --params src/params.rs
    python3 presets/validate.py --report /tmp/fracture-preset-report.json

Exit codes: 0 = valid, 1 = contract/schema/coherence error, 2 = infrastructure.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import re
import sys
from pathlib import Path

SCHEMA = "klyntone.fracture.presets"
VERSION = 2
VALUE_FORMAT = "native"
COUNTRY = "Klyntone"
CATEGORIES = ["Impact", "Drone", "Pulse", "Glass", "Noir", "Cosmic", "Collapse", "Hybrid"]
MACROS = [
    "macro_fracture",
    "macro_resonance",
    "macro_atmosphere",
    "macro_collapse",
    "macro_motion",
    "macro_tone",
]
AUDIO_EXTENSIONS = {
    ".wav", ".aif", ".aiff", ".flac", ".sfz", ".sf2", ".mid", ".midi",
    ".ogg", ".mp3", ".wv", ".opus", ".ir", ".irs", ".wavetable",
}
SLUG = re.compile(r"^[a-z0-9-]+$")

# Enum domains from preset spec §2.3. Plain integers (voice_count, rng_seed,
# resonator_modes, midi_channel, steps) only use the manifest min/max.
ENUM_DOMAINS = {
    "voice_mode": {0, 1, 2},
    "df_wave": {0, 1, 2, 3, 4, 5},
    "df_noise_color": {0, 1},
    "df_sub_octave": {1, 2},
    "cr_material": {0, 1, 2, 3, 4},
    "pt_character": {0, 1, 2, 3, 4},
    "tm_division": {0, 1, 2, 3, 4, 5, 6, 7, 8},
    "tm_shape": {0, 1, 2, 3, 4, 5},
    "tm2_shape": {0, 1, 2, 3, 4, 5},
    "tc_pitch_quantize": {0, 1, 2, 3},
    "tc_pulse_division": {0, 1, 2, 3, 4, 5, 6, 7, 8},
    "tc_routing": {0, 1, 2},
    "reverb_mode": {0, 1, 2},
    "oversample": {0, 1, 2},
    "quality": {0, 1, 2},
    "voice_steal_mode": {0, 1, 2},
    "midi_channel": set(range(0, 17)),
}

SPEC_RE = re.compile(
    r'spec\(\s*"(?P<id>[a-z0-9_]+)",\s*"(?P<name>[^"]*)",\s*'
    r"ParamKind::(?P<kind>\w+),\s*(?P<min>[^,]+),\s*(?P<max>[^,]+),\s*"
    r"(?P<default>[^,]+),\s*ParamUnit::(?P<unit>\w+),\s*"
    r"ParamCategory::(?P<category>\w+),\s*ParamEngine::(?P<engine>\w+),\s*"
    r"ParamGroup::(?P<group>\w+),?\s*\)",
    re.S,
)


class ValidationError(Exception):
    pass


def fail(code: str, message: str) -> None:
    raise ValidationError(f"{code}: {message}")


def parse_manifest(path: Path) -> tuple[dict[str, dict], list[str]]:
    try:
        source = path.read_text(encoding="utf-8")
    except OSError as error:
        raise SystemExit(f"cannot read {path}: {error}") from error
    marker = source.find("pub static PARAM_SPECS")
    if marker < 0:
        raise SystemExit(f"{path}: PARAM_SPECS not found")
    specs: dict[str, dict] = {}
    order: list[str] = []
    for match in SPEC_RE.finditer(source[marker:]):
        row = match.groupdict()
        pid = row["id"]
        if pid in specs:
            fail("CON-001", f"duplicate manifest ID {pid}")
        specs[pid] = {
            "kind": row["kind"],
            "min": float(row["min"]),
            "max": float(row["max"]),
            "default": float(row["default"]),
            "unit": row["unit"],
            "category": row["category"],
            "engine": row["engine"],
            "group": row["group"],
        }
        order.append(pid)
    if len(specs) != 144:
        fail("CON-002", f"expected 144 manifest IDs, parsed {len(specs)}")
    return specs, order


def _reject_duplicates(pairs: list[tuple[str, object]]) -> dict:
    result = {}
    for key, value in pairs:
        if key in result:
            fail("SCH-013", f"duplicate JSON key {key!r}")
        result[key] = value
    return result


def load_bank(path: Path) -> dict:
    try:
        raw = path.read_text(encoding="utf-8")
    except OSError as error:
        raise SystemExit(f"cannot read {path}: {error}") from error
    try:
        return json.loads(raw, object_pairs_hook=_reject_duplicates)
    except json.JSONDecodeError as error:
        fail("SCH-000", f"invalid JSON: {error}")


def is_number(value: object) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def native_value(spec: dict, value: object, pid: str) -> float:
    kind = spec["kind"]
    if kind == "Bool":
        if not isinstance(value, bool):
            fail("PAR-003", f"{pid}: expected boolean, got {type(value).__name__}")
        return 1.0 if value else 0.0
    if kind in ("Int", "Enum"):
        if isinstance(value, bool) or not isinstance(value, int):
            fail("PAR-002", f"{pid}: expected integer, got {type(value).__name__}")
        numeric = float(value)
    elif kind == "Float":
        if not is_number(value):
            fail("PAR-001", f"{pid}: expected finite number, got {type(value).__name__}")
        numeric = float(value)
    else:
        fail("PAR-000", f"{pid}: unknown kind {kind}")
    if not math.isfinite(numeric):
        fail("PAR-011", f"{pid}: non-finite value")
    if numeric < spec["min"] or numeric > spec["max"]:
        fail(
            "PAR-004",
            f"{pid}: {numeric} outside [{spec['min']}, {spec['max']}]",
        )
    if kind == "Enum" and int(numeric) not in ENUM_DOMAINS.get(pid, {int(numeric)}):
        fail("PAR-002", f"{pid}: enum value {numeric} is not in its domain")
    return numeric


def validate_schema(bank: dict) -> list[dict]:
    if bank.get("schema") != SCHEMA:
        fail("SCH-001", f"schema must be {SCHEMA!r}")
    if bank.get("version") not in (1, VERSION) or isinstance(bank.get("version"), bool):
        fail("SCH-002", f"version must be integer {VERSION}")
    engine = bank.get("engine")
    if not isinstance(engine, str) or not engine.strip():
        fail("SCH-003", "engine must be a non-empty string")
    if bank.get("value_format") != VALUE_FORMAT:
        fail("SCH-004", f"value_format must be {VALUE_FORMAT!r}")
    if bank.get("categories") != CATEGORIES:
        fail("SCH-005", f"categories must be exactly {CATEGORIES}")
    author = bank.get("author", COUNTRY)
    if not isinstance(author, str) or not 1 <= len(author) <= 64:
        fail("SCH-011", "author must be a 1..64 character string")

    presets = bank.get("presets")
    if not isinstance(presets, list):
        fail("SCH-006", "presets must be an array")
    if len(presets) != 11:
        fail("SCH-006", f"expected Init + 10 factory presets, found {len(presets)}")
    names = [preset.get("name") for preset in presets if isinstance(preset, dict)]
    init_count = names.count("Init")
    if init_count != 1:
        fail("SCH-006", f"expected exactly one Init preset, found {init_count}")
    if len(names) - init_count != 10:
        fail("SCH-006", "expected 10 sound-design presets plus Init")

    seen_names = set()
    for preset in presets:
        if not isinstance(preset, dict):
            fail("SCH-006", "every preset must be an object")
        name = preset.get("name")
        if not isinstance(name, str) or not 1 <= len(name) <= 48 or name != name.strip():
            fail("SCH-007", f"invalid preset name {name!r}")
        if name in seen_names:
            fail("DUP-001", f"duplicate preset name {name!r}")
        seen_names.add(name)

        category = preset.get("category")
        if category not in CATEGORIES:
            fail("SCH-010", f"{name}: category {category!r} is not one of {CATEGORIES}")
        if name == "Init" and category != "Hybrid":
            fail("SCH-010", "Init must use category Hybrid")

        description = preset.get("description")
        if not isinstance(description, str) or not 1 <= len(description) <= 160:
            fail("SCH-008", f"{name}: description must be 1..160 characters")

        preset_author = preset.get("author", author)
        if not isinstance(preset_author, str) or not 1 <= len(preset_author) <= 64:
            fail("SCH-011", f"{name}: author must be 1..64 characters")

        tags = preset.get("tags")
        if not isinstance(tags, list) or not 1 <= len(tags) <= 8:
            fail("SCH-009", f"{name}: tags must be 1..8 entries")
        if len(set(tags)) != len(tags):
            fail("DUP-004", f"{name}: duplicate tags")
        for tag in tags:
            if not isinstance(tag, str) or not SLUG.fullmatch(tag):
                fail("SCH-009", f"{name}: invalid tag {tag!r}")

        values = preset.get("values")
        if not isinstance(values, dict):
            fail("SCH-006", f"{name}: values must be an object")
    return presets


def validate_presets(presets: list[dict], specs: dict[str, dict], order: list[str]) -> dict:
    resolved: list[tuple[str, tuple]] = []
    descriptions: dict[str, str] = {}
    clamps_by_preset: dict[str, int] = {}
    expected_ids = set(specs)

    for preset in presets:
        name = preset["name"]
        values = preset["values"]
        ids = set(values)
        missing = expected_ids - ids
        unknown = ids - expected_ids
        if missing:
            fail("SCH-006", f"{name}: missing IDs {sorted(missing)[:5]}")
        if unknown:
            fail("SCH-006", f"{name}: unknown IDs {sorted(unknown)[:5]}")
        if len(values) != len(order):
            fail("SCH-006", f"{name}: expected {len(order)} IDs, found {len(values)}")

        native = {}
        for pid in order:
            native[pid] = native_value(specs[pid], values[pid], pid)

        # Floating point precision: maximum 6 decimals in the serialized bank.
        for pid, value in values.items():
            if isinstance(value, float):
                text = repr(value)
                if "." in text and len(text.split(".")[1]) > 6:
                    fail("PAR-012", f"{name}.{pid}: more than 6 decimals")

        # Init must be exactly the contract defaults.
        if name == "Init":
            for pid in order:
                expected = specs[pid]["default"]
                if specs[pid]["kind"] == "Bool":
                    expected = 1.0 if expected >= 0.5 else 0.0
                if abs(native[pid] - expected) > 1e-6:
                    fail("PAR-005", f"Init.{pid}: {native[pid]} != default {expected}")

        # Factory policy: limiter on at -1 dBFS and neutral macros.
        if native["limiter_on"] != 1.0:
            fail("COH-014", f"{name}: limiter_on must be true")
        if abs(native["limiter_ceiling_db"] + 1.0) > 1e-6:
            fail("COH-014", f"{name}: limiter_ceiling_db must be -1.0")
        for macro in MACROS:
            if abs(native[macro] - 0.5) > 1e-6:
                fail("COH-016", f"{name}: factory macro {macro} must be 0.5")

        # Optional macros block must match the canonical values exactly.
        if "macros" in preset:
            block = preset["macros"]
            if not isinstance(block, dict) or set(block) != set(MACROS):
                fail("SCH-012", f"{name}: macros must contain exactly the 6 macro IDs")
            for macro in MACROS:
                if not is_number(block[macro]) or abs(float(block[macro]) - native[macro]) > 1e-6:
                    fail("DUP-005", f"{name}: macros.{macro} disagrees with values")

        # Coherence rules from preset spec §5.6.
        def get(pid: str) -> float:
            return native[pid]

        if get("tc_amount") >= 0.8 and not (
            get("tc_damping") >= 0.4 and get("tc_feedback") <= 0.8
        ):
            fail("COH-001", f"{name}: tc_amount >= 0.8 needs damping >= 0.4 and feedback <= 0.8")
        if get("tc_freeze") == 1.0 and not (
            get("tc_freeze_amount") >= 0.5 and get("tc_mix") >= 0.3
        ):
            fail("COH-002", f"{name}: freeze needs freeze_amount >= 0.5 and mix >= 0.3")
        if get("tc_freeze") == 1.0 and get("tc_amount") >= 0.8 and get("tc_freeze_amount") > 0.5:
            fail("COH-003", f"{name}: full freeze with tc_amount >= 0.8")
        if get("cr_inharmonic") >= 0.6 and not (
            int(get("cr_material")) in {1, 2, 4} and get("cr_damping") >= 0.25
        ):
            fail("COH-004", f"{name}: inharmonic >= 0.6 needs Glass/Metal/Stone and damping >= 0.25")
        if get("df_fold") >= 0.5 and not (
            get("df_drive") <= 0.6 and get("master_gain") <= -6.0
        ):
            fail("COH-005", f"{name}: fold >= 0.5 needs drive <= 0.6 and master_gain <= -6")
        if get("df_sub_level") >= 0.7 and not (
            get("master_gain") <= -7.0 and int(get("df_sub_octave")) in {1, 2}
        ):
            fail("COH-006", f"{name}: sub >= 0.7 needs explicit sub_octave and master_gain <= -7")
        if get("reverb_mix") >= 0.45 and not (
            get("reverb_damping") >= 0.5 and get("reverb_decay_s") <= 12.0
        ):
            fail("COH-007", f"{name}: reverb_mix >= 0.45 needs damping >= 0.5 and decay <= 12 s")
        if get("tm_chaos") >= 0.3 and not (
            get("tm_step_smooth") >= 0.2 and get("tm_per_voice") == 1.0
        ):
            fail("COH-008", f"{name}: tm_chaos >= 0.3 needs step_smooth >= 0.2 and per_voice")
        if get("pt_character") == 4.0 and not (
            get("pt_random") <= 0.35 and get("pt_level") <= 0.65
        ):
            fail("COH-009", f"{name}: Shatter needs random <= 0.35 and level <= 0.65")
        if get("ca_choir") >= 0.8 and not (
            get("ca_formant") >= 0.2 and get("ca_voices") >= 2
        ):
            fail("COH-010", f"{name}: choir >= 0.8 needs formant >= 0.2 and voices >= 2")
        if get("voice_mode") == 2.0 and not (
            get("glide_ms") > 0.0 and get("voice_count") == 1
        ):
            fail("COH-011", f"{name}: Legato needs glide_ms > 0 and voice_count 1")
        if get("tc_pulse_depth") > 0.0 and "tc_pulse_division" not in values:
            fail("COH-012", f"{name}: tc_pulse_depth > 0 needs explicit pulse division")
        if get("reverb_mode") == 2.0 and not (
            get("reverb_decay_s") <= 4.0 and get("tc_freeze") == 0.0
        ):
            fail("COH-013", f"{name}: Gated needs decay <= 4 s and no freeze")
        if get("master_gain") > -3.0 and get("limiter_on") != 1.0:
            fail("COH-014", f"{name}: master_gain > -3 needs limiter")
        if get("tm_sync") == 1.0 and "tm_division" not in values:
            fail("COH-015", f"{name}: tm_sync needs explicit tm_division")

        resolved.append((name, tuple(native[pid] for pid in order)))
        descriptions.setdefault(preset["description"], name)
        if descriptions[preset["description"]] != name:
            fail("DUP-007", f"near-identical description in {name}")

        clamps_by_preset[name] = simulate_macros(native, specs)

    # DUP-002: distinct presets must not resolve to identical values.
    for index, (name, values) in enumerate(resolved):
        for other_name, other_values in resolved[:index]:
            if values == other_values:
                fail("DUP-002", f"{name} and {other_name} resolve to identical values")

    return {"clamps": clamps_by_preset}


def _apply_macro(effective: dict[str, float], macro: str, offset: float) -> None:
    if macro == "macro_fracture":
        effective["df_level"] += 1.0 * offset
        effective["df_fracture"] += 0.6 * offset
        effective["df_fold"] += 0.5 * offset
    elif macro == "macro_resonance":
        effective["cr_level"] += 1.0 * offset
        effective["cr_excitation"] += 0.5 * offset
        effective["cr_decay_s"] *= 2.0 ** (1.5 * offset)
    elif macro == "macro_atmosphere":
        effective["ca_level"] += 1.0 * offset
        effective["ca_air"] += 0.5 * offset
        effective["ca_evolution"] += 0.4 * offset
    elif macro == "macro_collapse":
        effective["tc_amount"] += 1.0 * offset
        effective["tc_feedback"] += 0.35 * offset
        effective["tc_blur"] += 0.5 * offset
    elif macro == "macro_motion":
        effective["tm_cutoff_depth"] += 0.5 * offset
        effective["tm_pitch_depth"] += 0.5 * offset
        effective["tm_chaos"] += 0.35 * offset
        effective["tm_rate_hz"] *= 2.0 ** (2.0 * offset)
    elif macro == "macro_tone":
        effective["chain_tone"] += 1.0 * offset
        effective["chain_eq_high_db"] += 6.0 * offset
        effective["reverb_damping"] -= 0.4 * offset
        effective["df_drive"] += 0.3 * offset


def simulate_macros(native: dict[str, float], specs: dict[str, dict]) -> int:
    """Evaluate MAC-003..006 for each macro sweep with the others neutral."""
    worst_clamps = 0
    for macro in MACROS:
        for value in (0.0, 0.25, 0.5, 0.75, 1.0):
            offset = (value - 0.5) * 2.0
            effective = dict(native)
            _apply_macro(effective, macro, offset)

            clamps = 0
            for pid, item in specs.items():
                raw = effective[pid]
                if not math.isfinite(raw):
                    fail("MAC-005", f"{macro} sweep produced non-finite {pid}")
                low, high = item["min"], item["max"]
                if raw < low or raw > high:
                    clamps += 1
                effective[pid] = min(max(raw, low), high)
            if effective["tc_feedback"] > 0.95 + 1e-6:
                fail("MAC-004", f"{macro} sweep exceeded tc_feedback 0.95")
            worst_clamps = max(worst_clamps, clamps)
    if worst_clamps > 3:
        fail("MAC-006", f"{worst_clamps} simultaneous macro clamps exceed the warning threshold")
    return worst_clamps


def validate_no_audio(bank_path: Path) -> None:
    root = bank_path.parent
    for path in root.rglob("*"):
        if path.is_file() and path.suffix.lower() in AUDIO_EXTENSIONS:
            fail("SCH-014", f"audio/sample asset is not allowed: {path.relative_to(root)}")


def sha256(path: Path) -> str:
    return "sha256:" + hashlib.sha256(path.read_bytes()).hexdigest()


def main(argv: list[str]) -> int:
    here = Path(__file__).resolve().parent
    plugin = here.parent
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bank", type=Path, default=here / "presets.json")
    parser.add_argument("--params", type=Path, default=plugin / "src" / "params.rs")
    parser.add_argument("--manifest", type=Path, default=None)
    parser.add_argument("--report", type=Path, default=None)
    parser.add_argument("--render-dir", type=Path, default=None)
    args = parser.parse_args(argv)

    try:
        specs, order = parse_manifest(args.params)
        bank = load_bank(args.bank)
        presets = validate_schema(bank)
        result = validate_presets(presets, specs, order)
        validate_no_audio(args.bank)

        report = {
            "status": "ok",
            "bank_hash": sha256(args.bank),
            "manifest_hash": sha256(args.params),
            "coverage": {
                "ids": len(order),
                "groups": {},
                "presets": len(presets),
                "sound_design": len(presets) - 1,
            },
            "presets": [
                {
                    "name": preset["name"],
                    "category": preset["category"],
                    "tags": preset["tags"],
                    "values": len(preset["values"]),
                    "macro_clamps": result["clamps"][preset["name"]],
                }
                for preset in presets
            ],
            "renders": [],
            "errors": [],
            "warnings": [],
        }
        for pid in order:
            group = specs[pid]["group"]
            report["coverage"]["groups"][group] = report["coverage"]["groups"].get(group, 0) + 1

        if args.manifest is not None:
            if not args.manifest.exists():
                raise SystemExit(f"manifest not found: {args.manifest}")
            report["manifest_hash"] = sha256(args.manifest)

        if args.report is not None:
            args.report.parent.mkdir(parents=True, exist_ok=True)
            args.report.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")

        print(
            f"OK: {len(presets)} presets (Init + 10), "
            f"{len(order)} IDs each, {len(CATEGORIES)} categories, no audio assets"
        )
        return 0
    except ValidationError as error:
        print(f"INVALID: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

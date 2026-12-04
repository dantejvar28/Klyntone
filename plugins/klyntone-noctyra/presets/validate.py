#!/usr/bin/env python3
"""Validate Klyntone NOCTYRA presets against the stable Rust parameter map.

The script parses `src/lib.rs` (never hardcodes the parameter list) and checks:

  * every value key is a real, stable parameter ID;
  * every preset carries the full 132-parameter set (59 global +
    oversample + 34 Layer I + 38 Layer II);
  * values are inside the ranges declared in `NoctyraParams::default()`;
  * integers and booleans have the right JSON type;
  * Layer II is silent in single presets and audible in dual/split presets;
  * arp latch and reverb on/off are coherent with their mix;
  * unison, LPF slope, LFO, saturation/distortion, EQ and width are coherent;
  * the 10-preset cinematic pack exists and `Atomic Brass` meets its design
    contract (5 voices, 12-18 cents, 24 dB LPF, slow envelopes, hall reverb);
  * names are unique and free of third-party/film references;
  * categories are valid and balanced (>= 10 Pad, 8 Brass, 5 Strings,
    4 Keys, 4 Lead, 6 Arp, 6 FX);
  * the bank has exactly 50 presets and no preset duplicates another;
  * no audio or sample files slipped into `presets/`.

Usage:
    python3 presets/validate.py
    python3 presets/validate.py --json path/to/presets.json
"""

from __future__ import annotations

import argparse
import json
import math
import re
import sys
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
DEFAULT_PRESETS = HERE / "presets.json"
LIB_RS = HERE.parent / "src" / "lib.rs"

SCHEMA = "klyntone.noctyra.presets"
SCHEMA_VERSION = 4
EXPECTED_PARAM_COUNT = 132
EXPECTED_PRESETS = 50
CATEGORIES = ["Pad", "Brass", "Strings", "Keys", "Lead", "Arp", "FX"]
MIN_PER_CATEGORY = {
    "Pad": 10,
    "Brass": 8,
    "Strings": 5,
    "Keys": 4,
    "Lead": 4,
    "Arp": 6,
    "FX": 6,
}
MIN_PRESETS = EXPECTED_PRESETS
MAX_PRESETS = EXPECTED_PRESETS
AUDIO_SUFFIXES = {".wav", ".wave", ".aif", ".aiff", ".flac", ".mp3", ".ogg", ".opus", ".mid", ".midi", ".sf2", ".sfz"}

# The v0.5 cinematic pack: original names, no film or brand references.
CINEMATIC_PACK = {
    "Atomic Brass": "Brass",
    "Basalt Brass": "Brass",
    "Carbon Fanfare": "Brass",
    "Iron Crown": "Brass",
    "Aether Bloom": "Pad",
    "Obsidian Choir": "Pad",
    "Meridian Dust": "Pad",
    "Slow Orbit": "Pad",
    "Signal Ash": "FX",
    "Terminal Glow": "FX",
}

# Originality guard: these strings must not appear in preset names.
FORBIDDEN_NAME_PARTS = [
    "blade runner",
    "tears in rain",
    "cs-80",
    "cs80",
    "yamaha",
    "arturia",
    "vangelis",
    "deckard",
    "tyrell",
    "replicant",
    "spinner",
    "star wars",
    "jedi",
    "sith",
    "mandalorian",
    "dune",
    "arrakis",
    "interstellar",
    "inception",
    "tenet",
    "oppenheimer",
    "hans zimmer",
    "john williams",
    "tron",
    "stranger things",
    "halo",
]


class ValidationError(Exception):
    pass


# ---------------------------------------------------------------------------
# Rust parsing
# ---------------------------------------------------------------------------


def _balanced_slice(text: str, open_index: int) -> str:
    """Return the contents between `text[open_index]` and its matching brace."""
    assert text[open_index] == "{"
    depth = 0
    in_string = False
    escaped = False
    for i in range(open_index, len(text)):
        ch = text[i]
        if in_string:
            if escaped:
                escaped = False
            elif ch == "\\":
                escaped = True
            elif ch == '"':
                in_string = False
            continue
        if ch == '"':
            in_string = True
        elif ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
            if depth == 0:
                return text[open_index + 1 : i]
    raise ValidationError("unbalanced braces in lib.rs")


def _split_top_level(text: str) -> list[str]:
    parts: list[str] = []
    depth = 0
    in_string = False
    escaped = False
    start = 0
    for i, ch in enumerate(text):
        if in_string:
            if escaped:
                escaped = False
            elif ch == "\\":
                escaped = True
            elif ch == '"':
                in_string = False
            continue
        if ch == '"':
            in_string = True
        elif ch in "({[":
            depth += 1
        elif ch in ")}]":
            depth -= 1
        elif ch == "," and depth == 0:
            parts.append(text[start:i])
            start = i + 1
    tail = text[start:]
    if tail.strip():
        parts.append(tail)
    return parts


def parse_parameter_ids(source: str) -> dict[str, tuple[str, str]]:
    """Map stable ID -> (Rust field, Rust type) from the #[id = ...] attributes."""
    pairs = re.findall(
        r'#\[id\s*=\s*"([^"]+)"\]\s*\n\s*pub\s+(\w+)\s*:\s*(\w+)',
        source,
    )
    if not pairs:
        raise ValidationError("could not parse any #[id = ...] parameters from lib.rs")
    params: dict[str, tuple[str, str]] = {}
    for pid, field, typ in pairs:
        if pid in params:
            raise ValidationError(f"duplicate parameter ID in lib.rs: {pid}")
        params[pid] = (field, typ)
    return params


def _parse_expr(expr: str) -> dict:
    e = re.sub(r"\s+", " ", expr).strip()
    e = re.sub(r"(?<=\d)_(?=\d)", "", e)

    def fnum(pattern: str) -> list[float] | None:
        m = re.search(pattern, e)
        return [float(x) for x in m.groups()] if m else None

    m = re.search(r'\bunit_param\("[^"]*", (-?[\d.]+), (-?[\d.]+), (-?[\d.]+)\)', e)
    if m:
        default, lo, hi = (float(x) for x in m.groups())
        return {"kind": "float", "min": lo, "max": hi, "default": default}

    m = re.search(r'\bpercent_param\("[^"]*", (-?[\d.]+)\)', e)
    if m:
        return {"kind": "float", "min": 0.0, "max": 1.0, "default": float(m.group(1))}

    m = re.search(r'\bbipolar_param\("[^"]*", (-?[\d.]+)\)', e)
    if m:
        return {"kind": "float", "min": -1.0, "max": 1.0, "default": float(m.group(1))}

    m = re.search(r'\beq_db_param\("[^"]*", (-?[\d.]+)\)', e)
    if m:
        return {"kind": "float", "min": -12.0, "max": 12.0, "default": float(m.group(1))}

    m = re.search(r'\btime_param\("[^"]*", (-?[\d.]+), (-?[\d.]+)\)', e)
    if m:
        default, hi = (float(x) for x in m.groups())
        return {"kind": "float", "min": 0.0, "max": hi, "default": default}

    m = re.search(r'\bfreq_param\("[^"]*", (-?[\d.]+), (-?[\d.]+), (-?[\d.]+)\)', e)
    if m:
        default, lo, hi = (float(x) for x in m.groups())
        return {"kind": "float", "min": lo, "max": hi, "default": default}

    m = re.search(r'\bint_param\("[^"]*", (-?\d+), (-?\d+), (-?\d+)\)', e)
    if m:
        default, lo, hi = (int(x) for x in m.groups())
        return {"kind": "int", "min": lo, "max": hi, "default": default}

    m = re.search(r'\bbool_param\("[^"]*", (true|false)\)', e)
    if m:
        return {"kind": "bool", "default": m.group(1) == "true"}

    if re.fullmatch(r"arp_mode_param\(\)", e):
        return {"kind": "int", "min": 0, "max": 5, "default": 0}

    if re.fullmatch(r"arp_rate_param\(\)", e):
        return {"kind": "int", "min": 0, "max": 5, "default": 1}

    if re.fullmatch(r"reverb_mode_param\(\)", e):
        return {"kind": "int", "min": 0, "max": 2, "default": 0}

    if re.fullmatch(r"lpf_slope_param\(\)", e):
        return {"kind": "int", "min": 12, "max": 24, "default": 12}

    if re.fullmatch(r"lfo_shape_param\(\)", e):
        return {"kind": "int", "min": 0, "max": 2, "default": 0}

    m = re.search(
        r'\bFloatParam::new\(\s*"[^"]*", (-?[\d.]+), FloatRange::Linear '
        r"\{ min: (-?[\d.]+), max: (-?[\d.]+),? \},? \)",
        e,
    )
    if m:
        default, lo, hi = (float(x) for x in m.groups())
        return {"kind": "float", "min": lo, "max": hi, "default": default}

    raise ValidationError(f"unsupported parameter expression: {e[:120]}")


def parse_parameter_specs(source: str, ids: dict[str, tuple[str, str]]) -> dict[str, dict]:
    """Parse the Default impl and attach a range/type spec to every stable ID."""
    impl_start = source.find("impl Default for NoctyraParams")
    if impl_start < 0:
        raise ValidationError("could not find `impl Default for NoctyraParams` in lib.rs")
    fn_self = source.find("Self {", impl_start)
    if fn_self < 0:
        raise ValidationError("could not find the Default return type")
    self_brace = source.find("Self {", fn_self + 1)
    if self_brace < 0:
        raise ValidationError("could not find the `Self {` struct literal in the Default impl")
    body = _balanced_slice(source, source.index("{", self_brace))

    by_field: dict[str, dict] = {}
    for entry in _split_top_level(body):
        if not entry.strip():
            continue
        m = re.match(r"\s*(\w+)\s*:\s*(.+?)\s*$", entry, re.S)
        if not m:
            raise ValidationError(f"could not parse Default field entry: {entry[:80]}")
        field, expr = m.groups()
        by_field[field] = _parse_expr(expr)

    specs: dict[str, dict] = {}
    for pid, (field, typ) in ids.items():
        if field not in by_field:
            raise ValidationError(f"parameter `{pid}` (field `{field}`) has no default")
        spec = dict(by_field[field])
        spec["field"] = field
        spec["rust_type"] = typ
        specs[pid] = spec

    unknown_fields = set(by_field) - {f for f, _ in ids.values()}
    if unknown_fields:
        raise ValidationError(f"Default impl fields without #[id]: {sorted(unknown_fields)}")
    return specs


# ---------------------------------------------------------------------------
# Preset validation
# ---------------------------------------------------------------------------


def fail(errors: list[str], message: str) -> None:
    errors.append(message)


def _no_duplicate_keys(pairs):
    out = {}
    for key, value in pairs:
        if key in out:
            raise ValidationError(f"duplicate JSON key: {key}")
        out[key] = value
    return out


def _reject_constant(token: str):
    raise ValidationError(f"non-finite number in JSON: {token}")


def load_json(path: Path):
    try:
        with path.open("r", encoding="utf-8") as handle:
            return json.load(
                handle,
                object_pairs_hook=_no_duplicate_keys,
                parse_constant=_reject_constant,
            )
    except FileNotFoundError:
        raise ValidationError(f"preset file not found: {path}")
    except json.JSONDecodeError as exc:
        raise ValidationError(f"invalid JSON in {path}: {exc}")


def validate(doc, specs: dict[str, dict], presets_dir: Path) -> tuple[list[str], dict]:
    errors: list[str] = []
    warnings: list[str] = []

    if not isinstance(doc, dict):
        raise ValidationError("top-level JSON must be an object")
    if doc.get("schema") != SCHEMA:
        fail(errors, f"schema must be {SCHEMA!r}, got {doc.get('schema')!r}")
    if doc.get("version") != SCHEMA_VERSION:
        fail(errors, f"version must be {SCHEMA_VERSION}, got {doc.get('version')!r}")
    if doc.get("value_format") != "native":
        fail(errors, "value_format must be 'native'")

    engine = doc.get("engine")
    if not isinstance(engine, str) or "0.5.0" not in engine or "132" not in engine:
        fail(errors, f"engine must reference NOCTYRA 0.5.0 and 132 parameters, got {engine!r}")

    categories = doc.get("categories")
    if categories != CATEGORIES:
        fail(errors, f"categories must be exactly {CATEGORIES}, got {categories!r}")

    presets = doc.get("presets")
    if not isinstance(presets, list):
        raise ValidationError("`presets` must be an array")

    count = len(presets)
    if MIN_PRESETS == MAX_PRESETS:
        if count != MIN_PRESETS:
            fail(errors, f"expected exactly {MIN_PRESETS} presets, found {count}")
    elif not MIN_PRESETS <= count <= MAX_PRESETS:
        fail(errors, f"expected {MIN_PRESETS}-{MAX_PRESETS} presets, found {count}")

    expected_ids = set(specs)
    seen_names: dict[str, int] = {}
    seen_values: dict[str, str] = {}
    category_counts: Counter[str] = Counter()
    layer_mode_counts: Counter[int] = Counter()
    arp_on_count = 0
    reverb_on_count = 0
    multi_unison_count = 0
    lpf24_count = 0
    saturation_count = 0
    distortion_count = 0
    eq_shaped_count = 0
    wide_count = 0

    for index, preset in enumerate(presets):
        label = f"presets[{index}]"
        if not isinstance(preset, dict):
            fail(errors, f"{label}: must be an object")
            continue

        name = preset.get("name")
        if not isinstance(name, str) or not name.strip():
            fail(errors, f"{label}: missing/empty name")
            name = f"<preset {index}>"
        else:
            name = name.strip()
            key = name.casefold()
            if key in seen_names:
                fail(errors, f"duplicate preset name {name!r} (index {seen_names[key]} and {index})")
            else:
                seen_names[key] = index
            lowered = name.casefold()
            for part in FORBIDDEN_NAME_PARTS:
                if part in lowered:
                    fail(errors, f"{label} ({name}): name contains forbidden reference {part!r}")

        category = preset.get("category")
        if category not in CATEGORIES:
            fail(errors, f"{label} ({name}): invalid category {category!r}")
        else:
            category_counts[category] += 1

        description = preset.get("description")
        if not isinstance(description, str) or len(description.strip()) < 20:
            fail(errors, f"{label} ({name}): description must be a meaningful string")

        tags = preset.get("tags")
        if not isinstance(tags, list) or not tags:
            fail(errors, f"{label} ({name}): tags must be a non-empty array")
        else:
            clean_tags = [t.strip() for t in tags if isinstance(t, str) and t.strip()]
            if len(clean_tags) != len(tags):
                fail(errors, f"{label} ({name}): tags must all be non-empty strings")
            if len({t.casefold() for t in clean_tags}) != len(clean_tags):
                fail(errors, f"{label} ({name}): duplicate tags")
            if not 2 <= len(clean_tags) <= 8:
                fail(errors, f"{label} ({name}): use 2-8 tags, found {len(clean_tags)}")

        values = preset.get("values")
        if not isinstance(values, dict) or not values:
            fail(errors, f"{label} ({name}): values must be a non-empty object")
            continue

        unknown = sorted(set(values) - expected_ids)
        missing = sorted(expected_ids - set(values))
        if unknown:
            fail(errors, f"{label} ({name}): unknown parameter IDs: {unknown}")
        if missing:
            fail(errors, f"{label} ({name}): missing parameter IDs: {missing}")
        if not unknown and not missing:
            signature = json.dumps(values, sort_keys=True)
            if signature in seen_values:
                fail(
                    errors,
                    f"{label} ({name}): identical values to preset {seen_values[signature]!r}",
                )
            else:
                seen_values[signature] = name

        for pid, value in values.items():
            spec = specs.get(pid)
            if spec is None:
                continue
            kind = spec["kind"]
            if kind == "bool":
                if not isinstance(value, bool):
                    fail(errors, f"{label} ({name}): `{pid}` must be a JSON boolean")
                continue
            if kind == "int":
                if isinstance(value, bool) or not isinstance(value, int):
                    fail(errors, f"{label} ({name}): `{pid}` must be a JSON integer")
                    continue
            else:
                if isinstance(value, bool) or not isinstance(value, (int, float)):
                    fail(errors, f"{label} ({name}): `{pid}` must be a number")
                    continue
                if not math.isfinite(float(value)):
                    fail(errors, f"{label} ({name}): `{pid}` is not finite")
                    continue
            if not spec["min"] <= float(value) <= spec["max"]:
                fail(
                    errors,
                    f"{label} ({name}): `{pid}`={value} outside "
                    f"[{spec['min']}, {spec['max']}]",
                )

        # Layer II consistency: single patches leave it silent; dual/split
        # patches must actually produce sound from the independent layer.
        if not unknown and not missing:
            try:
                mode = values["layer_mode"]
                if mode in (0, 1, 2):
                    layer_mode_counts[mode] += 1
                if mode == 0:
                    layer2_active = (
                        values["l2_vco_a_on"] is True
                        or values["l2_vco_b_on"] is True
                        or float(values["l2_sub_level"]) > 0.0
                        or float(values["l2_noise_level"]) > 0.0
                        or float(values["l2_ring_level"]) > 0.0
                    )
                    if layer2_active:
                        fail(
                            errors,
                            f"{label} ({name}): layer_mode 0 requires a silent Layer II "
                            "(oscillators off and all Layer II mixer levels at 0)",
                        )
                elif mode in (1, 2):
                    layer2_audible = (
                        (values["l2_vco_a_on"] is True and float(values["l2_vco_a_level"]) > 0.0)
                        or (values["l2_vco_b_on"] is True and float(values["l2_vco_b_level"]) > 0.0)
                        or float(values["l2_sub_level"]) > 0.0
                        or float(values["l2_noise_level"]) > 0.0
                        or (
                            float(values["l2_ring_level"]) > 0.0
                            and values["l2_vco_a_on"] is True
                            and values["l2_vco_b_on"] is True
                        )
                    )
                    if not layer2_audible:
                        fail(
                            errors,
                            f"{label} ({name}): layer_mode {mode} needs an audible Layer II "
                            "source (oscillator, sub or noise)",
                        )
                    if mode == 1 and not 0.0 < float(values["layer_balance"]) < 1.0:
                        fail(
                            errors,
                            f"{label} ({name}): dual mode needs layer_balance between 0 and 1 "
                            "so both layers are audible",
                        )
            except (KeyError, TypeError, ValueError):
                # Type/range errors are already reported above.
                pass

        # Arpeggiator / reverb coherence.
        if not unknown and not missing:
            try:
                arp_on = values["arp_on"] is True
                if arp_on:
                    arp_on_count += 1
                elif values["arp_latch"] is True:
                    fail(
                        errors,
                        f"{label} ({name}): arp_latch must be false when arp_on is false",
                    )

                reverb_on = values["reverb_on"] is True
                reverb_mix = float(values["reverb_mix"])
                if reverb_on:
                    reverb_on_count += 1
                    if reverb_mix <= 0.0:
                        fail(
                            errors,
                            f"{label} ({name}): reverb_on is true but reverb_mix is 0",
                        )
                    if reverb_mix > 0.7:
                        fail(
                            errors,
                            f"{label} ({name}): reverb_mix above 0.7 leaves no dry signal",
                        )
                    if float(values["reverb_width"]) <= 0.0:
                        fail(
                            errors,
                            f"{label} ({name}): reverb_on needs reverb_width > 0",
                        )
                    if int(values["reverb_mode"]) == 1 and float(values["reverb_decay"]) < 1.0:
                        fail(
                            errors,
                            f"{label} ({name}): Hall reverb needs reverb_decay >= 1 s",
                        )
                elif reverb_mix != 0.0:
                    fail(
                        errors,
                        f"{label} ({name}): reverb_on is false but reverb_mix is not 0",
                    )
            except (KeyError, TypeError, ValueError):
                # Type/range errors are already reported above.
                pass

        # v0.5 unison, filter, modulation and tone-chain coherence.
        if not unknown and not missing:
            try:
                voices = int(values["unison_voices"])
                detune = float(values["unison_detune"])
                spread = float(values["unison_spread"])
                if voices == 1:
                    if detune != 0.0 or spread != 0.0:
                        fail(
                            errors,
                            f"{label} ({name}): one unison voice requires "
                            "unison_detune=0 and unison_spread=0",
                        )
                else:
                    multi_unison_count += 1
                    if detune <= 0.0:
                        fail(
                            errors,
                            f"{label} ({name}): {voices} unison voices need unison_detune > 0",
                        )
                    if spread <= 0.0:
                        fail(
                            errors,
                            f"{label} ({name}): {voices} unison voices need unison_spread > 0",
                        )
                    if voices >= 4 and float(values["master_gain"]) > -8.0:
                        fail(
                            errors,
                            f"{label} ({name}): {voices} unison voices need master_gain <= -8 dB",
                        )

                slope = int(values["lpf_slope"])
                if slope not in (12, 24):
                    fail(
                        errors,
                        f"{label} ({name}): lpf_slope must be 12 or 24 dB/oct, got {slope}",
                    )
                elif slope == 24:
                    lpf24_count += 1

                sat = float(values["sat_amount"])
                dist = float(values["dist_amount"])
                if sat > 0.0:
                    saturation_count += 1
                if dist > 0.0:
                    distortion_count += 1
                    if int(values["oversample"]) < 2:
                        fail(
                            errors,
                            f"{label} ({name}): dist_amount > 0 requires oversample >= 2",
                        )
                if sat + dist > 0.9:
                    fail(
                        errors,
                        f"{label} ({name}): sat_amount + dist_amount must be <= 0.9",
                    )
                if any(
                    float(values[key]) != 0.0
                    for key in ("eq_low_db", "eq_mid_db", "eq_high_db")
                ):
                    eq_shaped_count += 1
                if float(values["stereo_width"]) > 1.25:
                    wide_count += 1

                if float(values["lfo_pitch_depth"]) > 0.0 and float(values["lfo_pitch_rate"]) > 12.0:
                    fail(
                        errors,
                        f"{label} ({name}): pitch LFO above 12 Hz is not a musical vibrato",
                    )
                if float(values["lfo_filter_depth"]) > 0.0 and float(values["lfo_filter_rate"]) > 12.0:
                    fail(
                        errors,
                        f"{label} ({name}): filter LFO above 12 Hz is not a musical sweep",
                    )
                if float(values["slow_mod_depth"]) > 0.0 and float(values["slow_mod_rate"]) > 1.0:
                    fail(
                        errors,
                        f"{label} ({name}): slow modulation should stay at or below 1 Hz",
                    )
            except (KeyError, TypeError, ValueError):
                # Type/range errors are already reported above.
                pass

    for category in CATEGORIES:
        minimum = MIN_PER_CATEGORY[category]
        if category_counts[category] < minimum:
            fail(
                errors,
                f"category {category!r} has {category_counts[category]} presets, minimum {minimum}",
            )

    # The v0.5 cinematic pack must be present with its declared categories.
    by_name = {preset.get("name"): preset for preset in presets if isinstance(preset, dict)}
    for pack_name, pack_category in CINEMATIC_PACK.items():
        preset = by_name.get(pack_name)
        if preset is None:
            fail(errors, f"missing cinematic preset {pack_name!r}")
        elif preset.get("category") != pack_category:
            fail(
                errors,
                f"cinematic preset {pack_name!r} must be {pack_category!r}, "
                f"got {preset.get('category')!r}",
            )

    # Design contract for the flagship preset.
    star = by_name.get("Atomic Brass")
    if star is not None:
        try:
            star_values = star["values"]

            def star_check(condition: bool, message: str) -> None:
                if not condition:
                    fail(errors, f"Atomic Brass: {message}")

            star_check(star.get("category") == "Brass", "category must be Brass")
            star_check(int(star_values["unison_voices"]) == 5, "unison_voices must be 5")
            star_check(
                12.0 <= float(star_values["unison_detune"]) <= 18.0,
                "unison_detune must stay between 12 and 18 cents",
            )
            star_check(
                float(star_values["unison_spread"]) >= 0.8,
                "unison_spread must be wide (>= 0.8)",
            )
            star_check(
                float(star_values["unison_phase"]) >= 0.8,
                "unison_phase must be near-random (>= 0.8)",
            )
            star_check(int(star_values["lpf_slope"]) == 24, "lpf_slope must be 24 dB/oct")
            star_check(
                1500.0 <= float(star_values["lpf_cutoff"]) <= 4500.0,
                "lpf_cutoff must be moderately closed (1.5-4.5 kHz)",
            )
            star_check(
                int(star_values["vco_a_wave"]) == 0 and int(star_values["vco_b_wave"]) == 3,
                "oscillators must be saw + triangle",
            )
            star_check(
                800.0 <= float(star_values["aenv_a"]) <= 1500.0,
                "amp attack must be 0.8-1.5 s",
            )
            star_check(
                3000.0 <= float(star_values["aenv_r"]) <= 6000.0,
                "amp release must be 3-6 s",
            )
            star_check(
                800.0 <= float(star_values["fenv_a"]) <= 3000.0,
                "filter attack must be slow (0.8-3 s)",
            )
            star_check(
                0.2 <= float(star_values["sat_amount"]) <= 0.6,
                "saturation must be moderate (0.2-0.6)",
            )
            star_check(
                0.05 <= float(star_values["dist_amount"]) <= 0.25,
                "distortion must be soft (0.05-0.25)",
            )
            star_check(
                star_values["reverb_on"] is True and int(star_values["reverb_mode"]) == 1,
                "reverb must be Hall",
            )
            star_check(
                float(star_values["reverb_mix"]) >= 0.3
                and float(star_values["reverb_size"]) >= 0.8
                and float(star_values["reverb_width"]) >= 0.8,
                "Hall must be wide and audible (mix >= 0.3, size/width >= 0.8)",
            )
            star_check(float(star_values["chorus_mix"]) > 0.0, "chorus must be audible")
            star_check(
                any(
                    float(star_values[key]) != 0.0
                    for key in ("eq_low_db", "eq_mid_db", "eq_high_db")
                ),
                "at least one EQ band must be active",
            )
            star_check(
                float(star_values["slow_mod_depth"]) > 0.0
                and (
                    float(star_values["random_pitch"]) > 0.0
                    or float(star_values["random_filter"]) > 0.0
                ),
                "slow modulation and per-note random must be present",
            )
        except (KeyError, TypeError, ValueError):
            # Missing/wrong types are already reported in the main loop.
            pass

    # No audio assets belong in this directory.
    for path in sorted(presets_dir.rglob("*")):
        if path.is_file() and path.suffix.casefold() in AUDIO_SUFFIXES:
            fail(errors, f"audio/sample file not allowed in presets/: {path.name}")

    summary = {
        "count": count,
        "categories": dict(category_counts),
        "layer_modes": dict(layer_mode_counts),
        "arp_on": arp_on_count,
        "reverb_on": reverb_on_count,
        "multi_unison": multi_unison_count,
        "lpf_24": lpf24_count,
        "saturation": saturation_count,
        "distortion": distortion_count,
        "eq_shaped": eq_shaped_count,
        "wide": wide_count,
        "parameters": len(specs),
        "warnings": warnings,
    }
    return errors, summary


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--json",
        type=Path,
        default=DEFAULT_PRESETS,
        help=f"preset bank to validate (default: {DEFAULT_PRESETS})",
    )
    parser.add_argument("--lib", type=Path, default=LIB_RS, help="path to src/lib.rs")
    args = parser.parse_args()

    try:
        if not args.lib.is_file():
            raise ValidationError(f"lib.rs not found: {args.lib}")
        source = args.lib.read_text(encoding="utf-8")
        ids = parse_parameter_ids(source)
        specs = parse_parameter_specs(source, ids)
        if len(specs) != EXPECTED_PARAM_COUNT:
            raise ValidationError(
                f"expected {EXPECTED_PARAM_COUNT} stable parameters in lib.rs, "
                f"parsed {len(specs)}"
            )
        doc = load_json(args.json)
        errors, summary = validate(doc, specs, HERE)
    except ValidationError as exc:
        print(f"FAIL: {exc}", file=sys.stderr)
        return 1

    if errors:
        print(f"FAIL: {len(errors)} validation error(s)", file=sys.stderr)
        for error in errors:
            print(f"  - {error}", file=sys.stderr)
        return 1

    print("OK: Klyntone NOCTYRA presets are valid")
    print(f"  file       : {args.json}")
    print(f"  schema     : {SCHEMA} v{SCHEMA_VERSION}")
    print(f"  presets    : {summary['count']} (exactly {EXPECTED_PRESETS} required)")
    print(f"  parameters : {summary['parameters']} stable IDs, complete in every preset")
    modes = summary["layer_modes"]
    print(
        f"  layers     : {modes.get(0, 0)} single, "
        f"{modes.get(1, 0)} dual, {modes.get(2, 0)} split"
    )
    print(f"  arp on     : {summary['arp_on']} presets")
    print(f"  reverb on  : {summary['reverb_on']} presets")
    print(f"  unison     : {summary['multi_unison']} multi-voice presets")
    print(f"  LPF 24 dB  : {summary['lpf_24']} presets")
    print(f"  drive      : {summary['saturation']} saturated, {summary['distortion']} distorted")
    print(f"  tone       : {summary['eq_shaped']} EQ-shaped, {summary['wide']} wide")
    for category in CATEGORIES:
        print(f"  {category:<10} : {summary['categories'][category]}")
    print("  cinematic  : 10 presets, Atomic Brass contract satisfied")
    print("  assets     : no audio/sample files")
    return 0


if __name__ == "__main__":
    sys.exit(main())

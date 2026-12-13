//! MIDI clip and note editing + transformation tools.

use std::collections::HashSet;

use klyntone_core::{ClipId, MidiClip, MidiNote, MidiNoteId, Project, TrackId, TrackKind};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::context::ToolContext;
use crate::error::{ToolError, ToolResult};
use crate::helpers::{
    ensure_track_exists, parse_args, parse_clip_id, parse_note_id, parse_track_id,
    resolve_optional_duration_samples, resolve_optional_start_samples, samples_to_beats,
    validate_non_empty_name,
};
use crate::registry::ToolRegistry;

pub fn register(registry: &mut ToolRegistry) {
    registry.register_fn(
        "midi_clip_create",
        "Create a MIDI clip on an instrument track, optionally populated with notes.",
        json!({
            "type": "object",
            "properties": {
                "track_id": { "type": "string" },
                "name": { "type": "string", "description": "Clip name (default: 'MIDI Clip')." },
                "start_beats": { "type": "number", "minimum": 0.0 },
                "start_bars": { "type": "number", "minimum": 0.0 },
                "start_samples": { "type": "integer", "minimum": 0 },
                "duration_beats": { "type": "number", "exclusiveMinimum": 0.0 },
                "duration_bars": { "type": "number", "exclusiveMinimum": 0.0 },
                "duration_samples": { "type": "integer", "minimum": 1 },
                "notes": {
                    "type": "array",
                    "items": note_input_schema()
                }
            },
            "required": ["track_id"],
            "additionalProperties": false
        }),
        true,
        midi_clip_create,
    );

    registry.register_fn(
        "midi_clip_move",
        "Move a MIDI clip to a new timeline start position (in beats, bars, or samples).",
        json!({
            "type": "object",
            "properties": {
                "track_id": { "type": "string" },
                "clip_id": { "type": "string" },
                "start_beats": { "type": "number", "minimum": 0.0 },
                "start_bars": { "type": "number", "minimum": 0.0 },
                "start_samples": { "type": "integer", "minimum": 0 }
            },
            "required": ["track_id", "clip_id"],
            "additionalProperties": false
        }),
        true,
        midi_clip_move,
    );

    registry.register_fn(
        "midi_clip_resize",
        "Resize or trim a MIDI clip by duration or explicit start/end bounds.",
        json!({
            "type": "object",
            "properties": {
                "track_id": { "type": "string" },
                "clip_id": { "type": "string" },
                "duration_beats": { "type": "number", "exclusiveMinimum": 0.0 },
                "duration_bars": { "type": "number", "exclusiveMinimum": 0.0 },
                "duration_samples": { "type": "integer", "minimum": 1 },
                "new_start_samples": { "type": "integer", "minimum": 0 },
                "new_end_samples": { "type": "integer", "minimum": 1 }
            },
            "required": ["track_id", "clip_id"],
            "additionalProperties": false
        }),
        true,
        midi_clip_resize,
    );

    registry.register_fn(
        "midi_clip_delete",
        "Delete a MIDI clip from a track.",
        json!({
            "type": "object",
            "properties": {
                "track_id": { "type": "string" },
                "clip_id": { "type": "string" }
            },
            "required": ["track_id", "clip_id"],
            "additionalProperties": false
        }),
        true,
        midi_clip_delete,
    );

    registry.register_fn(
        "midi_notes_get",
        "Read all MIDI notes in a MIDI clip.",
        json!({
            "type": "object",
            "properties": {
                "track_id": { "type": "string" },
                "clip_id": { "type": "string" }
            },
            "required": ["track_id", "clip_id"],
            "additionalProperties": false
        }),
        false,
        midi_notes_get,
    );

    registry.register_fn(
        "midi_notes_set",
        "Replace all MIDI notes in a clip with a new batch of notes.",
        json!({
            "type": "object",
            "properties": {
                "track_id": { "type": "string" },
                "clip_id": { "type": "string" },
                "notes": {
                    "type": "array",
                    "items": note_input_schema()
                }
            },
            "required": ["track_id", "clip_id", "notes"],
            "additionalProperties": false
        }),
        true,
        midi_notes_set,
    );

    registry.register_fn(
        "midi_notes_add",
        "Add a batch of MIDI notes to an existing MIDI clip.",
        json!({
            "type": "object",
            "properties": {
                "track_id": { "type": "string" },
                "clip_id": { "type": "string" },
                "notes": {
                    "type": "array",
                    "minItems": 1,
                    "items": note_input_schema()
                }
            },
            "required": ["track_id", "clip_id", "notes"],
            "additionalProperties": false
        }),
        true,
        midi_notes_add,
    );

    registry.register_fn(
        "midi_notes_remove",
        "Remove MIDI notes by explicit note_ids or by pitch / beat range filter.",
        json!({
            "type": "object",
            "properties": {
                "track_id": { "type": "string" },
                "clip_id": { "type": "string" },
                "note_ids": { "type": "array", "items": { "type": "string" } },
                "pitch": { "type": "integer", "minimum": 0, "maximum": 127 },
                "start_beat": { "type": "number", "minimum": 0.0 },
                "end_beat": { "type": "number", "minimum": 0.0 }
            },
            "required": ["track_id", "clip_id"],
            "additionalProperties": false
        }),
        true,
        midi_notes_remove,
    );

    registry.register_fn(
        "midi_transform",
        "Transform MIDI notes in a clip: quantize (with strength & swing), humanize (timing & velocity), transpose, and/or snap to musical scale.",
        json!({
            "type": "object",
            "properties": {
                "track_id": { "type": "string" },
                "clip_id": { "type": "string" },
                "note_ids": { "type": "array", "items": { "type": "string" }, "description": "Optional subset of note IDs; transforms all notes if omitted." },
                "transpose_semitones": { "type": "integer", "minimum": -127, "maximum": 127 },
                "quantize": {
                    "type": "object",
                    "properties": {
                        "grid_beats": { "type": "number", "exclusiveMinimum": 0.0 },
                        "strength": { "type": "number", "minimum": 0.0, "maximum": 1.0 },
                        "swing": { "type": "number", "minimum": 0.0, "maximum": 1.0 },
                        "quantize_duration": { "type": "boolean" }
                    },
                    "required": ["grid_beats"],
                    "additionalProperties": false
                },
                "scale_snap": {
                    "type": "object",
                    "properties": {
                        "root": { "description": "Root pitch class: note name ('C', 'F#', 'Bb', ...) or integer 0..11." },
                        "scale": {
                            "type": "string",
                            "enum": [
                                "major", "minor", "natural_minor", "harmonic_minor", "melodic_minor",
                                "dorian", "phrygian", "lydian", "mixolydian", "locrian",
                                "pentatonic_major", "pentatonic_minor", "blues", "whole_tone", "chromatic"
                            ]
                        },
                        "direction": { "type": "string", "enum": ["nearest", "up", "down"] }
                    },
                    "required": ["root", "scale"],
                    "additionalProperties": false
                },
                "humanize": {
                    "type": "object",
                    "properties": {
                        "timing_beats": { "type": "number", "minimum": 0.0, "maximum": 2.0 },
                        "velocity": { "type": "integer", "minimum": 0, "maximum": 64 },
                        "seed": { "type": "integer", "minimum": 0 }
                    },
                    "additionalProperties": false
                }
            },
            "required": ["track_id", "clip_id"],
            "additionalProperties": false
        }),
        true,
        midi_transform,
    );
}

fn note_input_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "pitch": { "type": "integer", "minimum": 0, "maximum": 127 },
            "velocity": { "type": "integer", "minimum": 1, "maximum": 127, "description": "Default: 100." },
            "start_beats": { "type": "number", "minimum": 0.0 },
            "duration_beats": { "type": "number", "exclusiveMinimum": 0.0 }
        },
        "required": ["pitch", "start_beats", "duration_beats"],
        "additionalProperties": false
    })
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct NoteInput {
    pitch: u8,
    velocity: Option<u8>,
    start_beats: f64,
    duration_beats: f64,
}

fn build_midi_note(input: &NoteInput, index: usize) -> ToolResult<MidiNote> {
    if input.pitch > 127 {
        return Err(ToolError::Validation(format!(
            "notes[{index}].pitch must be in 0..=127, got {}",
            input.pitch
        )));
    }
    let velocity = input.velocity.unwrap_or(100);
    if velocity == 0 || velocity > 127 {
        return Err(ToolError::Validation(format!(
            "notes[{index}].velocity must be in 1..=127, got {velocity}"
        )));
    }
    if !input.start_beats.is_finite() || input.start_beats < 0.0 {
        return Err(ToolError::Validation(format!(
            "notes[{index}].start_beats must be finite and >= 0.0, got {}",
            input.start_beats
        )));
    }
    if !input.duration_beats.is_finite() || input.duration_beats <= 0.0 {
        return Err(ToolError::Validation(format!(
            "notes[{index}].duration_beats must be finite and > 0.0, got {}",
            input.duration_beats
        )));
    }
    Ok(MidiNote::new(
        input.pitch,
        velocity,
        input.start_beats,
        input.duration_beats,
    ))
}

fn sort_notes(notes: &mut [MidiNote]) {
    notes.sort_by(|a, b| {
        a.start_beats
            .total_cmp(&b.start_beats)
            .then_with(|| a.pitch.cmp(&b.pitch))
    });
}

fn note_json(note: &MidiNote) -> Value {
    json!({
        "id": note.id.to_string(),
        "pitch": note.pitch,
        "velocity": note.velocity,
        "start_beats": note.start_beats,
        "duration_beats": note.duration_beats,
    })
}

fn midi_clip_json(project: &Project, track_id: TrackId, clip: &MidiClip) -> Value {
    json!({
        "clip_id": clip.id.to_string(),
        "track_id": track_id.to_string(),
        "name": clip.name,
        "start_samples": clip.start,
        "duration_samples": clip.duration,
        "start_beats": samples_to_beats(clip.start, project),
        "duration_beats": samples_to_beats(clip.duration, project),
        "note_count": clip.notes.len(),
    })
}

fn ensure_midi_clip(
    project: &Project,
    track_id: TrackId,
    clip_id: ClipId,
) -> ToolResult<&MidiClip> {
    ensure_track_exists(project, track_id)?;
    project
        .midi_clip(track_id, clip_id)
        .ok_or_else(|| ToolError::NotFound(format!("midi clip {clip_id} on track {track_id}")))
}

fn midi_clip_create(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_id: String,
        name: Option<String>,
        start_beats: Option<f64>,
        start_bars: Option<f64>,
        start_samples: Option<i64>,
        duration_beats: Option<f64>,
        duration_bars: Option<f64>,
        duration_samples: Option<i64>,
        notes: Option<Vec<NoteInput>>,
    }

    let args: Args = parse_args(args)?;
    let track_id = parse_track_id(&args.track_id)?;
    let track = ensure_track_exists(ctx.project(), track_id)?;
    if track.kind != TrackKind::Instrument {
        return Err(ToolError::Validation(format!(
            "track {} ({}) has kind {:?}; MIDI clips require an instrument track",
            track.name, track_id, track.kind
        )));
    }

    let name = match args.name {
        Some(ref raw) => validate_non_empty_name(raw, "name")?.to_string(),
        None => "MIDI Clip".to_string(),
    };
    let start_samples = resolve_optional_start_samples(
        args.start_samples,
        args.start_beats,
        args.start_bars,
        ctx.project(),
    )?
    .unwrap_or(0);
    let default_bar_beats = f64::from(ctx.project().tempo.time_sig_num.max(1));
    let duration_samples = resolve_optional_duration_samples(
        args.duration_samples,
        args.duration_beats,
        args.duration_bars,
        ctx.project(),
    )?
    .unwrap_or_else(|| {
        crate::helpers::beats_to_samples(default_bar_beats, ctx.project())
            .unwrap_or(48_000)
            .max(1)
    });

    let mut notes = Vec::new();
    if let Some(ref raw_notes) = args.notes {
        notes.reserve(raw_notes.len());
        for (idx, item) in raw_notes.iter().enumerate() {
            notes.push(build_midi_note(item, idx)?);
        }
        sort_notes(&mut notes);
    }

    let mut clip = MidiClip::new(name, start_samples, duration_samples);
    clip.notes = notes;
    let clip_id = clip.id;

    ctx.history.edit("Create MIDI clip", |project| {
        project.add_midi_clip(track_id, clip)?;
        Ok(())
    })?;

    let created = ctx
        .project()
        .midi_clip(track_id, clip_id)
        .expect("created clip");
    Ok(midi_clip_json(ctx.project(), track_id, created))
}

fn midi_clip_move(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_id: String,
        clip_id: String,
        start_beats: Option<f64>,
        start_bars: Option<f64>,
        start_samples: Option<i64>,
    }

    let args: Args = parse_args(args)?;
    let track_id = parse_track_id(&args.track_id)?;
    let clip_id = parse_clip_id(&args.clip_id)?;
    ensure_midi_clip(ctx.project(), track_id, clip_id)?;

    let new_start = resolve_optional_start_samples(
        args.start_samples,
        args.start_beats,
        args.start_bars,
        ctx.project(),
    )?
    .ok_or_else(|| {
        ToolError::InvalidArguments(
            "provide one of start_samples, start_beats, or start_bars".to_string(),
        )
    })?;

    ctx.history.edit("Move MIDI clip", |project| {
        let clip = project
            .midi_clip_mut(track_id, clip_id)
            .ok_or(klyntone_core::ProjectError::ClipNotFound(clip_id))?;
        clip.start = new_start;
        if let Some(track) = project.track_mut(track_id) {
            track.midi_clips.sort_by_key(|c| c.start);
        }
        Ok(())
    })?;

    let moved = ctx
        .project()
        .midi_clip(track_id, clip_id)
        .expect("moved clip");
    Ok(midi_clip_json(ctx.project(), track_id, moved))
}

fn midi_clip_resize(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_id: String,
        clip_id: String,
        duration_beats: Option<f64>,
        duration_bars: Option<f64>,
        duration_samples: Option<i64>,
        new_start_samples: Option<i64>,
        new_end_samples: Option<i64>,
    }

    let args: Args = parse_args(args)?;
    let track_id = parse_track_id(&args.track_id)?;
    let clip_id = parse_clip_id(&args.clip_id)?;
    let existing = ensure_midi_clip(ctx.project(), track_id, clip_id)?;
    let cur_start = existing.start;
    let cur_end = existing.end();

    let duration_override = resolve_optional_duration_samples(
        args.duration_samples,
        args.duration_beats,
        args.duration_bars,
        ctx.project(),
    )?;

    if duration_override.is_some()
        && (args.new_start_samples.is_some() || args.new_end_samples.is_some())
    {
        return Err(ToolError::InvalidArguments(
            "cannot combine duration_* with new_start_samples/new_end_samples".to_string(),
        ));
    }
    if duration_override.is_none()
        && args.new_start_samples.is_none()
        && args.new_end_samples.is_none()
    {
        return Err(ToolError::InvalidArguments(
            "provide duration_beats/bars/samples or new_start_samples/new_end_samples".to_string(),
        ));
    }

    if let Some(s) = args.new_start_samples {
        let effective_end = args.new_end_samples.unwrap_or(cur_end);
        if s < 0 || s >= effective_end {
            return Err(ToolError::Validation(format!(
                "new_start_samples ({s}) must be >= 0 and < end ({effective_end})"
            )));
        }
    }
    if let Some(e) = args.new_end_samples {
        let effective_start = args.new_start_samples.unwrap_or(cur_start);
        if e <= effective_start {
            return Err(ToolError::Validation(format!(
                "new_end_samples ({e}) must be > start ({effective_start})"
            )));
        }
    }

    ctx.history.edit("Resize MIDI clip", |project| {
        if let Some(duration) = duration_override {
            let clip = project
                .midi_clip_mut(track_id, clip_id)
                .ok_or(klyntone_core::ProjectError::ClipNotFound(clip_id))?;
            clip.duration = duration.max(1);
        } else {
            if let Some(new_start) = args.new_start_samples {
                project.trim_midi_clip_start(track_id, clip_id, new_start)?;
            }
            if let Some(new_end) = args.new_end_samples {
                project.trim_midi_clip_end(track_id, clip_id, new_end)?;
            }
            if let Some(track) = project.track_mut(track_id) {
                track.midi_clips.sort_by_key(|c| c.start);
            }
        }
        Ok(())
    })?;

    let resized = ctx
        .project()
        .midi_clip(track_id, clip_id)
        .expect("resized clip");
    Ok(midi_clip_json(ctx.project(), track_id, resized))
}

fn midi_clip_delete(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_id: String,
        clip_id: String,
    }

    let args: Args = parse_args(args)?;
    let track_id = parse_track_id(&args.track_id)?;
    let clip_id = parse_clip_id(&args.clip_id)?;
    let existing = ensure_midi_clip(ctx.project(), track_id, clip_id)?;
    let name = existing.name.clone();

    ctx.history.edit("Delete MIDI clip", |project| {
        project.remove_midi_clip(track_id, clip_id)?;
        Ok(())
    })?;

    Ok(json!({
        "deleted_clip_id": clip_id.to_string(),
        "track_id": track_id.to_string(),
        "name": name,
    }))
}

fn midi_notes_get(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_id: String,
        clip_id: String,
    }

    let args: Args = parse_args(args)?;
    let track_id = parse_track_id(&args.track_id)?;
    let clip_id = parse_clip_id(&args.clip_id)?;
    let clip = ensure_midi_clip(ctx.project(), track_id, clip_id)?;
    let notes: Vec<Value> = clip.notes.iter().map(note_json).collect();

    Ok(json!({
        "track_id": track_id.to_string(),
        "clip_id": clip_id.to_string(),
        "clip_name": clip.name,
        "start_samples": clip.start,
        "duration_samples": clip.duration,
        "notes": notes,
    }))
}

fn midi_notes_set(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_id: String,
        clip_id: String,
        notes: Vec<NoteInput>,
    }

    let args: Args = parse_args(args)?;
    let track_id = parse_track_id(&args.track_id)?;
    let clip_id = parse_clip_id(&args.clip_id)?;
    ensure_midi_clip(ctx.project(), track_id, clip_id)?;

    let mut notes = Vec::with_capacity(args.notes.len());
    for (idx, item) in args.notes.iter().enumerate() {
        notes.push(build_midi_note(item, idx)?);
    }
    sort_notes(&mut notes);

    ctx.history.edit("Set MIDI notes", |project| {
        let clip = project
            .midi_clip_mut(track_id, clip_id)
            .ok_or(klyntone_core::ProjectError::ClipNotFound(clip_id))?;
        clip.notes = notes;
        Ok(())
    })?;

    let clip = ctx
        .project()
        .midi_clip(track_id, clip_id)
        .expect("clip exists");
    Ok(json!({
        "track_id": track_id.to_string(),
        "clip_id": clip_id.to_string(),
        "note_count": clip.notes.len(),
        "notes": clip.notes.iter().map(note_json).collect::<Vec<_>>(),
    }))
}

fn midi_notes_add(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_id: String,
        clip_id: String,
        notes: Vec<NoteInput>,
    }

    let args: Args = parse_args(args)?;
    let track_id = parse_track_id(&args.track_id)?;
    let clip_id = parse_clip_id(&args.clip_id)?;
    ensure_midi_clip(ctx.project(), track_id, clip_id)?;

    if args.notes.is_empty() {
        return Err(ToolError::InvalidArguments(
            "notes must contain at least one note".to_string(),
        ));
    }

    let mut added = Vec::with_capacity(args.notes.len());
    for (idx, item) in args.notes.iter().enumerate() {
        added.push(build_midi_note(item, idx)?);
    }
    let added_json: Vec<Value> = added.iter().map(note_json).collect();

    ctx.history.edit("Add MIDI notes", |project| {
        let clip = project
            .midi_clip_mut(track_id, clip_id)
            .ok_or(klyntone_core::ProjectError::ClipNotFound(clip_id))?;
        clip.notes.extend(added);
        sort_notes(&mut clip.notes);
        Ok(())
    })?;

    let clip = ctx
        .project()
        .midi_clip(track_id, clip_id)
        .expect("clip exists");
    Ok(json!({
        "track_id": track_id.to_string(),
        "clip_id": clip_id.to_string(),
        "added_count": added_json.len(),
        "added_notes": added_json,
        "note_count": clip.notes.len(),
    }))
}

fn midi_notes_remove(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_id: String,
        clip_id: String,
        note_ids: Option<Vec<String>>,
        pitch: Option<u8>,
        start_beat: Option<f64>,
        end_beat: Option<f64>,
    }

    let args: Args = parse_args(args)?;
    let track_id = parse_track_id(&args.track_id)?;
    let clip_id = parse_clip_id(&args.clip_id)?;
    let clip = ensure_midi_clip(ctx.project(), track_id, clip_id)?;

    if args.note_ids.is_none()
        && args.pitch.is_none()
        && args.start_beat.is_none()
        && args.end_beat.is_none()
    {
        return Err(ToolError::InvalidArguments(
            "provide note_ids or at least one filter (pitch, start_beat, end_beat)".to_string(),
        ));
    }

    let ids_to_remove: Option<HashSet<MidiNoteId>> = match args.note_ids {
        Some(ref raw_ids) => {
            let mut set = HashSet::with_capacity(raw_ids.len());
            let existing_ids: HashSet<MidiNoteId> = clip.notes.iter().map(|n| n.id).collect();
            for raw in raw_ids {
                let id = parse_note_id(raw)?;
                if !existing_ids.contains(&id) {
                    return Err(ToolError::NotFound(format!(
                        "midi note {id} in clip {clip_id}"
                    )));
                }
                set.insert(id);
            }
            Some(set)
        }
        None => None,
    };

    if let Some(p) = args.pitch
        && p > 127
    {
        return Err(ToolError::Validation(format!(
            "pitch must be in 0..=127, got {p}"
        )));
    }
    if let Some(s) = args.start_beat
        && (!s.is_finite() || s < 0.0)
    {
        return Err(ToolError::Validation(format!(
            "start_beat must be finite and >= 0, got {s}"
        )));
    }
    if let Some(e) = args.end_beat
        && (!e.is_finite() || e < 0.0)
    {
        return Err(ToolError::Validation(format!(
            "end_beat must be finite and >= 0, got {e}"
        )));
    }
    if let (Some(s), Some(e)) = (args.start_beat, args.end_beat)
        && e < s
    {
        return Err(ToolError::Validation(format!(
            "end_beat ({e}) must be >= start_beat ({s})"
        )));
    }

    let mut removed_count = 0usize;
    ctx.history.edit("Remove MIDI notes", |project| {
        let clip = project
            .midi_clip_mut(track_id, clip_id)
            .ok_or(klyntone_core::ProjectError::ClipNotFound(clip_id))?;
        let before = clip.notes.len();
        clip.notes.retain(|note| {
            let matches_id = ids_to_remove
                .as_ref()
                .is_none_or(|ids| ids.contains(&note.id));
            let matches_pitch = args.pitch.is_none_or(|p| note.pitch == p);
            let matches_start = args.start_beat.is_none_or(|s| note.start_beats >= s);
            let matches_end = args.end_beat.is_none_or(|e| note.start_beats < e);
            !(matches_id && matches_pitch && matches_start && matches_end)
        });
        removed_count = before - clip.notes.len();
        Ok(())
    })?;

    let remaining = ctx
        .project()
        .midi_clip(track_id, clip_id)
        .expect("clip exists")
        .notes
        .len();
    Ok(json!({
        "track_id": track_id.to_string(),
        "clip_id": clip_id.to_string(),
        "removed_count": removed_count,
        "remaining_count": remaining,
    }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct QuantizeArgs {
    grid_beats: f64,
    strength: Option<f64>,
    swing: Option<f64>,
    #[serde(default)]
    quantize_duration: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ScaleSnapArgs {
    root: Value,
    scale: String,
    direction: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct HumanizeArgs {
    timing_beats: Option<f64>,
    velocity: Option<u8>,
    seed: Option<u64>,
}

#[derive(Debug, Clone, Copy)]
enum SnapDirection {
    Nearest,
    Up,
    Down,
}

fn parse_root_pitch_class(val: &Value) -> ToolResult<u8> {
    if let Some(num) = val.as_u64() {
        if num < 12 {
            return Ok(num as u8);
        }
        return Err(ToolError::Validation(format!(
            "root pitch class integer must be in 0..=11, got {num}"
        )));
    }
    let Some(name) = val.as_str() else {
        return Err(ToolError::InvalidArguments(
            "scale_snap.root must be a note name (e.g. 'C', 'F#', 'Bb') or integer 0..=11"
                .to_string(),
        ));
    };
    let normalized = name.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "c" | "b#" => Ok(0),
        "c#" | "db" => Ok(1),
        "d" => Ok(2),
        "d#" | "eb" => Ok(3),
        "e" | "fb" => Ok(4),
        "f" | "e#" => Ok(5),
        "f#" | "gb" => Ok(6),
        "g" => Ok(7),
        "g#" | "ab" => Ok(8),
        "a" => Ok(9),
        "a#" | "bb" => Ok(10),
        "b" | "cb" => Ok(11),
        _ => Err(ToolError::Validation(format!(
            "unknown root note name '{name}'"
        ))),
    }
}

fn scale_intervals(scale: &str) -> ToolResult<&'static [u8]> {
    match scale.trim().to_ascii_lowercase().as_str() {
        "major" | "ionian" => Ok(&[0, 2, 4, 5, 7, 9, 11]),
        "minor" | "natural_minor" | "aeolian" => Ok(&[0, 2, 3, 5, 7, 8, 10]),
        "harmonic_minor" => Ok(&[0, 2, 3, 5, 7, 8, 11]),
        "melodic_minor" => Ok(&[0, 2, 3, 5, 7, 9, 11]),
        "dorian" => Ok(&[0, 2, 3, 5, 7, 9, 10]),
        "phrygian" => Ok(&[0, 1, 3, 5, 7, 8, 10]),
        "lydian" => Ok(&[0, 2, 4, 6, 7, 9, 11]),
        "mixolydian" => Ok(&[0, 2, 4, 5, 7, 9, 10]),
        "locrian" => Ok(&[0, 1, 3, 5, 6, 8, 10]),
        "pentatonic_major" => Ok(&[0, 2, 4, 7, 9]),
        "pentatonic_minor" => Ok(&[0, 3, 5, 7, 10]),
        "blues" => Ok(&[0, 3, 5, 6, 7, 10]),
        "whole_tone" => Ok(&[0, 2, 4, 6, 8, 10]),
        "chromatic" => Ok(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
        other => Err(ToolError::Validation(format!("unknown scale '{other}'"))),
    }
}

fn snap_pitch_to_scale(pitch: u8, root_pc: u8, intervals: &[u8], dir: SnapDirection) -> u8 {
    let pc_allowed = |p: u8| -> bool {
        let rel = (p % 12 + 12 - root_pc) % 12;
        intervals.contains(&rel)
    };
    if pc_allowed(pitch) {
        return pitch;
    }

    let down = (0..pitch).rev().find(|&p| pc_allowed(p));
    let up = ((pitch + 1)..=127).find(|&p| pc_allowed(p));

    match dir {
        SnapDirection::Down => down.or(up).unwrap_or(pitch),
        SnapDirection::Up => up.or(down).unwrap_or(pitch),
        SnapDirection::Nearest => match (down, up) {
            (Some(d), Some(u)) => {
                if (pitch - d) <= (u - pitch) {
                    d
                } else {
                    u
                }
            }
            (Some(d), None) => d,
            (None, Some(u)) => u,
            (None, None) => pitch,
        },
    }
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn next_bipolar_f64(state: &mut u64) -> f64 {
    let bits = splitmix64(state) >> 11;
    let unit = (bits as f64) / ((1u64 << 53) as f64);
    unit * 2.0 - 1.0
}

fn midi_transform(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_id: String,
        clip_id: String,
        note_ids: Option<Vec<String>>,
        transpose_semitones: Option<i32>,
        quantize: Option<QuantizeArgs>,
        scale_snap: Option<ScaleSnapArgs>,
        humanize: Option<HumanizeArgs>,
    }

    let args: Args = parse_args(args)?;
    let track_id = parse_track_id(&args.track_id)?;
    let clip_id = parse_clip_id(&args.clip_id)?;
    let clip = ensure_midi_clip(ctx.project(), track_id, clip_id)?;

    if args.transpose_semitones.is_none()
        && args.quantize.is_none()
        && args.scale_snap.is_none()
        && args.humanize.is_none()
    {
        return Err(ToolError::InvalidArguments(
            "provide at least one transform: transpose_semitones, quantize, scale_snap, or humanize"
                .to_string(),
        ));
    }

    let target_ids: Option<HashSet<MidiNoteId>> = match args.note_ids {
        Some(ref raw) => {
            let existing: HashSet<MidiNoteId> = clip.notes.iter().map(|n| n.id).collect();
            let mut set = HashSet::with_capacity(raw.len());
            for item in raw {
                let id = parse_note_id(item)?;
                if !existing.contains(&id) {
                    return Err(ToolError::NotFound(format!(
                        "midi note {id} in clip {clip_id}"
                    )));
                }
                set.insert(id);
            }
            Some(set)
        }
        None => None,
    };

    if let Some(st) = args.transpose_semitones
        && !(-127..=127).contains(&st)
    {
        return Err(ToolError::Validation(format!(
            "transpose_semitones must be in -127..=127, got {st}"
        )));
    }

    let quantize_cfg = if let Some(ref q) = args.quantize {
        if !q.grid_beats.is_finite() || q.grid_beats <= 0.0 {
            return Err(ToolError::Validation(format!(
                "quantize.grid_beats must be finite and > 0, got {}",
                q.grid_beats
            )));
        }
        let strength = q.strength.unwrap_or(1.0);
        if !strength.is_finite() || !(0.0..=1.0).contains(&strength) {
            return Err(ToolError::Validation(format!(
                "quantize.strength must be finite and in 0.0..=1.0, got {strength}"
            )));
        }
        let swing = q.swing.unwrap_or(0.0);
        if !swing.is_finite() || !(0.0..=1.0).contains(&swing) {
            return Err(ToolError::Validation(format!(
                "quantize.swing must be finite and in 0.0..=1.0, got {swing}"
            )));
        }
        Some((q.grid_beats, strength, swing, q.quantize_duration))
    } else {
        None
    };

    let scale_cfg = if let Some(ref s) = args.scale_snap {
        let root_pc = parse_root_pitch_class(&s.root)?;
        let intervals = scale_intervals(&s.scale)?;
        let dir = match s
            .direction
            .as_deref()
            .unwrap_or("nearest")
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "nearest" => SnapDirection::Nearest,
            "up" => SnapDirection::Up,
            "down" => SnapDirection::Down,
            other => {
                return Err(ToolError::Validation(format!(
                    "scale_snap.direction must be 'nearest', 'up', or 'down', got '{other}'"
                )));
            }
        };
        Some((root_pc, intervals, dir))
    } else {
        None
    };

    let humanize_cfg = if let Some(ref h) = args.humanize {
        let timing_beats = h.timing_beats.unwrap_or(0.0);
        if !timing_beats.is_finite() || !(0.0..=2.0).contains(&timing_beats) {
            return Err(ToolError::Validation(format!(
                "humanize.timing_beats must be finite and in 0.0..=2.0, got {timing_beats}"
            )));
        }
        let velocity = h.velocity.unwrap_or(0);
        if velocity > 64 {
            return Err(ToolError::Validation(format!(
                "humanize.velocity must be in 0..=64, got {velocity}"
            )));
        }
        let seed = h.seed.unwrap_or(0x5EED_CAFE_BABE_1234);
        Some((timing_beats, velocity, seed))
    } else {
        None
    };

    let mut transformed_count = 0usize;
    ctx.history.edit("Transform MIDI notes", |project| {
        let clip = project
            .midi_clip_mut(track_id, clip_id)
            .ok_or(klyntone_core::ProjectError::ClipNotFound(clip_id))?;

        let mut rng_state = humanize_cfg.map(|(_, _, seed)| seed).unwrap_or(0);
        for note in &mut clip.notes {
            if let Some(ref ids) = target_ids
                && !ids.contains(&note.id)
            {
                continue;
            }
            transformed_count += 1;

            if let Some((grid, strength, swing, quantize_duration)) = quantize_cfg {
                let step = (note.start_beats / grid).round() as i64;
                let swing_offset = if step.rem_euclid(2) == 1 {
                    swing * 0.5 * grid
                } else {
                    0.0
                };
                let target_start = (step as f64 * grid + swing_offset).max(0.0);
                note.start_beats =
                    (note.start_beats + strength * (target_start - note.start_beats)).max(0.0);
                if quantize_duration {
                    let target_dur = ((note.duration_beats / grid).round().max(1.0)) * grid;
                    note.duration_beats = (note.duration_beats
                        + strength * (target_dur - note.duration_beats))
                        .max(0.01);
                }
            }

            if let Some(semitones) = args.transpose_semitones {
                note.pitch = (i32::from(note.pitch) + semitones).clamp(0, 127) as u8;
            }

            if let Some((root_pc, intervals, dir)) = scale_cfg {
                note.pitch = snap_pitch_to_scale(note.pitch, root_pc, intervals, dir);
            }

            if let Some((timing_beats, vel_range, _)) = humanize_cfg {
                if timing_beats > 0.0 {
                    let delta = next_bipolar_f64(&mut rng_state) * timing_beats;
                    note.start_beats = (note.start_beats + delta).max(0.0);
                }
                if vel_range > 0 {
                    let delta =
                        (next_bipolar_f64(&mut rng_state) * f64::from(vel_range)).round() as i32;
                    note.velocity = (i32::from(note.velocity) + delta).clamp(1, 127) as u8;
                }
            }
        }
        sort_notes(&mut clip.notes);
        Ok(())
    })?;

    let clip = ctx
        .project()
        .midi_clip(track_id, clip_id)
        .expect("clip exists");
    Ok(json!({
        "track_id": track_id.to_string(),
        "clip_id": clip_id.to_string(),
        "transformed_count": transformed_count,
        "notes": clip.notes.iter().map(note_json).collect::<Vec<_>>(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_pitch_class_parses_names_and_numbers() {
        assert_eq!(parse_root_pitch_class(&json!("C")).unwrap(), 0);
        assert_eq!(parse_root_pitch_class(&json!("f#")).unwrap(), 6);
        assert_eq!(parse_root_pitch_class(&json!("Bb")).unwrap(), 10);
        assert_eq!(parse_root_pitch_class(&json!(7)).unwrap(), 7);
        assert!(parse_root_pitch_class(&json!(12)).is_err());
        assert!(parse_root_pitch_class(&json!("H")).is_err());
    }

    #[test]
    fn scale_snap_respects_direction() {
        let minor = scale_intervals("minor").unwrap(); // A minor: A B C D E F G (root=9)
        // Pitch 61 (C#) is between C (60) and D (62) in A minor.
        assert_eq!(snap_pitch_to_scale(61, 9, minor, SnapDirection::Down), 60);
        assert_eq!(snap_pitch_to_scale(61, 9, minor, SnapDirection::Up), 62);
        assert_eq!(
            snap_pitch_to_scale(61, 9, minor, SnapDirection::Nearest),
            60
        );
        assert_eq!(
            snap_pitch_to_scale(64, 9, minor, SnapDirection::Nearest),
            64
        );
    }

    #[test]
    fn quantize_partial_strength_interpolates_start_beats() {
        let registry = ToolRegistry::with_default_tools();
        let mut ctx = ToolContext::new(Project::new("q", 48_000));
        let track = registry
            .execute(
                "track_create",
                json!({ "kind": "instrument", "name": "Keys" }),
                &mut ctx,
            )
            .unwrap();
        let tid = track["track_id"].as_str().unwrap();
        let clip = registry
            .execute(
                "midi_clip_create",
                json!({
                    "track_id": tid,
                    "notes": [{ "pitch": 60, "start_beats": 1.2, "duration_beats": 0.5 }]
                }),
                &mut ctx,
            )
            .unwrap();
        let cid = clip["clip_id"].as_str().unwrap();

        let res = registry
            .execute(
                "midi_transform",
                json!({
                    "track_id": tid,
                    "clip_id": cid,
                    "quantize": { "grid_beats": 1.0, "strength": 0.5 }
                }),
                &mut ctx,
            )
            .unwrap();
        let start = res["notes"][0]["start_beats"].as_f64().unwrap();
        assert!((start - 1.1).abs() < 1e-6);
    }
}

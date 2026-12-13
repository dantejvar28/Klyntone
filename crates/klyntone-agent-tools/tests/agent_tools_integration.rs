use std::f32::consts::TAU;

use klyntone_agent_tools::{SelectionContext, ToolContext, ToolError, ToolRegistry};
use klyntone_core::{Project, TrackId};
use serde_json::{Value, json};

fn write_sine_wav(path: &std::path::Path, sample_rate: u32, frames: usize, freq_hz: f32, amp: f32) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(path, spec).expect("create sine wav");
    for frame in 0..frames {
        let phase = TAU * freq_hz * frame as f32 / sample_rate as f32;
        writer
            .write_sample(amp * phase.sin())
            .expect("write sample");
    }
    writer.finalize().expect("finalize wav");
}

fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f64 = samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    (sum_sq / samples.len() as f64).sqrt() as f32
}

fn write_stereo_wav_f32(path: &std::path::Path, sample_rate: u32, samples: &[f32]) {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(path, spec).expect("create stereo wav");
    for &sample in samples {
        writer.write_sample(sample).expect("write sample");
    }
    writer.finalize().expect("finalize wav");
}

#[test]
fn registry_lists_all_default_tools_and_validates_unknown_tool() {
    let registry = ToolRegistry::with_default_tools();
    let tools = registry.list_tools();

    let expected_names = [
        "project_get_summary",
        "project_create",
        "project_open",
        "project_save",
        "project_set_transport",
        "project_snapshot_create",
        "project_snapshot_restore",
        "agent_undo_last_turn",
        "track_create",
        "track_update",
        "track_delete",
        "midi_clip_create",
        "midi_clip_move",
        "midi_clip_resize",
        "midi_clip_delete",
        "midi_notes_get",
        "midi_notes_set",
        "midi_notes_add",
        "midi_notes_remove",
        "midi_transform",
        "audio_clip_import",
        "audio_clip_edit",
        "mixer_set_channel",
        "dsp_insert_add",
        "dsp_insert_update",
        "dsp_insert_remove",
        "master_chain_get",
        "master_chain_set",
        "render_range",
        "render_stems",
        "export_master",
        "analyze_audio",
        "compare_audio_ab",
        "catalog_list_plugins",
        "plugin_load",
        "plugin_remove",
        "plugin_bypass",
        "plugin_params_list",
        "plugin_params_set",
        "plugin_presets_list",
        "plugin_preset_load",
        "automation_get_curve",
        "automation_set_curve",
    ];

    assert_eq!(tools.len(), expected_names.len());
    for name in expected_names {
        let def = registry
            .get_tool(name)
            .unwrap_or_else(|| panic!("missing tool definition: {name}"));
        assert_eq!(def.name, name);
        assert!(!def.description.is_empty());
        assert_eq!(def.input_schema["type"], "object");
    }

    let mut ctx = ToolContext::new(Project::new("Test", 48_000));
    let err = registry
        .execute("nonexistent_tool", json!({}), &mut ctx)
        .unwrap_err();
    assert!(matches!(err, ToolError::UnknownTool(_)));
}

#[test]
fn project_lifecycle_transport_and_summary_selection() {
    let dir = tempfile::tempdir().unwrap();
    let registry = ToolRegistry::with_default_tools();
    let mut ctx = ToolContext::new(Project::new("Initial", 48_000)).with_render_dir(dir.path());

    let project_file = dir.path().join("demo.klyntone");

    let created = registry
        .execute(
            "project_create",
            json!({
                "name": "Phase 1 Demo",
                "sample_rate": 48000,
                "bpm": 128.0,
                "time_sig_num": 4,
                "time_sig_den": 4,
                "path": project_file.to_string_lossy(),
            }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(created["name"], "Phase 1 Demo");
    assert_eq!(created["tempo"]["bpm"], 128.0);

    let transport = registry
        .execute(
            "project_set_transport",
            json!({
                "bpm": 140.0,
                "time_sig_num": 3,
                "time_sig_den": 4,
                "loop_enabled": true,
                "loop_start_beats": 0.0,
                "loop_end_beats": 12.0,
            }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(transport["tempo"]["bpm"], 140.0);
    assert_eq!(transport["tempo"]["time_sig_num"], 3);
    assert_eq!(transport["loop"]["enabled"], true);
    assert_eq!(transport["loop"]["end_beats"], 12.0);

    // Inject UI selection as Live Bridge would do.
    let fake_track_id = TrackId::new();
    ctx.selection = Some(SelectionContext {
        selected_track_id: Some(fake_track_id),
        playhead_samples: Some(24_000),
        ..Default::default()
    });

    let summary = registry
        .execute("project_get_summary", Value::Null, &mut ctx)
        .unwrap();
    assert_eq!(summary["selection"]["playhead_samples"], 24_000);
    assert_eq!(
        summary["selection"]["selected_track_id"],
        fake_track_id.to_string()
    );

    let saved = registry
        .execute("project_save", json!({}), &mut ctx)
        .unwrap();
    assert_eq!(saved["saved"], true);
    assert!(project_file.is_file());

    // Create a different project, then reopen the saved file.
    registry
        .execute("project_create", json!({ "name": "Temp" }), &mut ctx)
        .unwrap();
    assert_eq!(ctx.project().name, "Temp");

    let reopened = registry
        .execute(
            "project_open",
            json!({ "path": project_file.to_string_lossy() }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(reopened["name"], "Phase 1 Demo");
    assert_eq!(reopened["tempo"]["bpm"], 140.0);
    assert_eq!(reopened["tempo"]["time_sig_num"], 3);
}

#[test]
fn multi_track_midi_sequence_and_midi_transform() {
    let registry = ToolRegistry::with_default_tools();
    let mut ctx = ToolContext::new(Project::new("MIDI Song", 48_000));

    // Create 2 instrument tracks + 1 bus.
    let bus = registry
        .execute(
            "track_create",
            json!({ "kind": "bus", "name": "Synth Bus" }),
            &mut ctx,
        )
        .unwrap();
    let bus_id = bus["track_id"].as_str().unwrap().to_string();

    let lead = registry
        .execute(
            "track_create",
            json!({ "kind": "instrument", "name": "Lead Synth", "output": bus_id }),
            &mut ctx,
        )
        .unwrap();
    let lead_id = lead["track_id"].as_str().unwrap().to_string();

    let bass = registry
        .execute(
            "track_create",
            json!({ "kind": "instrument", "name": "Bass Synth", "output": bus_id }),
            &mut ctx,
        )
        .unwrap();
    let bass_id = bass["track_id"].as_str().unwrap().to_string();

    // Create MIDI clips on both tracks.
    let lead_clip = registry
        .execute(
            "midi_clip_create",
            json!({
                "track_id": lead_id,
                "name": "Lead Hook",
                "start_bars": 0.0,
                "duration_bars": 2.0,
                "notes": [
                    { "pitch": 61, "velocity": 100, "start_beats": 0.08, "duration_beats": 0.5 },
                    { "pitch": 63, "velocity": 95,  "start_beats": 0.52, "duration_beats": 0.5 },
                    { "pitch": 66, "velocity": 110, "start_beats": 1.03, "duration_beats": 0.5 }
                ]
            }),
            &mut ctx,
        )
        .unwrap();
    let lead_clip_id = lead_clip["clip_id"].as_str().unwrap().to_string();
    assert_eq!(lead_clip["note_count"], 3);

    let bass_clip = registry
        .execute(
            "midi_clip_create",
            json!({
                "track_id": bass_id,
                "name": "Bassline",
                "start_beats": 0.0,
                "duration_beats": 8.0
            }),
            &mut ctx,
        )
        .unwrap();
    let bass_clip_id = bass_clip["clip_id"].as_str().unwrap().to_string();

    // Add bass notes in batch.
    let added = registry
        .execute(
            "midi_notes_add",
            json!({
                "track_id": bass_id,
                "clip_id": bass_clip_id,
                "notes": [
                    { "pitch": 36, "velocity": 110, "start_beats": 0.0, "duration_beats": 1.0 },
                    { "pitch": 43, "velocity": 105, "start_beats": 2.0, "duration_beats": 1.0 }
                ]
            }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(added["note_count"], 2);

    // Transform Lead notes: quantize with 100% strength & swing 0.5 on 0.5-beat grid,
    // plus snap to C major scale!
    // Offsets: 0.08 -> step 0 (0.0), 0.52 -> step 1 (0.5 + 0.5*0.5*0.5 = 0.625), 1.03 -> step 2 (1.0).
    // Pitches: 61 (C#) -> 60 (C), 63 (D#) -> 62 (D), 66 (F#) -> 65 (F).
    let transformed = registry
        .execute(
            "midi_transform",
            json!({
                "track_id": lead_id,
                "clip_id": lead_clip_id,
                "quantize": { "grid_beats": 0.5, "strength": 1.0, "swing": 0.5 },
                "scale_snap": { "root": "C", "scale": "major", "direction": "down" }
            }),
            &mut ctx,
        )
        .unwrap();
    let notes = transformed["notes"].as_array().unwrap();
    assert_eq!(notes.len(), 3);
    assert!((notes[0]["start_beats"].as_f64().unwrap() - 0.0).abs() < 1e-6);
    assert!((notes[1]["start_beats"].as_f64().unwrap() - 0.625).abs() < 1e-6);
    assert!((notes[2]["start_beats"].as_f64().unwrap() - 1.0).abs() < 1e-6);
    assert_eq!(notes[0]["pitch"], 60);
    assert_eq!(notes[1]["pitch"], 62);
    assert_eq!(notes[2]["pitch"], 65);

    // Deterministic humanize + transpose.
    let humanized = registry
        .execute(
            "midi_transform",
            json!({
                "track_id": lead_id,
                "clip_id": lead_clip_id,
                "transpose_semitones": 12,
                "humanize": { "timing_beats": 0.02, "velocity": 8, "seed": 42 }
            }),
            &mut ctx,
        )
        .unwrap();
    let h_notes = humanized["notes"].as_array().unwrap();
    assert_eq!(h_notes[0]["pitch"], 72);
    assert_eq!(h_notes[1]["pitch"], 74);
    assert_eq!(h_notes[2]["pitch"], 77);

    // Read notes back, remove one by ID, move and resize clip.
    let fetched = registry
        .execute(
            "midi_notes_get",
            json!({ "track_id": lead_id, "clip_id": lead_clip_id }),
            &mut ctx,
        )
        .unwrap();
    let first_note_id = fetched["notes"][0]["id"].as_str().unwrap().to_string();

    let removed = registry
        .execute(
            "midi_notes_remove",
            json!({
                "track_id": lead_id,
                "clip_id": lead_clip_id,
                "note_ids": [first_note_id]
            }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(removed["removed_count"], 1);
    assert_eq!(removed["remaining_count"], 2);

    let moved = registry
        .execute(
            "midi_clip_move",
            json!({ "track_id": lead_id, "clip_id": lead_clip_id, "start_bars": 1.0 }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(moved["start_beats"], 4.0);

    let resized = registry
        .execute(
            "midi_clip_resize",
            json!({ "track_id": lead_id, "clip_id": lead_clip_id, "duration_beats": 16.0 }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(resized["duration_beats"], 16.0);

    // Replace notes via midi_notes_set, then delete clip.
    let replaced = registry
        .execute(
            "midi_notes_set",
            json!({
                "track_id": bass_id,
                "clip_id": bass_clip_id,
                "notes": [{ "pitch": 36, "start_beats": 0.0, "duration_beats": 4.0 }]
            }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(replaced["note_count"], 1);

    let deleted_clip = registry
        .execute(
            "midi_clip_delete",
            json!({ "track_id": bass_id, "clip_id": bass_clip_id }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(deleted_clip["deleted_clip_id"], bass_clip_id);

    // Deleting the bus clears child routing cleanly.
    registry
        .execute("track_delete", json!({ "track_id": bus_id }), &mut ctx)
        .unwrap();
    let lead_track_id: TrackId = TrackId(uuid::Uuid::parse_str(&lead_id).unwrap());
    assert_eq!(ctx.project().track(lead_track_id).unwrap().output, None);
}

#[test]
fn mixer_dsp_inserts_snapshot_and_grouped_undo() {
    let registry = ToolRegistry::with_default_tools();
    let mut ctx = ToolContext::new(Project::new("Mix & Undo", 48_000));

    let track = registry
        .execute(
            "track_create",
            json!({ "kind": "audio", "name": "Vocals" }),
            &mut ctx,
        )
        .unwrap();
    let track_id = track["track_id"].as_str().unwrap().to_string();

    // Snapshot before mixing.
    registry
        .execute(
            "project_snapshot_create",
            json!({ "name": "pre_mix" }),
            &mut ctx,
        )
        .unwrap();

    // Grouped transaction representing one agent turn.
    ctx.history.begin_transaction("Agent mix turn");

    let mix = registry
        .execute(
            "mixer_set_channel",
            json!({
                "track_id": track_id,
                "gain_db": -4.5,
                "pan": -0.25,
                "muted": false,
                "solo": true
            }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(mix["gain_db"], -4.5);
    assert_eq!(mix["pan"], -0.25);
    assert_eq!(mix["solo"], true);

    let eq = registry
        .execute(
            "dsp_insert_add",
            json!({
                "track_id": track_id,
                "effect_id": "parametric_eq",
                "params": { "low_gain": -3.0, "high_gain": 2.5 }
            }),
            &mut ctx,
        )
        .unwrap();
    let eq_slot_id = eq["slot_id"].as_str().unwrap().to_string();
    assert_eq!(eq["effect_id"], "parametric_eq");

    let comp = registry
        .execute(
            "dsp_insert_add",
            json!({
                "track_id": track_id,
                "effect_id": "compressor",
                "params": { "Threshold": -20.0, "Ratio": 4.0 }
            }),
            &mut ctx,
        )
        .unwrap();
    let comp_slot_id = comp["slot_id"].as_str().unwrap().to_string();

    let updated_eq = registry
        .execute(
            "dsp_insert_update",
            json!({
                "track_id": track_id,
                "slot_id": eq_slot_id,
                "bypassed": true,
                "params": { "mid_gain": 1.5 },
                "move_to_index": 1
            }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(updated_eq["bypassed"], true);
    assert_eq!(updated_eq["index"], 1);

    registry
        .execute(
            "master_chain_set",
            json!({
                "master_gain_db": -0.5,
                "effects": [
                    { "effect_id": "limiter", "params": { "Ceiling": -1.0, "Release": 60.0 } }
                ]
            }),
            &mut ctx,
        )
        .unwrap();

    let master = registry
        .execute("master_chain_get", json!({}), &mut ctx)
        .unwrap();
    assert_eq!(master["master_gain_db"], -0.5);
    assert_eq!(master["effects"].as_array().unwrap().len(), 1);
    assert_eq!(master["effects"][0]["effect_id"], "limiter");

    registry
        .execute(
            "dsp_insert_remove",
            json!({ "track_id": track_id, "slot_id": comp_slot_id }),
            &mut ctx,
        )
        .unwrap();

    assert!(ctx.history.commit_transaction());

    // Single agent_undo_last_turn reverts the entire grouped turn.
    let undo_res = registry
        .execute("agent_undo_last_turn", json!({}), &mut ctx)
        .unwrap();
    assert_eq!(undo_res["undone"], true);
    assert_eq!(undo_res["label"], "Agent mix turn");

    let track_uuid = TrackId(uuid::Uuid::parse_str(&track_id).unwrap());
    let track_after_undo = ctx.project().track(track_uuid).unwrap();
    assert_eq!(track_after_undo.gain_db, 0.0);
    assert_eq!(track_after_undo.pan, 0.0);
    assert!(!track_after_undo.solo);
    assert!(track_after_undo.effects.is_empty());
    assert!(ctx.project().master_effects.is_empty());

    // Mutate again, then restore snapshot; verify restore itself is undoable.
    registry
        .execute(
            "mixer_set_channel",
            json!({ "track_id": "master", "gain_db": -6.0 }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(ctx.project().master_gain_db, -6.0);

    registry
        .execute(
            "project_snapshot_restore",
            json!({ "name": "pre_mix" }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(ctx.project().master_gain_db, 0.0);

    registry
        .execute("agent_undo_last_turn", json!({}), &mut ctx)
        .unwrap();
    assert_eq!(ctx.project().master_gain_db, -6.0);
}

#[test]
fn validation_errors_are_clear_and_non_destructive() {
    let registry = ToolRegistry::with_default_tools();
    let mut ctx = ToolContext::new(Project::new("Validation", 48_000));

    // Invalid track UUID
    let err = registry
        .execute(
            "track_update",
            json!({ "track_id": "not-a-uuid", "gain_db": 0.0 }),
            &mut ctx,
        )
        .unwrap_err();
    assert!(matches!(err, ToolError::InvalidId { kind: "track", .. }));

    // Nonexistent track
    let missing_id = TrackId::new().to_string();
    let err = registry
        .execute(
            "mixer_set_channel",
            json!({ "track_id": missing_id, "gain_db": 0.0 }),
            &mut ctx,
        )
        .unwrap_err();
    assert!(matches!(err, ToolError::NotFound(_)));

    // Out-of-range gain & pan on master
    let err = registry
        .execute(
            "mixer_set_channel",
            json!({ "track_id": "master", "gain_db": 48.0 }),
            &mut ctx,
        )
        .unwrap_err();
    assert!(matches!(err, ToolError::Validation(_)));

    let err = registry
        .execute(
            "mixer_set_channel",
            json!({ "track_id": "master", "pan": 0.5 }),
            &mut ctx,
        )
        .unwrap_err();
    assert!(matches!(err, ToolError::Validation(_)));

    // Unknown built-in DSP effect and out-of-range DSP param
    let track = registry
        .execute(
            "track_create",
            json!({ "kind": "audio", "name": "Audio" }),
            &mut ctx,
        )
        .unwrap();
    let track_id = track["track_id"].as_str().unwrap();

    let err = registry
        .execute(
            "dsp_insert_add",
            json!({ "track_id": track_id, "effect_id": "does_not_exist" }),
            &mut ctx,
        )
        .unwrap_err();
    assert!(matches!(err, ToolError::NotFound(_)));

    let err = registry
        .execute(
            "dsp_insert_add",
            json!({
                "track_id": track_id,
                "effect_id": "compressor",
                "params": { "Ratio": 999.0 }
            }),
            &mut ctx,
        )
        .unwrap_err();
    assert!(matches!(err, ToolError::Validation(_)));
}

#[test]
fn audio_import_dsp_render_range_stems_and_export_master_produce_valid_wavs() {
    let dir = tempfile::tempdir().unwrap();
    let render_dir = dir.path().join("renders");
    let registry = ToolRegistry::with_default_tools();
    let mut ctx =
        ToolContext::new(Project::new("Render Test", 48_000)).with_render_dir(&render_dir);

    // 240 BPM in 4/4 => 1 bar = 1 second = 48_000 samples.
    registry
        .execute(
            "project_set_transport",
            json!({ "bpm": 240.0, "time_sig_num": 4, "time_sig_den": 4 }),
            &mut ctx,
        )
        .unwrap();

    let wav_a = dir.path().join("tone_a.wav");
    let wav_b = dir.path().join("tone_b.wav");
    write_sine_wav(&wav_a, 48_000, 48_000, 440.0, 0.6);
    write_sine_wav(&wav_b, 48_000, 48_000, 880.0, 0.5);

    // Import Track A at bar 0, apply -6 dB built-in gain insert.
    let imp_a = registry
        .execute(
            "audio_clip_import",
            json!({
                "path": wav_a.to_string_lossy(),
                "name": "Lead Tone",
                "start_bars": 0.0
            }),
            &mut ctx,
        )
        .unwrap();
    let track_a = imp_a["track_id"].as_str().unwrap().to_string();
    let clip_a = imp_a["clip_id"].as_str().unwrap().to_string();

    // Exercise audio_clip_edit (fade_in + gain + split).
    let edited_a = registry
        .execute(
            "audio_clip_edit",
            json!({
                "track_id": track_a,
                "clip_id": clip_a,
                "fade_in_samples": 120,
                "gain_db": 0.0,
                "split_at_samples": 24_000
            }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(edited_a["fade_in_samples"], 120);
    assert!(edited_a["split_right_clip_id"].as_str().is_some());

    registry
        .execute(
            "dsp_insert_add",
            json!({
                "track_id": track_a,
                "effect_id": "gain",
                "params": { "Gain": -6.0 }
            }),
            &mut ctx,
        )
        .unwrap();

    // Import Track B at bar 1.
    let imp_b = registry
        .execute(
            "audio_clip_import",
            json!({
                "path": wav_b.to_string_lossy(),
                "name": "Pad Tone",
                "start_bars": 1.0
            }),
            &mut ctx,
        )
        .unwrap();
    let track_b = imp_b["track_id"].as_str().unwrap().to_string();

    // Render 2 bars via render_range.
    let range_res = registry
        .execute(
            "render_range",
            json!({
                "mode": "bars",
                "start": 0.0,
                "end": 2.0,
                "format": "pcm16",
                "filename": "mix_2bars.wav"
            }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(range_res["sample_rate"], 48_000);
    assert_eq!(range_res["frames"], 96_000);
    assert_eq!(range_res["format"], "pcm16");

    let range_path = std::path::PathBuf::from(range_res["path"].as_str().unwrap());
    let mut reader = hound::WavReader::open(&range_path).expect("open rendered WAV");
    assert_eq!(reader.spec().sample_rate, 48_000);
    assert_eq!(reader.spec().channels, 2);
    assert_eq!(reader.spec().bits_per_sample, 16);
    let samples: Vec<f32> = reader
        .samples::<i16>()
        .map(|s| s.unwrap() as f32 / i16::MAX as f32)
        .collect();
    assert_eq!(samples.len(), 96_000 * 2);

    let mid = samples.len() / 2;
    let first_rms = rms(&samples[..mid]);
    let second_rms = rms(&samples[mid..]);
    assert!(first_rms > 0.05, "expected audible bar 0..1 ({first_rms})");
    assert!(second_rms > 0.1, "expected audible bar 1..2 ({second_rms})");
    assert!(
        second_rms > first_rms * 1.3,
        "expected -6 dB gain insert on Track A ({first_rms} vs {second_rms})"
    );

    // Render stems for Track A and Track B.
    let stems_res = registry
        .execute(
            "render_stems",
            json!({
                "track_ids": [track_a, track_b],
                "mode": "bars",
                "start": 0.0,
                "end": 2.0,
                "format": "float32"
            }),
            &mut ctx,
        )
        .unwrap();
    let stems = stems_res["stems"].as_array().unwrap();
    assert_eq!(stems.len(), 2);

    let stem_a_path = std::path::PathBuf::from(stems[0]["path"].as_str().unwrap());
    let stem_b_path = std::path::PathBuf::from(stems[1]["path"].as_str().unwrap());
    let mut reader_a = hound::WavReader::open(&stem_a_path).unwrap();
    let samples_a: Vec<f32> = reader_a.samples::<f32>().map(|s| s.unwrap()).collect();
    let mut reader_b = hound::WavReader::open(&stem_b_path).unwrap();
    let samples_b: Vec<f32> = reader_b.samples::<f32>().map(|s| s.unwrap()).collect();

    assert!(rms(&samples_a[..mid]) > 0.05);
    assert!(rms(&samples_a[mid..]) < 1e-5);
    assert!(rms(&samples_b[..mid]) < 1e-5);
    assert!(rms(&samples_b[mid..]) > 0.1);

    // Export full master as 24-bit PCM.
    let master_path = dir.path().join("master_24bit.wav");
    let export_res = registry
        .execute(
            "export_master",
            json!({
                "path": master_path.to_string_lossy(),
                "format": "pcm24"
            }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(export_res["format"], "pcm24");
    assert_eq!(export_res["frames"], 96_000);
    let master_reader = hound::WavReader::open(&master_path).unwrap();
    assert_eq!(master_reader.spec().bits_per_sample, 24);
    assert_eq!(master_reader.spec().sample_format, hound::SampleFormat::Int);
}

#[test]
fn analyze_audio_and_compare_audio_ab_via_tool_registry() {
    let dir = tempfile::tempdir().unwrap();
    let registry = ToolRegistry::with_default_tools();
    let mut ctx = ToolContext::new(Project::new("Analyze Test", 48_000));

    // 1. 1 kHz mono sine wave at -14 dBFS RMS => sample peak ~ -10.99 dBFS, mid band dominant, peak ~1000 Hz.
    let sine_path = dir.path().join("sine_1khz_m14.wav");
    let amp_m14_rms = (std::f64::consts::SQRT_2 * 10.0_f64.powf(-14.0 / 20.0)) as f32;
    write_sine_wav(&sine_path, 48_000, 48_000 * 2, 1000.0, amp_m14_rms);

    let res_sine = registry
        .execute(
            "analyze_audio",
            json!({ "path": sine_path.to_string_lossy() }),
            &mut ctx,
        )
        .unwrap();
    assert!((res_sine["rms_dbfs"].as_f64().unwrap() - (-14.0)).abs() < 0.05);
    assert!((res_sine["sample_peak_dbfs"]["max"].as_f64().unwrap() - (-10.99)).abs() < 0.05);
    assert!((res_sine["integrated_lufs"].as_f64().unwrap() - (-14.0)).abs() < 0.25);
    assert!(
        (res_sine["bands"]["mid"]["avg_dbfs"].as_f64().unwrap() - (-14.0)).abs() < 0.2,
        "mid={}",
        res_sine["bands"]["mid"]
    );
    assert!(
        (res_sine["dominant_peaks_hz"][0]["freq_hz"]
            .as_f64()
            .unwrap()
            - 1000.0)
            .abs()
            < 1.5
    );

    // 2. Phase-inverted stereo signal (R = -L) => stereo_correlation ~ -1.0 and phase warning.
    let inv_path = dir.path().join("phase_inverted.wav");
    let mut inv_samples = Vec::with_capacity(48_000 * 2);
    for n in 0..48_000 {
        let t = n as f32 / 48_000.0;
        let v = 0.25 * (TAU * 90.0 * t).sin() + 0.25 * (TAU * 1000.0 * t).sin();
        inv_samples.push(v);
        inv_samples.push(-v);
    }
    write_stereo_wav_f32(&inv_path, 48_000, &inv_samples);

    let res_inv = registry
        .execute(
            "analyze_audio",
            json!({ "path": inv_path.to_string_lossy() }),
            &mut ctx,
        )
        .unwrap();
    assert!((res_inv["stereo_correlation"].as_f64().unwrap() - (-1.0)).abs() < 1e-3);
    assert!((res_inv["low_end_correlation"].as_f64().unwrap() - (-1.0)).abs() < 1e-2);
    let inv_warnings = res_inv["warnings"].as_array().unwrap();
    assert!(
        inv_warnings
            .iter()
            .any(|w| w.as_str().unwrap().contains("phase cancellation"))
    );

    // 3. Clipped WAV => has_clipping == true, clipped_samples > 0.
    let clip_path = dir.path().join("clipped.wav");
    write_sine_wav(&clip_path, 48_000, 24_000, 440.0, 1.25);
    let res_clip = registry
        .execute(
            "analyze_audio",
            json!({ "path": clip_path.to_string_lossy() }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(res_clip["has_clipping"], true);
    assert!(res_clip["clipped_samples"].as_u64().unwrap() > 0);

    // 4. Silent WAV => is_silent == true.
    let silent_path = dir.path().join("silent.wav");
    write_stereo_wav_f32(&silent_path, 48_000, &vec![0.0f32; 48_000 * 2]);
    let res_silent = registry
        .execute(
            "analyze_audio",
            json!({ "path": silent_path.to_string_lossy() }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(res_silent["is_silent"], true);
    assert_eq!(res_silent["silence_ratio"], 1.0);

    // 5. compare_audio_ab: A vs B (-6 dB attenuated) => delta_integrated_lufs ~ -6.0, delta_true_peak_dbtp ~ -6.0.
    let path_a = dir.path().join("ref_a.wav");
    let path_b = dir.path().join("attenuated_b.wav");
    let samples_a: Vec<f32> = (0..48_000 * 2)
        .map(|i| {
            let frame = i / 2;
            0.5 * (TAU * 1000.0 * frame as f32 / 48_000.0).sin()
        })
        .collect();
    let gain_m6 = 10.0_f32.powf(-6.0 / 20.0);
    let samples_b: Vec<f32> = samples_a.iter().map(|&s| s * gain_m6).collect();
    write_stereo_wav_f32(&path_a, 48_000, &samples_a);
    write_stereo_wav_f32(&path_b, 48_000, &samples_b);

    let cmp = registry
        .execute(
            "compare_audio_ab",
            json!({
                "path_a": path_a.to_string_lossy(),
                "path_b": path_b.to_string_lossy(),
            }),
            &mut ctx,
        )
        .unwrap();
    assert!((cmp["delta_integrated_lufs"].as_f64().unwrap() - (-6.0)).abs() < 0.05);
    assert!((cmp["delta_true_peak_dbtp"].as_f64().unwrap() - (-6.0)).abs() < 0.05);
    assert!((cmp["delta_bands_db"]["mid"].as_f64().unwrap() - (-6.0)).abs() < 0.05);

    // 6. Inline render_range analysis when path is omitted.
    registry
        .execute(
            "project_set_transport",
            json!({ "bpm": 240.0, "time_sig_num": 4, "time_sig_den": 4 }),
            &mut ctx,
        )
        .unwrap();
    registry
        .execute(
            "audio_clip_import",
            json!({
                "path": sine_path.to_string_lossy(),
                "name": "Inline Tone",
                "start_bars": 0.0
            }),
            &mut ctx,
        )
        .unwrap();
    let inline = registry
        .execute(
            "analyze_audio",
            json!({ "mode": "bars", "start": 0.0, "end": 1.0 }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(inline["channels"], 2);
    assert_eq!(inline["frames"], 48_000);
    assert_eq!(inline["is_silent"], false);
    assert!((inline["dominant_peaks_hz"][0]["freq_hz"].as_f64().unwrap() - 1000.0).abs() < 2.0);

    // 7. Validation errors: conflicting path + render mode, and missing WAV file.
    let err_conflict = registry
        .execute(
            "analyze_audio",
            json!({ "path": sine_path.to_string_lossy(), "mode": "bars", "start": 0.0, "end": 1.0 }),
            &mut ctx,
        )
        .unwrap_err();
    assert!(matches!(err_conflict, ToolError::InvalidArguments(_)));

    let err_missing = registry
        .execute(
            "analyze_audio",
            json!({ "path": dir.path().join("does_not_exist.wav").to_string_lossy() }),
            &mut ctx,
        )
        .unwrap_err();
    assert!(matches!(err_missing, ToolError::NotFound(_)));
}

#[test]
fn catalog_list_plugins_filters_by_query_format_category_and_limit() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();

    // Create mock VST3 bundles, VST2, CLAP, and LV2 entries.
    let synth_bin = root
        .join("Klyntone Noctyra.vst3")
        .join("Contents")
        .join(if cfg!(windows) {
            "x86_64-win"
        } else {
            "x86_64-linux"
        })
        .join(if cfg!(windows) {
            "Klyntone Noctyra.vst3"
        } else {
            "Klyntone Noctyra.so"
        });
    std::fs::create_dir_all(synth_bin.parent().unwrap()).unwrap();
    std::fs::write(&synth_bin, b"mock").unwrap();

    let fx_bin = root
        .join("WarmPlate.vst3")
        .join("Contents")
        .join(if cfg!(windows) {
            "x86_64-win"
        } else {
            "x86_64-linux"
        })
        .join(if cfg!(windows) {
            "WarmPlate.vst3"
        } else {
            "WarmPlate.so"
        });
    std::fs::create_dir_all(fx_bin.parent().unwrap()).unwrap();
    std::fs::write(&fx_bin, b"mock").unwrap();

    let vst2_ext = if cfg!(windows) { "dll" } else { "so" };
    std::fs::write(root.join(format!("TapeComp.{vst2_ext}")), b"mock").unwrap();
    std::fs::write(root.join("AirEQ.clap"), b"mock").unwrap();

    let registry = ToolRegistry::with_default_tools();
    let mut ctx = ToolContext::new(Project::new("Catalog Test", 48_000));
    let search_paths = vec![root.to_string_lossy().to_string()];

    // Unfiltered external scan.
    let all = registry
        .execute(
            "catalog_list_plugins",
            json!({ "search_paths": search_paths }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(all["total_matched"], 4);

    // Filter by category = instrument -> only Klyntone Noctyra.
    let insts = registry
        .execute(
            "catalog_list_plugins",
            json!({
                "search_paths": search_paths,
                "category": "instrument"
            }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(insts["total_matched"], 1);
    assert_eq!(insts["plugins"][0]["name"], "Klyntone Noctyra");
    assert_eq!(insts["plugins"][0]["is_klyntone_native"], true);
    assert_eq!(insts["plugins"][0]["format"], "vst3");

    // Filter by format = clap.
    let claps = registry
        .execute(
            "catalog_list_plugins",
            json!({
                "search_paths": search_paths,
                "format": "clap"
            }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(claps["total_matched"], 1);
    assert_eq!(claps["plugins"][0]["name"], "AirEQ");

    // Filter by query + limit.
    let limited = registry
        .execute(
            "catalog_list_plugins",
            json!({
                "search_paths": search_paths,
                "include_builtin": true,
                "limit": 2
            }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(limited["returned"], 2);
    assert!(limited["total_matched"].as_u64().unwrap() > 4);

    let query_hit = registry
        .execute(
            "catalog_list_plugins",
            json!({
                "search_paths": search_paths,
                "query": "noctyra"
            }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(query_hit["total_matched"], 1);
}

#[test]
fn plugin_load_bypass_remove_and_error_handling() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();

    let synth_bundle = root.join("DemoSynth.vst3");
    let synth_bin = synth_bundle
        .join("Contents")
        .join(if cfg!(windows) {
            "x86_64-win"
        } else {
            "x86_64-linux"
        })
        .join(if cfg!(windows) {
            "DemoSynth.vst3"
        } else {
            "DemoSynth.so"
        });
    std::fs::create_dir_all(synth_bin.parent().unwrap()).unwrap();
    std::fs::write(&synth_bin, b"not-a-real-elf").unwrap();

    let clap_file = root.join("Unsupported.clap");
    std::fs::write(&clap_file, b"mock").unwrap();

    let registry = ToolRegistry::with_default_tools();
    let mut ctx = ToolContext::new(Project::new("Plugin Lifecycle", 48_000));

    let inst_track = registry
        .execute(
            "track_create",
            json!({ "kind": "instrument", "name": "Lead" }),
            &mut ctx,
        )
        .unwrap();
    let inst_track_id = inst_track["track_id"].as_str().unwrap().to_string();

    let audio_track = registry
        .execute(
            "track_create",
            json!({ "kind": "audio", "name": "Vox" }),
            &mut ctx,
        )
        .unwrap();
    let audio_track_id = audio_track["track_id"].as_str().unwrap().to_string();

    // Missing plugin returns NotFound.
    let err_missing = registry
        .execute(
            "plugin_load",
            json!({
                "track_id": inst_track_id,
                "path": root.join("DoesNotExist.vst3").to_string_lossy()
            }),
            &mut ctx,
        )
        .unwrap_err();
    assert!(matches!(err_missing, ToolError::NotFound(_)));

    let err_missing_id = registry
        .execute(
            "plugin_load",
            json!({
                "track_id": inst_track_id,
                "plugin_id": "nonexistent-plugin-xyz",
                "search_paths": [root.to_string_lossy()]
            }),
            &mut ctx,
        )
        .unwrap_err();
    assert!(matches!(err_missing_id, ToolError::NotFound(_)));

    // CLAP hosting is explicitly rejected with Validation.
    let err_clap = registry
        .execute(
            "plugin_load",
            json!({
                "track_id": audio_track_id,
                "path": clap_file.to_string_lossy()
            }),
            &mut ctx,
        )
        .unwrap_err();
    assert!(matches!(err_clap, ToolError::Validation(_)));

    // Loading instrument role onto master or audio track is rejected.
    let err_master_inst = registry
        .execute(
            "plugin_load",
            json!({
                "track_id": "master",
                "path": synth_bundle.to_string_lossy(),
                "role": "instrument"
            }),
            &mut ctx,
        )
        .unwrap_err();
    assert!(matches!(err_master_inst, ToolError::Validation(_)));

    let err_audio_inst = registry
        .execute(
            "plugin_load",
            json!({
                "track_id": audio_track_id,
                "path": synth_bundle.to_string_lossy(),
                "role": "instrument"
            }),
            &mut ctx,
        )
        .unwrap_err();
    assert!(matches!(err_audio_inst, ToolError::Validation(_)));

    // Load DemoSynth onto instrument track -> auto-places in instrument slot.
    let loaded = registry
        .execute(
            "plugin_load",
            json!({
                "track_id": inst_track_id,
                "plugin_id": "DemoSynth",
                "search_paths": [root.to_string_lossy()]
            }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(loaded["role"], "instrument");
    assert_eq!(loaded["bypassed"], false);
    let slot_id = loaded["slot_id"].as_str().unwrap().to_string();

    // Bypass toggle and explicit set.
    let toggled = registry
        .execute(
            "plugin_bypass",
            json!({ "track_id": inst_track_id, "slot_id": slot_id }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(toggled["bypassed"], true);

    let unbypassed = registry
        .execute(
            "plugin_bypass",
            json!({ "track_id": inst_track_id, "slot_id": slot_id, "bypassed": false }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(unbypassed["bypassed"], false);

    // Inspecting parameters on an invalid/corrupt dummy binary fails cleanly with ToolError::Plugin.
    let err_corrupt = registry
        .execute(
            "plugin_params_list",
            json!({ "track_id": inst_track_id, "slot_id": slot_id }),
            &mut ctx,
        )
        .unwrap_err();
    assert!(matches!(err_corrupt, ToolError::Plugin(_)));

    // Remove slot and undo restoration.
    let removed = registry
        .execute(
            "plugin_remove",
            json!({ "track_id": inst_track_id, "slot_id": slot_id }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(removed["removed_slot_id"], slot_id);
    assert_eq!(removed["role"], "instrument");

    let summary_after = registry
        .execute("project_get_summary", Value::Null, &mut ctx)
        .unwrap();
    assert_eq!(summary_after["tracks"][0]["has_instrument"], false);

    registry
        .execute("agent_undo_last_turn", json!({}), &mut ctx)
        .unwrap();
    let summary_restored = registry
        .execute("project_get_summary", Value::Null, &mut ctx)
        .unwrap();
    assert_eq!(summary_restored["tracks"][0]["has_instrument"], true);
    assert_eq!(summary_restored["tracks"][0]["instrument_slot_id"], slot_id);
}

#[test]
fn builtin_plugin_params_presets_and_automation_affect_offline_render() {
    let dir = tempfile::tempdir().unwrap();
    let sine_path = dir.path().join("tone_1k.wav");
    write_sine_wav(&sine_path, 48_000, 48_000 * 2, 1000.0, 0.5);

    let preset_dir = dir.path().join("presets");
    std::fs::create_dir_all(&preset_dir).unwrap();
    std::fs::write(
        preset_dir.join("QuietMinus12.json"),
        serde_json::to_vec_pretty(&json!({
            "name": "QuietMinus12",
            "builtin": "gain",
            "params": { "0": -12.0 }
        }))
        .unwrap(),
    )
    .unwrap();

    let registry = ToolRegistry::with_default_tools();
    let mut ctx = ToolContext::new(Project::new("Automation Demo", 48_000))
        .with_render_dir(dir.path().join("renders"));

    // BPM 120 -> 2 beats/sec -> 2 seconds = 4 beats.
    let imported = registry
        .execute(
            "audio_clip_import",
            json!({ "path": sine_path.to_string_lossy(), "name": "Sine" }),
            &mut ctx,
        )
        .unwrap();
    let track_id = imported["track_id"].as_str().unwrap().to_string();

    // Load built-in 'gain' via plugin_load, inspect/set params, list & load preset.
    let loaded = registry
        .execute(
            "plugin_load",
            json!({
                "track_id": track_id,
                "plugin_id": "gain",
                "format": "builtin"
            }),
            &mut ctx,
        )
        .unwrap();
    let slot_id = loaded["slot_id"].as_str().unwrap().to_string();
    assert_eq!(loaded["format"], "builtin");

    let params_list = registry
        .execute(
            "plugin_params_list",
            json!({
                "track_id": track_id,
                "slot_id": slot_id,
                "query": "gain",
                "limit": 5
            }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(params_list["filtered_params"], 1);
    assert_eq!(params_list["params"][0]["name"], "Gain");

    let params_set = registry
        .execute(
            "plugin_params_set",
            json!({
                "track_id": track_id,
                "slot_id": slot_id,
                "params": { "Gain": -6.0 }
            }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(params_set["updated"][0]["value"], -6.0);

    let presets = registry
        .execute(
            "plugin_presets_list",
            json!({
                "track_id": track_id,
                "slot_id": slot_id,
                "preset_dirs": [preset_dir.to_string_lossy()]
            }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(presets["total_presets"], 1);
    assert_eq!(presets["presets"][0]["name"], "QuietMinus12");

    let loaded_preset = registry
        .execute(
            "plugin_preset_load",
            json!({
                "track_id": track_id,
                "slot_id": slot_id,
                "preset_name": "QuietMinus12",
                "preset_dirs": [preset_dir.to_string_lossy()]
            }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(loaded_preset["loaded_preset"], "QuietMinus12");

    // Verify preset updated the param to -12 dB.
    let params_after_preset = registry
        .execute(
            "plugin_params_list",
            json!({ "track_id": track_id, "slot_id": slot_id }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(params_after_preset["params"][0]["value"], -12.0);

    // Set TrackGain automation: 0 dB at beat 0..1, dropping to -24 dB by beat 3..4.
    let curve_empty = registry
        .execute(
            "automation_get_curve",
            json!({ "track_id": track_id, "target_type": "gain" }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(curve_empty["exists"], false);

    let curve_set = registry
        .execute(
            "automation_set_curve",
            json!({
                "track_id": track_id,
                "target_type": "gain",
                "points": [
                    { "beat": 0.0, "value": 0.0 },
                    { "beat": 1.0, "value": 0.0 },
                    { "beat": 3.0, "value": -24.0 }
                ]
            }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(curve_set["point_count"], 3);

    // Upsert an extra point on the same lane and also automate the built-in DSP param.
    let curve_upsert = registry
        .execute(
            "automation_set_curve",
            json!({
                "track_id": track_id,
                "target_type": "gain",
                "mode": "upsert",
                "points": [
                    { "beat": 4.0, "value": -24.0 }
                ]
            }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(curve_upsert["point_count"], 4);

    let dsp_curve = registry
        .execute(
            "automation_set_curve",
            json!({
                "track_id": track_id,
                "target_type": "param",
                "slot_id": slot_id,
                "param": "Gain",
                "points": [
                    { "beat": 0.0, "value": 0.0 },
                    { "beat": 4.0, "value": 0.0 }
                ]
            }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(dsp_curve["point_count"], 2);

    let curve_read = registry
        .execute(
            "automation_get_curve",
            json!({ "track_id": track_id, "target_type": "gain" }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(curve_read["exists"], true);
    assert_eq!(curve_read["points"].as_array().unwrap().len(), 4);

    // Invalid automation value must fail cleanly.
    let err_range = registry
        .execute(
            "automation_set_curve",
            json!({
                "track_id": track_id,
                "target_type": "pan",
                "points": [{ "beat": 0.0, "value": 2.5 }]
            }),
            &mut ctx,
        )
        .unwrap_err();
    assert!(matches!(err_range, ToolError::Validation(_)));

    // Render beat 0..1 (loud: 0 dB) vs beat 3..4 (quiet: -24 dB) and compare.
    let early = registry
        .execute(
            "render_range",
            json!({ "mode": "beats", "start": 0.0, "end": 1.0, "filename": "early.wav" }),
            &mut ctx,
        )
        .unwrap();
    let late = registry
        .execute(
            "render_range",
            json!({ "mode": "beats", "start": 3.0, "end": 4.0, "filename": "late.wav" }),
            &mut ctx,
        )
        .unwrap();

    let cmp = registry
        .execute(
            "compare_audio_ab",
            json!({
                "path_a": early["path"].as_str().unwrap(),
                "path_b": late["path"].as_str().unwrap()
            }),
            &mut ctx,
        )
        .unwrap();
    assert!(
        (cmp["delta_integrated_lufs"].as_f64().unwrap() - (-24.0)).abs() < 0.5,
        "expected ~-24 LUFS drop from automation, got {}",
        cmp["delta_integrated_lufs"]
    );
}

#[test]
fn real_klyntone_noctyra_vst3_params_state_and_offline_render() {
    let registry = ToolRegistry::with_default_tools();
    let mut ctx = ToolContext::new(Project::new("Noctyra Test", 48_000));

    let catalog = registry
        .execute(
            "catalog_list_plugins",
            json!({ "query": "Klyntone Noctyra", "format": "vst3", "category": "instrument" }),
            &mut ctx,
        )
        .unwrap();
    if catalog["total_matched"].as_u64().unwrap_or(0) == 0 {
        // Skip cleanly on environments where Klyntone Noctyra.vst3 is not installed.
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    ctx = ctx.with_render_dir(dir.path());

    let track = registry
        .execute(
            "track_create",
            json!({ "kind": "instrument", "name": "Noctyra Lead" }),
            &mut ctx,
        )
        .unwrap();
    let track_id = track["track_id"].as_str().unwrap().to_string();

    let loaded = registry
        .execute(
            "plugin_load",
            json!({ "track_id": track_id, "plugin_id": "Klyntone Noctyra", "format": "vst3" }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(loaded["role"], "instrument");
    let slot_id = loaded["slot_id"].as_str().unwrap().to_string();

    let params = registry
        .execute(
            "plugin_params_list",
            json!({
                "track_id": track_id,
                "slot_id": slot_id,
                "query": "Master Gain",
                "limit": 10
            }),
            &mut ctx,
        )
        .unwrap();
    assert!(params["total_params"].as_u64().unwrap() > 100);
    assert_eq!(params["filtered_params"], 1);
    assert_eq!(params["params"][0]["name"], "Master Gain");

    let updated = registry
        .execute(
            "plugin_params_set",
            json!({
                "track_id": track_id,
                "slot_id": slot_id,
                "params": { "Master Gain": 0.9 }
            }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(updated["state_saved"], true);
    let slot_uuid = klyntone_core::PluginSlotId(uuid::Uuid::parse_str(&slot_id).unwrap());
    assert!(ctx.plugin_states.contains_key(&slot_uuid));

    registry
        .execute(
            "midi_clip_create",
            json!({
                "track_id": track_id,
                "name": "Note",
                "start_beats": 0.0,
                "duration_beats": 2.0,
                "notes": [
                    { "pitch": 60, "velocity": 110, "start_beats": 0.0, "duration_beats": 1.5 }
                ]
            }),
            &mut ctx,
        )
        .unwrap();

    let analysis = registry
        .execute(
            "analyze_audio",
            json!({ "mode": "beats", "start": 0.0, "end": 2.0 }),
            &mut ctx,
        )
        .unwrap();
    assert_eq!(analysis["is_silent"], false);
}

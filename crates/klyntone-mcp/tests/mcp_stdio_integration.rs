use std::f32::consts::TAU;
use std::io::{BufReader, Cursor, Write};
use std::process::{Command, Stdio};

use klyntone_agent_tools::ToolContext;
use klyntone_core::Project;
use klyntone_mcp::{CliAction, HeadlessExecutor, McpServer, parse_cli_args};
use serde_json::{Value, json};

fn send_lines(server: &mut McpServer<HeadlessExecutor>, requests: &[Value]) -> Vec<Value> {
    let mut input = String::new();
    for req in requests {
        input.push_str(&serde_json::to_string(req).unwrap());
        input.push('\n');
    }

    let reader = BufReader::new(Cursor::new(input.into_bytes()));
    let mut out_bytes = Vec::new();
    server.run(reader, &mut out_bytes).unwrap();

    let out_str = String::from_utf8(out_bytes).unwrap();
    out_str
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .collect()
}

fn parse_tool_result_json(resp: &Value) -> Value {
    assert!(
        resp.get("error").is_none(),
        "unexpected JSON-RPC error: {resp}"
    );
    let result = &resp["result"];
    assert_eq!(result["isError"], false, "unexpected tool error: {result}");
    let text = result["content"][0]["text"].as_str().unwrap();
    serde_json::from_str(text).unwrap()
}

fn write_sine_wav(path: &std::path::Path, sample_rate: u32, frames: usize, freq_hz: f32, amp: f32) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    for frame in 0..frames {
        let phase = TAU * freq_hz * frame as f32 / sample_rate as f32;
        writer.write_sample(amp * phase.sin()).unwrap();
    }
    writer.finalize().unwrap();
}

#[test]
fn mcp_full_json_rpc_lifecycle_over_memory_buffers() {
    let dir = tempfile::tempdir().unwrap();
    let render_dir = dir.path().join("renders");
    let sine_path = dir.path().join("tone.wav");
    write_sine_wav(&sine_path, 48_000, 48_000, 440.0, 0.25);

    let ctx = ToolContext::new(Project::new("Initial", 48_000)).with_render_dir(&render_dir);
    let mut server = McpServer::new(HeadlessExecutor::new(ctx));

    // 1. Handshake: initialize -> notifications/initialized (no reply) -> ping -> tools/list
    let handshake = send_lines(
        &mut server,
        &[
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": {},
                    "clientInfo": { "name": "test-client", "version": "1.0" }
                }
            }),
            json!({
                "jsonrpc": "2.0",
                "method": "notifications/initialized"
            }),
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "ping"
            }),
            json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/list"
            }),
        ],
    );

    // Notification must not produce a response line.
    assert_eq!(handshake.len(), 3);
    assert_eq!(handshake[0]["id"], 1);
    assert_eq!(handshake[0]["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(handshake[0]["result"]["serverInfo"]["name"], "klyntone-mcp");
    assert_eq!(handshake[1]["id"], 2);
    assert_eq!(handshake[1]["result"], json!({}));

    assert_eq!(handshake[2]["id"], 3);
    let tools = handshake[2]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 43);
    assert!(
        tools
            .iter()
            .any(|t| t["name"] == "project_create" && t["inputSchema"]["type"] == "object")
    );
    assert!(tools.iter().any(|t| t["name"] == "catalog_list_plugins"));
    assert!(tools.iter().any(|t| t["name"] == "automation_set_curve"));

    // 2. Tool calls: project_create -> track_create -> midi_clip_create -> midi_notes_set
    let step1 = send_lines(
        &mut server,
        &[
            json!({
                "jsonrpc": "2.0",
                "id": 10,
                "method": "tools/call",
                "params": {
                    "name": "project_create",
                    "arguments": { "name": "MCP Song", "bpm": 120.0, "sample_rate": 48000 }
                }
            }),
            json!({
                "jsonrpc": "2.0",
                "id": 11,
                "method": "tools/call",
                "params": {
                    "name": "track_create",
                    "arguments": { "kind": "instrument", "name": "Synth" }
                }
            }),
        ],
    );
    let proj = parse_tool_result_json(&step1[0]);
    assert_eq!(proj["name"], "MCP Song");
    let inst_track = parse_tool_result_json(&step1[1]);
    let inst_track_id = inst_track["track_id"].as_str().unwrap().to_string();

    let step2 = send_lines(
        &mut server,
        &[
            json!({
                "jsonrpc": "2.0",
                "id": 12,
                "method": "tools/call",
                "params": {
                    "name": "midi_clip_create",
                    "arguments": {
                        "track_id": inst_track_id,
                        "name": "Pattern A",
                        "start_beats": 0.0,
                        "duration_beats": 4.0
                    }
                }
            }),
            json!({
                "jsonrpc": "2.0",
                "id": 13,
                "method": "tools/call",
                "params": {
                    "name": "audio_clip_import",
                    "arguments": {
                        "path": sine_path.to_string_lossy(),
                        "name": "Reference Tone"
                    }
                }
            }),
        ],
    );
    let midi_clip = parse_tool_result_json(&step2[0]);
    let clip_id = midi_clip["clip_id"].as_str().unwrap().to_string();
    let audio_import = parse_tool_result_json(&step2[1]);
    assert_eq!(audio_import["name"], "Reference Tone");

    let step3 = send_lines(
        &mut server,
        &[
            json!({
                "jsonrpc": "2.0",
                "id": 14,
                "method": "tools/call",
                "params": {
                    "name": "midi_notes_set",
                    "arguments": {
                        "track_id": inst_track_id,
                        "clip_id": clip_id,
                        "notes": [
                            { "pitch": 60, "velocity": 100, "start_beats": 0.0, "duration_beats": 1.0 },
                            { "pitch": 64, "velocity": 100, "start_beats": 1.0, "duration_beats": 1.0 },
                            { "pitch": 67, "velocity": 100, "start_beats": 2.0, "duration_beats": 1.0 }
                        ]
                    }
                }
            }),
            json!({
                "jsonrpc": "2.0",
                "id": 15,
                "method": "tools/call",
                "params": {
                    "name": "render_range",
                    "arguments": {
                        "mode": "beats",
                        "start": 0.0,
                        "end": 2.0,
                        "filename": "mcp_mix.wav"
                    }
                }
            }),
        ],
    );
    let notes_set = parse_tool_result_json(&step3[0]);
    assert_eq!(notes_set["note_count"], 3);
    let rendered = parse_tool_result_json(&step3[1]);
    let wav_path = rendered["path"].as_str().unwrap().to_string();
    assert!(std::path::Path::new(&wav_path).is_file());

    let step4 = send_lines(
        &mut server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 16,
            "method": "tools/call",
            "params": {
                "name": "analyze_audio",
                "arguments": { "path": wav_path }
            }
        })],
    );
    let analysis = parse_tool_result_json(&step4[0]);
    assert_eq!(analysis["is_silent"], false);
    assert!(
        (analysis["dominant_peaks_hz"][0]["freq_hz"]
            .as_f64()
            .unwrap()
            - 440.0)
            .abs()
            < 2.0
    );
}

#[test]
fn mcp_protocol_and_tool_errors_are_well_formed() {
    let mut server = McpServer::new(HeadlessExecutor::new(ToolContext::new(Project::new(
        "Err", 48_000,
    ))));

    let mut input = String::new();
    input.push_str("{ not valid json }\n");
    input.push_str(
        &serde_json::to_string(&json!({ "jsonrpc": "2.0", "id": 1, "method": "unknown/method" }))
            .unwrap(),
    );
    input.push('\n');
    input.push_str(&serde_json::to_string(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "track_delete", "arguments": { "track_id": "not-a-uuid" } } })).unwrap());
    input.push('\n');
    input.push_str(&serde_json::to_string(&json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "nonexistent_tool", "arguments": {} } })).unwrap());
    input.push('\n');
    input.push_str(&serde_json::to_string(&json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "project_get_summary", "arguments": "not-an-object" } })).unwrap());
    input.push('\n');

    let mut out = Vec::new();
    server
        .run(BufReader::new(Cursor::new(input.into_bytes())), &mut out)
        .unwrap();
    let resps: Vec<Value> = String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();

    assert_eq!(resps.len(), 5);
    assert_eq!(resps[0]["error"]["code"], -32700);
    assert_eq!(resps[1]["error"]["code"], -32601);
    assert_eq!(resps[2]["result"]["isError"], true);
    assert_eq!(resps[3]["result"]["isError"], true);
    assert_eq!(resps[4]["error"]["code"], -32602);
}

#[test]
fn cli_arg_parser_supports_project_render_dir_and_live() {
    let parsed = parse_cli_args([
        "--project".to_string(),
        "/tmp/song.klyntone".to_string(),
        "--render-dir=/tmp/renders".to_string(),
    ])
    .unwrap();
    let CliAction::Run(opts) = parsed else {
        panic!("expected Run action");
    };
    assert_eq!(
        opts.project.as_deref(),
        Some(std::path::Path::new("/tmp/song.klyntone"))
    );
    assert_eq!(
        opts.render_dir.as_deref(),
        Some(std::path::Path::new("/tmp/renders"))
    );
    assert!(!opts.live);

    let err = parse_cli_args([
        "--live".to_string(),
        "--project".to_string(),
        "/tmp/song.klyntone".to_string(),
    ])
    .unwrap_err();
    assert!(err.contains("--project"));

    assert_eq!(
        parse_cli_args(["--help".to_string()]).unwrap(),
        CliAction::Help
    );
    assert_eq!(
        parse_cli_args(["--version".to_string()]).unwrap(),
        CliAction::Version
    );
}

#[test]
fn binary_stdio_pipe_has_clean_stdout_and_handles_project_flag() {
    let dir = tempfile::tempdir().unwrap();
    let project_path = dir.path().join("saved.klyntone");
    let mut project = Project::new("Persisted MCP Project", 48_000);
    project.tempo.bpm = 135.0;
    project.save(&project_path).unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_klyntone-mcp"))
        .arg("--project")
        .arg(&project_path)
        .arg("--render-dir")
        .arg(dir.path().join("renders"))
        .env("RUST_LOG", "info")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    {
        let stdin = child.stdin.as_mut().unwrap();
        let reqs = [
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } }),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "project_get_summary", "arguments": {} } }),
        ];
        for r in reqs {
            writeln!(stdin, "{}", serde_json::to_string(&r).unwrap()).unwrap();
        }
    }

    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout_str = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<Value> = stdout_str
        .lines()
        .map(|l| {
            serde_json::from_str::<Value>(l)
                .unwrap_or_else(|e| panic!("non-JSON line on stdout ({e}): {l}"))
        })
        .collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["id"], 1);
    let summary = parse_tool_result_json(&lines[1]);
    assert_eq!(summary["name"], "Persisted MCP Project");
    assert_eq!(summary["tempo"]["bpm"], 135.0);

    // Tracing logs must go only to stderr, never stdout.
    let stderr_str = String::from_utf8_lossy(&output.stderr);
    assert!(stderr_str.contains("starting klyntone-mcp"));
}

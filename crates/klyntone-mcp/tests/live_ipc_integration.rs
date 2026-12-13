use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use klyntone_agent_tools::{ToolContext, ToolRegistry};
use klyntone_core::Project;
use klyntone_mcp::{
    ExecutorError, IpcRequest, IpcRequestEnvelope, IpcResponse, LiveIpcExecutor, LiveIpcServer,
    LiveSessionInfo, ToolExecutor, companion_session_path, send_raw_envelope,
};
use serde_json::{Value, json};

struct LiveHostHandle {
    session: LiveSessionInfo,
    session_file: Option<PathBuf>,
    socket_file: Option<PathBuf>,
    ctx: Arc<Mutex<ToolContext>>,
    stop: Arc<AtomicBool>,
    join: Option<thread::JoinHandle<()>>,
}

impl LiveHostHandle {
    fn shutdown(mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for LiveHostHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

fn spawn_live_host(socket_or_session: Option<PathBuf>, project: Project) -> LiveHostHandle {
    let server = LiveIpcServer::start_headless(socket_or_session).unwrap();
    let session = server.session_info().clone();
    let session_file = server.session_file().map(PathBuf::from);
    let socket_file = server.socket_file().map(PathBuf::from);

    let ctx = Arc::new(Mutex::new(ToolContext::new(project)));
    let ctx_worker = Arc::clone(&ctx);
    let stop = Arc::new(AtomicBool::new(false));
    let stop_worker = Arc::clone(&stop);

    let join = thread::spawn(move || {
        let registry = ToolRegistry::with_default_tools();
        while !stop_worker.load(Ordering::Acquire) {
            match server.recv_timeout(Duration::from_millis(20)) {
                Ok(cmd) => {
                    let response = match cmd.request {
                        IpcRequest::Ping => IpcResponse::Pong,
                        IpcRequest::ListTools => IpcResponse::Tools(registry.list_tools()),
                        IpcRequest::BeginTurn { label } => {
                            let mut guard = ctx_worker.lock().unwrap();
                            guard.history.begin_transaction(label);
                            IpcResponse::TurnAck
                        }
                        IpcRequest::EndTurn { commit } => {
                            let mut guard = ctx_worker.lock().unwrap();
                            if !guard.history.in_transaction() {
                                IpcResponse::Error("no active turn transaction".to_string())
                            } else if commit {
                                guard.history.commit_transaction();
                                IpcResponse::TurnAck
                            } else {
                                guard.history.rollback_transaction();
                                IpcResponse::TurnAck
                            }
                        }
                        IpcRequest::CallTool { name, arguments } => {
                            let mut guard = ctx_worker.lock().unwrap();
                            match registry.execute(&name, arguments, &mut guard) {
                                Ok(val) => IpcResponse::ToolOutput(val),
                                Err(err) => IpcResponse::Error(err.to_string()),
                            }
                        }
                    };
                    let _ = cmd.reply_tx.send(response);
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    });

    LiveHostHandle {
        session,
        session_file,
        socket_file,
        ctx,
        stop,
        join: Some(join),
    }
}

#[test]
fn live_ipc_protocol_ping_auth_list_tools_and_turn_undo() {
    let dir = tempfile::tempdir().unwrap();
    let sock = dir.path().join("klyntone-live.sock");

    let mut project = Project::new("Live IPC Song", 48_000);
    project.tempo.bpm = 124.0;
    let host = spawn_live_host(Some(sock.clone()), project);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let sock_mode = std::fs::metadata(&sock).unwrap().permissions().mode() & 0o777;
        assert_eq!(sock_mode, 0o600);
        let sess_mode = std::fs::metadata(companion_session_path(&sock))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(sess_mode, 0o600);
    }

    // 1. Invalid token must be rejected.
    let bad_resp = send_raw_envelope(
        &host.session.endpoint,
        &IpcRequestEnvelope {
            token: "00000000-0000-0000-0000-000000000000".to_string(),
            request: IpcRequest::Ping,
        },
    )
    .unwrap();
    match bad_resp {
        IpcResponse::Error(msg) => assert!(msg.contains("unauthorized"), "got: {msg}"),
        other => panic!("expected Error for invalid token, got {other:?}"),
    }

    // 2. Valid LiveIpcExecutor connects, pings, and lists all tools.
    let mut exec = LiveIpcExecutor::connect(Some(sock.clone())).unwrap();
    exec.ping().unwrap();

    let tools = exec.list_tools().unwrap();
    assert_eq!(
        tools.len(),
        ToolRegistry::with_default_tools().list_tools().len()
    );

    // 3. BeginTurn -> multiple mutating tool calls -> EndTurn(commit: true).
    exec.begin_turn("Compose verse").unwrap();

    let created_track = exec
        .call_tool(
            "track_create",
            json!({ "kind": "instrument", "name": "Bass" }),
        )
        .unwrap();
    let track_id = created_track["track_id"].as_str().unwrap().to_string();

    let created_clip = exec
        .call_tool(
            "midi_clip_create",
            json!({
                "track_id": track_id,
                "start_beats": 0.0,
                "duration_beats": 4.0,
                "name": "Bassline"
            }),
        )
        .unwrap();
    let clip_id = created_clip["clip_id"].as_str().unwrap().to_string();

    exec.call_tool(
        "midi_notes_set",
        json!({
            "track_id": track_id,
            "clip_id": clip_id,
            "notes": [
                { "pitch": 36, "start_beats": 0.0, "duration_beats": 1.0, "velocity": 110 },
                { "pitch": 43, "start_beats": 2.0, "duration_beats": 1.0, "velocity": 100 }
            ]
        }),
    )
    .unwrap();

    exec.end_turn(true).unwrap();

    // Verify all 3 mutations are grouped under one undo entry and undo() reverts all of them.
    {
        let mut guard = host.ctx.lock().unwrap();
        assert_eq!(guard.project().tracks.len(), 1);
        assert_eq!(guard.project().tracks[0].midi_clips.len(), 1);
        assert_eq!(guard.project().tracks[0].midi_clips[0].notes.len(), 2);
        assert_eq!(guard.history.undo_depth(), 1);
        assert_eq!(guard.history.undo_label(), Some("Compose verse"));

        assert!(guard.history.undo());
        assert!(guard.project().tracks.is_empty());
        assert_eq!(guard.history.undo_depth(), 0);
    }

    // 4. BeginTurn -> mutate -> EndTurn(commit: false) rolls back without polluting undo stack.
    exec.begin_turn("Rollback turn").unwrap();
    exec.call_tool(
        "track_create",
        json!({ "kind": "audio", "name": "Temp Audio" }),
    )
    .unwrap();
    exec.end_turn(false).unwrap();

    {
        let guard = host.ctx.lock().unwrap();
        assert!(guard.project().tracks.is_empty());
        assert_eq!(guard.history.undo_depth(), 0);
    }

    // 5. Remote tool error surfaces as ExecutorError::RemoteTool.
    let err = exec.call_tool("nonexistent_tool", json!({})).unwrap_err();
    assert!(matches!(err, ExecutorError::RemoteTool(_)));

    drop(exec);
    let session_file = host.session_file.clone();
    let socket_file = host.socket_file.clone();
    host.shutdown();

    if let Some(sf) = session_file {
        assert!(!sf.exists(), "session file should be removed on shutdown");
    }
    if let Some(sockf) = socket_file {
        assert!(!sockf.exists(), "socket file should be removed on shutdown");
    }
}

#[test]
fn klyntone_mcp_live_stdio_against_in_memory_ipc_server() {
    let dir = tempfile::tempdir().unwrap();
    let sock = dir.path().join("stdio-live.sock");

    let mut project = Project::new("Live Studio Session", 48_000);
    project.tempo.bpm = 138.0;
    let host = spawn_live_host(Some(sock.clone()), project);

    let mut child = Command::new(env!("CARGO_BIN_EXE_klyntone-mcp"))
        .arg("--live")
        .arg("--socket")
        .arg(&sock)
        .env("RUST_LOG", "warn")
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
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
            json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "project_get_summary", "arguments": {} } }),
            json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "track_create", "arguments": { "kind": "instrument", "name": "Live Synth" } } }),
            json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": { "name": "unknown_tool", "arguments": {} } }),
        ];
        for r in reqs {
            writeln!(stdin, "{}", serde_json::to_string(&r).unwrap()).unwrap();
        }
    }

    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "klyntone-mcp --live failed: stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8(output.stdout).unwrap();
    let resps: Vec<Value> = stdout
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(resps.len(), 5);

    // tools/list
    let tools = resps[1]["result"]["tools"].as_array().unwrap();
    assert_eq!(
        tools.len(),
        ToolRegistry::with_default_tools().list_tools().len()
    );

    // project_get_summary
    let summary_text = resps[2]["result"]["content"][0]["text"].as_str().unwrap();
    let summary: Value = serde_json::from_str(summary_text).unwrap();
    assert_eq!(summary["name"], "Live Studio Session");
    assert_eq!(summary["tempo"]["bpm"], 138.0);

    // track_create
    assert_eq!(resps[3]["result"]["isError"], false);
    let track_text = resps[3]["result"]["content"][0]["text"].as_str().unwrap();
    let track_out: Value = serde_json::from_str(track_text).unwrap();
    assert_eq!(track_out["name"], "Live Synth");

    // unknown_tool -> MCP tool error (isError = true), not JSON-RPC internal error
    assert_eq!(resps[4]["result"]["isError"], true);

    // Verify mutation landed on the live server's ToolContext.
    {
        let guard = host.ctx.lock().unwrap();
        assert_eq!(guard.project().tracks.len(), 1);
        assert_eq!(guard.project().tracks[0].name, "Live Synth");
    }

    host.shutdown();
}

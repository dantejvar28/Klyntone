//! Integration tests for `klyntone-agent` covering OpenAI-compatible,
//! Anthropic, Gemini, ACP subprocesses, approval gates, credentials, and `AgentRuntime`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use klyntone_agent::{
    AcpBackend, AgentBackend, AgentConfig, AgentError, AgentEvent, AgentRuntime, AgentSession,
    ApprovalMode, CredentialStore, DirectApiBackend, InMemoryKeyringBackend, MusicalPreset,
    ProviderConfig, ProviderKind, SharedToolExecutor, UserTurn, build_mcp_servers_for_session,
    is_destructive_tool,
};
use klyntone_agent_tools::ToolContext;
use klyntone_core::Project;
use klyntone_mcp::{HeadlessExecutor, LIVE_TOKEN_ENV, LiveSessionInfo};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

#[derive(Debug, Clone)]
struct RecordedRequest {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Value,
}

struct MockResponse {
    status: u16,
    content_type: &'static str,
    chunks: Vec<Vec<u8>>,
}

impl MockResponse {
    fn json(body: Value) -> Self {
        Self {
            status: 200,
            content_type: "application/json",
            chunks: vec![serde_json::to_vec(&body).unwrap()],
        }
    }

    fn sse(chunks: Vec<String>) -> Self {
        Self {
            status: 200,
            content_type: "text/event-stream",
            chunks: chunks.into_iter().map(String::into_bytes).collect(),
        }
    }
}

async fn spawn_mock_http_server<F>(
    handler: F,
) -> (
    String,
    Arc<Mutex<Vec<RecordedRequest>>>,
    tokio::task::JoinHandle<()>,
)
where
    F: Fn(usize, &RecordedRequest) -> MockResponse + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let recorded = Arc::new(Mutex::new(Vec::new()));
    let recorded_clone = Arc::clone(&recorded);
    let handler = Arc::new(handler);

    let handle = tokio::spawn(async move {
        let mut call_idx = 0usize;
        while let Ok((mut stream, _)) = listener.accept().await {
            let current_idx = call_idx;
            call_idx += 1;
            let recorded_inner = Arc::clone(&recorded_clone);
            let handler_inner = Arc::clone(&handler);

            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                let header_end;
                loop {
                    let n = stream.read(&mut tmp).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        header_end = pos + 4;
                        break;
                    }
                }

                let header_str = String::from_utf8_lossy(&buf[..header_end]);
                let mut lines = header_str.split("\r\n");
                let request_line = lines.next().unwrap_or("");
                let mut parts = request_line.split_whitespace();
                let method = parts.next().unwrap_or("").to_string();
                let path = parts.next().unwrap_or("").to_string();

                let mut headers = HashMap::new();
                let mut content_length = 0usize;
                for line in lines {
                    if let Some((k, v)) = line.split_once(':') {
                        let key = k.trim().to_ascii_lowercase();
                        let val = v.trim().to_string();
                        if key == "content-length" {
                            content_length = val.parse().unwrap_or(0);
                        }
                        headers.insert(key, val);
                    }
                }

                while buf.len() < header_end + content_length {
                    let n = stream.read(&mut tmp).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                }

                let body_bytes = &buf[header_end..header_end + content_length];
                let body: Value = if body_bytes.is_empty() {
                    Value::Null
                } else {
                    serde_json::from_slice(body_bytes).unwrap_or(Value::Null)
                };

                let req = RecordedRequest {
                    method,
                    path,
                    headers,
                    body,
                };
                recorded_inner.lock().unwrap().push(req.clone());

                let resp = handler_inner(current_idx, &req);
                let head = format!(
                    "HTTP/1.1 {} OK\r\nContent-Type: {}\r\nConnection: close\r\n\r\n",
                    resp.status, resp.content_type
                );
                let _ = stream.write_all(head.as_bytes()).await;
                for chunk in resp.chunks {
                    let _ = stream.write_all(&chunk).await;
                    let _ = stream.flush().await;
                }
                let _ = stream.shutdown().await;
            });
        }
    });

    (format!("http://{addr}"), recorded, handle)
}

fn make_headless_executor() -> SharedToolExecutor {
    let ctx = ToolContext::new(Project::new("Initial", 48_000));
    let exec = HeadlessExecutor::new(ctx);
    SharedToolExecutor::new(exec)
}

fn memory_credentials(provider_id: &str, key: &str) -> Arc<CredentialStore> {
    let store = CredentialStore::with_in_memory();
    store.set_api_key(provider_id, key).unwrap();
    Arc::new(store)
}

#[tokio::test]
async fn openai_streaming_multi_round_tool_calling_and_models() {
    let (base_url, recorded, server_handle) = spawn_mock_http_server(|_idx, req| {
        if req.method == "GET" && req.path == "/v1/models" {
            return MockResponse::json(json!({
                "data": [
                    { "id": "gpt-4o" },
                    { "id": "o3-mini" }
                ]
            }));
        }

        let messages = req.body["messages"].as_array().unwrap();
        let has_tool_result = messages.iter().any(|m| m["role"] == "tool");
        if !has_tool_result {
            // Split SSE chunks arbitrarily across lines/JSON to test incremental SseParser + delta assembly.
            let c1 = "data: {\"choices\":[{\"delta\":{\"content\":\"Setting \"}}]}\n\n".to_string();
            let c2 = "data: {\"choices\":[{\"delta\":{\"content\":\"up... \",\"tool_calls\":[{\"index\":0,\"id\":\"call_proj\",\"function\":{\"name\":\"project_create\",\"arguments\":\"{\\\"name\\\":\\\"Test\"}}]}}]}\n\n".to_string();
            let c3 = "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\" Song\\\",\\\"bpm\\\":132.0}\"}},{\"index\":1,\"id\":\"call_trk\",\"function\":{\"name\":\"track_create\",\"arguments\":\"{\\\"kind\\\":\\\"instrument\\\",\\\"name\\\":\\\"Lead\\\"}\"}}]}}]}\n\n".to_string();
            let c4 = "data: [DONE]\n\n".to_string();
            MockResponse::sse(vec![c1, c2, c3, c4])
        } else {
            MockResponse::sse(vec![
                "data: {\"choices\":[{\"delta\":{\"content\":\"Project and track ready!\"}}]}\n\n".to_string(),
                "data: [DONE]\n\n".to_string(),
            ])
        }
    })
    .await;

    let mut cfg = ProviderConfig::openai();
    cfg.base_url = Some(format!("{base_url}/v1"));
    let creds = memory_credentials("openai", "sk-test-openai");
    let tools = make_headless_executor();
    let backend = DirectApiBackend::new(cfg, creds, tools.clone());

    let models = backend.list_models().await.unwrap();
    assert_eq!(models.len(), 2);
    assert_eq!(models[0].id, "gpt-4o");

    let mut session = AgentSession::new(MusicalPreset::Compose, ApprovalMode::Auto);
    let (tx, mut rx) = mpsc::channel(64);
    backend
        .send_turn(
            &mut session,
            UserTurn::new("Create a 132 BPM song with a Lead track").with_context("Empty project"),
            tx,
        )
        .await
        .unwrap();

    let mut events = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        events.push(ev);
    }

    let full_text: String = events
        .iter()
        .filter_map(|e| match e {
            AgentEvent::TextDelta { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(full_text, "Setting up... Project and track ready!");
    assert!(matches!(
        events.first(),
        Some(AgentEvent::TurnStarted { .. })
    ));
    assert!(matches!(
        events.last(),
        Some(AgentEvent::TurnCompleted { mutated: true, .. })
    ));

    // Verify tools actually mutated the underlying HeadlessExecutor project.
    let summary = tools
        .call_tool("project_get_summary", json!({}))
        .await
        .unwrap();
    assert_eq!(summary["name"], "Test Song");
    assert_eq!(summary["tempo"]["bpm"], 132.0);
    let tracks = summary["tracks"].as_array().unwrap();
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0]["name"], "Lead");

    // Verify Authorization header & round-2 tool messages.
    let reqs = recorded.lock().unwrap();
    assert_eq!(reqs.len(), 3); // GET /v1/models + 2 chat/completions rounds
    assert_eq!(
        reqs[1].headers.get("authorization").map(String::as_str),
        Some("Bearer sk-test-openai")
    );
    assert!(
        reqs[2].body["messages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["role"] == "tool" && m["tool_call_id"] == "call_trk")
    );

    server_handle.abort();
}

#[tokio::test]
async fn ollama_list_models_uses_api_tags() {
    let (base_url, _recorded, server_handle) = spawn_mock_http_server(|_idx, req| {
        assert_eq!(req.path, "/api/tags");
        MockResponse::json(json!({
            "models": [
                { "name": "llama3.2:latest" },
                { "name": "qwen2.5:14b" }
            ]
        }))
    })
    .await;

    let mut cfg = ProviderConfig::ollama();
    cfg.base_url = Some(base_url);
    let creds = Arc::new(CredentialStore::with_in_memory());
    let tools = make_headless_executor();
    let backend = DirectApiBackend::new(cfg, creds, tools);

    let models = backend.list_models().await.unwrap();
    assert_eq!(models.len(), 2);
    assert_eq!(models[0].id, "llama3.2:latest");
    assert_eq!(models[1].id, "qwen2.5:14b");

    server_handle.abort();
}

#[tokio::test]
async fn anthropic_streaming_multi_round_tool_calling() {
    let (base_url, recorded, server_handle) = spawn_mock_http_server(|_idx, req| {
        assert_eq!(req.path, "/v1/messages");
        let messages = req.body["messages"].as_array().unwrap();
        let has_tool_result = messages.iter().any(|m| {
            m["content"]
                .as_array()
                .is_some_and(|arr| arr.iter().any(|b| b["type"] == "tool_result"))
        });

        if !has_tool_result {
            let sse = [
                "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
                "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Working on it...\"}}\n\n",
                "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
                "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":1,\"content_block\":{\"type\":\"tool_use\",\"id\":\"toolu_1\",\"name\":\"track_create\",\"input\":{}}}\n\n",
                "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"kind\\\":\\\"audio\\\",\"}}\n\n",
                "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"\\\"name\\\":\\\"Vocals\\\"}\"}}\n\n",
                "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":1}\n\n",
                "event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n",
            ]
            .into_iter()
            .map(String::from)
            .collect();
            MockResponse::sse(sse)
        } else {
            MockResponse::sse(vec![
                "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\" Added Vocals track.\"}}\n\n".to_string(),
                "event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n".to_string(),
            ])
        }
    })
    .await;

    let mut cfg = ProviderConfig::anthropic();
    cfg.base_url = Some(base_url);
    let creds = memory_credentials("anthropic", "sk-ant-test");
    let tools = make_headless_executor();
    let backend = DirectApiBackend::new(cfg, creds, tools.clone());

    let mut session = AgentSession::new(MusicalPreset::Mix, ApprovalMode::Auto);
    let (tx, mut rx) = mpsc::channel(64);
    backend
        .send_turn(&mut session, UserTurn::new("Add a Vocals track"), tx)
        .await
        .unwrap();

    let mut events = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        events.push(ev);
    }

    let full_text: String = events
        .iter()
        .filter_map(|e| match e {
            AgentEvent::TextDelta { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(full_text, "Working on it... Added Vocals track.");
    assert!(matches!(
        events.last(),
        Some(AgentEvent::TurnCompleted { mutated: true, .. })
    ));

    let summary = tools
        .call_tool("project_get_summary", json!({}))
        .await
        .unwrap();
    let tracks = summary["tracks"].as_array().unwrap();
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0]["name"], "Vocals");

    let reqs = recorded.lock().unwrap();
    assert_eq!(reqs.len(), 2);
    assert_eq!(
        reqs[0].headers.get("x-api-key").map(String::as_str),
        Some("sk-ant-test")
    );
    assert_eq!(
        reqs[0].headers.get("anthropic-version").map(String::as_str),
        Some("2023-06-01")
    );

    server_handle.abort();
}

#[tokio::test]
async fn gemini_streaming_multi_round_tool_calling() {
    let (base_url, recorded, server_handle) = spawn_mock_http_server(|_idx, req| {
        assert_eq!(
            req.path,
            "/v1beta/models/gemini-2.5-flash:streamGenerateContent?alt=sse"
        );
        let contents = req.body["contents"].as_array().unwrap();
        let has_fn_resp = contents.iter().any(|c| {
            c["parts"]
                .as_array()
                .is_some_and(|parts| parts.iter().any(|p| p.get("functionResponse").is_some()))
        });

        if !has_fn_resp {
            MockResponse::sse(vec![
                "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"Creating bass... \"},{\"functionCall\":{\"name\":\"track_create\",\"args\":{\"kind\":\"instrument\",\"name\":\"Sub Bass\"}}}]}}]}\n\n".to_string(),
            ])
        } else {
            MockResponse::sse(vec![
                "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"Sub Bass ready.\"}]}}]}\n\n".to_string(),
            ])
        }
    })
    .await;

    let mut cfg = ProviderConfig::gemini();
    cfg.base_url = Some(base_url);
    let creds = memory_credentials("gemini", "gem-key-123");
    let tools = make_headless_executor();
    let backend = DirectApiBackend::new(cfg, creds, tools.clone());

    let mut session = AgentSession::new(MusicalPreset::SoundDesignFx, ApprovalMode::Auto);
    let (tx, mut rx) = mpsc::channel(64);
    backend
        .send_turn(&mut session, UserTurn::new("Create Sub Bass"), tx)
        .await
        .unwrap();

    let mut events = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        events.push(ev);
    }

    let full_text: String = events
        .iter()
        .filter_map(|e| match e {
            AgentEvent::TextDelta { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(full_text, "Creating bass... Sub Bass ready.");
    assert!(matches!(
        events.last(),
        Some(AgentEvent::TurnCompleted { mutated: true, .. })
    ));

    let summary = tools
        .call_tool("project_get_summary", json!({}))
        .await
        .unwrap();
    assert_eq!(summary["tracks"][0]["name"], "Sub Bass");

    let reqs = recorded.lock().unwrap();
    assert_eq!(reqs.len(), 2);
    assert_eq!(
        reqs[0].headers.get("x-goog-api-key").map(String::as_str),
        Some("gem-key-123")
    );
    assert!(reqs[0].body["tools"][0]["functionDeclarations"].is_array());

    server_handle.abort();
}

#[tokio::test]
async fn approval_mode_confirm_destructive_blocks_and_approves() {
    assert!(!is_destructive_tool(
        "plugin_load",
        &json!({ "plugin_id": "klyntone-noctyra" })
    ));
    assert!(is_destructive_tool(
        "plugin_load",
        &json!({ "plugin_id": "vst3:serum" })
    ));
    assert!(is_destructive_tool(
        "track_delete",
        &json!({ "track_id": "t1" })
    ));
    assert!(!is_destructive_tool(
        "track_create",
        &json!({ "kind": "audio", "name": "A" })
    ));

    let tools = make_headless_executor();
    let created = tools
        .call_tool(
            "track_create",
            json!({ "kind": "audio", "name": "TempTrack" }),
        )
        .await
        .unwrap();
    let track_id = created["track_id"].as_str().unwrap().to_string();

    let track_id_clone = track_id.clone();
    let (base_url, _recorded, server_handle) = spawn_mock_http_server(move |_idx, req| {
        let messages = req.body["messages"].as_array().unwrap();
        let last_is_tool = messages.last().is_some_and(|m| m["role"] == "tool");
        if !last_is_tool {
            let args_json = json!({ "track_id": track_id_clone }).to_string();
            let payload = json!({
                "choices": [{
                    "delta": {
                        "tool_calls": [{
                            "index": 0,
                            "id": "call_del",
                            "function": {
                                "name": "track_delete",
                                "arguments": args_json
                            }
                        }]
                    }
                }]
            });
            MockResponse::sse(vec![
                format!("data: {payload}\n\n"),
                "data: [DONE]\n\n".to_string(),
            ])
        } else {
            MockResponse::sse(vec![
                "data: {\"choices\":[{\"delta\":{\"content\":\"Handled.\"}}]}\n\n".to_string(),
                "data: [DONE]\n\n".to_string(),
            ])
        }
    })
    .await;

    let mut cfg = ProviderConfig::openai();
    cfg.base_url = Some(format!("{base_url}/v1"));
    let creds = memory_credentials("openai", "sk-test");
    let backend = Arc::new(DirectApiBackend::new(cfg, creds, tools.clone()));

    // 1. Reject destructive tool call.
    let (tx, mut rx) = mpsc::channel(32);
    let backend_reject = Arc::clone(&backend);
    let turn_handle = tokio::spawn(async move {
        let mut session =
            AgentSession::new(MusicalPreset::General, ApprovalMode::ConfirmDestructive);
        backend_reject
            .send_turn(&mut session, UserTurn::new("Delete track"), tx)
            .await
    });

    let mut saw_rejection_error = false;
    while let Some(ev) = rx.recv().await {
        match ev {
            AgentEvent::ToolApprovalRequested {
                respond_tx, name, ..
            } => {
                assert_eq!(name, "track_delete");
                respond_tx.send(false).unwrap();
            }
            AgentEvent::ToolCallFinished {
                is_error, output, ..
            } => {
                saw_rejection_error =
                    is_error && output["error"].as_str().unwrap().contains("rejected");
            }
            AgentEvent::TurnCompleted { mutated, .. } => {
                assert!(!mutated);
                break;
            }
            _ => {}
        }
    }
    turn_handle.await.unwrap().unwrap();
    assert!(saw_rejection_error);

    let summary_after_reject = tools
        .call_tool("project_get_summary", json!({}))
        .await
        .unwrap();
    assert_eq!(summary_after_reject["tracks"].as_array().unwrap().len(), 1);

    // 2. Approve destructive tool call.
    let (tx2, mut rx2) = mpsc::channel(32);
    let backend_approve = Arc::clone(&backend);
    let turn_handle2 = tokio::spawn(async move {
        let mut session =
            AgentSession::new(MusicalPreset::General, ApprovalMode::ConfirmDestructive);
        backend_approve
            .send_turn(&mut session, UserTurn::new("Delete track"), tx2)
            .await
    });

    let mut saw_completed_mutated = false;
    while let Some(ev) = rx2.recv().await {
        match ev {
            AgentEvent::ToolApprovalRequested { respond_tx, .. } => {
                respond_tx.send(true).unwrap();
            }
            AgentEvent::ToolCallFinished { is_error, .. } => {
                assert!(!is_error);
            }
            AgentEvent::TurnCompleted { mutated, .. } => {
                saw_completed_mutated = mutated;
                break;
            }
            _ => {}
        }
    }
    turn_handle2.await.unwrap().unwrap();
    assert!(saw_completed_mutated);

    let summary_after_approve = tools
        .call_tool("project_get_summary", json!({}))
        .await
        .unwrap();
    assert_eq!(summary_after_approve["tracks"].as_array().unwrap().len(), 0);

    server_handle.abort();
}

#[tokio::test]
async fn acp_backend_handshake_mcp_injection_and_streaming() {
    let live = LiveSessionInfo {
        endpoint: "/tmp/klyntone-live-test.sock".to_string(),
        token: "secret-live-token".to_string(),
        pid: 9999,
    };
    let servers = build_mcp_servers_for_session("/usr/local/bin/klyntone-mcp", Some(&live));
    assert_eq!(servers.len(), 1);
    assert_eq!(
        servers[0]["args"],
        json!(["--live", "--socket", "/tmp/klyntone-live-test.sock"])
    );
    assert_eq!(
        servers[0]["env"],
        json!([{ "name": LIVE_TOKEN_ENV, "value": "secret-live-token" }])
    );

    let mock_acp_py = r#"
import json, sys

seen_mcp = None
for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    msg = json.loads(line)
    method = msg.get("method")
    req_id = msg.get("id")
    if method == "initialize":
        print(json.dumps({"jsonrpc": "2.0", "id": req_id, "result": {"protocolVersion": 1}}), flush=True)
    elif method == "session/new":
        seen_mcp = msg["params"]["mcpServers"]
        print(json.dumps({"jsonrpc": "2.0", "id": req_id, "result": {"sessionId": "acp-sess-1"}}), flush=True)
    elif method == "session/prompt":
        print(json.dumps({"jsonrpc": "2.0", "method": "session/update", "params": {"update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "Checking session... "}}}}), flush=True)
        print(json.dumps({"jsonrpc": "2.0", "method": "session/update", "params": {"update": {"sessionUpdate": "tool_call", "toolCallId": "tc1", "name": "mcp__klyntone__track_create", "rawInput": {"kind": "instrument", "name": "Pad"}}}}), flush=True)
        print(json.dumps({"jsonrpc": "2.0", "id": 900, "method": "session/request_permission", "params": {"toolCall": {"toolCallId": "tc1", "name": "mcp__klyntone__track_create", "rawInput": {}}, "options": [{"optionId": "allow_1", "kind": "allow_once"}]}}), flush=True)
        perm_line = sys.stdin.readline()
        perm_resp = json.loads(perm_line)
        assert perm_resp["result"]["outcome"]["optionId"] == "allow_1"
        print(json.dumps({"jsonrpc": "2.0", "method": "session/update", "params": {"update": {"sessionUpdate": "tool_call_update", "toolCallId": "tc1", "status": "completed", "rawOutput": {"track_id": "t1", "mcp": seen_mcp}}}}), flush=True)
        print(json.dumps({"jsonrpc": "2.0", "method": "session/update", "params": {"update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "Done!"}}}}), flush=True)
        print(json.dumps({"jsonrpc": "2.0", "id": req_id, "result": {"stopReason": "end_turn"}}), flush=True)
"#;

    let cfg = ProviderConfig {
        id: "mock-acp".to_string(),
        name: "Mock ACP".to_string(),
        kind: ProviderKind::Acp,
        base_url: None,
        default_model: "default".to_string(),
        models: vec!["default".to_string()],
        acp_command: Some("python3".to_string()),
        acp_args: vec!["-u".to_string(), "-c".to_string(), mock_acp_py.to_string()],
        login_command: None,
        login_args: Vec::new(),
        requires_api_key: false,
    };

    let backend = AcpBackend::new(cfg)
        .with_live_session(Some(live))
        .with_mcp_command("/opt/bin/klyntone-mcp");

    let mut session = AgentSession::new(MusicalPreset::General, ApprovalMode::Auto);
    let (tx, mut rx) = mpsc::channel(32);
    backend
        .send_turn(&mut session, UserTurn::new("Add a Pad track"), tx)
        .await
        .unwrap();

    let mut events = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        events.push(ev);
    }

    let text: String = events
        .iter()
        .filter_map(|e| match e {
            AgentEvent::TextDelta { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(text, "Checking session... Done!");

    let finished = events.iter().find_map(|e| match e {
        AgentEvent::ToolCallFinished {
            output, is_error, ..
        } => Some((output, *is_error)),
        _ => None,
    });
    let (out, is_err) = finished.unwrap();
    assert!(!is_err);
    assert_eq!(out["mcp"][0]["command"], "/opt/bin/klyntone-mcp");
    assert_eq!(
        out["mcp"][0]["args"],
        json!(["--live", "--socket", "/tmp/klyntone-live-test.sock"])
    );
    assert!(matches!(
        events.last(),
        Some(AgentEvent::TurnCompleted { mutated: true, .. })
    ));

    backend.shutdown().await.unwrap();
}

#[tokio::test]
async fn acp_backend_supports_cancellation() {
    let slow_acp_py = r#"
import json, sys, time

for line in sys.stdin:
    msg = json.loads(line)
    method = msg.get("method")
    req_id = msg.get("id")
    if method == "initialize":
        print(json.dumps({"jsonrpc": "2.0", "id": req_id, "result": {}}), flush=True)
    elif method == "session/new":
        print(json.dumps({"jsonrpc": "2.0", "id": req_id, "result": {"sessionId": "slow-1"}}), flush=True)
    elif method == "session/prompt":
        print(json.dumps({"jsonrpc": "2.0", "method": "session/update", "params": {"update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "Starting..."}}}}), flush=True)
        time.sleep(30)
"#;

    let cfg = ProviderConfig {
        id: "slow-acp".to_string(),
        name: "Slow ACP".to_string(),
        kind: ProviderKind::Acp,
        base_url: None,
        default_model: "default".to_string(),
        models: vec!["default".to_string()],
        acp_command: Some("python3".to_string()),
        acp_args: vec!["-u".to_string(), "-c".to_string(), slow_acp_py.to_string()],
        login_command: None,
        login_args: Vec::new(),
        requires_api_key: false,
    };

    let backend = Arc::new(AcpBackend::new(cfg));
    let backend_cancel = Arc::clone(&backend);
    let (tx, mut rx) = mpsc::channel(16);

    let handle = tokio::spawn(async move {
        let mut session = AgentSession::default();
        backend
            .send_turn(&mut session, UserTurn::new("Long task"), tx)
            .await
    });

    // Wait for first streamed chunk, then cancel.
    loop {
        if let Some(AgentEvent::TextDelta { .. }) = rx.recv().await {
            break;
        }
    }
    backend_cancel.cancel().await.unwrap();

    let res = handle.await.unwrap();
    assert!(matches!(res, Err(AgentError::Cancelled)));
}

#[test]
fn credential_store_in_memory_and_env_fallback() {
    let store = CredentialStore::with_in_memory();
    assert!(!store.has_api_key("custom_provider_xyz"));
    store
        .set_api_key("custom_provider_xyz", "secret-123")
        .unwrap();
    assert!(store.has_api_key("custom_provider_xyz"));
    assert_eq!(
        store.get_api_key("custom_provider_xyz").unwrap().as_deref(),
        Some("secret-123")
    );
    store.delete_api_key("custom_provider_xyz").unwrap();
    assert_eq!(store.get_api_key("custom_provider_xyz").unwrap(), None);

    // Env var fallback without touching process env.
    let backend = Arc::new(InMemoryKeyringBackend::new());
    let env_store = CredentialStore::with_backend_and_env(backend, |var| match var {
        "OPENAI_API_KEY" => Some("env-openai-key".to_string()),
        "ANTHROPIC_API_KEY" => Some("env-anthropic-key".to_string()),
        "GEMINI_API_KEY" => Some("env-gemini-key".to_string()),
        "OPENROUTER_API_KEY" => Some("env-openrouter-key".to_string()),
        _ => None,
    });

    assert_eq!(
        env_store.get_api_key("openai").unwrap().as_deref(),
        Some("env-openai-key")
    );
    assert_eq!(
        env_store.get_api_key("anthropic").unwrap().as_deref(),
        Some("env-anthropic-key")
    );
    assert_eq!(
        env_store.get_api_key("gemini").unwrap().as_deref(),
        Some("env-gemini-key")
    );
    assert_eq!(
        env_store.get_api_key("openrouter").unwrap().as_deref(),
        Some("env-openrouter-key")
    );

    // Keyring takes precedence over env fallback.
    env_store
        .set_api_key("openai", "keyring-openai-key")
        .unwrap();
    assert_eq!(
        env_store.get_api_key("openai").unwrap().as_deref(),
        Some("keyring-openai-key")
    );
}

#[test]
fn agent_runtime_sync_ui_flow_and_config_persistence() {
    let rt_helper = tokio::runtime::Runtime::new().unwrap();
    let (base_url, _recorded, server_handle) =
        rt_helper.block_on(spawn_mock_http_server(|_idx, req| {
            if req.method == "GET" && req.path == "/v1/models" {
                return MockResponse::json(json!({ "data": [{ "id": "gpt-4o" }] }));
            }
            MockResponse::sse(vec![
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hello \"}}]}\n\n".to_string(),
                "data: {\"choices\":[{\"delta\":{\"content\":\"from runtime!\"}}]}\n\n".to_string(),
                "data: [DONE]\n\n".to_string(),
            ])
        }));

    let mut config = AgentConfig::default();
    let openai = config.provider_by_id_mut("openai").unwrap();
    openai.base_url = Some(format!("{base_url}/v1"));
    config.active_provider_id = "openai".to_string();

    let creds = memory_credentials("openai", "sk-runtime-secret");
    let exec = HeadlessExecutor::new(ToolContext::new(Project::new("Initial", 48_000)));
    let mut runtime = AgentRuntime::new(config, creds, exec).unwrap();

    // Config save/load never writes API keys.
    let tmp = TempDir::new().unwrap();
    let cfg_path = tmp.path().join("agent_config.json");
    runtime.save_config_to(&cfg_path).unwrap();
    let raw_cfg = std::fs::read_to_string(&cfg_path).unwrap();
    assert!(!raw_cfg.contains("sk-runtime-secret"));
    runtime.load_config_from(&cfg_path).unwrap();

    // Synchronous list_models & send_prompt + poll_events loop.
    let models = runtime.list_models().unwrap();
    assert_eq!(models[0].id, "gpt-4o");

    runtime
        .send_prompt("Say hello", Some("120 BPM".to_string()))
        .unwrap();

    let mut collected = Vec::new();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let mut done = false;
    while !done && std::time::Instant::now() < deadline {
        for ev in runtime.poll_events() {
            if matches!(
                ev,
                AgentEvent::TurnCompleted { .. } | AgentEvent::Error { .. }
            ) {
                done = true;
            }
            collected.push(ev);
        }
        if !done {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    assert!(done, "timed out waiting for AgentRuntime turn completion");

    // Wait briefly for BusyGuard drop.
    let busy_deadline = std::time::Instant::now() + Duration::from_secs(1);
    while runtime.is_busy() && std::time::Instant::now() < busy_deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!runtime.is_busy());

    let text: String = collected
        .iter()
        .filter_map(|e| match e {
            AgentEvent::TextDelta { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(text, "Hello from runtime!");

    let snapshot = runtime.session_snapshot();
    assert_eq!(snapshot.messages.len(), 2);

    rt_helper.block_on(async move {
        server_handle.abort();
    });
}

#[tokio::test]
async fn grouped_undo_reverts_entire_agent_turn_in_one_step() {
    let (base_url, _recorded, server_handle) = spawn_mock_http_server(|_idx, req| {
        let messages = req.body["messages"].as_array().unwrap();
        let has_tool = messages.iter().any(|m| m["role"] == "tool");
        if !has_tool {
            let p1 = json!({
                "choices": [{
                    "delta": {
                        "tool_calls": [
                            {
                                "index": 0,
                                "id": "c1",
                                "function": { "name": "track_create", "arguments": "{\"kind\":\"instrument\",\"name\":\"Keys\"}" }
                            },
                            {
                                "index": 1,
                                "id": "c2",
                                "function": { "name": "track_create", "arguments": "{\"kind\":\"audio\",\"name\":\"Guitar\"}" }
                            }
                        ]
                    }
                }]
            });
            MockResponse::sse(vec![format!("data: {p1}\n\n"), "data: [DONE]\n\n".to_string()])
        } else {
            MockResponse::sse(vec![
                "data: {\"choices\":[{\"delta\":{\"content\":\"Created two tracks.\"}}]}\n\n".to_string(),
                "data: [DONE]\n\n".to_string(),
            ])
        }
    })
    .await;

    let mut cfg = ProviderConfig::openai();
    cfg.base_url = Some(format!("{base_url}/v1"));
    let creds = memory_credentials("openai", "sk-undo");
    let tools = make_headless_executor();
    let backend = DirectApiBackend::new(cfg, creds, tools.clone());

    let mut session = AgentSession::new(MusicalPreset::Compose, ApprovalMode::Auto);
    let (tx, _rx) = mpsc::channel(32);
    backend
        .send_turn(&mut session, UserTurn::new("Create two tracks"), tx)
        .await
        .unwrap();

    let summary_before = tools
        .call_tool("project_get_summary", json!({}))
        .await
        .unwrap();
    assert_eq!(summary_before["tracks"].as_array().unwrap().len(), 2);

    // A single `agent_undo_last_turn` should revert BOTH track_create calls at once.
    tools
        .call_tool("agent_undo_last_turn", json!({}))
        .await
        .unwrap();
    let summary_after = tools
        .call_tool("project_get_summary", json!({}))
        .await
        .unwrap();
    assert_eq!(summary_after["tracks"].as_array().unwrap().len(), 0);

    server_handle.abort();
}

#[tokio::test]
async fn acp_list_models_parses_available_models_and_returns_auth_required() {
    let models_py = r#"
import json, sys

for line in sys.stdin:
    msg = json.loads(line)
    method = msg.get("method")
    req_id = msg.get("id")
    if method == "initialize":
        print(json.dumps({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {"protocolVersion": 1, "authMethods": [{"id": "oauth"}]}
        }), flush=True)
    elif method == "session/new":
        print(json.dumps({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {
                "sessionId": "s-models",
                "models": {
                    "currentModelId": "gemini-2.5-pro",
                    "availableModels": [
                        {"modelId": "gemini-2.5-pro", "name": "Gemini 2.5 Pro", "description": "Reasoning"},
                        {"modelId": "claude-sonnet-4", "name": "Claude Sonnet 4", "description": "Fast"}
                    ]
                }
            }
        }), flush=True)
"#;

    let cfg = ProviderConfig {
        id: "mock-acp-models".to_string(),
        name: "Mock ACP Models".to_string(),
        kind: ProviderKind::Acp,
        base_url: None,
        default_model: "default".to_string(),
        models: vec!["default".to_string()],
        acp_command: Some("python3".to_string()),
        acp_args: vec!["-u".to_string(), "-c".to_string(), models_py.to_string()],
        login_command: None,
        login_args: Vec::new(),
        requires_api_key: false,
    };

    let backend = AcpBackend::new(cfg);
    let models = backend.list_models().await.unwrap();
    assert_eq!(models.len(), 2);
    assert_eq!(models[0].id, "gemini-2.5-pro");
    assert_eq!(models[0].name, "Gemini 2.5 Pro");
    assert_eq!(models[1].id, "claude-sonnet-4");
    assert_eq!(models[1].name, "Claude Sonnet 4");

    // Auth required error from session/new.
    let auth_py = r#"
import json, sys

for line in sys.stdin:
    msg = json.loads(line)
    method = msg.get("method")
    req_id = msg.get("id")
    if method == "initialize":
        print(json.dumps({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {"protocolVersion": 1, "authMethods": [{"id": "login"}]}
        }), flush=True)
    elif method == "session/new":
        print(json.dumps({
            "jsonrpc": "2.0",
            "id": req_id,
            "error": {"code": -32000, "message": "Please sign in with agy login"}
        }), flush=True)
"#;

    let auth_cfg = ProviderConfig {
        id: "mock-acp-auth".to_string(),
        name: "Antigravity (ACP)".to_string(),
        kind: ProviderKind::Acp,
        base_url: None,
        default_model: "default".to_string(),
        models: vec!["default".to_string()],
        acp_command: Some("python3".to_string()),
        acp_args: vec!["-u".to_string(), "-c".to_string(), auth_py.to_string()],
        login_command: Some("agy".to_string()),
        login_args: vec!["login".to_string()],
        requires_api_key: false,
    };

    let auth_backend = AcpBackend::new(auth_cfg);
    let err = auth_backend.list_models().await.unwrap_err();
    match err {
        AgentError::AuthRequired { provider, message } => {
            assert_eq!(provider, "Antigravity (ACP)");
            assert!(message.contains("sign in"));
        }
        other => panic!("expected AgentError::AuthRequired, got {other:?}"),
    }
}

#[tokio::test]
async fn acp_send_turn_sends_session_set_model_when_non_default_model_selected() {
    let set_model_py = r#"
import json, sys

selected_model = None
for line in sys.stdin:
    msg = json.loads(line)
    method = msg.get("method")
    req_id = msg.get("id")
    if method == "initialize":
        print(json.dumps({"jsonrpc": "2.0", "id": req_id, "result": {}}), flush=True)
    elif method == "session/new":
        print(json.dumps({"jsonrpc": "2.0", "id": req_id, "result": {"sessionId": "sess-model"}}), flush=True)
    elif method == "session/set_model":
        selected_model = msg["params"]["modelId"]
        assert msg["params"]["sessionId"] == "sess-model"
        print(json.dumps({"jsonrpc": "2.0", "id": req_id, "result": {}}), flush=True)
    elif method == "session/prompt":
        text = f"used model={selected_model}"
        print(json.dumps({"jsonrpc": "2.0", "method": "session/update", "params": {"update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}}}}), flush=True)
        print(json.dumps({"jsonrpc": "2.0", "id": req_id, "result": {"stopReason": "end_turn"}}), flush=True)
"#;

    let cfg = ProviderConfig {
        id: "mock-acp-set-model".to_string(),
        name: "Mock ACP SetModel".to_string(),
        kind: ProviderKind::Acp,
        base_url: None,
        default_model: "default".to_string(),
        models: vec!["default".to_string(), "claude-sonnet-4".to_string()],
        acp_command: Some("python3".to_string()),
        acp_args: vec!["-u".to_string(), "-c".to_string(), set_model_py.to_string()],
        login_command: None,
        login_args: Vec::new(),
        requires_api_key: false,
    };

    let backend = AcpBackend::new(cfg).with_model("claude-sonnet-4");
    let mut session = AgentSession::new(MusicalPreset::General, ApprovalMode::Auto);
    let (tx, mut rx) = mpsc::channel(16);
    backend
        .send_turn(&mut session, UserTurn::new("Hello"), tx)
        .await
        .unwrap();

    let mut text = String::new();
    while let Ok(ev) = rx.try_recv() {
        if let AgentEvent::TextDelta { text: delta } = ev {
            text.push_str(&delta);
        }
    }
    assert_eq!(text, "used model=claude-sonnet-4");
    backend.shutdown().await.unwrap();
}

#[tokio::test]
async fn acp_send_turn_continues_if_set_model_method_not_found() {
    let unsupported_py = r#"
import json, sys

for line in sys.stdin:
    msg = json.loads(line)
    method = msg.get("method")
    req_id = msg.get("id")
    if method == "initialize":
        print(json.dumps({"jsonrpc": "2.0", "id": req_id, "result": {}}), flush=True)
    elif method == "session/new":
        print(json.dumps({"jsonrpc": "2.0", "id": req_id, "result": {"sessionId": "sess-fallback"}}), flush=True)
    elif method == "session/set_model":
        print(json.dumps({"jsonrpc": "2.0", "id": req_id, "error": {"code": -32601, "message": "Method not found"}}), flush=True)
    elif method == "session/prompt":
        print(json.dumps({"jsonrpc": "2.0", "method": "session/update", "params": {"update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "ok"}}}}), flush=True)
        print(json.dumps({"jsonrpc": "2.0", "id": req_id, "result": {"stopReason": "end_turn"}}), flush=True)
"#;

    let cfg = ProviderConfig {
        id: "mock-acp-nomodel".to_string(),
        name: "Mock ACP NoSetModel".to_string(),
        kind: ProviderKind::Acp,
        base_url: None,
        default_model: "default".to_string(),
        models: vec!["default".to_string()],
        acp_command: Some("python3".to_string()),
        acp_args: vec![
            "-u".to_string(),
            "-c".to_string(),
            unsupported_py.to_string(),
        ],
        login_command: None,
        login_args: Vec::new(),
        requires_api_key: false,
    };

    let backend = AcpBackend::new(cfg).with_model("custom-model");
    let mut session = AgentSession::default();
    let (tx, mut rx) = mpsc::channel(16);
    backend
        .send_turn(&mut session, UserTurn::new("Ping"), tx)
        .await
        .unwrap();

    let mut text = String::new();
    while let Ok(ev) = rx.try_recv() {
        if let AgentEvent::TextDelta { text: delta } = ev {
            text.push_str(&delta);
        }
    }
    assert_eq!(text, "ok");
    backend.shutdown().await.unwrap();
}

#[test]
fn agent_config_load_from_path_merges_missing_antigravity_and_opencode() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("agent_config.json");
    let old_config = json!({
        "providers": [
            {
                "id": "openai",
                "name": "OpenAI",
                "kind": "open_ai_compatible",
                "base_url": "https://api.openai.com/v1",
                "default_model": "gpt-4o",
                "models": ["gpt-4o"],
                "acp_command": null,
                "acp_args": [],
                "requires_api_key": true
            }
        ],
        "active_provider_id": "openai",
        "active_model": "gpt-4o",
        "approval_mode": "confirm_destructive",
        "musical_preset": "mix",
        "max_tool_rounds": 12
    });
    std::fs::write(&path, serde_json::to_string_pretty(&old_config).unwrap()).unwrap();

    let loaded = AgentConfig::load_from_path(&path).unwrap();
    assert_eq!(loaded.active_provider_id, "openai");
    assert_eq!(loaded.active_model.as_deref(), Some("gpt-4o"));
    assert_eq!(loaded.approval_mode, ApprovalMode::ConfirmDestructive);
    assert_eq!(loaded.musical_preset, MusicalPreset::Mix);
    assert_eq!(loaded.max_tool_rounds, 12);
    assert!(loaded.provider_by_id("antigravity_acp").is_some());
    assert!(loaded.provider_by_id("opencode_acp").is_some());
    assert!(loaded.provider_by_id("claude_code_acp").is_some());
    assert!(loaded.provider_by_id("codex_acp").is_some());
    assert!(loaded.provider_by_id("gemini_acp").is_some());
}

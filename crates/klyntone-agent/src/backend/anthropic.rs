//! Anthropic Messages API HTTP/SSE client (`/v1/messages`).

use std::collections::BTreeMap;

use futures_util::StreamExt;
use klyntone_agent_tools::ToolDefinition;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::backend::sse::{SseEvent, SseParser};
use crate::backend::{CompletionRequest, ModelStepOutput, PendingToolCall};
use crate::config::{ModelInfo, ProviderConfig};
use crate::error::{AgentError, AgentResult};
use crate::events::AgentEvent;
use crate::session::{AgentSession, ChatMessage};

const DEFAULT_ANTHROPIC_BASE: &str = "https://api.anthropic.com";
const ANTHROPIC_VERSION: &str = "2023-06-01";
const DEFAULT_MAX_TOKENS: u32 = 4096;

fn resolve_v1_base(config: &ProviderConfig) -> String {
    let raw = config
        .base_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_ANTHROPIC_BASE)
        .trim_end_matches('/');
    if raw.ends_with("/v1") {
        raw.to_string()
    } else {
        format!("{raw}/v1")
    }
}

/// Fetches models from Anthropic's `/v1/models` endpoint, falling back to
/// configured models if unsupported.
pub async fn list_models(
    http: &reqwest::Client,
    config: &ProviderConfig,
    api_key: Option<&str>,
) -> AgentResult<Vec<ModelInfo>> {
    let url = format!("{}/models", resolve_v1_base(config));
    let mut req = http
        .get(&url)
        .header("anthropic-version", ANTHROPIC_VERSION);
    if let Some(key) = api_key {
        req = req.header("x-api-key", key);
    }

    let resp = req.send().await?;
    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(AgentError::Backend(format!(
            "Anthropic list_models HTTP {status}: {body}"
        )));
    }

    let body: Value = resp.json().await?;
    let mut models = Vec::new();
    if let Some(data) = body.get("data").and_then(Value::as_array) {
        for item in data {
            if let Some(id) = item.get("id").and_then(Value::as_str) {
                let name = item
                    .get("display_name")
                    .and_then(Value::as_str)
                    .unwrap_or(id)
                    .to_string();
                models.push(ModelInfo {
                    id: id.to_string(),
                    name,
                });
            }
        }
    }
    Ok(models)
}

fn build_messages(session: &AgentSession) -> Vec<Value> {
    let mut out = Vec::new();
    let mut i = 0;

    while i < session.messages.len() {
        match &session.messages[i] {
            ChatMessage::User { content } => {
                out.push(json!({
                    "role": "user",
                    "content": content,
                }));
                i += 1;
            }
            ChatMessage::Assistant { .. } | ChatMessage::ToolCall { .. } => {
                let mut blocks = Vec::new();
                let mut text_acc = String::new();
                while i < session.messages.len() {
                    match &session.messages[i] {
                        ChatMessage::Assistant { content } => {
                            text_acc.push_str(content);
                            i += 1;
                        }
                        ChatMessage::ToolCall {
                            call_id,
                            name,
                            arguments,
                        } => {
                            if !text_acc.is_empty() {
                                blocks.push(json!({
                                    "type": "text",
                                    "text": std::mem::take(&mut text_acc),
                                }));
                            }
                            blocks.push(json!({
                                "type": "tool_use",
                                "id": call_id,
                                "name": name,
                                "input": arguments,
                            }));
                            i += 1;
                        }
                        _ => break,
                    }
                }
                if !text_acc.is_empty() {
                    blocks.push(json!({
                        "type": "text",
                        "text": text_acc,
                    }));
                }
                if !blocks.is_empty() {
                    out.push(json!({
                        "role": "assistant",
                        "content": blocks,
                    }));
                }
            }
            ChatMessage::ToolResult { .. } => {
                let mut blocks = Vec::new();
                while i < session.messages.len() {
                    match &session.messages[i] {
                        ChatMessage::ToolResult {
                            call_id,
                            output,
                            is_error,
                            ..
                        } => {
                            let content =
                                serde_json::to_string(output).unwrap_or_else(|_| "{}".to_string());
                            blocks.push(json!({
                                "type": "tool_result",
                                "tool_use_id": call_id,
                                "content": content,
                                "is_error": is_error,
                            }));
                            i += 1;
                        }
                        _ => break,
                    }
                }
                out.push(json!({
                    "role": "user",
                    "content": blocks,
                }));
            }
        }
    }

    out
}

fn build_tools(tools: &[ToolDefinition]) -> Vec<Value> {
    tools
        .iter()
        .map(|tool| {
            json!({
                "name": tool.name,
                "description": tool.description,
                "input_schema": tool.input_schema,
            })
        })
        .collect()
}

struct PartialAnthropicTool {
    id: String,
    name: String,
    input_json: String,
}

/// Executes a single streaming `/v1/messages` turn step.
pub(crate) async fn stream_completion(
    req_ctx: CompletionRequest<'_>,
) -> AgentResult<ModelStepOutput> {
    let CompletionRequest {
        http,
        config,
        model,
        api_key,
        session,
        tools,
        event_tx,
        cancel,
    } = req_ctx;
    let url = format!("{}/messages", resolve_v1_base(config));
    let mut body = json!({
        "model": model,
        "max_tokens": DEFAULT_MAX_TOKENS,
        "stream": true,
        "messages": build_messages(session),
    });
    let system_prompt = session.effective_system_prompt();
    if !system_prompt.trim().is_empty() {
        body["system"] = Value::String(system_prompt);
    }
    if !tools.is_empty() {
        body["tools"] = Value::Array(build_tools(tools));
    }

    let mut req = http
        .post(&url)
        .header("anthropic-version", ANTHROPIC_VERSION)
        .json(&body);
    if let Some(key) = api_key {
        req = req.header("x-api-key", key);
    }

    let resp = tokio::select! {
        res = req.send() => res?,
        _ = cancel.cancelled() => return Err(AgentError::Cancelled),
    };

    let status = resp.status();
    if !status.is_success() {
        let err_body = resp.text().await.unwrap_or_default();
        return Err(AgentError::Backend(format!(
            "Anthropic HTTP {status}: {err_body}"
        )));
    }

    let mut stream = resp.bytes_stream();
    let mut parser = SseParser::new();
    let mut text_acc = String::new();
    let mut tool_blocks: BTreeMap<usize, PartialAnthropicTool> = BTreeMap::new();
    let mut stopped = false;

    while !stopped {
        let next_chunk = tokio::select! {
            chunk = stream.next() => chunk,
            _ = cancel.cancelled() => return Err(AgentError::Cancelled),
        };
        let Some(chunk_res) = next_chunk else {
            break;
        };
        let chunk = chunk_res?;
        for sse in parser.push_bytes(&chunk) {
            if process_sse_event(&sse, &mut text_acc, &mut tool_blocks, event_tx).await? {
                stopped = true;
                break;
            }
        }
    }

    if !stopped {
        for sse in parser.finish() {
            if process_sse_event(&sse, &mut text_acc, &mut tool_blocks, event_tx).await? {
                break;
            }
        }
    }

    let tool_calls = tool_blocks
        .into_values()
        .map(|tb| {
            let id = if tb.id.is_empty() {
                format!("toolu_{}", Uuid::new_v4().simple())
            } else {
                tb.id
            };
            let trimmed = tb.input_json.trim();
            let (arguments, parse_error) = if trimmed.is_empty() {
                (Value::Object(serde_json::Map::new()), None)
            } else {
                match serde_json::from_str::<Value>(trimmed) {
                    Ok(v) => (v, None),
                    Err(err) => (
                        json!({ "_raw": tb.input_json }),
                        Some(format!("invalid tool input JSON: {err}")),
                    ),
                }
            };
            PendingToolCall {
                id,
                name: tb.name,
                arguments,
                parse_error,
            }
        })
        .collect();

    Ok(ModelStepOutput {
        text: text_acc,
        tool_calls,
    })
}

async fn process_sse_event(
    sse: &SseEvent,
    text_acc: &mut String,
    tool_blocks: &mut BTreeMap<usize, PartialAnthropicTool>,
    event_tx: &mpsc::Sender<AgentEvent>,
) -> AgentResult<bool> {
    let trimmed = sse.data.trim();
    if trimmed.is_empty() {
        return Ok(false);
    }

    let payload: Value = serde_json::from_str(trimmed)?;
    let kind = sse
        .event
        .as_deref()
        .or_else(|| payload.get("type").and_then(Value::as_str))
        .unwrap_or("");

    match kind {
        "error" => {
            let msg = payload
                .get("error")
                .and_then(|e| e.get("message"))
                .and_then(Value::as_str)
                .map(ToString::to_string)
                .unwrap_or_else(|| payload.to_string());
            return Err(AgentError::Backend(msg));
        }
        "message_stop" => return Ok(true),
        "content_block_start" => {
            let idx = payload.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
            if let Some(block) = payload.get("content_block")
                && block.get("type").and_then(Value::as_str) == Some("tool_use")
            {
                let id = block
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let name = block
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let initial_input = block
                    .get("input")
                    .filter(|v| v.is_object() && !v.as_object().is_none_or(|m| m.is_empty()))
                    .map(|v| serde_json::to_string(v).unwrap_or_default())
                    .unwrap_or_default();
                tool_blocks.insert(
                    idx,
                    PartialAnthropicTool {
                        id,
                        name,
                        input_json: initial_input,
                    },
                );
            }
        }
        "content_block_delta" => {
            let idx = payload.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
            if let Some(delta) = payload.get("delta") {
                match delta.get("type").and_then(Value::as_str) {
                    Some("text_delta") => {
                        if let Some(text) = delta.get("text").and_then(Value::as_str)
                            && !text.is_empty()
                        {
                            text_acc.push_str(text);
                            let _ = event_tx
                                .send(AgentEvent::TextDelta {
                                    text: text.to_string(),
                                })
                                .await;
                        }
                    }
                    Some("input_json_delta") => {
                        if let Some(partial) = delta.get("partial_json").and_then(Value::as_str)
                            && let Some(tb) = tool_blocks.get_mut(&idx)
                        {
                            tb.input_json.push_str(partial);
                        }
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }

    Ok(false)
}

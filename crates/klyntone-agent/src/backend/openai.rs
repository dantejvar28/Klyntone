//! OpenAI-compatible HTTP/SSE client (covers OpenAI, OpenRouter, Ollama `/v1`,
//! LM Studio, Groq, and DeepSeek).

use std::collections::BTreeMap;

use futures_util::StreamExt;
use klyntone_agent_tools::ToolDefinition;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::backend::sse::SseParser;
use crate::backend::{CompletionRequest, ModelStepOutput, PendingToolCall};
use crate::config::{ModelInfo, ProviderConfig, ProviderKind};
use crate::error::{AgentError, AgentResult};
use crate::events::AgentEvent;
use crate::session::{AgentSession, ChatMessage};

const DEFAULT_OPENAI_BASE: &str = "https://api.openai.com/v1";
const DEFAULT_OLLAMA_BASE: &str = "http://127.0.0.1:11434";

fn resolve_v1_base(config: &ProviderConfig) -> String {
    let default_base = match config.kind {
        ProviderKind::Ollama => DEFAULT_OLLAMA_BASE,
        _ => DEFAULT_OPENAI_BASE,
    };
    let base = config
        .base_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default_base)
        .trim_end_matches('/');

    if base.ends_with("/v1") {
        base.to_string()
    } else {
        format!("{base}/v1")
    }
}

fn chat_completions_url(config: &ProviderConfig) -> String {
    let raw = config
        .base_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(match config.kind {
            ProviderKind::Ollama => DEFAULT_OLLAMA_BASE,
            _ => DEFAULT_OPENAI_BASE,
        })
        .trim_end_matches('/');

    if raw.ends_with("/chat/completions") {
        raw.to_string()
    } else {
        format!("{}/chat/completions", resolve_v1_base(config))
    }
}

fn ollama_tags_url(config: &ProviderConfig) -> String {
    let raw = config
        .base_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_OLLAMA_BASE)
        .trim_end_matches('/');
    let root = raw.strip_suffix("/v1").unwrap_or(raw).trim_end_matches('/');
    format!("{root}/api/tags")
}

/// Fetches available models from `/v1/models` (or `/api/tags` first for Ollama).
pub async fn list_models(
    http: &reqwest::Client,
    config: &ProviderConfig,
    api_key: Option<&str>,
) -> AgentResult<Vec<ModelInfo>> {
    if config.kind == ProviderKind::Ollama {
        let tags_url = ollama_tags_url(config);
        if let Ok(resp) = http.get(&tags_url).send().await
            && resp.status().is_success()
            && let Ok(body) = resp.json::<Value>().await
            && let Some(models) = body.get("models").and_then(Value::as_array)
        {
            let parsed: Vec<ModelInfo> = models
                .iter()
                .filter_map(|m| m.get("name").and_then(Value::as_str))
                .map(|name| ModelInfo {
                    id: name.to_string(),
                    name: name.to_string(),
                })
                .collect();
            if !parsed.is_empty() {
                return Ok(parsed);
            }
        }
    }

    let url = format!("{}/models", resolve_v1_base(config));
    let mut req = http.get(&url);
    if let Some(key) = api_key {
        req = req.bearer_auth(key);
    }

    let resp = req.send().await?;
    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(AgentError::Backend(format!(
            "list_models HTTP {status} from {url}: {body}"
        )));
    }

    let body: Value = resp.json().await?;
    let mut models = Vec::new();
    if let Some(data) = body.get("data").and_then(Value::as_array) {
        for item in data {
            if let Some(id) = item.get("id").and_then(Value::as_str) {
                let name = item
                    .get("name")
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
    let system_prompt = session.effective_system_prompt();
    if !system_prompt.trim().is_empty() {
        out.push(json!({
            "role": "system",
            "content": system_prompt,
        }));
    }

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
                let mut text_parts = Vec::new();
                let mut tool_calls = Vec::new();
                while i < session.messages.len() {
                    match &session.messages[i] {
                        ChatMessage::Assistant { content } => {
                            if !content.is_empty() {
                                text_parts.push(content.as_str());
                            }
                            i += 1;
                        }
                        ChatMessage::ToolCall {
                            call_id,
                            name,
                            arguments,
                        } => {
                            let args_str = serde_json::to_string(arguments)
                                .unwrap_or_else(|_| "{}".to_string());
                            tool_calls.push(json!({
                                "id": call_id,
                                "type": "function",
                                "function": {
                                    "name": name,
                                    "arguments": args_str,
                                }
                            }));
                            i += 1;
                        }
                        _ => break,
                    }
                }
                let joined_text = text_parts.join("");
                let mut msg = serde_json::Map::new();
                msg.insert("role".to_string(), Value::String("assistant".to_string()));
                if joined_text.is_empty() && !tool_calls.is_empty() {
                    msg.insert("content".to_string(), Value::Null);
                } else {
                    msg.insert("content".to_string(), Value::String(joined_text));
                }
                if !tool_calls.is_empty() {
                    msg.insert("tool_calls".to_string(), Value::Array(tool_calls));
                }
                out.push(Value::Object(msg));
            }
            ChatMessage::ToolResult {
                call_id, output, ..
            } => {
                let content = serde_json::to_string(output).unwrap_or_else(|_| "{}".to_string());
                out.push(json!({
                    "role": "tool",
                    "tool_call_id": call_id,
                    "content": content,
                }));
                i += 1;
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
                "type": "function",
                "function": {
                    "name": tool.name,
                    "description": tool.description,
                    "parameters": tool.input_schema,
                }
            })
        })
        .collect()
}

#[derive(Default)]
struct PartialToolCall {
    id: String,
    name: String,
    arguments_raw: String,
}

/// Executes a single streaming `/v1/chat/completions` turn step.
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
    let url = chat_completions_url(config);
    let mut body = json!({
        "model": model,
        "stream": true,
        "messages": build_messages(session),
    });
    if !tools.is_empty() {
        body["tools"] = Value::Array(build_tools(tools));
    }

    let mut req = http.post(&url).json(&body);
    if let Some(key) = api_key {
        req = req.bearer_auth(key);
    }

    let resp = tokio::select! {
        res = req.send() => res?,
        _ = cancel.cancelled() => return Err(AgentError::Cancelled),
    };

    let status = resp.status();
    if !status.is_success() {
        let err_body = resp.text().await.unwrap_or_default();
        return Err(AgentError::Backend(format!(
            "{} HTTP {status}: {err_body}",
            config.name
        )));
    }

    let mut stream = resp.bytes_stream();
    let mut parser = SseParser::new();
    let mut text_acc = String::new();
    let mut tool_calls_acc: BTreeMap<usize, PartialToolCall> = BTreeMap::new();
    let mut done = false;

    while !done {
        let next_chunk = tokio::select! {
            chunk = stream.next() => chunk,
            _ = cancel.cancelled() => return Err(AgentError::Cancelled),
        };

        let Some(chunk_res) = next_chunk else {
            break;
        };
        let chunk = chunk_res?;
        for sse in parser.push_bytes(&chunk) {
            if process_sse_data(&sse.data, &mut text_acc, &mut tool_calls_acc, event_tx).await? {
                done = true;
                break;
            }
        }
    }

    if !done {
        for sse in parser.finish() {
            if process_sse_data(&sse.data, &mut text_acc, &mut tool_calls_acc, event_tx).await? {
                break;
            }
        }
    }

    let tool_calls = tool_calls_acc
        .into_values()
        .map(|tc| {
            let id = if tc.id.is_empty() {
                format!("call_{}", Uuid::new_v4().simple())
            } else {
                tc.id
            };
            let trimmed = tc.arguments_raw.trim();
            let (arguments, parse_error) = if trimmed.is_empty() {
                (Value::Object(serde_json::Map::new()), None)
            } else {
                match serde_json::from_str::<Value>(trimmed) {
                    Ok(v) => (v, None),
                    Err(err) => (
                        json!({ "_raw": tc.arguments_raw }),
                        Some(format!("invalid tool arguments JSON: {err}")),
                    ),
                }
            };
            PendingToolCall {
                id,
                name: tc.name,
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

async fn process_sse_data(
    data: &str,
    text_acc: &mut String,
    tool_calls_acc: &mut BTreeMap<usize, PartialToolCall>,
    event_tx: &mpsc::Sender<AgentEvent>,
) -> AgentResult<bool> {
    let trimmed = data.trim();
    if trimmed.is_empty() {
        return Ok(false);
    }
    if trimmed == "[DONE]" {
        return Ok(true);
    }

    let payload: Value = serde_json::from_str(trimmed)?;
    if let Some(err_obj) = payload.get("error") {
        let msg = err_obj
            .get("message")
            .and_then(Value::as_str)
            .map(ToString::to_string)
            .unwrap_or_else(|| err_obj.to_string());
        return Err(AgentError::Backend(msg));
    }

    let Some(choices) = payload.get("choices").and_then(Value::as_array) else {
        return Ok(false);
    };
    let Some(choice) = choices.first() else {
        return Ok(false);
    };

    if let Some(delta) = choice.get("delta") {
        if let Some(content) = delta.get("content").and_then(Value::as_str)
            && !content.is_empty()
        {
            text_acc.push_str(content);
            let _ = event_tx
                .send(AgentEvent::TextDelta {
                    text: content.to_string(),
                })
                .await;
        }

        if let Some(tc_deltas) = delta.get("tool_calls").and_then(Value::as_array) {
            for tc_delta in tc_deltas {
                let idx = tc_delta.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                let entry = tool_calls_acc.entry(idx).or_default();
                if let Some(id) = tc_delta.get("id").and_then(Value::as_str)
                    && !id.is_empty()
                {
                    entry.id = id.to_string();
                }
                if let Some(func) = tc_delta.get("function") {
                    if let Some(name) = func.get("name").and_then(Value::as_str) {
                        entry.name.push_str(name);
                    }
                    if let Some(args) = func.get("arguments").and_then(Value::as_str) {
                        entry.arguments_raw.push_str(args);
                    }
                }
            }
        }
    }

    Ok(false)
}

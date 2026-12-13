//! Google Gemini API HTTP/SSE client (`v1beta/models/{model}:streamGenerateContent?alt=sse`).

use futures_util::StreamExt;
use klyntone_agent_tools::ToolDefinition;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::backend::sse::SseParser;
use crate::backend::{CompletionRequest, ModelStepOutput, PendingToolCall};
use crate::config::{ModelInfo, ProviderConfig};
use crate::error::{AgentError, AgentResult};
use crate::events::AgentEvent;
use crate::session::{AgentSession, ChatMessage};

const DEFAULT_GEMINI_BASE: &str = "https://generativelanguage.googleapis.com";

fn resolve_v1beta_base(config: &ProviderConfig) -> String {
    let raw = config
        .base_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_GEMINI_BASE)
        .trim_end_matches('/');
    if raw.ends_with("/v1beta") {
        raw.to_string()
    } else {
        format!("{raw}/v1beta")
    }
}

/// Lists models available on the Gemini `v1beta/models` endpoint.
pub async fn list_models(
    http: &reqwest::Client,
    config: &ProviderConfig,
    api_key: Option<&str>,
) -> AgentResult<Vec<ModelInfo>> {
    let url = format!("{}/models", resolve_v1beta_base(config));
    let mut req = http.get(&url);
    if let Some(key) = api_key {
        req = req.header("x-goog-api-key", key);
    }

    let resp = req.send().await?;
    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(AgentError::Backend(format!(
            "Gemini list_models HTTP {status}: {body}"
        )));
    }

    let body: Value = resp.json().await?;
    let mut models = Vec::new();
    if let Some(list) = body.get("models").and_then(Value::as_array) {
        for item in list {
            if let Some(raw_name) = item.get("name").and_then(Value::as_str) {
                let id = raw_name.strip_prefix("models/").unwrap_or(raw_name);
                let display = item
                    .get("displayName")
                    .and_then(Value::as_str)
                    .unwrap_or(id)
                    .to_string();
                models.push(ModelInfo {
                    id: id.to_string(),
                    name: display,
                });
            }
        }
    }
    Ok(models)
}

fn sanitize_schema_for_gemini(schema: &Value) -> Value {
    match schema {
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (k, v) in map {
                if k == "$schema" || k == "additionalProperties" {
                    continue;
                }
                out.insert(k.clone(), sanitize_schema_for_gemini(v));
            }
            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(sanitize_schema_for_gemini).collect()),
        other => other.clone(),
    }
}

fn build_contents(session: &AgentSession) -> Vec<Value> {
    let mut out = Vec::new();
    let mut i = 0;

    while i < session.messages.len() {
        match &session.messages[i] {
            ChatMessage::User { content } => {
                out.push(json!({
                    "role": "user",
                    "parts": [{ "text": content }],
                }));
                i += 1;
            }
            ChatMessage::Assistant { .. } | ChatMessage::ToolCall { .. } => {
                let mut parts = Vec::new();
                let mut text_acc = String::new();
                while i < session.messages.len() {
                    match &session.messages[i] {
                        ChatMessage::Assistant { content } => {
                            text_acc.push_str(content);
                            i += 1;
                        }
                        ChatMessage::ToolCall {
                            name, arguments, ..
                        } => {
                            if !text_acc.is_empty() {
                                parts.push(json!({ "text": std::mem::take(&mut text_acc) }));
                            }
                            parts.push(json!({
                                "functionCall": {
                                    "name": name,
                                    "args": arguments,
                                }
                            }));
                            i += 1;
                        }
                        _ => break,
                    }
                }
                if !text_acc.is_empty() {
                    parts.push(json!({ "text": text_acc }));
                }
                if !parts.is_empty() {
                    out.push(json!({
                        "role": "model",
                        "parts": parts,
                    }));
                }
            }
            ChatMessage::ToolResult { .. } => {
                let mut parts = Vec::new();
                while i < session.messages.len() {
                    match &session.messages[i] {
                        ChatMessage::ToolResult {
                            name,
                            output,
                            is_error,
                            ..
                        } => {
                            let response_obj = if *is_error {
                                json!({ "error": output })
                            } else {
                                json!({ "result": output })
                            };
                            parts.push(json!({
                                "functionResponse": {
                                    "name": name,
                                    "response": response_obj,
                                }
                            }));
                            i += 1;
                        }
                        _ => break,
                    }
                }
                out.push(json!({
                    "role": "user",
                    "parts": parts,
                }));
            }
        }
    }

    out
}

fn build_tools(tools: &[ToolDefinition]) -> Vec<Value> {
    let declarations: Vec<Value> = tools
        .iter()
        .map(|tool| {
            json!({
                "name": tool.name,
                "description": tool.description,
                "parameters": sanitize_schema_for_gemini(&tool.input_schema),
            })
        })
        .collect();
    vec![json!({ "functionDeclarations": declarations })]
}

/// Executes a single streaming `streamGenerateContent?alt=sse` turn step.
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
    let model_id = model.strip_prefix("models/").unwrap_or(model);
    let url = format!(
        "{}/models/{model_id}:streamGenerateContent?alt=sse",
        resolve_v1beta_base(config)
    );

    let mut body = json!({
        "contents": build_contents(session),
    });
    let system_prompt = session.effective_system_prompt();
    if !system_prompt.trim().is_empty() {
        body["systemInstruction"] = json!({
            "parts": [{ "text": system_prompt }]
        });
    }
    if !tools.is_empty() {
        body["tools"] = Value::Array(build_tools(tools));
    }

    let mut req = http.post(&url).json(&body);
    if let Some(key) = api_key {
        req = req.header("x-goog-api-key", key);
    }

    let resp = tokio::select! {
        res = req.send() => res?,
        _ = cancel.cancelled() => return Err(AgentError::Cancelled),
    };

    let status = resp.status();
    if !status.is_success() {
        let err_body = resp.text().await.unwrap_or_default();
        return Err(AgentError::Backend(format!(
            "Gemini HTTP {status}: {err_body}"
        )));
    }

    let mut stream = resp.bytes_stream();
    let mut parser = SseParser::new();
    let mut text_acc = String::new();
    let mut tool_calls = Vec::new();

    loop {
        let next_chunk = tokio::select! {
            chunk = stream.next() => chunk,
            _ = cancel.cancelled() => return Err(AgentError::Cancelled),
        };
        let Some(chunk_res) = next_chunk else {
            break;
        };
        let chunk = chunk_res?;
        for sse in parser.push_bytes(&chunk) {
            process_sse_data(&sse.data, &mut text_acc, &mut tool_calls, event_tx).await?;
        }
    }

    for sse in parser.finish() {
        process_sse_data(&sse.data, &mut text_acc, &mut tool_calls, event_tx).await?;
    }

    Ok(ModelStepOutput {
        text: text_acc,
        tool_calls,
    })
}

async fn process_sse_data(
    data: &str,
    text_acc: &mut String,
    tool_calls: &mut Vec<PendingToolCall>,
    event_tx: &mpsc::Sender<AgentEvent>,
) -> AgentResult<()> {
    let trimmed = data.trim();
    if trimmed.is_empty() {
        return Ok(());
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

    let Some(candidates) = payload.get("candidates").and_then(Value::as_array) else {
        return Ok(());
    };
    let Some(candidate) = candidates.first() else {
        return Ok(());
    };
    let Some(parts) = candidate
        .get("content")
        .and_then(|c| c.get("parts"))
        .and_then(Value::as_array)
    else {
        return Ok(());
    };

    for part in parts {
        if let Some(text) = part.get("text").and_then(Value::as_str)
            && !text.is_empty()
        {
            text_acc.push_str(text);
            let _ = event_tx
                .send(AgentEvent::TextDelta {
                    text: text.to_string(),
                })
                .await;
        }
        if let Some(fc) = part.get("functionCall")
            && let Some(name) = fc.get("name").and_then(Value::as_str)
        {
            let arguments = fc
                .get("args")
                .cloned()
                .unwrap_or_else(|| Value::Object(serde_json::Map::new()));
            tool_calls.push(PendingToolCall {
                id: format!("gemini_{}", Uuid::new_v4().simple()),
                name: name.to_string(),
                arguments,
                parse_error: None,
            });
        }
    }

    Ok(())
}

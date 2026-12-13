//! Unified [`AgentBackend`] trait and [`DirectApiBackend`] implementation.

pub mod acp;
pub mod anthropic;
pub mod gemini;
pub mod openai;
pub mod sse;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use klyntone_agent_tools::ToolDefinition;
use serde_json::{Value, json};
use tokio::sync::{Notify, mpsc, oneshot};
use uuid::Uuid;

use crate::config::{ApprovalMode, ModelInfo, ProviderConfig, ProviderKind, is_destructive_tool};
use crate::credentials::CredentialStore;
use crate::error::{AgentError, AgentResult};
use crate::events::AgentEvent;
use crate::session::{AgentSession, UserTurn};
use crate::tools_bridge::SharedToolExecutor;

const DEFAULT_MAX_TOOL_ROUNDS: usize = 16;

/// Unified async backend implemented by HTTP API adapters and ACP subprocesses.
#[async_trait]
pub trait AgentBackend: Send + Sync {
    fn id(&self) -> &str;
    fn name(&self) -> &str;
    async fn list_models(&self) -> AgentResult<Vec<ModelInfo>>;
    async fn send_turn(
        &self,
        session: &mut AgentSession,
        prompt: UserTurn,
        event_tx: mpsc::Sender<AgentEvent>,
    ) -> AgentResult<()>;
    async fn cancel(&self) -> AgentResult<()>;
}

/// Race-free cancellation token shared between `send_turn` and `cancel`.
#[derive(Debug, Clone, Default)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
    notify: Arc<Notify>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&self) {
        self.cancelled.store(false, Ordering::SeqCst);
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.notify.notify_waiters();
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    pub async fn cancelled(&self) {
        if self.is_cancelled() {
            return;
        }
        loop {
            let notified = self.notify.notified();
            if self.is_cancelled() {
                return;
            }
            notified.await;
            if self.is_cancelled() {
                return;
            }
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct PendingToolCall {
    pub id: String,
    pub name: String,
    pub arguments: Value,
    pub parse_error: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct ModelStepOutput {
    pub text: String,
    pub tool_calls: Vec<PendingToolCall>,
}

pub(crate) struct CompletionRequest<'a> {
    pub http: &'a reqwest::Client,
    pub config: &'a ProviderConfig,
    pub model: &'a str,
    pub api_key: Option<&'a str>,
    pub session: &'a AgentSession,
    pub tools: &'a [ToolDefinition],
    pub event_tx: &'a mpsc::Sender<AgentEvent>,
    pub cancel: &'a CancelToken,
}

/// Direct HTTP/SSE backend supporting OpenAI-compatible, Ollama, Anthropic, and
/// Google Gemini APIs with a multi-round tool-calling loop.
pub struct DirectApiBackend {
    config: ProviderConfig,
    model: RwLock<String>,
    credentials: Arc<CredentialStore>,
    tools: SharedToolExecutor,
    http: reqwest::Client,
    max_tool_rounds: usize,
    cancel_token: CancelToken,
}

impl std::fmt::Debug for DirectApiBackend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DirectApiBackend")
            .field("id", &self.config.id)
            .field("kind", &self.config.kind)
            .field("max_tool_rounds", &self.max_tool_rounds)
            .finish()
    }
}

impl DirectApiBackend {
    pub fn new(
        config: ProviderConfig,
        credentials: Arc<CredentialStore>,
        tools: SharedToolExecutor,
    ) -> Self {
        let model = config.default_model.clone();
        Self {
            config,
            model: RwLock::new(model),
            credentials,
            tools,
            http: reqwest::Client::new(),
            max_tool_rounds: DEFAULT_MAX_TOOL_ROUNDS,
            cancel_token: CancelToken::new(),
        }
    }

    pub fn with_model(self, model: impl Into<String>) -> Self {
        self.set_model(model);
        self
    }

    pub fn with_max_tool_rounds(mut self, max_rounds: usize) -> Self {
        self.max_tool_rounds = max_rounds.max(1);
        self
    }

    pub fn with_http_client(mut self, client: reqwest::Client) -> Self {
        self.http = client;
        self
    }

    pub fn set_model(&self, model: impl Into<String>) {
        if let Ok(mut guard) = self.model.write() {
            *guard = model.into();
        }
    }

    pub fn current_model(&self) -> String {
        self.model
            .read()
            .map(|g| g.clone())
            .unwrap_or_else(|_| self.config.default_model.clone())
    }

    fn resolve_api_key(&self) -> AgentResult<Option<String>> {
        let key = self.credentials.get_api_key(&self.config.id)?;
        if self.config.requires_api_key && key.is_none() {
            return Err(AgentError::Credential(format!(
                "missing API key for provider '{}' ({})",
                self.config.name, self.config.id
            )));
        }
        Ok(key)
    }
}

#[async_trait]
impl AgentBackend for DirectApiBackend {
    fn id(&self) -> &str {
        &self.config.id
    }

    fn name(&self) -> &str {
        &self.config.name
    }

    async fn list_models(&self) -> AgentResult<Vec<ModelInfo>> {
        let api_key = self.credentials.get_api_key(&self.config.id)?;
        let fetched = match self.config.kind {
            ProviderKind::OpenAiCompatible | ProviderKind::Ollama => {
                openai::list_models(&self.http, &self.config, api_key.as_deref()).await
            }
            ProviderKind::Anthropic => {
                anthropic::list_models(&self.http, &self.config, api_key.as_deref()).await
            }
            ProviderKind::Gemini => {
                gemini::list_models(&self.http, &self.config, api_key.as_deref()).await
            }
            ProviderKind::Acp => {
                return Err(AgentError::Config(
                    "DirectApiBackend cannot be used with ProviderKind::Acp".to_string(),
                ));
            }
        };

        match fetched {
            Ok(models) if !models.is_empty() => Ok(models),
            Ok(_) | Err(_) if !self.config.models.is_empty() => {
                if let Err(err) = fetched {
                    tracing::debug!(provider = %self.config.id, error = %err, "falling back to static model list");
                }
                Ok(self
                    .config
                    .models
                    .iter()
                    .map(|m| ModelInfo {
                        id: m.clone(),
                        name: m.clone(),
                    })
                    .collect())
            }
            Ok(models) => Ok(models),
            Err(err) => Err(err),
        }
    }

    async fn send_turn(
        &self,
        session: &mut AgentSession,
        prompt: UserTurn,
        event_tx: mpsc::Sender<AgentEvent>,
    ) -> AgentResult<()> {
        if self.config.kind == ProviderKind::Acp {
            return Err(AgentError::Config(
                "DirectApiBackend cannot be used with ProviderKind::Acp".to_string(),
            ));
        }

        self.cancel_token.reset();

        if let Some(ctx) = prompt.context_summary {
            session.context_summary = Some(ctx);
        }
        session.push_user(prompt.text);

        let turn_id = Uuid::new_v4().to_string();
        let _ = event_tx
            .send(AgentEvent::TurnStarted {
                turn_id: turn_id.clone(),
            })
            .await;

        let api_key = match self.resolve_api_key() {
            Ok(key) => key,
            Err(err) => {
                let _ = event_tx
                    .send(AgentEvent::Error {
                        message: err.to_string(),
                    })
                    .await;
                return Err(err);
            }
        };

        let tool_defs = match self.tools.list_tools().await {
            Ok(defs) => defs,
            Err(err) => {
                let _ = event_tx
                    .send(AgentEvent::Error {
                        message: err.to_string(),
                    })
                    .await;
                return Err(err);
            }
        };
        let mutating_by_name: HashMap<String, bool> = tool_defs
            .iter()
            .map(|d| (d.name.clone(), d.mutating))
            .collect();

        if let Err(err) = self
            .tools
            .begin_turn(format!("AI Turn {}", &turn_id[..8]))
            .await
        {
            let _ = event_tx
                .send(AgentEvent::Error {
                    message: err.to_string(),
                })
                .await;
            return Err(err);
        }

        let model = self.current_model();
        let mut mutated = false;

        for _round in 0..self.max_tool_rounds {
            if self.cancel_token.is_cancelled() {
                let _ = self.tools.end_turn(false).await;
                let _ = event_tx
                    .send(AgentEvent::Error {
                        message: "turn cancelled".to_string(),
                    })
                    .await;
                return Err(AgentError::Cancelled);
            }

            let req = CompletionRequest {
                http: &self.http,
                config: &self.config,
                model: &model,
                api_key: api_key.as_deref(),
                session,
                tools: &tool_defs,
                event_tx: &event_tx,
                cancel: &self.cancel_token,
            };

            let step_result = match self.config.kind {
                ProviderKind::OpenAiCompatible | ProviderKind::Ollama => {
                    openai::stream_completion(req).await
                }
                ProviderKind::Anthropic => anthropic::stream_completion(req).await,
                ProviderKind::Gemini => gemini::stream_completion(req).await,
                ProviderKind::Acp => unreachable!(),
            };

            let step = match step_result {
                Ok(step) => step,
                Err(AgentError::Cancelled) => {
                    let _ = self.tools.end_turn(false).await;
                    let _ = event_tx
                        .send(AgentEvent::Error {
                            message: "turn cancelled".to_string(),
                        })
                        .await;
                    return Err(AgentError::Cancelled);
                }
                Err(err) => {
                    let _ = self.tools.end_turn(false).await;
                    let _ = event_tx
                        .send(AgentEvent::Error {
                            message: err.to_string(),
                        })
                        .await;
                    return Err(err);
                }
            };

            if !step.text.is_empty() {
                session.push_assistant(step.text);
            }

            if step.tool_calls.is_empty() {
                if let Err(err) = self.tools.end_turn(true).await {
                    let _ = event_tx
                        .send(AgentEvent::Error {
                            message: err.to_string(),
                        })
                        .await;
                    return Err(err);
                }
                let _ = event_tx
                    .send(AgentEvent::TurnCompleted { turn_id, mutated })
                    .await;
                return Ok(());
            }

            for call in step.tool_calls {
                if self.cancel_token.is_cancelled() {
                    let _ = self.tools.end_turn(false).await;
                    let _ = event_tx
                        .send(AgentEvent::Error {
                            message: "turn cancelled".to_string(),
                        })
                        .await;
                    return Err(AgentError::Cancelled);
                }

                session.push_tool_call(&call.id, &call.name, call.arguments.clone());
                let _ = event_tx
                    .send(AgentEvent::ToolCallStarted {
                        call_id: call.id.clone(),
                        name: call.name.clone(),
                        arguments: call.arguments.clone(),
                    })
                    .await;

                if let Some(parse_err) = call.parse_error {
                    let output = json!({ "error": parse_err });
                    session.push_tool_result(&call.id, &call.name, output.clone(), true);
                    let _ = event_tx
                        .send(AgentEvent::ToolCallFinished {
                            call_id: call.id,
                            name: call.name,
                            output,
                            is_error: true,
                        })
                        .await;
                    continue;
                }

                let approved = if session.approval_mode == ApprovalMode::ConfirmDestructive
                    && is_destructive_tool(&call.name, &call.arguments)
                {
                    let (respond_tx, respond_rx) = oneshot::channel();
                    if event_tx
                        .send(AgentEvent::ToolApprovalRequested {
                            call_id: call.id.clone(),
                            name: call.name.clone(),
                            arguments: call.arguments.clone(),
                            respond_tx,
                        })
                        .await
                        .is_err()
                    {
                        false
                    } else {
                        tokio::select! {
                            decision = respond_rx => decision.unwrap_or(false),
                            _ = self.cancel_token.cancelled() => {
                                let _ = self.tools.end_turn(false).await;
                                let _ = event_tx
                                    .send(AgentEvent::Error {
                                        message: "turn cancelled".to_string(),
                                    })
                                    .await;
                                return Err(AgentError::Cancelled);
                            }
                        }
                    }
                } else {
                    true
                };

                let (output, is_error) = if !approved {
                    (json!({ "error": "Tool execution rejected by user" }), true)
                } else {
                    let exec_res = tokio::select! {
                        res = self.tools.call_tool(&call.name, call.arguments.clone()) => res,
                        _ = self.cancel_token.cancelled() => {
                            let _ = self.tools.end_turn(false).await;
                            let _ = event_tx
                                .send(AgentEvent::Error {
                                    message: "turn cancelled".to_string(),
                                })
                                .await;
                            return Err(AgentError::Cancelled);
                        }
                    };
                    match exec_res {
                        Ok(val) => {
                            if mutating_by_name.get(&call.name).copied().unwrap_or(false) {
                                mutated = true;
                            }
                            (val, false)
                        }
                        Err(err) => (json!({ "error": err.to_string() }), true),
                    }
                };

                session.push_tool_result(&call.id, &call.name, output.clone(), is_error);
                let _ = event_tx
                    .send(AgentEvent::ToolCallFinished {
                        call_id: call.id,
                        name: call.name,
                        output,
                        is_error,
                    })
                    .await;
            }
        }

        let _ = self.tools.end_turn(true).await;
        let msg = format!("exceeded maximum tool rounds ({})", self.max_tool_rounds);
        let _ = event_tx
            .send(AgentEvent::Error {
                message: msg.clone(),
            })
            .await;
        Err(AgentError::Backend(msg))
    }

    async fn cancel(&self) -> AgentResult<()> {
        self.cancel_token.cancel();
        Ok(())
    }
}

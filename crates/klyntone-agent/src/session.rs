//! Conversation session state and message history types.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::config::{ApprovalMode, MusicalPreset};

/// Single entry in an [`AgentSession`] conversation history.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "snake_case")]
pub enum ChatMessage {
    User {
        content: String,
    },
    Assistant {
        content: String,
    },
    ToolCall {
        call_id: String,
        name: String,
        arguments: Value,
    },
    ToolResult {
        call_id: String,
        name: String,
        output: Value,
        is_error: bool,
    },
}

/// Prompt payload submitted by the user to start a turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserTurn {
    pub text: String,
    pub context_summary: Option<String>,
}

impl UserTurn {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            context_summary: None,
        }
    }

    pub fn with_context(mut self, context_summary: impl Into<String>) -> Self {
        self.context_summary = Some(context_summary.into());
        self
    }
}

/// Mutable conversation session passed to [`crate::backend::AgentBackend::send_turn`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentSession {
    pub id: String,
    pub messages: Vec<ChatMessage>,
    pub system_prompt: String,
    pub approval_mode: ApprovalMode,
    pub context_summary: Option<String>,
}

impl Default for AgentSession {
    fn default() -> Self {
        Self::new(MusicalPreset::General, ApprovalMode::Auto)
    }
}

impl AgentSession {
    /// Creates a new empty session initialized from a [`MusicalPreset`] and [`ApprovalMode`].
    pub fn new(preset: MusicalPreset, approval_mode: ApprovalMode) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            messages: Vec::new(),
            system_prompt: preset.system_prompt().to_string(),
            approval_mode,
            context_summary: None,
        }
    }

    /// Creates a new empty session with an explicit custom system prompt.
    pub fn with_system_prompt(
        system_prompt: impl Into<String>,
        approval_mode: ApprovalMode,
    ) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            messages: Vec::new(),
            system_prompt: system_prompt.into(),
            approval_mode,
            context_summary: None,
        }
    }

    pub fn push_user(&mut self, content: impl Into<String>) {
        self.messages.push(ChatMessage::User {
            content: content.into(),
        });
    }

    pub fn push_assistant(&mut self, content: impl Into<String>) {
        self.messages.push(ChatMessage::Assistant {
            content: content.into(),
        });
    }

    pub fn push_tool_call(
        &mut self,
        call_id: impl Into<String>,
        name: impl Into<String>,
        arguments: Value,
    ) {
        self.messages.push(ChatMessage::ToolCall {
            call_id: call_id.into(),
            name: name.into(),
            arguments,
        });
    }

    pub fn push_tool_result(
        &mut self,
        call_id: impl Into<String>,
        name: impl Into<String>,
        output: Value,
        is_error: bool,
    ) {
        self.messages.push(ChatMessage::ToolResult {
            call_id: call_id.into(),
            name: name.into(),
            output,
            is_error,
        });
    }

    /// Clears conversation history and rotates the session ID.
    pub fn clear(&mut self) {
        self.id = Uuid::new_v4().to_string();
        self.messages.clear();
    }

    /// Combines `system_prompt` with `context_summary` (if non-empty).
    pub fn effective_system_prompt(&self) -> String {
        match self
            .context_summary
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(ctx) if !self.system_prompt.trim().is_empty() => {
                format!("{}\n\nCurrent DAW Context:\n{}", self.system_prompt, ctx)
            }
            Some(ctx) => format!("Current DAW Context:\n{ctx}"),
            None => self.system_prompt.clone(),
        }
    }

    /// Formats a compact recap of messages prior to the latest turn so freshly spawned
    /// ACP child processes can seamlessly continue a restored conversation.
    pub fn format_prior_conversation_recap(&self, max_chars: usize) -> Option<String> {
        // The latest user message is already pushed into `self.messages`; only include prior items.
        if self.messages.len() <= 1 || max_chars == 0 {
            return None;
        }
        let prior = &self.messages[..self.messages.len() - 1];
        let mut lines = Vec::new();
        for msg in prior {
            match msg {
                ChatMessage::User { content } => {
                    let trimmed = content.trim();
                    if !trimmed.is_empty() {
                        lines.push(format!("User: {trimmed}"));
                    }
                }
                ChatMessage::Assistant { content } => {
                    let trimmed = content.trim();
                    if !trimmed.is_empty() {
                        lines.push(format!("Assistant: {trimmed}"));
                    }
                }
                ChatMessage::ToolCall { name, .. } => {
                    lines.push(format!("[Tool called: {name}]"));
                }
                ChatMessage::ToolResult { name, is_error, .. } => {
                    if *is_error {
                        lines.push(format!("[Tool {name} failed]"));
                    }
                }
            }
        }
        if lines.is_empty() {
            return None;
        }

        // Keep the most recent lines that fit within `max_chars`.
        let mut kept_rev = Vec::new();
        let mut total = 0usize;
        for line in lines.into_iter().rev() {
            let line_len = line.len() + 1;
            if total + line_len > max_chars && !kept_rev.is_empty() {
                break;
            }
            total += line_len;
            kept_rev.push(line);
        }
        kept_rev.reverse();
        Some(kept_rev.join("\n"))
    }
}

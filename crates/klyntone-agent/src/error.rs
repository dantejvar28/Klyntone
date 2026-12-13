//! Error types for `klyntone-agent`.

use thiserror::Error;

/// Unified error type returned by `klyntone-agent` operations.
#[derive(Debug, Error)]
pub enum AgentError {
    #[error("configuration error: {0}")]
    Config(String),

    #[error("credential error: {0}")]
    Credential(String),

    #[error("authentication required for {provider}: {message}")]
    AuthRequired { provider: String, message: String },

    #[error("backend error: {0}")]
    Backend(String),

    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("tool execution error: {0}")]
    Tool(String),

    #[error("turn cancelled")]
    Cancelled,
}

/// Convenience result alias for `klyntone-agent`.
pub type AgentResult<T> = Result<T, AgentError>;

//! Error types for `klyntone-agent-tools`.

/// Result alias returned by all agent tool operations.
pub type ToolResult<T> = Result<T, ToolError>;

/// Errors produced during tool lookup, argument validation, or execution.
#[derive(Debug, thiserror::Error)]
pub enum ToolError {
    /// Requested tool name is not registered in [`crate::ToolRegistry`].
    #[error("unknown tool: {0}")]
    UnknownTool(String),

    /// Input JSON could not be deserialized or violated schema constraints.
    #[error("invalid arguments: {0}")]
    InvalidArguments(String),

    /// A string ID could not be parsed into the expected UUID identifier.
    #[error("invalid {kind} id '{value}': {reason}")]
    InvalidId {
        kind: &'static str,
        value: String,
        reason: String,
    },

    /// Referenced track, clip, note, slot, snapshot, or file does not exist.
    #[error("not found: {0}")]
    NotFound(String),

    /// Domain validation rule failed (out-of-range parameter, invalid routing, etc.).
    #[error("validation error: {0}")]
    Validation(String),

    /// External or native plugin hosting, introspection, or preset error.
    #[error("plugin error: {0}")]
    Plugin(String),

    /// Error propagated from `klyntone-core`.
    #[error("project error: {0}")]
    Project(#[from] klyntone_core::ProjectError),

    /// Error propagated from `klyntone-audio` offline rendering.
    #[error("render error: {0}")]
    Render(#[from] klyntone_audio::OfflineRenderError),

    /// Error propagated from `klyntone-media`.
    #[error("media error: {0}")]
    Media(#[from] klyntone_media::MediaError),

    /// Filesystem I/O failure.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    /// JSON serialization/deserialization failure.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

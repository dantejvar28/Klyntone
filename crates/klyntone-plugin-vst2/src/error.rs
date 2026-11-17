//! Error type for the VST2 host wrapper.

use std::path::PathBuf;

/// Errors returned while loading, controlling or processing a VST2 plugin.
#[derive(Debug, thiserror::Error)]
pub enum Vst2Error {
    /// The plugin path could not be inspected or resolved.
    #[error("I/O error for {path}: {source}")]
    Io {
        /// Path that caused the error.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },

    /// `dlopen` failed.
    #[error("failed to load VST2 library {path}: {source}")]
    Load {
        /// Path passed to the dynamic loader.
        path: PathBuf,
        /// Underlying dynamic-loader error.
        #[source]
        source: libloading::Error,
    },

    /// Neither `VSTPluginMain` nor the legacy `main` entry point was exported.
    #[error("VST2 entry point not found in {path}: {detail}")]
    EntryPoint {
        /// Path that was inspected.
        path: PathBuf,
        /// Details for each attempted symbol.
        detail: String,
    },

    /// The entry point returned a null or structurally invalid `AEffect`.
    #[error("invalid VST2 effect: {0}")]
    InvalidEffect(String),

    /// A `dispatcher` opcode failed.
    #[error("VST2 dispatcher error (opcode {opcode}): {message}")]
    Dispatcher {
        /// VST2 dispatcher opcode.
        opcode: i32,
        /// Human-readable description.
        message: String,
    },

    /// Audio processing failed or buffers did not match the plugin layout.
    #[error("VST2 process error: {0}")]
    Process(String),

    /// The native editor could not be opened, closed or idled.
    #[error("VST2 editor error: {0}")]
    Editor(String),

    /// A bank/program chunk could not be read or restored.
    #[error("VST2 state error: {0}")]
    State(String),
}

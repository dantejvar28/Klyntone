//! Standard MCP (Model Context Protocol) server for Klyntone.
//!
//! Exposes `klyntone-agent-tools` over newline-delimited JSON-RPC 2.0 on
//! `stdin`/`stdout`. Logging goes exclusively to `stderr` so the JSON-RPC
//! transport stream stays clean.

pub mod cli;
pub mod executor;
pub mod ipc;
pub mod protocol;
pub mod server;

pub use cli::{CliAction, CliOptions, help_text, parse_cli_args};
pub use executor::{ExecutorError, HeadlessExecutor, LiveIpcExecutor, ToolExecutor};
pub use ipc::{
    IpcRequest, IpcRequestEnvelope, IpcResponse, LIVE_SESSION_ENV, LIVE_SESSION_FILENAME,
    LIVE_TOKEN_ENV, LiveIpcCommand, LiveIpcServer, LiveSessionInfo, companion_session_path,
    default_cache_dir, default_session_file_path, resolve_session_info, send_raw_envelope,
};
pub use protocol::{
    CallToolParams, CallToolResult, ContentBlock, DEFAULT_PROTOCOL_VERSION, JsonRpcError,
    JsonRpcRequest, JsonRpcResponse, McpTool, ToolsListResult,
};
pub use server::McpServer;

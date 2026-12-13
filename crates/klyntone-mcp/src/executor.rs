//! Tool execution abstraction and implementations for `klyntone-mcp`.

use std::path::{Path, PathBuf};

use klyntone_agent_tools::{ToolContext, ToolDefinition, ToolError, ToolRegistry};
use klyntone_core::Project;
use serde_json::Value;

use crate::ipc::{
    self, IpcClientConnection, IpcRequest, IpcRequestEnvelope, IpcResponse, LiveSessionInfo,
};

/// Errors returned by a [`ToolExecutor`].
#[derive(Debug, thiserror::Error)]
pub enum ExecutorError {
    /// Tool lookup, validation, or execution failed inside `klyntone-agent-tools`.
    #[error("{0}")]
    Tool(#[from] ToolError),

    /// Tool execution failed on the remote/live host.
    #[error("{0}")]
    RemoteTool(String),

    /// Project file loading failed.
    #[error("project error: {0}")]
    Project(#[from] klyntone_core::ProjectError),

    /// Filesystem or IPC I/O failure.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    /// Feature or mode not yet implemented.
    #[error("not implemented: {0}")]
    NotImplemented(String),

    /// Transport-level failure talking to a remote/live host.
    #[error("transport error: {0}")]
    Transport(String),
}

/// Execution backend for MCP tool discovery and invocation.
///
/// Phase 3 provides [`HeadlessExecutor`]; Phase 4 adds [`LiveIpcExecutor`]
/// forwarding calls over local IPC into a running `klyntone-app` instance.
pub trait ToolExecutor: Send {
    /// Returns all available tool definitions.
    fn list_tools(&mut self) -> Result<Vec<ToolDefinition>, ExecutorError>;

    /// Executes a tool by name with JSON arguments.
    fn call_tool(&mut self, name: &str, arguments: Value) -> Result<Value, ExecutorError>;
}

/// In-process headless executor backed by [`ToolRegistry`] and [`ToolContext`].
#[derive(Debug)]
pub struct HeadlessExecutor {
    registry: ToolRegistry,
    context: ToolContext,
}

impl HeadlessExecutor {
    /// Creates a headless executor with the default tool registry and `context`.
    pub fn new(context: ToolContext) -> Self {
        Self {
            registry: ToolRegistry::with_default_tools(),
            context,
        }
    }

    /// Creates a headless executor with a custom [`ToolRegistry`] and `context`.
    pub fn with_registry(registry: ToolRegistry, context: ToolContext) -> Self {
        Self { registry, context }
    }

    /// Builds a headless executor from CLI options: loads `project_path` if
    /// provided (failing if the file cannot be read) or starts a fresh
    /// `Untitled` 48 kHz project, and applies an optional `render_dir`.
    pub fn from_options(
        project_path: Option<&Path>,
        render_dir: Option<&Path>,
    ) -> Result<Self, ExecutorError> {
        let mut context = match project_path {
            Some(path) => {
                let project = Project::load(path)?;
                ToolContext::new(project).with_project_path(path.to_path_buf())
            }
            None => ToolContext::new(Project::new("Untitled", 48_000)),
        };

        if let Some(dir) = render_dir {
            context = context.with_render_dir(dir.to_path_buf());
        }

        Ok(Self::new(context))
    }

    pub fn registry(&self) -> &ToolRegistry {
        &self.registry
    }

    pub fn context(&self) -> &ToolContext {
        &self.context
    }

    pub fn context_mut(&mut self) -> &mut ToolContext {
        &mut self.context
    }
}

impl ToolExecutor for HeadlessExecutor {
    fn list_tools(&mut self) -> Result<Vec<ToolDefinition>, ExecutorError> {
        Ok(self.registry.list_tools())
    }

    fn call_tool(&mut self, name: &str, arguments: Value) -> Result<Value, ExecutorError> {
        Ok(self.registry.execute(name, arguments, &mut self.context)?)
    }
}

/// Live IPC executor forwarding MCP tool calls to a running `klyntone-app`
/// instance over a local authenticated socket/pipe.
#[derive(Debug)]
pub struct LiveIpcExecutor {
    pub socket_path: Option<PathBuf>,
    session: LiveSessionInfo,
    conn: Option<IpcClientConnection>,
}

impl LiveIpcExecutor {
    /// Resolves the live session (`live-session.json` or explicit `socket_path`),
    /// connects to the IPC endpoint, and verifies connectivity with `Ping`.
    pub fn connect(socket_path: Option<PathBuf>) -> Result<Self, ExecutorError> {
        let session = ipc::resolve_session_info(socket_path.as_deref())?;
        let mut executor = Self {
            socket_path,
            session,
            conn: None,
        };
        executor.ping()?;
        Ok(executor)
    }

    /// Connects directly using pre-resolved [`LiveSessionInfo`] and verifies
    /// connectivity with `Ping`.
    pub fn connect_session(session: LiveSessionInfo) -> Result<Self, ExecutorError> {
        let mut executor = Self {
            socket_path: None,
            session,
            conn: None,
        };
        executor.ping()?;
        Ok(executor)
    }

    pub fn session_info(&self) -> &LiveSessionInfo {
        &self.session
    }

    /// Sends a `Ping` health check to the live host.
    pub fn ping(&mut self) -> Result<(), ExecutorError> {
        match self.send_request(IpcRequest::Ping)? {
            IpcResponse::Pong => Ok(()),
            IpcResponse::Error(msg) => Err(ExecutorError::Transport(msg)),
            other => Err(ExecutorError::Transport(format!(
                "unexpected IPC response to Ping: {other:?}"
            ))),
        }
    }

    /// Opens a grouped `ProjectHistory` turn transaction on the live host.
    pub fn begin_turn(&mut self, label: impl Into<String>) -> Result<(), ExecutorError> {
        match self.send_request(IpcRequest::BeginTurn {
            label: label.into(),
        })? {
            IpcResponse::TurnAck => Ok(()),
            IpcResponse::Error(msg) => Err(ExecutorError::Transport(msg)),
            other => Err(ExecutorError::Transport(format!(
                "unexpected IPC response to BeginTurn: {other:?}"
            ))),
        }
    }

    /// Commits (`commit = true`) or rolls back (`commit = false`) the active
    /// turn transaction on the live host.
    pub fn end_turn(&mut self, commit: bool) -> Result<(), ExecutorError> {
        match self.send_request(IpcRequest::EndTurn { commit })? {
            IpcResponse::TurnAck => Ok(()),
            IpcResponse::Error(msg) => Err(ExecutorError::Transport(msg)),
            other => Err(ExecutorError::Transport(format!(
                "unexpected IPC response to EndTurn: {other:?}"
            ))),
        }
    }

    fn ensure_connected(&mut self) -> Result<&mut IpcClientConnection, ExecutorError> {
        if self.conn.is_none() {
            let conn = IpcClientConnection::connect(&self.session.endpoint)?;
            self.conn = Some(conn);
        }
        Ok(self.conn.as_mut().expect("connection initialized"))
    }

    fn send_request(&mut self, request: IpcRequest) -> Result<IpcResponse, ExecutorError> {
        let envelope = IpcRequestEnvelope {
            token: self.session.token.clone(),
            request,
        };

        let first_attempt = self.ensure_connected()?.send_envelope(&envelope);
        match first_attempt {
            Ok(resp) => Ok(resp),
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::BrokenPipe
                        | std::io::ErrorKind::ConnectionReset
                        | std::io::ErrorKind::UnexpectedEof
                ) =>
            {
                // Reconnect once if the live host recycled the connection.
                self.conn = None;
                self.ensure_connected()?
                    .send_envelope(&envelope)
                    .map_err(ExecutorError::Io)
            }
            Err(err) => {
                self.conn = None;
                Err(ExecutorError::Io(err))
            }
        }
    }
}

impl ToolExecutor for LiveIpcExecutor {
    fn list_tools(&mut self) -> Result<Vec<ToolDefinition>, ExecutorError> {
        match self.send_request(IpcRequest::ListTools)? {
            IpcResponse::Tools(defs) => Ok(defs),
            IpcResponse::Error(msg) => Err(ExecutorError::Transport(msg)),
            other => Err(ExecutorError::Transport(format!(
                "unexpected IPC response to ListTools: {other:?}"
            ))),
        }
    }

    fn call_tool(&mut self, name: &str, arguments: Value) -> Result<Value, ExecutorError> {
        match self.send_request(IpcRequest::CallTool {
            name: name.to_string(),
            arguments,
        })? {
            IpcResponse::ToolOutput(value) => Ok(value),
            IpcResponse::Error(msg) => {
                if msg.starts_with("unauthorized:") {
                    Err(ExecutorError::Transport(msg))
                } else {
                    Err(ExecutorError::RemoteTool(msg))
                }
            }
            other => Err(ExecutorError::Transport(format!(
                "unexpected IPC response to CallTool: {other:?}"
            ))),
        }
    }
}

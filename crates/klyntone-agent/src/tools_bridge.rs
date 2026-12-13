//! Async-safe bridge between agent backends and `klyntone-mcp`'s [`ToolExecutor`].

use std::sync::Arc;

use klyntone_agent_tools::ToolDefinition;
use klyntone_mcp::{ExecutorError, HeadlessExecutor, LiveIpcExecutor, ToolExecutor};
use serde_json::Value;
use tokio::sync::Mutex;

use crate::error::{AgentError, AgentResult};

/// Extends [`ToolExecutor`] with optional turn-scoped undo transaction hooks.
pub trait TurnToolExecutor: ToolExecutor + Send {
    /// Opens a grouped undo transaction for the current agent turn.
    fn begin_turn(&mut self, _label: &str) -> Result<(), ExecutorError> {
        Ok(())
    }

    /// Commits (`commit = true`) or rolls back (`commit = false`) the current
    /// grouped undo transaction.
    fn end_turn(&mut self, _commit: bool) -> Result<(), ExecutorError> {
        Ok(())
    }
}

impl TurnToolExecutor for HeadlessExecutor {
    fn begin_turn(&mut self, label: &str) -> Result<(), ExecutorError> {
        self.context_mut().history.begin_transaction(label);
        Ok(())
    }

    fn end_turn(&mut self, commit: bool) -> Result<(), ExecutorError> {
        if commit {
            let _ = self.context_mut().history.commit_transaction();
        } else {
            let _ = self.context_mut().history.rollback_transaction();
        }
        Ok(())
    }
}

impl TurnToolExecutor for LiveIpcExecutor {
    fn begin_turn(&mut self, label: &str) -> Result<(), ExecutorError> {
        LiveIpcExecutor::begin_turn(self, label)
    }

    fn end_turn(&mut self, commit: bool) -> Result<(), ExecutorError> {
        LiveIpcExecutor::end_turn(self, commit)
    }
}

/// Shared, `Send + Sync` handle wrapping a blocking [`TurnToolExecutor`] so
/// async backends can invoke tools and undo transactions via `spawn_blocking`.
#[derive(Clone)]
pub struct SharedToolExecutor {
    inner: Arc<Mutex<Box<dyn TurnToolExecutor>>>,
}

impl std::fmt::Debug for SharedToolExecutor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SharedToolExecutor").finish_non_exhaustive()
    }
}

impl SharedToolExecutor {
    pub fn new<E>(executor: E) -> Self
    where
        E: TurnToolExecutor + 'static,
    {
        Self {
            inner: Arc::new(Mutex::new(Box::new(executor))),
        }
    }

    pub fn from_boxed(executor: Box<dyn TurnToolExecutor>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(executor)),
        }
    }

    /// Returns all available tool definitions from the wrapped executor.
    pub async fn list_tools(&self) -> AgentResult<Vec<ToolDefinition>> {
        let inner = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let mut guard = inner.blocking_lock();
            guard
                .list_tools()
                .map_err(|err| AgentError::Tool(err.to_string()))
        })
        .await
        .map_err(|err| AgentError::Tool(format!("tool task join error: {err}")))?
    }

    /// Opens a turn-scoped undo transaction on the wrapped executor.
    pub async fn begin_turn(&self, label: impl Into<String>) -> AgentResult<()> {
        let inner = Arc::clone(&self.inner);
        let label = label.into();
        tokio::task::spawn_blocking(move || {
            let mut guard = inner.blocking_lock();
            guard
                .begin_turn(&label)
                .map_err(|err| AgentError::Tool(err.to_string()))
        })
        .await
        .map_err(|err| AgentError::Tool(format!("begin_turn task join error: {err}")))?
    }

    /// Commits or rolls back the active turn-scoped undo transaction.
    pub async fn end_turn(&self, commit: bool) -> AgentResult<()> {
        let inner = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let mut guard = inner.blocking_lock();
            guard
                .end_turn(commit)
                .map_err(|err| AgentError::Tool(err.to_string()))
        })
        .await
        .map_err(|err| AgentError::Tool(format!("end_turn task join error: {err}")))?
    }

    /// Executes a tool by `name` with `arguments`, returning the raw [`ExecutorError`]
    /// on failure so the agent loop can feed tool errors back to the model.
    pub async fn call_tool(
        &self,
        name: impl Into<String>,
        arguments: Value,
    ) -> Result<Value, ExecutorError> {
        let inner = Arc::clone(&self.inner);
        let name = name.into();
        tokio::task::spawn_blocking(move || {
            let mut guard = inner.blocking_lock();
            guard.call_tool(&name, arguments)
        })
        .await
        .map_err(|err| ExecutorError::Transport(format!("tool task join error: {err}")))?
    }
}

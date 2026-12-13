//! Streaming events emitted by agent backends to the UI runtime.

use serde_json::Value;
use tokio::sync::oneshot;

/// Channel used by the UI to approve (`true`) or reject (`false`) a pending
/// destructive tool call.
pub type ApprovalSender = oneshot::Sender<bool>;

/// Events streamed asynchronously during an agent turn.
#[derive(Debug)]
pub enum AgentEvent {
    TurnStarted {
        turn_id: String,
    },
    TextDelta {
        text: String,
    },
    ToolCallStarted {
        call_id: String,
        name: String,
        arguments: Value,
    },
    ToolApprovalRequested {
        call_id: String,
        name: String,
        arguments: Value,
        respond_tx: ApprovalSender,
    },
    ToolCallFinished {
        call_id: String,
        name: String,
        output: Value,
        is_error: bool,
    },
    TurnCompleted {
        turn_id: String,
        mutated: bool,
    },
    AuthRequired {
        provider: String,
        message: String,
    },
    Error {
        message: String,
    },
}

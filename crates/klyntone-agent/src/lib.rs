//! AI agent connectivity, credentials, session management, and runtime for Klyntone.

pub mod backend;
pub mod config;
pub mod credentials;
pub mod error;
pub mod events;
pub mod history_store;
pub mod runtime;
pub mod session;
pub mod tools_bridge;

pub use backend::acp::{
    AcpBackend, AcpLoginResult, build_mcp_servers_for_session, launch_acp_login, resolve_binary,
};
pub use backend::{AgentBackend, CancelToken, DirectApiBackend};
pub use config::{
    AgentConfig, ApprovalMode, ModelInfo, MusicalPreset, ProviderConfig, ProviderKind,
    is_destructive_tool,
};
pub use credentials::{
    CredentialStore, InMemoryKeyringBackend, KEYRING_SERVICE, KeyringBackend, OsKeyringBackend,
    env_vars_for_provider,
};
pub use error::{AgentError, AgentResult};
pub use events::{AgentEvent, ApprovalSender};
pub use history_store::{
    ChatHistoryStore, PersistedChatThread, ProjectChatHistory, now_unix_secs, project_storage_key,
};
pub use runtime::AgentRuntime;
pub use session::{AgentSession, ChatMessage, UserTurn};
pub use tools_bridge::{SharedToolExecutor, TurnToolExecutor};

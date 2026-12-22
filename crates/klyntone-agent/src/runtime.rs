//! Synchronous UI-friendly runtime wrapping a background Tokio runtime for `egui`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex as StdMutex};

use klyntone_mcp::{HeadlessExecutor, LiveSessionInfo};
use tokio::runtime::{Builder as RuntimeBuilder, Runtime};
use tokio::sync::{Mutex as AsyncMutex, mpsc};

use crate::backend::acp::{AcpBackend, launch_acp_login as acp_launch_login, resolve_binary};
use crate::backend::{AgentBackend, DirectApiBackend};
use crate::config::{
    AgentConfig, ApprovalMode, ModelInfo, MusicalPreset, ProviderConfig, ProviderKind,
};
use crate::credentials::CredentialStore;
use crate::error::{AgentError, AgentResult};
use crate::events::AgentEvent;
use crate::session::{AgentSession, UserTurn};
use crate::tools_bridge::{SharedToolExecutor, TurnToolExecutor};

const EVENT_CHANNEL_CAPACITY: usize = 256;

/// Progress/completion event emitted by [`AgentRuntime::download_whisper_model_async`].
#[derive(Debug)]
pub enum WhisperDownloadEvent {
    Progress(f32),
    Finished(AgentResult<PathBuf>),
}

struct BusyGuard {
    busy: Arc<AtomicBool>,
    active_backend: Arc<StdMutex<Option<Arc<dyn AgentBackend>>>>,
}

impl Drop for BusyGuard {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.active_backend.lock() {
            *guard = None;
        }
        self.busy.store(false, Ordering::SeqCst);
    }
}

/// Synchronous handle managing a dedicated multi-threaded Tokio runtime in the
/// background so `egui` / `klyntone-app` can stream events without running async
/// code on the UI thread.
pub struct AgentRuntime {
    tokio_rt: Runtime,
    config: AgentConfig,
    credentials: Arc<CredentialStore>,
    tools: SharedToolExecutor,
    live_session: Option<LiveSessionInfo>,
    mcp_command: Option<String>,
    session: Arc<AsyncMutex<AgentSession>>,
    event_tx: mpsc::Sender<AgentEvent>,
    event_rx: StdMutex<mpsc::Receiver<AgentEvent>>,
    busy: Arc<AtomicBool>,
    active_backend: Arc<StdMutex<Option<Arc<dyn AgentBackend>>>>,
    acp_backends: Arc<StdMutex<HashMap<String, Arc<AcpBackend>>>>,
}

impl std::fmt::Debug for AgentRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentRuntime")
            .field("active_provider_id", &self.config.active_provider_id)
            .field("busy", &self.is_busy())
            .finish()
    }
}

impl AgentRuntime {
    /// Creates an [`AgentRuntime`] backed by any [`TurnToolExecutor`].
    pub fn new<E>(
        config: AgentConfig,
        credentials: Arc<CredentialStore>,
        executor: E,
    ) -> AgentResult<Self>
    where
        E: TurnToolExecutor + 'static,
    {
        Self::with_shared_executor(config, credentials, SharedToolExecutor::new(executor))
    }

    /// Creates an [`AgentRuntime`] backed by an already-wrapped [`SharedToolExecutor`].
    pub fn with_shared_executor(
        config: AgentConfig,
        credentials: Arc<CredentialStore>,
        tools: SharedToolExecutor,
    ) -> AgentResult<Self> {
        let tokio_rt = RuntimeBuilder::new_multi_thread()
            .worker_threads(2)
            .thread_name("klyntone-agent")
            .enable_all()
            .build()?;

        let (event_tx, event_rx) = mpsc::channel(EVENT_CHANNEL_CAPACITY);
        let session = AgentSession::new(config.musical_preset, config.approval_mode);

        Ok(Self {
            tokio_rt,
            config,
            credentials,
            tools,
            live_session: None,
            mcp_command: None,
            session: Arc::new(AsyncMutex::new(session)),
            event_tx,
            event_rx: StdMutex::new(event_rx),
            busy: Arc::new(AtomicBool::new(false)),
            active_backend: Arc::new(StdMutex::new(None)),
            acp_backends: Arc::new(StdMutex::new(HashMap::new())),
        })
    }

    /// Convenience constructor creating an in-process [`HeadlessExecutor`] runtime.
    pub fn headless(project_path: Option<&Path>, render_dir: Option<&Path>) -> AgentResult<Self> {
        let executor = HeadlessExecutor::from_options(project_path, render_dir)
            .map_err(|err| AgentError::Tool(err.to_string()))?;
        let config = AgentConfig::load_default().unwrap_or_default();
        let credentials = Arc::new(CredentialStore::new());
        Self::new(config, credentials, executor)
    }

    /// Attaches [`LiveSessionInfo`] so ACP backends inject `klyntone-mcp --live`.
    pub fn with_live_session(mut self, live_session: LiveSessionInfo) -> Self {
        self.set_live_session(Some(live_session));
        self
    }

    /// Overrides the `klyntone-mcp` command path injected into ACP sessions.
    pub fn with_mcp_command(mut self, command: impl Into<String>) -> Self {
        self.mcp_command = Some(command.into());
        self
    }

    /// Updates [`LiveSessionInfo`] for future ACP sessions.
    pub fn set_live_session(&mut self, live_session: Option<LiveSessionInfo>) {
        self.live_session = live_session.clone();
        if let Ok(guard) = self.acp_backends.lock() {
            for acp in guard.values() {
                acp.set_live_session(live_session.clone());
            }
        }
    }

    pub fn config(&self) -> &AgentConfig {
        &self.config
    }

    pub fn config_mut(&mut self) -> &mut AgentConfig {
        &mut self.config
    }

    pub fn credentials(&self) -> &CredentialStore {
        &self.credentials
    }

    pub fn is_busy(&self) -> bool {
        self.busy.load(Ordering::SeqCst)
    }

    /// Selects the active provider by ID and resets `active_model` to that
    /// provider's `default_model`.
    pub fn set_active_provider(&mut self, provider_id: &str) -> AgentResult<()> {
        let provider = self
            .config
            .provider_by_id(provider_id)
            .ok_or_else(|| AgentError::Config(format!("unknown provider '{provider_id}'")))?;
        let default_model = provider.default_model.clone();
        self.config.active_provider_id = provider_id.to_string();
        self.config.active_model = Some(default_model);
        Ok(())
    }

    pub fn set_active_model(&mut self, model: impl Into<String>) {
        self.config.active_model = Some(model.into());
    }

    pub fn set_approval_mode(&mut self, mode: ApprovalMode) {
        self.config.approval_mode = mode;
        let mut session = self.session.blocking_lock();
        session.approval_mode = mode;
    }

    pub fn set_musical_preset(&mut self, preset: MusicalPreset) {
        self.config.musical_preset = preset;
        let mut session = self.session.blocking_lock();
        session.system_prompt = preset.system_prompt().to_string();
    }

    pub fn set_system_prompt(&mut self, system_prompt: impl Into<String>) {
        let mut session = self.session.blocking_lock();
        session.system_prompt = system_prompt.into();
    }

    /// Clears the conversation history and terminates any cached ACP child process.
    pub fn clear_session(&self) {
        {
            let mut session = self.session.blocking_lock();
            session.clear();
        }
        self.shutdown_cached_acp_backends();
    }

    /// Restores a previously persisted conversation into the active session and resets
    /// any cached ACP child process so the next turn injects the restored context.
    pub fn restore_session(
        &self,
        session_id: impl Into<String>,
        messages: Vec<crate::session::ChatMessage>,
    ) {
        {
            let mut session = self.session.blocking_lock();
            session.id = session_id.into();
            session.messages = messages;
        }
        self.shutdown_cached_acp_backends();
    }

    fn shutdown_cached_acp_backends(&self) {
        let acp_list: Vec<Arc<AcpBackend>> = self
            .acp_backends
            .lock()
            .map(|mut map| map.drain().map(|(_, v)| v).collect())
            .unwrap_or_default();
        if !acp_list.is_empty() {
            self.tokio_rt.block_on(async move {
                for acp in acp_list {
                    let _ = acp.shutdown().await;
                }
            });
        }
    }

    /// Returns a cloned snapshot of the current [`AgentSession`].
    pub fn session_snapshot(&self) -> AgentSession {
        self.session.blocking_lock().clone()
    }

    /// Non-blocking variant of [`Self::session_snapshot`] for UI frames during an active turn.
    pub fn try_session_snapshot(&self) -> Option<AgentSession> {
        self.session.try_lock().ok().map(|g| g.clone())
    }

    /// Starts an asynchronous turn on the background Tokio runtime and returns
    /// immediately; poll [`Self::poll_events`] from the UI loop for streaming updates.
    pub fn send_prompt(
        &self,
        prompt: impl Into<String>,
        context_summary: Option<String>,
    ) -> AgentResult<()> {
        if self
            .busy
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(AgentError::Backend(
                "an agent turn is already in progress".to_string(),
            ));
        }

        let provider = match self.config.active_provider() {
            Ok(p) => p.clone(),
            Err(err) => {
                self.busy.store(false, Ordering::SeqCst);
                return Err(err);
            }
        };
        let model = self
            .config
            .effective_model()
            .unwrap_or_else(|_| provider.default_model.clone());
        let backend = self.build_backend(&provider, &model);

        if let Ok(mut guard) = self.active_backend.lock() {
            *guard = Some(Arc::clone(&backend));
        }

        let mut user_turn = UserTurn::new(prompt);
        if let Some(ctx) = context_summary {
            user_turn = user_turn.with_context(ctx);
        }

        let session = Arc::clone(&self.session);
        let event_tx = self.event_tx.clone();
        let busy = Arc::clone(&self.busy);
        let active_backend = Arc::clone(&self.active_backend);
        let approval_mode = self.config.approval_mode;

        self.tokio_rt.spawn(async move {
            let _guard = BusyGuard {
                busy,
                active_backend,
            };
            let mut session_guard = session.lock().await;
            session_guard.approval_mode = approval_mode;
            if let Err(err) = backend
                .send_turn(&mut session_guard, user_turn, event_tx)
                .await
            {
                tracing::debug!(error = %err, "agent turn ended with error/cancellation");
            }
        });

        Ok(())
    }

    /// Requests cancellation of the currently active turn, if any.
    pub fn cancel_turn(&self) {
        let backend_opt = self
            .active_backend
            .lock()
            .ok()
            .and_then(|guard| guard.clone());
        if let Some(backend) = backend_opt {
            self.tokio_rt.spawn(async move {
                let _ = backend.cancel().await;
            });
        }
    }

    /// Drains all pending [`AgentEvent`]s without blocking the UI thread.
    pub fn poll_events(&self) -> Vec<AgentEvent> {
        let Ok(mut rx) = self.event_rx.lock() else {
            return Vec::new();
        };
        let mut events = Vec::new();
        while let Ok(ev) = rx.try_recv() {
            events.push(ev);
        }
        events
    }

    /// Queries available models for the currently active provider.
    pub fn list_models(&self) -> AgentResult<Vec<ModelInfo>> {
        let provider = self.config.active_provider()?.clone();
        self.list_models_for(&provider)
    }

    /// Queries available models for a specific [`ProviderConfig`].
    pub fn list_models_for(&self, provider: &ProviderConfig) -> AgentResult<Vec<ModelInfo>> {
        let backend = self.build_backend(provider, &provider.default_model);
        self.tokio_rt.block_on(backend.list_models())
    }

    /// Queries available models for `provider` asynchronously on the background
    /// Tokio runtime so the UI thread never blocks on network I/O.
    pub fn list_models_async(
        &self,
        provider: &ProviderConfig,
    ) -> std::sync::mpsc::Receiver<AgentResult<Vec<ModelInfo>>> {
        let backend = self.build_backend(provider, &provider.default_model);
        let (tx, rx) = std::sync::mpsc::channel();
        self.tokio_rt.spawn(async move {
            let result = backend.list_models().await;
            let _ = tx.send(result);
        });
        rx
    }

    /// Queries available models for the provider with `provider_id`
    /// asynchronously on the background Tokio runtime.
    pub fn list_models_async_for(
        &self,
        provider_id: &str,
    ) -> std::sync::mpsc::Receiver<AgentResult<Vec<ModelInfo>>> {
        match self.config.provider_by_id(provider_id) {
            Some(provider) => self.list_models_async(provider),
            None => {
                let (tx, rx) = std::sync::mpsc::channel();
                let _ = tx.send(Err(AgentError::Config(format!(
                    "unknown provider '{provider_id}'"
                ))));
                rx
            }
        }
    }

    /// Transcribes mono `f32` audio asynchronously using the active [`crate::SttConfig`].
    pub fn transcribe_audio_async(
        &self,
        samples: Vec<f32>,
        sample_rate: u32,
    ) -> std::sync::mpsc::Receiver<AgentResult<String>> {
        let stt_cfg = self.config.stt.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.tokio_rt.spawn(async move {
            let result = crate::stt::transcribe_audio(&samples, sample_rate, &stt_cfg).await;
            let _ = tx.send(result);
        });
        rx
    }

    /// Downloads a local Whisper GGML model (`tiny`, `base`, `small`) asynchronously,
    /// streaming progress updates (`0.0..=1.0`) and final result over an mpsc channel.
    pub fn download_whisper_model_async(
        &self,
        model_name: String,
    ) -> std::sync::mpsc::Receiver<WhisperDownloadEvent> {
        let (tx, rx) = std::sync::mpsc::channel();
        self.tokio_rt.spawn(async move {
            let tx_prog = tx.clone();
            let result =
                crate::stt::download_whisper_model(&model_name, move |downloaded, total| {
                    if let Some(total) = total
                        && total > 0
                    {
                        let pct = (downloaded as f32 / total as f32).clamp(0.0, 1.0);
                        let _ = tx_prog.send(WhisperDownloadEvent::Progress(pct));
                    }
                })
                .await;
            let _ = tx.send(WhisperDownloadEvent::Finished(result));
        });
        rx
    }

    /// Resolves the configured ACP executable for `provider` if present in
    /// `PATH` or standard user/system binary directories.
    pub fn probe_acp_binary(&self, provider: &ProviderConfig) -> Option<PathBuf> {
        provider.acp_command.as_deref().and_then(resolve_binary)
    }

    /// Launches the interactive or browser-based login command for an ACP
    /// provider, returning a human-readable description of what was started.
    pub fn launch_acp_login(&self, provider: &ProviderConfig) -> AgentResult<String> {
        acp_launch_login(provider).map(|res| res.message)
    }

    /// Saves [`AgentConfig`] to Klyntone's OS configuration directory (never stores API keys).
    pub fn save_config(&self) -> AgentResult<PathBuf> {
        self.config.save_default()
    }

    /// Loads [`AgentConfig`] from Klyntone's OS configuration directory.
    pub fn load_config(&mut self) -> AgentResult<()> {
        let loaded = AgentConfig::load_default()?;
        self.apply_loaded_config(loaded);
        Ok(())
    }

    /// Saves [`AgentConfig`] to an explicit file path (never stores API keys).
    pub fn save_config_to(&self, path: &Path) -> AgentResult<()> {
        self.config.save_to_path(path)
    }

    /// Loads [`AgentConfig`] from an explicit file path.
    pub fn load_config_from(&mut self, path: &Path) -> AgentResult<()> {
        let loaded = AgentConfig::load_from_path(path)?;
        self.apply_loaded_config(loaded);
        Ok(())
    }

    fn apply_loaded_config(&mut self, loaded: AgentConfig) {
        self.config = loaded;
        let mut session = self.session.blocking_lock();
        session.approval_mode = self.config.approval_mode;
        session.system_prompt = self.config.musical_preset.system_prompt().to_string();
    }

    fn build_backend(&self, provider: &ProviderConfig, model: &str) -> Arc<dyn AgentBackend> {
        if provider.kind == ProviderKind::Acp
            && let Ok(mut cache) = self.acp_backends.lock()
        {
            if let Some(existing) = cache.get(&provider.id) {
                existing.set_model(model.to_string());
                return Arc::clone(existing) as Arc<dyn AgentBackend>;
            }
            let mut acp = AcpBackend::new(provider.clone())
                .with_model(model.to_string())
                .with_live_session(self.live_session.clone());
            if let Some(cmd) = &self.mcp_command {
                acp = acp.with_mcp_command(cmd.clone());
            }
            let arc = Arc::new(acp);
            cache.insert(provider.id.clone(), Arc::clone(&arc));
            return arc as Arc<dyn AgentBackend>;
        }

        let backend = DirectApiBackend::new(
            provider.clone(),
            Arc::clone(&self.credentials),
            self.tools.clone(),
        )
        .with_model(model.to_string())
        .with_max_tool_rounds(self.config.max_tool_rounds);
        Arc::new(backend)
    }
}

impl Drop for AgentRuntime {
    fn drop(&mut self) {
        let acp_list: Vec<Arc<AcpBackend>> = self
            .acp_backends
            .lock()
            .map(|mut map| map.drain().map(|(_, v)| v).collect())
            .unwrap_or_default();
        if !acp_list.is_empty() {
            self.tokio_rt.block_on(async move {
                for acp in acp_list {
                    let _ = acp.shutdown().await;
                }
            });
        }
    }
}

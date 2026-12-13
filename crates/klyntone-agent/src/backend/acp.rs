//! Agent Client Protocol (ACP) subprocess backend over JSON-RPC 2.0 `stdio`.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::io::{BufRead, BufReader as StdBufReader};
use std::path::{Path, PathBuf};
use std::process::{Command as StdCommand, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex as StdMutex, RwLock};
use std::time::Duration;

use async_trait::async_trait;
use klyntone_mcp::{LIVE_TOKEN_ENV, LiveSessionInfo};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::{Mutex, mpsc, oneshot};
use uuid::Uuid;

use crate::backend::{AgentBackend, CancelToken};
use crate::config::{ApprovalMode, ModelInfo, ProviderConfig, ProviderKind, is_destructive_tool};
use crate::error::{AgentError, AgentResult};
use crate::events::AgentEvent;
use crate::session::{AgentSession, UserTurn};

const ACP_PROTOCOL_VERSION: u64 = 1;
const ACP_LIST_MODELS_TIMEOUT: Duration = Duration::from_secs(15);
const STDERR_TAIL_LIMIT: usize = 32;

/// Outcome returned by [`launch_acp_login`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcpLoginResult {
    pub command: PathBuf,
    pub args: Vec<String>,
    pub terminal: Option<String>,
    pub message: String,
}

/// Resolves an executable command name or path, searching `PATH` first and then
/// standard user/system binary directories (`~/.local/bin`, `~/.opencode/bin`,
/// `~/.cargo/bin`, `/usr/local/bin`, `/usr/bin` on Unix; `%LOCALAPPDATA%` and
/// `%USERPROFILE%` on Windows).
pub fn resolve_binary(cmd: &str) -> Option<PathBuf> {
    let extra_dirs = standard_binary_dirs();
    let path_env = std::env::var_os("PATH");
    resolve_binary_in(cmd, path_env.as_deref(), &extra_dirs)
}

pub(crate) fn resolve_binary_in(
    cmd: &str,
    path_env: Option<&OsStr>,
    extra_dirs: &[PathBuf],
) -> Option<PathBuf> {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some(expanded) = expand_tilde_path(trimmed) {
        return find_executable_candidate(&expanded);
    }

    let direct = Path::new(trimmed);
    if direct.is_absolute() || trimmed.contains('/') || trimmed.contains('\\') {
        return find_executable_candidate(direct);
    }

    if let Some(path_val) = path_env {
        for dir in std::env::split_paths(path_val) {
            if let Some(found) = find_executable_candidate(&dir.join(trimmed)) {
                return Some(found);
            }
        }
    }

    for dir in extra_dirs {
        if let Some(found) = find_executable_candidate(&dir.join(trimmed)) {
            return Some(found);
        }
    }

    None
}

fn expand_tilde_path(cmd: &str) -> Option<PathBuf> {
    let rest = cmd.strip_prefix("~/").or_else(|| cmd.strip_prefix("~\\"))?;
    let home = user_home_dir()?;
    Some(home.join(rest))
}

fn user_home_dir() -> Option<PathBuf> {
    #[cfg(unix)]
    {
        std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| directories::BaseDirs::new().map(|d| d.home_dir().to_path_buf()))
    }
    #[cfg(windows)]
    {
        std::env::var_os("USERPROFILE")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| directories::BaseDirs::new().map(|d| d.home_dir().to_path_buf()))
    }
}

fn standard_binary_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    #[cfg(unix)]
    {
        if let Some(home) = user_home_dir() {
            dirs.push(home.join(".local/bin"));
            dirs.push(home.join(".opencode/bin"));
            dirs.push(home.join(".cargo/bin"));
        }
        dirs.push(PathBuf::from("/usr/local/bin"));
        dirs.push(PathBuf::from("/usr/bin"));
        #[cfg(target_os = "macos")]
        {
            dirs.push(PathBuf::from("/opt/homebrew/bin"));
        }
    }
    #[cfg(windows)]
    {
        if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
            let local = PathBuf::from(local_app_data);
            dirs.push(local.join("Programs"));
            dirs.push(local.join("Microsoft").join("WinGet").join("Links"));
            dirs.push(local);
        }
        if let Some(home) = user_home_dir() {
            dirs.push(home.join(".local").join("bin"));
            dirs.push(home.join(".opencode").join("bin"));
            dirs.push(home.join(".cargo").join("bin"));
        }
    }
    dirs
}

fn find_executable_candidate(path: &Path) -> Option<PathBuf> {
    if is_executable_file(path) {
        return Some(path.to_path_buf());
    }
    #[cfg(windows)]
    if path.extension().is_none() {
        for ext in ["exe", "cmd", "bat"] {
            let with_ext = path.with_extension(ext);
            if is_executable_file(&with_ext) {
                return Some(with_ext);
            }
        }
    }
    None
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        (meta.permissions().mode() & 0o111) != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

struct AcpProcessState {
    child: Child,
    stdin: ChildStdin,
    stdout_lines: Lines<BufReader<ChildStdout>>,
    stderr_tail: Arc<StdMutex<Vec<String>>>,
    session_id: String,
    agent_session_key: String,
    active_model: Option<String>,
    next_req_id: u64,
    sent_system_prompt: bool,
}

/// JSON-RPC 2.0 `stdio` client for local ACP-compatible agents (Antigravity,
/// OpenCode, Claude Code, Codex CLI, Gemini CLI, or custom configured commands).
pub struct AcpBackend {
    config: ProviderConfig,
    model: RwLock<String>,
    live_session: RwLock<Option<LiveSessionInfo>>,
    mcp_command: Option<String>,
    cwd: Option<PathBuf>,
    state: Mutex<Option<AcpProcessState>>,
    cancel_token: CancelToken,
}

impl std::fmt::Debug for AcpBackend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AcpBackend")
            .field("id", &self.config.id)
            .field("command", &self.config.acp_command)
            .finish()
    }
}

impl AcpBackend {
    pub fn new(config: ProviderConfig) -> Self {
        let default_model = config.default_model.clone();
        Self {
            config,
            model: RwLock::new(default_model),
            live_session: RwLock::new(None),
            mcp_command: None,
            cwd: None,
            state: Mutex::new(None),
            cancel_token: CancelToken::new(),
        }
    }

    pub fn with_model(self, model: impl Into<String>) -> Self {
        self.set_model(model);
        self
    }

    pub fn set_model(&self, model: impl Into<String>) {
        if let Ok(mut guard) = self.model.write() {
            *guard = model.into();
        }
    }

    pub fn current_model(&self) -> String {
        self.model
            .read()
            .map(|g| g.clone())
            .unwrap_or_else(|_| self.config.default_model.clone())
    }

    pub fn with_live_session(self, live_session: Option<LiveSessionInfo>) -> Self {
        self.set_live_session(live_session);
        self
    }

    pub fn with_mcp_command(mut self, command: impl Into<String>) -> Self {
        self.mcp_command = Some(command.into());
        self
    }

    pub fn with_cwd(mut self, cwd: impl Into<PathBuf>) -> Self {
        self.cwd = Some(cwd.into());
        self
    }

    pub fn set_live_session(&self, live_session: Option<LiveSessionInfo>) {
        if let Ok(mut guard) = self.live_session.write() {
            *guard = live_session;
        }
    }

    /// Shuts down any running ACP child process cleanly.
    pub async fn shutdown(&self) -> AgentResult<()> {
        let mut guard = self.state.lock().await;
        if let Some(mut proc_state) = guard.take() {
            let _ = proc_state.child.kill().await;
            let _ = proc_state.child.wait().await;
        }
        Ok(())
    }

    fn resolve_mcp_command(&self) -> String {
        if let Some(cmd) = &self.mcp_command {
            let trimmed = cmd.trim();
            if !trimmed.is_empty() {
                if trimmed.contains('/') || trimmed.contains('\\') {
                    return trimmed.to_string();
                }
                if let Some(resolved) = resolve_binary(trimmed) {
                    return resolved.display().to_string();
                }
                return trimmed.to_string();
            }
        }
        if let Ok(exe) = std::env::current_exe()
            && let Some(dir) = exe.parent()
        {
            let bin_name = if cfg!(windows) {
                "klyntone-mcp.exe"
            } else {
                "klyntone-mcp"
            };
            let sibling = dir.join(bin_name);
            if is_executable_file(&sibling) {
                return sibling.display().to_string();
            }
        }
        if let Some(resolved) = resolve_binary("klyntone-mcp") {
            return resolved.display().to_string();
        }
        "klyntone-mcp".to_string()
    }

    fn current_live_session(&self) -> Option<LiveSessionInfo> {
        self.live_session
            .read()
            .ok()
            .and_then(|guard| guard.clone())
    }

    fn session_key(&self, session: &AgentSession) -> String {
        let live_key = self
            .current_live_session()
            .map(|l| format!("{}:{}", l.endpoint, l.token))
            .unwrap_or_default();
        format!("{}|{}", session.id, live_key)
    }

    async fn ensure_process<'a>(
        &self,
        guard: &'a mut Option<AcpProcessState>,
        session: &AgentSession,
    ) -> AgentResult<&'a mut AcpProcessState> {
        let desired_key = self.session_key(session);
        let needs_respawn = match guard.as_mut() {
            Some(proc_state) => {
                let exited = matches!(proc_state.child.try_wait(), Ok(Some(_)));
                exited || proc_state.agent_session_key != desired_key
            }
            None => true,
        };

        if needs_respawn {
            if let Some(mut old) = guard.take() {
                let _ = old.child.kill().await;
                let _ = old.child.wait().await;
            }
            let (spawned, _new_resp) = self.spawn_and_handshake(&desired_key, true).await?;
            *guard = Some(spawned);
        }

        Ok(guard.as_mut().expect("ACP process state initialized"))
    }

    async fn spawn_and_handshake(
        &self,
        session_key: &str,
        inject_mcp: bool,
    ) -> AgentResult<(AcpProcessState, Value)> {
        if self.config.kind != ProviderKind::Acp {
            return Err(AgentError::Config(format!(
                "provider '{}' is not an ACP provider",
                self.config.id
            )));
        }
        let raw_command = self
            .config
            .acp_command
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                AgentError::Config(format!(
                    "missing acp_command for ACP provider '{}'",
                    self.config.id
                ))
            })?;

        let resolved_command =
            resolve_binary(raw_command).unwrap_or_else(|| PathBuf::from(raw_command));

        let mut cmd = Command::new(&resolved_command);
        cmd.args(&self.config.acp_args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        if let Some(cwd) = &self.cwd {
            cmd.current_dir(cwd);
        }

        let mut child = cmd.spawn().map_err(|err| {
            AgentError::Backend(format!(
                "failed to spawn ACP command '{}' ({}): {err}",
                raw_command,
                resolved_command.display()
            ))
        })?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| AgentError::Backend("ACP child missing stdin pipe".to_string()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| AgentError::Backend("ACP child missing stdout pipe".to_string()))?;
        let stderr_tail = Arc::new(StdMutex::new(Vec::<String>::new()));
        if let Some(stderr) = child.stderr.take() {
            let cmd_name = raw_command.to_string();
            let tail_ref = Arc::clone(&stderr_tail);
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    tracing::debug!(acp_command = %cmd_name, stderr = %line, "ACP stderr");
                    if let Ok(mut buf) = tail_ref.lock() {
                        if buf.len() >= STDERR_TAIL_LIMIT {
                            buf.remove(0);
                        }
                        buf.push(line);
                    }
                }
            });
        }

        let mut proc_state = AcpProcessState {
            child,
            stdin,
            stdout_lines: BufReader::new(stdout).lines(),
            stderr_tail,
            session_id: String::new(),
            agent_session_key: session_key.to_string(),
            active_model: None,
            next_req_id: 1,
            sent_system_prompt: false,
        };

        // 1. ACP `initialize` handshake.
        let init_id = proc_state.next_req_id;
        proc_state.next_req_id += 1;
        let init_req = json!({
            "jsonrpc": "2.0",
            "id": init_id,
            "method": "initialize",
            "params": {
                "protocolVersion": ACP_PROTOCOL_VERSION,
                "clientCapabilities": {
                    "fs": { "readTextFile": false, "writeTextFile": false },
                    "terminal": false
                },
                "clientInfo": {
                    "name": "klyntone-agent",
                    "version": env!("CARGO_PKG_VERSION"),
                }
            }
        });
        if let Err(err) = write_json_line(&mut proc_state.stdin, &init_req).await {
            let _ = proc_state.child.kill().await;
            let _ = proc_state.child.wait().await;
            return Err(err);
        }
        let init_resp = match read_handshake_response(
            &mut proc_state.stdout_lines,
            init_id,
            &self.cancel_token,
            &self.config.name,
            &proc_state.stderr_tail,
        )
        .await
        {
            Ok(val) => val,
            Err(err) => {
                let _ = proc_state.child.kill().await;
                let _ = proc_state.child.wait().await;
                return Err(err);
            }
        };

        let has_auth_methods = init_resp
            .get("authMethods")
            .and_then(Value::as_array)
            .is_some_and(|arr| !arr.is_empty());

        // 2. ACP `session/new` injecting `klyntone-mcp --live` when LiveSessionInfo is present.
        let new_id = proc_state.next_req_id;
        proc_state.next_req_id += 1;
        let cwd = self
            .cwd
            .clone()
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let mcp_servers = if inject_mcp {
            let live = self.current_live_session();
            build_mcp_servers_for_session(&self.resolve_mcp_command(), live.as_ref())
        } else {
            Vec::new()
        };

        let new_req = json!({
            "jsonrpc": "2.0",
            "id": new_id,
            "method": "session/new",
            "params": {
                "cwd": cwd.display().to_string(),
                "mcpServers": mcp_servers,
            }
        });
        if let Err(err) = write_json_line(&mut proc_state.stdin, &new_req).await {
            let _ = proc_state.child.kill().await;
            let _ = proc_state.child.wait().await;
            return Err(err);
        }
        let new_resp = match read_handshake_response(
            &mut proc_state.stdout_lines,
            new_id,
            &self.cancel_token,
            &self.config.name,
            &proc_state.stderr_tail,
        )
        .await
        {
            Ok(val) => val,
            Err(err) => {
                let _ = proc_state.child.kill().await;
                let _ = proc_state.child.wait().await;
                if has_auth_methods
                    && let AgentError::Backend(ref msg) = err
                    && is_auth_error_message(msg)
                {
                    return Err(AgentError::AuthRequired {
                        provider: self.config.name.clone(),
                        message: msg.clone(),
                    });
                }
                return Err(err);
            }
        };

        let session_id = new_resp
            .get("sessionId")
            .or_else(|| new_resp.get("session_id"))
            .and_then(Value::as_str)
            .map(ToString::to_string)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                AgentError::Backend(format!(
                    "ACP session/new response missing sessionId: {new_resp}"
                ))
            })?;
        proc_state.session_id = session_id;

        Ok((proc_state, new_resp))
    }

    async fn list_models_inner(&self) -> AgentResult<Vec<ModelInfo>> {
        let (mut proc_state, new_resp) = self.spawn_and_handshake("list_models", false).await?;
        let _ = proc_state.child.kill().await;
        let _ = proc_state.child.wait().await;

        let extracted = extract_models_from_session_new(&new_resp);
        if !extracted.is_empty() {
            return Ok(extracted);
        }

        let fallback = if self.config.models.is_empty() {
            vec![self.config.default_model.clone()]
        } else {
            self.config.models.clone()
        };
        Ok(fallback
            .into_iter()
            .map(|id| ModelInfo {
                name: id.clone(),
                id,
            })
            .collect())
    }

    async fn apply_model_if_needed(
        &self,
        proc_state: &mut AcpProcessState,
        event_tx: &mpsc::Sender<AgentEvent>,
    ) -> AgentResult<()> {
        let desired_raw = self.current_model();
        let desired = desired_raw.trim();
        if desired.is_empty() || desired.eq_ignore_ascii_case("default") {
            return Ok(());
        }
        if proc_state.active_model.as_deref() == Some(desired) {
            return Ok(());
        }

        let set_model_id = proc_state.next_req_id;
        proc_state.next_req_id += 1;
        let req = json!({
            "jsonrpc": "2.0",
            "id": set_model_id,
            "method": "session/set_model",
            "params": {
                "sessionId": proc_state.session_id,
                "modelId": desired,
            }
        });
        write_json_line(&mut proc_state.stdin, &req).await?;

        loop {
            let line_opt = tokio::select! {
                res = proc_state.stdout_lines.next_line() => res?,
                _ = self.cancel_token.cancelled() => return Err(AgentError::Cancelled),
            };
            let Some(line) = line_opt else {
                return Err(eof_error(&self.config.name, &proc_state.stderr_tail));
            };
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(msg) = serde_json::from_str::<Value>(trimmed) else {
                continue;
            };

            if let Some(method) = msg.get("method").and_then(Value::as_str) {
                if is_auth_request_method(method) {
                    let err = AgentError::AuthRequired {
                        provider: self.config.name.clone(),
                        message: format!("ACP agent requested authentication ({method})"),
                    };
                    emit_agent_error(event_tx, &err).await;
                    return Err(err);
                }
                continue;
            }

            if msg.get("id").and_then(Value::as_u64) == Some(set_model_id) {
                if let Some(err_obj) = msg.get("error").filter(|v| !v.is_null()) {
                    if is_auth_jsonrpc_error(err_obj) {
                        let (_, err_msg) = extract_jsonrpc_error(err_obj);
                        let err = AgentError::AuthRequired {
                            provider: self.config.name.clone(),
                            message: err_msg,
                        };
                        emit_agent_error(event_tx, &err).await;
                        return Err(err);
                    }
                    let (code, err_msg) = extract_jsonrpc_error(err_obj);
                    if code == Some(-32601)
                        || err_msg.to_ascii_lowercase().contains("method not found")
                    {
                        tracing::warn!(
                            provider = %self.config.id,
                            model = %desired,
                            error = %err_msg,
                            "ACP server does not support session/set_model; continuing with server default"
                        );
                        proc_state.active_model = Some(desired.to_string());
                        return Ok(());
                    }
                    return Err(AgentError::Backend(format!(
                        "ACP session/set_model failed: {err_msg}"
                    )));
                }
                proc_state.active_model = Some(desired.to_string());
                return Ok(());
            }
        }
    }
}

/// Launches the configured login command for an ACP provider.
///
/// On Linux/Unix, tries available graphical terminal emulators so interactive
/// CLI login prompts are visible to the user, and falls back to running in the
/// background while capturing `https://...` URLs and opening them in the
/// default browser.
pub fn launch_acp_login(provider: &ProviderConfig) -> AgentResult<AcpLoginResult> {
    let raw_cmd = provider
        .login_command
        .as_deref()
        .or(provider.acp_command.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            AgentError::Config(format!(
                "missing login_command/acp_command for provider '{}'",
                provider.id
            ))
        })?;

    let bin_path = resolve_binary(raw_cmd).ok_or_else(|| {
        AgentError::Config(format!(
            "login command '{raw_cmd}' not found in PATH or standard directories"
        ))
    })?;
    let args = provider.login_args.clone();

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let has_display =
            std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some();
        if has_display && let Some(res) = try_launch_unix_terminal(provider, &bin_path, &args) {
            return Ok(res);
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(res) = try_launch_macos_terminal(provider, &bin_path, &args) {
            return Ok(res);
        }
    }

    #[cfg(windows)]
    {
        if let Some(res) = try_launch_windows_terminal(provider, &bin_path, &args) {
            return Ok(res);
        }
    }

    launch_login_background(provider, bin_path, args)
}

#[cfg(unix)]
fn build_posix_command_line(bin: &Path, args: &[String]) -> String {
    let mut parts = Vec::with_capacity(args.len() + 1);
    parts.push(shell_quote_posix(&bin.display().to_string()));
    for arg in args {
        parts.push(shell_quote_posix(arg));
    }
    parts.join(" ")
}

#[cfg(unix)]
fn shell_quote_posix(s: &str) -> String {
    let escaped = s.replace('\'', "'\\''");
    format!("'{escaped}'")
}

#[cfg(all(unix, not(target_os = "macos")))]
fn try_launch_unix_terminal(
    provider: &ProviderConfig,
    bin: &Path,
    args: &[String],
) -> Option<AcpLoginResult> {
    const TERMINALS: &[&str] = &[
        "kitty",
        "alacritty",
        "konsole",
        "gnome-terminal",
        "xfce4-terminal",
        "wezterm",
        "foot",
        "x-terminal-emulator",
        "xterm",
    ];

    let cmd_line = build_posix_command_line(bin, args);
    let script = format!(
        "{cmd_line}; status=$?; if [ $status -ne 0 ]; then echo ''; echo \"Login exited with status $status. Press Enter to close...\"; read _; fi"
    );

    for term in TERMINALS {
        let Some(term_bin) = resolve_binary(term) else {
            continue;
        };
        let mut cmd = StdCommand::new(&term_bin);
        match *term {
            "gnome-terminal" => {
                cmd.args(["--", "sh", "-c", &script]);
            }
            "wezterm" => {
                cmd.args(["start", "--", "sh", "-c", &script]);
            }
            "xfce4-terminal" => {
                cmd.args(["-x", "sh", "-c", &script]);
            }
            "kitty" | "foot" => {
                cmd.args(["sh", "-c", &script]);
            }
            _ => {
                cmd.args(["-e", "sh", "-c", &script]);
            }
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        if cmd.spawn().is_ok() {
            return Some(AcpLoginResult {
                command: bin.to_path_buf(),
                args: args.to_vec(),
                terminal: Some((*term).to_string()),
                message: format!(
                    "Launched login for {} in terminal '{term}' ({})",
                    provider.name,
                    bin.display()
                ),
            });
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn try_launch_macos_terminal(
    provider: &ProviderConfig,
    bin: &Path,
    args: &[String],
) -> Option<AcpLoginResult> {
    let osascript = resolve_binary("osascript")?;
    let cmd_line = build_posix_command_line(bin, args).replace('"', "\\\"");
    let script = format!("tell application \"Terminal\" to do script \"{cmd_line}\"");
    if StdCommand::new(osascript)
        .args(["-e", &script])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
    {
        return Some(AcpLoginResult {
            command: bin.to_path_buf(),
            args: args.to_vec(),
            terminal: Some("Terminal.app".to_string()),
            message: format!(
                "Launched login for {} in Terminal.app ({})",
                provider.name,
                bin.display()
            ),
        });
    }
    None
}

#[cfg(windows)]
fn try_launch_windows_terminal(
    provider: &ProviderConfig,
    bin: &Path,
    args: &[String],
) -> Option<AcpLoginResult> {
    let mut cmd = StdCommand::new("cmd");
    cmd.args(["/C", "start", ""])
        .arg(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if cmd.spawn().is_ok() {
        return Some(AcpLoginResult {
            command: bin.to_path_buf(),
            args: args.to_vec(),
            terminal: Some("cmd".to_string()),
            message: format!(
                "Launched login for {} in console ({})",
                provider.name,
                bin.display()
            ),
        });
    }
    None
}

fn launch_login_background(
    provider: &ProviderConfig,
    bin: PathBuf,
    args: Vec<String>,
) -> AgentResult<AcpLoginResult> {
    let mut cmd = StdCommand::new(&bin);
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn().map_err(|err| {
        AgentError::Backend(format!(
            "failed to launch login command '{}': {err}",
            bin.display()
        ))
    })?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let opened_url = Arc::new(AtomicBool::new(false));

    let out_handle = spawn_url_watcher(stdout, Arc::clone(&opened_url));
    let err_handle = spawn_url_watcher(stderr, Arc::clone(&opened_url));

    std::thread::spawn(move || {
        let _ = child.wait();
        if let Some(h) = out_handle {
            let _ = h.join();
        }
        if let Some(h) = err_handle {
            let _ = h.join();
        }
    });

    Ok(AcpLoginResult {
        command: bin.clone(),
        args,
        terminal: None,
        message: format!(
            "Started background login for {} ({})",
            provider.name,
            bin.display()
        ),
    })
}

fn spawn_url_watcher<R: std::io::Read + Send + 'static>(
    pipe: Option<R>,
    flag: Arc<AtomicBool>,
) -> Option<std::thread::JoinHandle<()>> {
    pipe.map(|p| {
        std::thread::spawn(move || {
            let reader = StdBufReader::new(p);
            for line in reader.lines().map_while(Result::ok) {
                if !flag.load(Ordering::SeqCst)
                    && let Some(url) = extract_https_url(&line)
                    && flag
                        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                        .is_ok()
                {
                    open_url_in_browser(&url);
                }
            }
        })
    })
}

fn extract_https_url(line: &str) -> Option<String> {
    let start = line.find("https://")?;
    let rest = &line[start..];
    let raw: String = rest
        .chars()
        .take_while(|c| !c.is_whitespace() && !matches!(c, '"' | '\'' | '>' | ')' | ']'))
        .collect();
    let trimmed = raw.trim_end_matches(['.', ',', ';', ':']);
    if trimmed.len() > "https://".len() {
        Some(trimmed.to_string())
    } else {
        None
    }
}

fn open_url_in_browser(url: &str) {
    #[cfg(target_os = "macos")]
    {
        let _ = StdCommand::new("open")
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
    #[cfg(windows)]
    {
        let _ = StdCommand::new("cmd")
            .args(["/C", "start", "", url])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let opener = resolve_binary("xdg-open").unwrap_or_else(|| PathBuf::from("xdg-open"));
        let _ = StdCommand::new(opener)
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

/// Builds the ACP `mcpServers` payload injecting `klyntone-mcp --live --socket`
/// whenever a [`LiveSessionInfo`] is active.
pub fn build_mcp_servers_for_session(
    mcp_command: &str,
    live_session: Option<&LiveSessionInfo>,
) -> Vec<Value> {
    let Some(live) = live_session else {
        return Vec::new();
    };

    let mut env = Vec::new();
    if !live.token.trim().is_empty() {
        env.push(json!({
            "name": LIVE_TOKEN_ENV,
            "value": live.token,
        }));
    }

    vec![json!({
        "name": "klyntone",
        "command": mcp_command,
        "args": ["--live", "--socket", live.endpoint],
        "env": env,
    })]
}

#[async_trait]
impl AgentBackend for AcpBackend {
    fn id(&self) -> &str {
        &self.config.id
    }

    fn name(&self) -> &str {
        &self.config.name
    }

    async fn list_models(&self) -> AgentResult<Vec<ModelInfo>> {
        self.cancel_token.reset();
        match tokio::time::timeout(ACP_LIST_MODELS_TIMEOUT, self.list_models_inner()).await {
            Ok(result) => result,
            Err(_) => Err(AgentError::Backend(format!(
                "timed out after {}s while querying models for '{}'",
                ACP_LIST_MODELS_TIMEOUT.as_secs(),
                self.config.name
            ))),
        }
    }

    async fn send_turn(
        &self,
        session: &mut AgentSession,
        prompt: UserTurn,
        event_tx: mpsc::Sender<AgentEvent>,
    ) -> AgentResult<()> {
        self.cancel_token.reset();

        if let Some(ctx) = prompt.context_summary {
            session.context_summary = Some(ctx);
        }
        session.push_user(prompt.text.clone());

        let turn_id = Uuid::new_v4().to_string();
        let _ = event_tx
            .send(AgentEvent::TurnStarted {
                turn_id: turn_id.clone(),
            })
            .await;

        let mut guard = self.state.lock().await;
        let proc_state = match self.ensure_process(&mut guard, session).await {
            Ok(state) => state,
            Err(err) => {
                emit_agent_error(&event_tx, &err).await;
                return Err(err);
            }
        };

        if let Err(err) = self.apply_model_if_needed(proc_state, &event_tx).await {
            if matches!(err, AgentError::Cancelled) {
                let _ = event_tx
                    .send(AgentEvent::Error {
                        message: "turn cancelled".to_string(),
                    })
                    .await;
            } else if !matches!(err, AgentError::AuthRequired { .. }) {
                emit_agent_error(&event_tx, &err).await;
            }
            let exited = matches!(proc_state.child.try_wait(), Ok(Some(_)));
            if (exited
                || matches!(
                    err,
                    AgentError::Io(_) | AgentError::Cancelled | AgentError::AuthRequired { .. }
                ))
                && let Some(mut old) = guard.take()
            {
                let _ = old.child.kill().await;
                let _ = old.child.wait().await;
            }
            return Err(err);
        }

        let full_prompt = if !proc_state.sent_system_prompt {
            proc_state.sent_system_prompt = true;
            let sys = session.effective_system_prompt();
            let recap = session.format_prior_conversation_recap(6000);
            let mut sections = Vec::new();
            if !sys.trim().is_empty() {
                sections.push(sys);
            }
            if let Some(history_recap) = recap {
                sections.push(format!(
                    "Previous conversation history (resumed session):\n{history_recap}"
                ));
            }
            if sections.is_empty() {
                prompt.text
            } else {
                sections.push(format!("User request:\n{}", prompt.text));
                sections.join("\n\n")
            }
        } else if let Some(ctx) = session
            .context_summary
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            format!(
                "Current DAW Context:\n{ctx}\n\nUser request:\n{}",
                prompt.text
            )
        } else {
            prompt.text
        };

        let prompt_id = proc_state.next_req_id;
        proc_state.next_req_id += 1;
        let prompt_req = json!({
            "jsonrpc": "2.0",
            "id": prompt_id,
            "method": "session/prompt",
            "params": {
                "sessionId": proc_state.session_id,
                "prompt": [
                    { "type": "text", "text": full_prompt }
                ]
            }
        });

        if let Err(err) = write_json_line(&mut proc_state.stdin, &prompt_req).await {
            *guard = None;
            emit_agent_error(&event_tx, &err).await;
            return Err(err);
        }

        let mut text_acc = String::new();
        let mut active_tools: HashMap<String, (String, Value)> = HashMap::new();
        let mut mutated = false;

        loop {
            let line_opt = tokio::select! {
                res = proc_state.stdout_lines.next_line() => {
                    match res {
                        Ok(line) => line,
                        Err(err) => {
                            *guard = None;
                            let agent_err = AgentError::Io(err);
                            emit_agent_error(&event_tx, &agent_err).await;
                            return Err(agent_err);
                        }
                    }
                }
                _ = self.cancel_token.cancelled() => {
                    let cancel_notif = json!({
                        "jsonrpc": "2.0",
                        "method": "session/cancel",
                        "params": { "sessionId": proc_state.session_id }
                    });
                    let _ = write_json_line(&mut proc_state.stdin, &cancel_notif).await;
                    if let Some(mut old) = guard.take() {
                        let _ = old.child.kill().await;
                        let _ = old.child.wait().await;
                    }
                    let _ = event_tx
                        .send(AgentEvent::Error {
                            message: "turn cancelled".to_string(),
                        })
                        .await;
                    return Err(AgentError::Cancelled);
                }
            };

            let Some(line) = line_opt else {
                let err = eof_error(&self.config.name, &proc_state.stderr_tail);
                *guard = None;
                emit_agent_error(&event_tx, &err).await;
                return Err(err);
            };

            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }

            let msg: Value = match serde_json::from_str(trimmed) {
                Ok(v) => v,
                Err(err) => {
                    tracing::debug!(line = %trimmed, error = %err, "ignoring non-JSON ACP stdout line");
                    continue;
                }
            };

            // Check if this is the response to our `session/prompt` request.
            if msg.get("method").is_none()
                && msg.get("id").and_then(Value::as_u64) == Some(prompt_id)
            {
                if let Some(err_obj) = msg.get("error").filter(|v| !v.is_null()) {
                    let (_, err_msg) = extract_jsonrpc_error(err_obj);
                    let err = if is_auth_jsonrpc_error(err_obj) {
                        AgentError::AuthRequired {
                            provider: self.config.name.clone(),
                            message: err_msg,
                        }
                    } else {
                        AgentError::Backend(err_msg)
                    };
                    emit_agent_error(&event_tx, &err).await;
                    return Err(err);
                }

                if !text_acc.is_empty() {
                    session.push_assistant(text_acc);
                }
                let _ = event_tx
                    .send(AgentEvent::TurnCompleted { turn_id, mutated })
                    .await;
                return Ok(());
            }

            let Some(method) = msg.get("method").and_then(Value::as_str) else {
                continue;
            };
            let params = msg.get("params").cloned().unwrap_or(Value::Null);

            if is_auth_request_method(method) {
                let err = AgentError::AuthRequired {
                    provider: self.config.name.clone(),
                    message: format!("ACP agent requested authentication ({method})"),
                };
                emit_agent_error(&event_tx, &err).await;
                return Err(err);
            }

            match method {
                "session/update" => {
                    handle_session_update(
                        &params,
                        session,
                        &mut text_acc,
                        &mut active_tools,
                        &mut mutated,
                        &event_tx,
                    )
                    .await;
                }
                "session/request_permission" => {
                    if let Some(req_id) = msg.get("id").cloned() {
                        let resp = handle_permission_request(
                            req_id,
                            &params,
                            session.approval_mode,
                            &event_tx,
                            &self.cancel_token,
                        )
                        .await;
                        match resp {
                            Ok(reply) => {
                                if let Err(err) =
                                    write_json_line(&mut proc_state.stdin, &reply).await
                                {
                                    *guard = None;
                                    emit_agent_error(&event_tx, &err).await;
                                    return Err(err);
                                }
                            }
                            Err(AgentError::Cancelled) => {
                                if let Some(mut old) = guard.take() {
                                    let _ = old.child.kill().await;
                                    let _ = old.child.wait().await;
                                }
                                let _ = event_tx
                                    .send(AgentEvent::Error {
                                        message: "turn cancelled".to_string(),
                                    })
                                    .await;
                                return Err(AgentError::Cancelled);
                            }
                            Err(err) => {
                                emit_agent_error(&event_tx, &err).await;
                                return Err(err);
                            }
                        }
                    }
                }
                other => {
                    tracing::debug!(method = %other, "unhandled ACP notification/request");
                }
            }
        }
    }

    async fn cancel(&self) -> AgentResult<()> {
        self.cancel_token.cancel();
        Ok(())
    }
}

async fn emit_agent_error(event_tx: &mpsc::Sender<AgentEvent>, err: &AgentError) {
    let event = match err {
        AgentError::AuthRequired { provider, message } => AgentEvent::AuthRequired {
            provider: provider.clone(),
            message: message.clone(),
        },
        other => AgentEvent::Error {
            message: other.to_string(),
        },
    };
    let _ = event_tx.send(event).await;
}

async fn write_json_line(stdin: &mut ChildStdin, value: &Value) -> AgentResult<()> {
    let mut line = serde_json::to_string(value)?;
    line.push('\n');
    stdin.write_all(line.as_bytes()).await?;
    stdin.flush().await?;
    Ok(())
}

async fn read_handshake_response(
    stdout_lines: &mut Lines<BufReader<ChildStdout>>,
    target_id: u64,
    cancel: &CancelToken,
    provider_name: &str,
    stderr_tail: &StdMutex<Vec<String>>,
) -> AgentResult<Value> {
    loop {
        let line_opt = tokio::select! {
            res = stdout_lines.next_line() => res?,
            _ = cancel.cancelled() => return Err(AgentError::Cancelled),
        };
        let Some(line) = line_opt else {
            let tail = stderr_summary(stderr_tail);
            if !tail.is_empty() && is_auth_error_message(&tail) {
                return Err(AgentError::AuthRequired {
                    provider: provider_name.to_string(),
                    message: tail,
                });
            }
            let msg = if tail.is_empty() {
                "ACP process exited before completing handshake".to_string()
            } else {
                format!("ACP process exited before completing handshake: {tail}")
            };
            return Err(AgentError::Backend(msg));
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if let Some(method) = msg.get("method").and_then(Value::as_str) {
            if is_auth_request_method(method) {
                return Err(AgentError::AuthRequired {
                    provider: provider_name.to_string(),
                    message: format!("ACP agent requested authentication ({method})"),
                });
            }
            continue;
        }
        if msg.get("id").and_then(Value::as_u64) == Some(target_id) {
            if let Some(err_obj) = msg.get("error").filter(|v| !v.is_null()) {
                let (_, err_msg) = extract_jsonrpc_error(err_obj);
                if is_auth_jsonrpc_error(err_obj) {
                    return Err(AgentError::AuthRequired {
                        provider: provider_name.to_string(),
                        message: err_msg,
                    });
                }
                return Err(AgentError::Backend(format!(
                    "ACP handshake error: {err_msg}"
                )));
            }
            return Ok(msg.get("result").cloned().unwrap_or(Value::Null));
        }
    }
}

fn stderr_summary(stderr_tail: &StdMutex<Vec<String>>) -> String {
    stderr_tail
        .lock()
        .map(|lines| lines.join(" | "))
        .unwrap_or_default()
}

fn eof_error(provider_name: &str, stderr_tail: &StdMutex<Vec<String>>) -> AgentError {
    let tail = stderr_summary(stderr_tail);
    if !tail.is_empty() && is_auth_error_message(&tail) {
        return AgentError::AuthRequired {
            provider: provider_name.to_string(),
            message: tail,
        };
    }
    if tail.is_empty() {
        AgentError::Backend("ACP process closed stdout unexpectedly".to_string())
    } else {
        AgentError::Backend(format!("ACP process closed stdout unexpectedly: {tail}"))
    }
}

fn is_auth_request_method(method: &str) -> bool {
    matches!(method, "authenticate" | "session/authenticate")
}

fn extract_jsonrpc_error(err_obj: &Value) -> (Option<i64>, String) {
    let code = err_obj.get("code").and_then(Value::as_i64);
    let msg = err_obj
        .get("message")
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .unwrap_or_else(|| err_obj.to_string());
    (code, msg)
}

fn is_auth_jsonrpc_error(err_obj: &Value) -> bool {
    let code = err_obj.get("code").and_then(Value::as_i64);
    if matches!(code, Some(-32000 | 401 | 403)) {
        return true;
    }
    if let Some(msg) = err_obj.get("message").and_then(Value::as_str)
        && is_auth_error_message(msg)
    {
        return true;
    }
    if let Some(data) = err_obj.get("data").filter(|v| !v.is_null()) {
        let data_str = data
            .as_str()
            .map(ToString::to_string)
            .unwrap_or_else(|| data.to_string());
        if is_auth_error_message(&data_str) {
            return true;
        }
    }
    false
}

fn is_auth_error_message(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    const SUBSTRINGS: &[&str] = &[
        "sign in",
        "signin",
        "unauthenticated",
        "unauthorized",
        "authenticat",
        "auth_required",
        "auth required",
        "oauth",
        "reauth",
        "login",
        "log in",
        "not logged in",
        "no active account",
        "missing credentials",
        "invalid credentials",
        "token expired",
    ];
    if SUBSTRINGS.iter().any(|s| lower.contains(s)) {
        return true;
    }
    contains_word(&lower, "auth")
}

fn contains_word(haystack: &str, needle: &str) -> bool {
    haystack
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| word == needle)
}

fn extract_models_from_session_new(resp: &Value) -> Vec<ModelInfo> {
    let mut models = Vec::new();
    let mut seen = HashSet::new();

    if let Some(models_val) = resp.get("models") {
        if let Some(available) = models_val.get("availableModels").and_then(Value::as_array) {
            for item in available {
                push_model_entry(item, &mut models, &mut seen);
            }
        } else if let Some(arr) = models_val.as_array() {
            for item in arr {
                push_model_entry(item, &mut models, &mut seen);
            }
        }

        if models.is_empty()
            && let Some(current) = models_val
                .get("currentModelId")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
        {
            push_model_id_name(current, current, &mut models, &mut seen);
        }
    }

    if let Some(config_opts) = resp.get("configOptions").and_then(Value::as_array) {
        for opt in config_opts {
            let is_model_cat = opt.get("category").and_then(Value::as_str) == Some("model")
                || opt.get("id").and_then(Value::as_str) == Some("model");
            if !is_model_cat {
                continue;
            }
            if let Some(options) = opt.get("options").and_then(Value::as_array) {
                for entry in options {
                    if let Some(nested) = entry.get("options").and_then(Value::as_array) {
                        for sub in nested {
                            push_config_option_entry(sub, &mut models, &mut seen);
                        }
                    } else {
                        push_config_option_entry(entry, &mut models, &mut seen);
                    }
                }
            }
            if models.is_empty()
                && let Some(current) = opt
                    .get("currentValue")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            {
                push_model_id_name(current, current, &mut models, &mut seen);
            }
        }
    }

    models
}

fn push_model_entry(item: &Value, out: &mut Vec<ModelInfo>, seen: &mut HashSet<String>) {
    if let Some(id_str) = item.as_str() {
        push_model_id_name(id_str, id_str, out, seen);
        return;
    }
    let Some(id) = item
        .get("modelId")
        .or_else(|| item.get("id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return;
    };
    let name = item
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(id);
    push_model_id_name(id, name, out, seen);
}

fn push_config_option_entry(entry: &Value, out: &mut Vec<ModelInfo>, seen: &mut HashSet<String>) {
    let Some(id) = entry
        .get("value")
        .or_else(|| entry.get("modelId"))
        .or_else(|| entry.get("id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return;
    };
    let name = entry
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(id);
    push_model_id_name(id, name, out, seen);
}

fn push_model_id_name(id: &str, name: &str, out: &mut Vec<ModelInfo>, seen: &mut HashSet<String>) {
    if seen.insert(id.to_string()) {
        out.push(ModelInfo {
            id: id.to_string(),
            name: name.to_string(),
        });
    }
}

async fn handle_session_update(
    params: &Value,
    session: &mut AgentSession,
    text_acc: &mut String,
    active_tools: &mut HashMap<String, (String, Value)>,
    mutated: &mut bool,
    event_tx: &mpsc::Sender<AgentEvent>,
) {
    let update = params.get("update").unwrap_or(params);
    let kind = update
        .get("sessionUpdate")
        .or_else(|| update.get("type"))
        .and_then(Value::as_str)
        .unwrap_or("");

    match kind {
        "agent_message_chunk" => {
            if let Some(text) = extract_text_from_content(update.get("content"))
                && !text.is_empty()
            {
                text_acc.push_str(&text);
                let _ = event_tx.send(AgentEvent::TextDelta { text }).await;
            }
        }
        "tool_call" => {
            let call_id = update
                .get("toolCallId")
                .or_else(|| update.get("tool_call_id"))
                .or_else(|| update.get("id"))
                .and_then(Value::as_str)
                .map(ToString::to_string)
                .unwrap_or_else(|| format!("acp_{}", Uuid::new_v4().simple()));
            let name = update
                .get("name")
                .or_else(|| update.get("title"))
                .and_then(Value::as_str)
                .unwrap_or("tool")
                .to_string();
            let arguments = update
                .get("rawInput")
                .or_else(|| update.get("input"))
                .or_else(|| update.get("arguments"))
                .cloned()
                .unwrap_or_else(|| Value::Object(serde_json::Map::new()));

            active_tools.insert(call_id.clone(), (name.clone(), arguments.clone()));
            session.push_tool_call(&call_id, &name, arguments.clone());
            let _ = event_tx
                .send(AgentEvent::ToolCallStarted {
                    call_id,
                    name,
                    arguments,
                })
                .await;
        }
        "tool_call_update" => {
            let call_id = update
                .get("toolCallId")
                .or_else(|| update.get("tool_call_id"))
                .or_else(|| update.get("id"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let status = update.get("status").and_then(Value::as_str).unwrap_or("");

            if matches!(status, "completed" | "failed" | "error") {
                let name = update
                    .get("name")
                    .or_else(|| update.get("title"))
                    .and_then(Value::as_str)
                    .map(ToString::to_string)
                    .or_else(|| active_tools.get(&call_id).map(|(n, _)| n.clone()))
                    .unwrap_or_else(|| "tool".to_string());
                let output = update
                    .get("rawOutput")
                    .or_else(|| update.get("output"))
                    .or_else(|| update.get("content"))
                    .cloned()
                    .unwrap_or(Value::Null);
                let is_error = status != "completed";

                if !is_error && is_likely_mutating_acp_tool(&name) {
                    *mutated = true;
                }
                session.push_tool_result(&call_id, &name, output.clone(), is_error);
                let _ = event_tx
                    .send(AgentEvent::ToolCallFinished {
                        call_id,
                        name,
                        output,
                        is_error,
                    })
                    .await;
            }
        }
        _ => {}
    }
}

async fn handle_permission_request(
    req_id: Value,
    params: &Value,
    approval_mode: ApprovalMode,
    event_tx: &mpsc::Sender<AgentEvent>,
    cancel: &CancelToken,
) -> AgentResult<Value> {
    let tool_call = params.get("toolCall").unwrap_or(params);
    let call_id = tool_call
        .get("toolCallId")
        .or_else(|| tool_call.get("id"))
        .and_then(Value::as_str)
        .unwrap_or("perm")
        .to_string();
    let name = tool_call
        .get("name")
        .or_else(|| tool_call.get("title"))
        .and_then(Value::as_str)
        .unwrap_or("tool")
        .to_string();
    let arguments = tool_call
        .get("rawInput")
        .or_else(|| tool_call.get("input"))
        .cloned()
        .unwrap_or_else(|| Value::Object(serde_json::Map::new()));

    let options = params
        .get("options")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let allow_id = find_option_id(&options, &["allow_once", "allow_always"])
        .unwrap_or_else(|| "allow".to_string());
    let reject_id = find_option_id(&options, &["reject_once", "reject_always"])
        .unwrap_or_else(|| "reject".to_string());

    let normalized_name = name.strip_prefix("mcp__klyntone__").unwrap_or(&name);
    let approved = if approval_mode == ApprovalMode::ConfirmDestructive
        && is_destructive_tool(normalized_name, &arguments)
    {
        let (respond_tx, respond_rx) = oneshot::channel();
        if event_tx
            .send(AgentEvent::ToolApprovalRequested {
                call_id,
                name,
                arguments,
                respond_tx,
            })
            .await
            .is_err()
        {
            false
        } else {
            tokio::select! {
                decision = respond_rx => decision.unwrap_or(false),
                _ = cancel.cancelled() => return Err(AgentError::Cancelled),
            }
        }
    } else {
        true
    };

    let selected = if approved { allow_id } else { reject_id };
    Ok(json!({
        "jsonrpc": "2.0",
        "id": req_id,
        "result": {
            "outcome": {
                "outcome": "selected",
                "optionId": selected,
            }
        }
    }))
}

fn find_option_id(options: &[Value], preferred_kinds: &[&str]) -> Option<String> {
    for kind in preferred_kinds {
        for opt in options {
            if opt.get("kind").and_then(Value::as_str) == Some(*kind)
                && let Some(id) = opt
                    .get("optionId")
                    .or_else(|| opt.get("id"))
                    .and_then(Value::as_str)
            {
                return Some(id.to_string());
            }
        }
    }
    options.first().and_then(|opt| {
        opt.get("optionId")
            .or_else(|| opt.get("id"))
            .and_then(Value::as_str)
            .map(ToString::to_string)
    })
}

fn extract_text_from_content(content: Option<&Value>) -> Option<String> {
    let val = content?;
    if let Some(text) = val.get("text").and_then(Value::as_str) {
        return Some(text.to_string());
    }
    if let Some(arr) = val.as_array() {
        let joined: String = arr
            .iter()
            .filter_map(|item| item.get("text").and_then(Value::as_str))
            .collect();
        if !joined.is_empty() {
            return Some(joined);
        }
    }
    val.as_str().map(ToString::to_string)
}

fn is_likely_mutating_acp_tool(name: &str) -> bool {
    let base = name.strip_prefix("mcp__klyntone__").unwrap_or(name);
    !matches!(
        base,
        "project_get_summary"
            | "midi_notes_get"
            | "catalog_list_plugins"
            | "plugin_params_list"
            | "plugin_presets_list"
            | "automation_get_curve"
            | "master_chain_get"
            | "analyze_audio"
            | "compare_audio_ab"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use tempfile::TempDir;

    fn write_executable(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&path).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&path, perms).unwrap();
        }
        path
    }

    #[test]
    fn resolve_binary_finds_executable_in_custom_directory() {
        let tmp = TempDir::new().unwrap();
        let custom_dir = tmp.path().join("custom_bin");
        std::fs::create_dir_all(&custom_dir).unwrap();
        let bin_path = write_executable(&custom_dir, "agy-custom");

        // Direct path resolution via `resolve_binary`.
        assert_eq!(
            resolve_binary(&bin_path.display().to_string()).as_deref(),
            Some(bin_path.as_path())
        );

        // Bare command lookup searching `extra_dirs` when not in `PATH`.
        let empty_path = OsString::from("");
        let found = resolve_binary_in(
            "agy-custom",
            Some(&empty_path),
            std::slice::from_ref(&custom_dir),
        );
        assert_eq!(found.as_deref(), Some(bin_path.as_path()));

        // Non-executable files should be skipped on Unix.
        #[cfg(unix)]
        {
            let non_exec = custom_dir.join("not-exec");
            std::fs::write(&non_exec, "plain text").unwrap();
            assert_eq!(
                resolve_binary_in("not-exec", Some(&empty_path), &[custom_dir]),
                None
            );
        }
    }

    #[test]
    fn extract_models_supports_available_models_and_config_options() {
        let resp_available = json!({
            "sessionId": "s1",
            "models": {
                "currentModelId": "claude-sonnet-4",
                "availableModels": [
                    { "modelId": "claude-sonnet-4", "name": "Claude Sonnet 4", "description": "Balanced" },
                    { "modelId": "gemini-2.5-pro", "name": "Gemini 2.5 Pro" }
                ]
            }
        });
        let models = extract_models_from_session_new(&resp_available);
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "claude-sonnet-4");
        assert_eq!(models[0].name, "Claude Sonnet 4");
        assert_eq!(models[1].id, "gemini-2.5-pro");

        let resp_config = json!({
            "sessionId": "s2",
            "configOptions": [
                {
                    "id": "mode",
                    "category": "mode",
                    "options": [{ "value": "code", "name": "Code" }]
                },
                {
                    "id": "model",
                    "category": "model",
                    "options": [
                        { "value": "opencode/gpt-5", "name": "GPT-5" },
                        {
                            "group": "Anthropic",
                            "options": [
                                { "value": "opencode/claude-4", "name": "Claude 4" }
                            ]
                        }
                    ]
                }
            ]
        });
        let config_models = extract_models_from_session_new(&resp_config);
        assert_eq!(config_models.len(), 2);
        assert_eq!(config_models[0].id, "opencode/gpt-5");
        assert_eq!(config_models[1].id, "opencode/claude-4");
    }

    #[test]
    fn extract_https_url_parses_login_urls() {
        assert_eq!(
            extract_https_url("Open https://accounts.example.com/oauth?code=123 to continue."),
            Some("https://accounts.example.com/oauth?code=123".to_string())
        );
        assert_eq!(extract_https_url("no url here"), None);
    }
}

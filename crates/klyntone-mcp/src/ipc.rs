//! Cross-platform local IPC protocol and transport for Klyntone Live Bridge.
//!
//! - On Unix (`#[cfg(unix)]`), uses [`std::os::unix::net::UnixListener`] /
//!   [`UnixStream`](std::os::unix::net::UnixStream) with `0o600` permissions.
//! - On Windows (`#[cfg(windows)]`), binds an ephemeral TCP loopback socket
//!   (`127.0.0.1:0`) and records the port in the JSON session discovery file.
//!
//! All requests are newline-delimited JSON envelopes authenticated with a
//! per-session UUID v4 `token`.

use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[cfg(windows)]
use std::net::{TcpListener, TcpStream};
#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};

use directories::ProjectDirs;
use klyntone_agent_tools::ToolDefinition;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

/// Environment variable overriding the default `live-session.json` path.
pub const LIVE_SESSION_ENV: &str = "KLYNTONE_LIVE_SESSION";

/// Environment variable overriding the session token when connecting to a raw socket.
pub const LIVE_TOKEN_ENV: &str = "KLYNTONE_LIVE_TOKEN";

/// Default discovery file name inside Klyntone's cache directory.
pub const LIVE_SESSION_FILENAME: &str = "live-session.json";

const IO_TIMEOUT: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Session discovery metadata written to `live-session.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LiveSessionInfo {
    /// Unix socket path (Unix) or `"127.0.0.1:<port>"` (Windows).
    pub endpoint: String,
    /// Per-session random UUID v4 authentication token.
    pub token: String,
    /// Process ID of the hosting `klyntone-app` or test server.
    pub pid: u32,
}

/// Authenticated newline-delimited JSON request envelope.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcRequestEnvelope {
    pub token: String,
    pub request: IpcRequest,
}

/// Supported operations on the Live Bridge IPC channel.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum IpcRequest {
    Ping,
    ListTools,
    CallTool { name: String, arguments: Value },
    BeginTurn { label: String },
    EndTurn { commit: bool },
}

/// Response returned for each [`IpcRequestEnvelope`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum IpcResponse {
    Pong,
    Tools(Vec<ToolDefinition>),
    ToolOutput(Value),
    TurnAck,
    Error(String),
}

/// Dispatched command received by the main thread from the IPC listener.
#[derive(Debug)]
pub struct LiveIpcCommand {
    pub request: IpcRequest,
    pub reply_tx: SyncSender<IpcResponse>,
}

/// Returns Klyntone's cache directory (`~/.cache/klyntone` on Linux).
pub fn default_cache_dir() -> PathBuf {
    ProjectDirs::from("", "", "klyntone")
        .map(|dirs| dirs.cache_dir().to_path_buf())
        .unwrap_or_else(|| std::env::temp_dir().join("klyntone"))
}

/// Returns the default `live-session.json` discovery file path.
///
/// Respects [`LIVE_SESSION_ENV`] when set to a non-empty value.
pub fn default_session_file_path() -> PathBuf {
    if let Ok(path) = std::env::var(LIVE_SESSION_ENV) {
        let trimmed = path.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    default_cache_dir().join(LIVE_SESSION_FILENAME)
}

/// Returns the companion discovery file path for an explicit socket path.
pub fn companion_session_path(socket_path: &Path) -> PathBuf {
    PathBuf::from(format!("{}.session.json", socket_path.display()))
}

/// Resolves [`LiveSessionInfo`] from an explicit `--socket` path or the default
/// `live-session.json` discovery file.
pub fn resolve_session_info(socket_or_session: Option<&Path>) -> io::Result<LiveSessionInfo> {
    let token_override = std::env::var(LIVE_TOKEN_ENV)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());

    let Some(path) = socket_or_session else {
        let session_path = default_session_file_path();
        let mut info = read_session_file(&session_path)?;
        if let Some(token) = token_override {
            info.token = token;
        }
        return Ok(info);
    };

    if path.extension().and_then(|ext| ext.to_str()) == Some("json") {
        let mut info = read_session_file(path)?;
        if let Some(token) = token_override {
            info.token = token;
        }
        return Ok(info);
    }

    // If `path` itself is a JSON discovery file (for instance on Windows or in
    // tests passing a non-.json discovery file), try parsing it directly.
    if let Ok(mut info) = read_session_file(path) {
        if let Some(token) = token_override {
            info.token = token;
        }
        return Ok(info);
    }

    // Otherwise treat `path` as a Unix socket endpoint and look up its companion
    // session metadata file or `live-session.json` in the same directory.
    let companion = companion_session_path(path);
    if companion.exists() {
        let mut info = read_session_file(&companion)?;
        if let Some(token) = token_override {
            info.token = token;
        }
        return Ok(info);
    }

    if let Some(parent) = path.parent() {
        let sibling = parent.join(LIVE_SESSION_FILENAME);
        if sibling.exists()
            && let Ok(mut info) = read_session_file(&sibling)
            && Path::new(&info.endpoint) == path
        {
            if let Some(token) = token_override {
                info.token = token;
            }
            return Ok(info);
        }
    }

    if let Some(token) = token_override {
        return Ok(LiveSessionInfo {
            endpoint: path.display().to_string(),
            token,
            pid: 0,
        });
    }

    Err(io::Error::new(
        io::ErrorKind::NotFound,
        format!(
            "no live session discovery file found for '{}' (checked '{}' and {})",
            path.display(),
            companion.display(),
            LIVE_TOKEN_ENV
        ),
    ))
}

fn read_session_file(path: &Path) -> io::Result<LiveSessionInfo> {
    let raw = fs::read_to_string(path).map_err(|err| {
        io::Error::new(
            err.kind(),
            format!(
                "failed to read live session file '{}': {err}",
                path.display()
            ),
        )
    })?;
    serde_json::from_str(&raw).map_err(|err| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("invalid live session file '{}': {err}", path.display()),
        )
    })
}

fn write_session_file_atomic(path: &Path, info: &LiveSessionInfo) -> io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
        #[cfg(unix)]
        let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
    }

    let payload = serde_json::to_vec_pretty(info)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;

    let tmp_name = format!(
        ".{}.tmp-{}",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("live-session.json"),
        Uuid::new_v4()
    );
    let tmp_path = path.with_file_name(tmp_name);

    let write_res = (|| -> io::Result<()> {
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        opts.mode(0o600);
        let mut file = opts.open(&tmp_path)?;
        file.write_all(&payload)?;
        file.write_all(b"\n")?;
        file.flush()?;
        fs::rename(&tmp_path, path)?;
        Ok(())
    })();

    if write_res.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    write_res
}

fn tokens_match(a: &str, b: &str) -> bool {
    let a_bytes = a.as_bytes();
    let b_bytes = b.as_bytes();
    if a_bytes.len() != b_bytes.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a_bytes.iter().zip(b_bytes.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(unix)]
type NativeStream = UnixStream;
#[cfg(windows)]
type NativeStream = TcpStream;

#[cfg(unix)]
type NativeListener = UnixListener;
#[cfg(windows)]
type NativeListener = TcpListener;

fn connect_native_stream(endpoint: &str) -> io::Result<NativeStream> {
    #[cfg(unix)]
    {
        let stream = UnixStream::connect(endpoint)?;
        let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
        let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
        Ok(stream)
    }
    #[cfg(windows)]
    {
        let addr: std::net::SocketAddr = endpoint.parse().map_err(|err| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("invalid TCP endpoint '{endpoint}': {err}"),
            )
        })?;
        let stream = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)?;
        let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
        let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
        Ok(stream)
    }
}

/// Persistent client connection to a [`LiveIpcServer`].
pub(crate) struct IpcClientConnection {
    reader: BufReader<NativeStream>,
    writer: BufWriter<NativeStream>,
}

impl std::fmt::Debug for IpcClientConnection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IpcClientConnection")
            .finish_non_exhaustive()
    }
}

impl IpcClientConnection {
    pub(crate) fn connect(endpoint: &str) -> io::Result<Self> {
        let _ = CONNECT_TIMEOUT;
        let stream = connect_native_stream(endpoint)?;
        let write_stream = stream.try_clone()?;
        Ok(Self {
            reader: BufReader::new(stream),
            writer: BufWriter::new(write_stream),
        })
    }

    pub(crate) fn send_envelope(
        &mut self,
        envelope: &IpcRequestEnvelope,
    ) -> io::Result<IpcResponse> {
        let line = serde_json::to_string(envelope)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
        self.writer.write_all(line.as_bytes())?;
        self.writer.write_all(b"\n")?;
        self.writer.flush()?;

        let mut reply_line = String::new();
        let bytes = self.reader.read_line(&mut reply_line)?;
        if bytes == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "live IPC server closed the connection",
            ));
        }

        serde_json::from_str(reply_line.trim_end_matches(['\r', '\n'])).map_err(|err| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("invalid IPC response JSON: {err}"),
            )
        })
    }
}

/// Sends a single raw [`IpcRequestEnvelope`] to `endpoint` and reads one response.
pub fn send_raw_envelope(endpoint: &str, envelope: &IpcRequestEnvelope) -> io::Result<IpcResponse> {
    let mut conn = IpcClientConnection::connect(endpoint)?;
    conn.send_envelope(envelope)
}

/// Local authenticated IPC server hosted by `klyntone-app` (or test fixtures).
///
/// Incoming requests are validated on a background thread and forwarded over an
/// `mpsc` channel so the UI/main thread can execute tools safely without
/// blocking the audio thread.
pub struct LiveIpcServer {
    session: LiveSessionInfo,
    session_file: Option<PathBuf>,
    socket_file: Option<PathBuf>,
    shutdown: Arc<AtomicBool>,
    listener_thread: Option<JoinHandle<()>>,
    command_rx: Receiver<LiveIpcCommand>,
}

impl std::fmt::Debug for LiveIpcServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveIpcServer")
            .field("session", &self.session)
            .field("session_file", &self.session_file)
            .field("socket_file", &self.socket_file)
            .finish()
    }
}

impl LiveIpcServer {
    /// Starts the IPC server and writes discovery metadata to `live-session.json`
    /// (or the custom `socket_or_session` path).
    ///
    /// Calls `notify()` whenever a validated request is queued for the main thread.
    pub fn start(
        socket_or_session: Option<PathBuf>,
        notify: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let token = Uuid::new_v4().to_string();
        let pid = std::process::id();

        let (listener, endpoint, session_file, socket_file) =
            bind_listener(socket_or_session, pid)?;

        let session = LiveSessionInfo {
            endpoint,
            token,
            pid,
        };

        if let Some(ref session_path) = session_file
            && let Err(err) = write_session_file_atomic(session_path, &session)
        {
            if let Some(ref sock) = socket_file {
                let _ = fs::remove_file(sock);
            }
            return Err(err);
        }

        let (command_tx, command_rx) = mpsc::channel();
        let shutdown = Arc::new(AtomicBool::new(false));
        let notify: Arc<dyn Fn() + Send + Sync> = Arc::new(notify);

        let thread_shutdown = Arc::clone(&shutdown);
        let expected_token = session.token.clone();
        let listener_thread = thread::Builder::new()
            .name("klyntone-live-ipc".to_string())
            .spawn(move || {
                accept_loop(
                    listener,
                    expected_token,
                    command_tx,
                    notify,
                    thread_shutdown,
                );
            })?;

        Ok(Self {
            session,
            session_file,
            socket_file,
            shutdown,
            listener_thread: Some(listener_thread),
            command_rx,
        })
    }

    /// Starts the IPC server with a no-op wakeup callback (useful in tests).
    pub fn start_headless(socket_or_session: Option<PathBuf>) -> io::Result<Self> {
        Self::start(socket_or_session, || {})
    }

    pub fn session_info(&self) -> &LiveSessionInfo {
        &self.session
    }

    pub fn session_file(&self) -> Option<&Path> {
        self.session_file.as_deref()
    }

    pub fn socket_file(&self) -> Option<&Path> {
        self.socket_file.as_deref()
    }

    pub fn try_recv(&self) -> Result<LiveIpcCommand, TryRecvError> {
        self.command_rx.try_recv()
    }

    pub fn recv_timeout(&self, timeout: Duration) -> Result<LiveIpcCommand, RecvTimeoutError> {
        self.command_rx.recv_timeout(timeout)
    }

    pub fn receiver(&self) -> &Receiver<LiveIpcCommand> {
        &self.command_rx
    }
}

impl Drop for LiveIpcServer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        // Unblock `accept()` cleanly by initiating a local connection.
        let _ = connect_native_stream(&self.session.endpoint);
        if let Some(handle) = self.listener_thread.take() {
            let _ = handle.join();
        }
        #[cfg(unix)]
        if let Some(ref sock) = self.socket_file {
            let _ = fs::remove_file(sock);
        }
        if let Some(ref session_path) = self.session_file
            && let Ok(existing) = read_session_file(session_path)
            && existing.token == self.session.token
            && existing.pid == self.session.pid
        {
            let _ = fs::remove_file(session_path);
        }
    }
}

fn bind_listener(
    socket_or_session: Option<PathBuf>,
    pid: u32,
) -> io::Result<(NativeListener, String, Option<PathBuf>, Option<PathBuf>)> {
    #[cfg(unix)]
    {
        let (socket_path, session_path) = match socket_or_session {
            None => {
                let session_path = default_session_file_path();
                let dir = session_path
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .map(Path::to_path_buf)
                    .unwrap_or_else(default_cache_dir);
                let socket_path = dir.join(format!("live-{pid}.sock"));
                (socket_path, session_path)
            }
            Some(path) => {
                if path.extension().and_then(|ext| ext.to_str()) == Some("json") {
                    let socket_path = path.with_extension("sock");
                    (socket_path, path)
                } else {
                    let session_path = companion_session_path(&path);
                    (path, session_path)
                }
            }
        };

        if let Some(parent) = socket_path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
            let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
        }

        if socket_path.exists() {
            // Avoid stealing a live socket; only clean up stale files.
            match UnixStream::connect(&socket_path) {
                Ok(_) => {
                    return Err(io::Error::new(
                        io::ErrorKind::AddrInUse,
                        format!(
                            "live IPC socket '{}' is already active",
                            socket_path.display()
                        ),
                    ));
                }
                Err(_) => {
                    let _ = fs::remove_file(&socket_path);
                }
            }
        }

        let listener = UnixListener::bind(&socket_path)?;
        fs::set_permissions(&socket_path, fs::Permissions::from_mode(0o600))?;
        let endpoint = socket_path.display().to_string();
        Ok((listener, endpoint, Some(session_path), Some(socket_path)))
    }

    #[cfg(windows)]
    {
        let _ = pid;
        let session_path = socket_or_session.unwrap_or_else(default_session_file_path);
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let endpoint = listener.local_addr()?.to_string();
        Ok((listener, endpoint, Some(session_path), None))
    }
}

fn accept_loop(
    listener: NativeListener,
    expected_token: String,
    command_tx: mpsc::Sender<LiveIpcCommand>,
    notify: Arc<dyn Fn() + Send + Sync>,
    shutdown: Arc<AtomicBool>,
) {
    loop {
        if shutdown.load(Ordering::Acquire) {
            break;
        }
        match listener.accept() {
            Ok((stream, _addr)) => {
                if shutdown.load(Ordering::Acquire) {
                    break;
                }
                let token = expected_token.clone();
                let tx = command_tx.clone();
                let wake = Arc::clone(&notify);
                let conn_shutdown = Arc::clone(&shutdown);
                let _ = thread::Builder::new()
                    .name("klyntone-ipc-conn".to_string())
                    .spawn(move || {
                        handle_client_stream(stream, &token, &tx, &*wake, &conn_shutdown);
                    });
            }
            Err(err) => {
                if shutdown.load(Ordering::Acquire) {
                    break;
                }
                tracing::warn!(%err, "live IPC accept error");
                thread::sleep(Duration::from_millis(25));
            }
        }
    }
}

fn handle_client_stream(
    stream: NativeStream,
    expected_token: &str,
    command_tx: &mpsc::Sender<LiveIpcCommand>,
    notify: &dyn Fn(),
    shutdown: &AtomicBool,
) {
    let Ok(write_stream) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);
    let mut writer = BufWriter::new(write_stream);
    let mut line = String::new();

    loop {
        if shutdown.load(Ordering::Acquire) {
            break;
        }
        line.clear();
        let bytes = match reader.read_line(&mut line) {
            Ok(n) => n,
            Err(_) => break,
        };
        if bytes == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let response = match serde_json::from_str::<IpcRequestEnvelope>(trimmed) {
            Err(err) => IpcResponse::Error(format!("invalid IPC request: {err}")),
            Ok(envelope) if !tokens_match(&envelope.token, expected_token) => {
                IpcResponse::Error("unauthorized: invalid session token".to_string())
            }
            Ok(envelope) => {
                let (reply_tx, reply_rx) = mpsc::sync_channel(1);
                if command_tx
                    .send(LiveIpcCommand {
                        request: envelope.request,
                        reply_tx,
                    })
                    .is_err()
                {
                    IpcResponse::Error("live bridge is shutting down".to_string())
                } else {
                    notify();
                    match reply_rx.recv() {
                        Ok(resp) => resp,
                        Err(_) => IpcResponse::Error("live bridge dropped request".to_string()),
                    }
                }
            }
        };

        let Ok(encoded) = serde_json::to_string(&response) else {
            break;
        };
        if writer.write_all(encoded.as_bytes()).is_err()
            || writer.write_all(b"\n").is_err()
            || writer.flush().is_err()
        {
            break;
        }
    }
}

//! Per-project persistent AI chat history store.
//!
//! Stores conversation threads in `~/.local/share/klyntone/agent_chats/<project_key>.json`
//! (or `$XDG_DATA_HOME/klyntone/agent_chats/`) so `.klynt` project files stay lean while
//! each song retains its full AI chat history across Klyntone restarts.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::AgentResult;
use crate::session::ChatMessage;

const HISTORY_SCHEMA_VERSION: u32 = 1;
const MAX_THREADS_PER_PROJECT: usize = 40;

/// Single persisted AI chat thread for a project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersistedChatThread {
    pub id: String,
    pub title: String,
    pub updated_at_secs: u64,
    #[serde(default)]
    pub provider_id: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub preset: String,
    #[serde(default)]
    pub messages: Vec<ChatMessage>,
}

impl PersistedChatThread {
    /// Derives a concise display title from the first user prompt in `messages`.
    pub fn derive_title(messages: &[ChatMessage]) -> String {
        for msg in messages {
            if let ChatMessage::User { content } = msg {
                let single_line = content.split_whitespace().collect::<Vec<_>>().join(" ");
                if !single_line.is_empty() {
                    let mut chars = single_line.chars();
                    let taken: String = chars.by_ref().take(48).collect();
                    return if chars.next().is_some() {
                        format!("{taken}…")
                    } else {
                        taken
                    };
                }
            }
        }
        "New chat".to_string()
    }

    /// Number of user turns in this thread.
    pub fn user_turn_count(&self) -> usize {
        self.messages
            .iter()
            .filter(|m| matches!(m, ChatMessage::User { .. }))
            .count()
    }
}

/// Collection of persisted chat threads associated with a single Klyntone project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectChatHistory {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub project_label: String,
    #[serde(default)]
    pub active_thread_id: Option<String>,
    #[serde(default)]
    pub threads: Vec<PersistedChatThread>,
}

fn default_version() -> u32 {
    HISTORY_SCHEMA_VERSION
}

impl Default for ProjectChatHistory {
    fn default() -> Self {
        Self {
            version: HISTORY_SCHEMA_VERSION,
            project_label: String::new(),
            active_thread_id: None,
            threads: Vec::new(),
        }
    }
}

impl ProjectChatHistory {
    pub fn active_thread(&self) -> Option<&PersistedChatThread> {
        if let Some(id) = self.active_thread_id.as_deref()
            && let Some(found) = self.threads.iter().find(|t| t.id == id)
        {
            return Some(found);
        }
        self.threads.first()
    }

    pub fn thread_by_id(&self, id: &str) -> Option<&PersistedChatThread> {
        self.threads.iter().find(|t| t.id == id)
    }
}

/// Computes a stable, filesystem-safe storage key for a Klyntone project.
pub fn project_storage_key(project_path: Option<&Path>, project_name: &str) -> String {
    match project_path {
        Some(path) => {
            let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
            let path_str = canonical.to_string_lossy();
            let stem = canonical
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(project_name);
            let clean = sanitize_slug(stem);
            let hash = fnv1a_64(path_str.as_bytes());
            format!("{clean}_{hash:016x}")
        }
        None => {
            let clean = sanitize_slug(project_name);
            if clean.is_empty() || clean == "untitled" {
                "unsaved_default".to_string()
            } else {
                format!("unsaved_{clean}")
            }
        }
    }
}

/// Current Unix timestamp in seconds.
pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Persistent file-backed store for per-project AI chat threads.
#[derive(Debug, Clone)]
pub struct ChatHistoryStore {
    dir: PathBuf,
}

impl Default for ChatHistoryStore {
    fn default() -> Self {
        Self::new()
    }
}

impl ChatHistoryStore {
    /// Creates a store rooted at `$XDG_DATA_HOME/klyntone/agent_chats` (or `~/.local/share/...`).
    pub fn new() -> Self {
        Self {
            dir: Self::default_dir(),
        }
    }

    /// Creates a store rooted at a custom directory (useful for tests).
    pub fn with_dir(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// Default per-user directory for persisted agent chats.
    pub fn default_dir() -> PathBuf {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME")
            && !xdg.trim().is_empty()
        {
            return PathBuf::from(xdg).join("klyntone").join("agent_chats");
        }
        if let Ok(home) = std::env::var("HOME")
            && !home.trim().is_empty()
        {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("klyntone")
                .join("agent_chats");
        }
        std::env::temp_dir().join("klyntone_agent_chats")
    }

    pub fn file_path(&self, project_key: &str) -> PathBuf {
        let safe_key = sanitize_slug(project_key);
        let name = if safe_key.is_empty() {
            "default".to_string()
        } else {
            safe_key
        };
        self.dir.join(format!("{name}.json"))
    }

    /// Loads saved chat history for `project_key`, returning an empty history if none exists.
    pub fn load(&self, project_key: &str) -> ProjectChatHistory {
        let path = self.file_path(project_key);
        let Ok(raw) = fs::read_to_string(&path) else {
            return ProjectChatHistory::default();
        };
        serde_json::from_str::<ProjectChatHistory>(&raw).unwrap_or_default()
    }

    /// Atomically writes `history` to disk.
    pub fn save(&self, project_key: &str, history: &ProjectChatHistory) -> AgentResult<()> {
        fs::create_dir_all(&self.dir)?;
        let path = self.file_path(project_key);
        let tmp_path = path.with_extension("json.tmp");
        let serialized = serde_json::to_string_pretty(history)?;
        fs::write(&tmp_path, serialized)?;
        fs::rename(&tmp_path, &path)?;
        Ok(())
    }

    /// Inserts or updates `thread`, marks it active, sorts newest-first, and saves to disk.
    pub fn upsert_thread(
        &self,
        project_key: &str,
        project_label: &str,
        mut thread: PersistedChatThread,
    ) -> AgentResult<ProjectChatHistory> {
        let mut history = self.load(project_key);
        history.version = HISTORY_SCHEMA_VERSION;
        if !project_label.trim().is_empty() {
            history.project_label = project_label.to_string();
        }
        if thread.title.trim().is_empty() {
            thread.title = PersistedChatThread::derive_title(&thread.messages);
        }
        if thread.updated_at_secs == 0 {
            thread.updated_at_secs = now_unix_secs();
        }
        let thread_id = thread.id.clone();
        history.threads.retain(|t| t.id != thread_id);
        history.threads.insert(0, thread);
        history
            .threads
            .sort_by_key(|t| std::cmp::Reverse(t.updated_at_secs));
        history.threads.truncate(MAX_THREADS_PER_PROJECT);
        history.active_thread_id = Some(thread_id);
        self.save(project_key, &history)?;
        Ok(history)
    }

    /// Deletes a saved thread by ID and persists the updated history.
    pub fn delete_thread(
        &self,
        project_key: &str,
        thread_id: &str,
    ) -> AgentResult<ProjectChatHistory> {
        let mut history = self.load(project_key);
        history.threads.retain(|t| t.id != thread_id);
        if history.active_thread_id.as_deref() == Some(thread_id) {
            history.active_thread_id = history.threads.first().map(|t| t.id.clone());
        }
        self.save(project_key, &history)?;
        Ok(history)
    }

    /// Updates which thread is marked active for `project_key`.
    pub fn set_active_thread(
        &self,
        project_key: &str,
        thread_id: Option<&str>,
    ) -> AgentResult<ProjectChatHistory> {
        let mut history = self.load(project_key);
        history.active_thread_id = thread_id.map(ToString::to_string);
        self.save(project_key, &history)?;
        Ok(history)
    }
}

fn sanitize_slug(input: &str) -> String {
    let mut out = String::with_capacity(input.len().min(48));
    let mut last_underscore = false;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_underscore = false;
        } else if (ch == '-' || ch == '_' || ch == ' ') && !out.is_empty() && !last_underscore {
            out.push('_');
            last_underscore = true;
        }
        if out.len() >= 40 {
            break;
        }
    }
    out.trim_matches('_').to_string()
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_key_is_deterministic_and_distinguishes_paths() {
        let k1 = project_storage_key(Some(Path::new("/tmp/a/My Song.klynt")), "My Song");
        let k2 = project_storage_key(Some(Path::new("/tmp/b/My Song.klynt")), "My Song");
        let k3 = project_storage_key(Some(Path::new("/tmp/a/My Song.klynt")), "My Song");
        assert_eq!(k1, k3);
        assert_ne!(k1, k2);
        assert!(k1.starts_with("my_song_"));
        assert_eq!(project_storage_key(None, "Untitled"), "unsaved_default");
    }

    #[test]
    fn store_round_trips_upserts_and_deletes_threads() {
        let dir =
            std::env::temp_dir().join(format!("klyntone_chat_store_test_{}", uuid::Uuid::new_v4()));
        let store = ChatHistoryStore::with_dir(dir.clone());
        let key = "song_1234";

        let t1 = PersistedChatThread {
            id: "thread-1".to_string(),
            title: String::new(),
            updated_at_secs: 100,
            provider_id: "antigravity_acp".to_string(),
            model: "gemini-4-neon-medium".to_string(),
            preset: "compose".to_string(),
            messages: vec![
                ChatMessage::User {
                    content: "Crea una progresion de acordes en Do menor".to_string(),
                },
                ChatMessage::Assistant {
                    content: "Listo, agregue Cm - Ab - Eb - Bb.".to_string(),
                },
            ],
        };
        let saved = store.upsert_thread(key, "Demo Song", t1).expect("save t1");
        assert_eq!(saved.threads.len(), 1);
        assert_eq!(
            saved.threads[0].title,
            "Crea una progresion de acordes en Do menor"
        );
        assert_eq!(saved.active_thread_id.as_deref(), Some("thread-1"));

        let t2 = PersistedChatThread {
            id: "thread-2".to_string(),
            title: "Mezcla de bateria".to_string(),
            updated_at_secs: 200,
            provider_id: "antigravity_acp".to_string(),
            model: "gemini-4-neon-medium".to_string(),
            preset: "mix".to_string(),
            messages: vec![ChatMessage::User {
                content: "Mezcla el bombo y el bajo".to_string(),
            }],
        };
        let saved2 = store.upsert_thread(key, "Demo Song", t2).expect("save t2");
        assert_eq!(saved2.threads.len(), 2);
        assert_eq!(saved2.threads[0].id, "thread-2");
        assert_eq!(saved2.active_thread_id.as_deref(), Some("thread-2"));

        let loaded = store.load(key);
        assert_eq!(loaded, saved2);

        let after_del = store.delete_thread(key, "thread-2").expect("delete t2");
        assert_eq!(after_del.threads.len(), 1);
        assert_eq!(after_del.active_thread_id.as_deref(), Some("thread-1"));

        let _ = fs::remove_dir_all(&dir);
    }
}

//! Secure API key storage backed by the OS keyring, with environment variable
//! fallback and an in-memory backend for headless tests.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use crate::error::{AgentError, AgentResult};

/// Keyring service identifier used for all Klyntone agent credentials.
pub const KEYRING_SERVICE: &str = "klyntone-agent";

/// Abstraction over secret storage backends (OS keyring or in-memory test double).
pub trait KeyringBackend: Send + Sync {
    fn get_secret(&self, service: &str, user: &str) -> AgentResult<Option<String>>;
    fn set_secret(&self, service: &str, user: &str, secret: &str) -> AgentResult<()>;
    fn delete_secret(&self, service: &str, user: &str) -> AgentResult<()>;
}

/// Production backend delegating to the OS secret store via `keyring`.
#[derive(Debug, Default)]
pub struct OsKeyringBackend;

impl KeyringBackend for OsKeyringBackend {
    fn get_secret(&self, service: &str, user: &str) -> AgentResult<Option<String>> {
        let entry = keyring::Entry::new(service, user)
            .map_err(|err| AgentError::Credential(format!("keyring init failed: {err}")))?;
        match entry.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(err) => Err(AgentError::Credential(format!(
                "keyring read failed for '{user}': {err}"
            ))),
        }
    }

    fn set_secret(&self, service: &str, user: &str, secret: &str) -> AgentResult<()> {
        let entry = keyring::Entry::new(service, user)
            .map_err(|err| AgentError::Credential(format!("keyring init failed: {err}")))?;
        entry.set_password(secret).map_err(|err| {
            AgentError::Credential(format!("keyring write failed for '{user}': {err}"))
        })
    }

    fn delete_secret(&self, service: &str, user: &str) -> AgentResult<()> {
        let entry = keyring::Entry::new(service, user)
            .map_err(|err| AgentError::Credential(format!("keyring init failed: {err}")))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(AgentError::Credential(format!(
                "keyring delete failed for '{user}': {err}"
            ))),
        }
    }
}

/// Thread-safe in-memory secret backend for headless tests.
#[derive(Debug, Default)]
pub struct InMemoryKeyringBackend {
    secrets: RwLock<HashMap<(String, String), String>>,
}

impl InMemoryKeyringBackend {
    pub fn new() -> Self {
        Self::default()
    }
}

impl KeyringBackend for InMemoryKeyringBackend {
    fn get_secret(&self, service: &str, user: &str) -> AgentResult<Option<String>> {
        let guard = self
            .secrets
            .read()
            .map_err(|_| AgentError::Credential("in-memory keyring lock poisoned".to_string()))?;
        Ok(guard.get(&(service.to_string(), user.to_string())).cloned())
    }

    fn set_secret(&self, service: &str, user: &str, secret: &str) -> AgentResult<()> {
        let mut guard = self
            .secrets
            .write()
            .map_err(|_| AgentError::Credential("in-memory keyring lock poisoned".to_string()))?;
        guard.insert((service.to_string(), user.to_string()), secret.to_string());
        Ok(())
    }

    fn delete_secret(&self, service: &str, user: &str) -> AgentResult<()> {
        let mut guard = self
            .secrets
            .write()
            .map_err(|_| AgentError::Credential("in-memory keyring lock poisoned".to_string()))?;
        guard.remove(&(service.to_string(), user.to_string()));
        Ok(())
    }
}

type EnvLookupFn = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// Manages provider API keys without ever persisting secrets to project files.
pub struct CredentialStore {
    service: String,
    backend: Arc<dyn KeyringBackend>,
    env_lookup: EnvLookupFn,
}

impl std::fmt::Debug for CredentialStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CredentialStore")
            .field("service", &self.service)
            .finish()
    }
}

impl Default for CredentialStore {
    fn default() -> Self {
        Self::new()
    }
}

impl CredentialStore {
    /// Creates a credential store backed by the OS keyring and `std::env::var`.
    pub fn new() -> Self {
        Self {
            service: KEYRING_SERVICE.to_string(),
            backend: Arc::new(OsKeyringBackend),
            env_lookup: Arc::new(|name| std::env::var(name).ok()),
        }
    }

    /// Creates an isolated in-memory credential store for headless tests.
    pub fn with_in_memory() -> Self {
        Self {
            service: KEYRING_SERVICE.to_string(),
            backend: Arc::new(InMemoryKeyringBackend::new()),
            env_lookup: Arc::new(|name| std::env::var(name).ok()),
        }
    }

    /// Creates a credential store with a custom backend and environment lookup function.
    pub fn with_backend_and_env<F>(backend: Arc<dyn KeyringBackend>, env_lookup: F) -> Self
    where
        F: Fn(&str) -> Option<String> + Send + Sync + 'static,
    {
        Self {
            service: KEYRING_SERVICE.to_string(),
            backend,
            env_lookup: Arc::new(env_lookup),
        }
    }

    /// Stores or updates an API key for `provider_id`.
    pub fn set_api_key(&self, provider_id: &str, api_key: &str) -> AgentResult<()> {
        let trimmed = api_key.trim();
        if trimmed.is_empty() {
            return Err(AgentError::Credential(
                "API key must not be empty".to_string(),
            ));
        }
        self.backend.set_secret(&self.service, provider_id, trimmed)
    }

    /// Deletes any stored API key for `provider_id`.
    pub fn delete_api_key(&self, provider_id: &str) -> AgentResult<()> {
        self.backend.delete_secret(&self.service, provider_id)
    }

    /// Returns `true` if a non-empty API key is available in the keyring or environment.
    pub fn has_api_key(&self, provider_id: &str) -> bool {
        matches!(self.get_api_key(provider_id), Ok(Some(_)))
    }

    /// Retrieves the API key for `provider_id`, checking the keyring first and
    /// falling back to standard environment variables (`OPENAI_API_KEY`,
    /// `ANTHROPIC_API_KEY`, `GEMINI_API_KEY`, `OPENROUTER_API_KEY`).
    pub fn get_api_key(&self, provider_id: &str) -> AgentResult<Option<String>> {
        match self.backend.get_secret(&self.service, provider_id) {
            Ok(Some(secret)) if !secret.trim().is_empty() => return Ok(Some(secret)),
            Ok(_) => {}
            Err(err) => {
                // In headless environments without a secret-service daemon, fall
                // back to environment variables before surfacing an error.
                tracing::debug!(provider_id, error = %err, "keyring lookup unavailable; checking env fallback");
                if let Some(env_val) = self.lookup_env_fallback(provider_id) {
                    return Ok(Some(env_val));
                }
                return Ok(None);
            }
        }

        Ok(self.lookup_env_fallback(provider_id))
    }

    fn lookup_env_fallback(&self, provider_id: &str) -> Option<String> {
        for var_name in env_vars_for_provider(provider_id) {
            if let Some(val) = (self.env_lookup)(&var_name) {
                let trimmed = val.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
        None
    }
}

/// Returns candidate environment variable names for a given `provider_id`.
pub fn env_vars_for_provider(provider_id: &str) -> Vec<String> {
    let mut vars = match provider_id {
        "openai" => vec!["OPENAI_API_KEY".to_string()],
        "anthropic" => vec!["ANTHROPIC_API_KEY".to_string()],
        "gemini" => vec!["GEMINI_API_KEY".to_string(), "GOOGLE_API_KEY".to_string()],
        "openrouter" => vec!["OPENROUTER_API_KEY".to_string()],
        _ => Vec::new(),
    };
    let sanitized: String = provider_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    let custom_var = format!("KLYNTONE_AGENT_API_KEY_{sanitized}");
    if !vars.contains(&custom_var) {
        vars.push(custom_var);
    }
    vars
}

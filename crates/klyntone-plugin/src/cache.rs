use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;

use crate::info::PluginInfo;
use crate::scanner::PluginScanner;

const APP_QUALIFIER: &str = "";
const APP_ORGANIZATION: &str = "";
const APP_NAME: &str = "klyntone";

/// Errors produced while writing the plugin cache.
#[derive(Debug, thiserror::Error)]
pub enum PluginError {
    #[error("could not determine the plugin cache directory")]
    NoCacheDir,
    #[error("failed to create cache directory `{path}`: {source}")]
    CreateDir {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("failed to serialize plugin cache: {0}")]
    Serialize(#[from] serde_json::Error),
    #[error("failed to write plugin cache `{path}`: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("failed to replace plugin cache `{path}`: {source}")]
    Rename {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

/// JSON cache of discovered plugin metadata.
///
/// The default location is `~/.cache/klyntone/plugins-v3.json` (following
/// `$XDG_CACHE_HOME` when set).  Use [`PluginCache::with_path`] to point the
/// cache somewhere else, for example in tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginCache {
    path: PathBuf,
}

impl PluginCache {
    /// Default cache file location, or `None` when no cache directory can be
    /// determined (for example when neither `$XDG_CACHE_HOME` nor `$HOME` is
    /// set).
    pub fn cache_path() -> Option<PathBuf> {
        ProjectDirs::from(APP_QUALIFIER, APP_ORGANIZATION, APP_NAME)
            .map(|dirs| dirs.cache_dir().join("plugins-v3.json"))
    }

    /// Create a cache handle at the default location.
    pub fn new() -> Result<Self, PluginError> {
        let path = Self::cache_path().ok_or(PluginError::NoCacheDir)?;
        Ok(Self::with_path(path))
    }

    /// Create a cache handle at an explicit path.
    pub fn with_path(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// The cache file path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Load cached plugins.
    ///
    /// Returns `None` when the cache does not exist, cannot be read, or
    /// contains invalid data.  Callers should rescan in that case; a corrupt
    /// cache is never an error that prevents the application from starting.
    pub fn load(&self) -> Option<Vec<PluginInfo>> {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return None,
            Err(error) => {
                tracing::warn!(
                    path = %self.path.display(),
                    %error,
                    "failed to read plugin cache"
                );
                return None;
            }
        };

        match serde_json::from_slice(&bytes) {
            Ok(plugins) => Some(plugins),
            Err(error) => {
                tracing::warn!(
                    path = %self.path.display(),
                    %error,
                    "ignoring invalid plugin cache"
                );
                None
            }
        }
    }

    /// Atomically write plugin metadata to the cache.
    pub fn save(&self, plugins: &[PluginInfo]) -> Result<(), PluginError> {
        if let Some(parent) = self
            .path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent).map_err(|source| PluginError::CreateDir {
                path: parent.to_path_buf(),
                source,
            })?;
        }

        let json = serde_json::to_vec_pretty(plugins)?;
        let temp = self
            .path
            .with_extension(format!("json.{}.tmp", std::process::id()));

        fs::write(&temp, json).map_err(|source| PluginError::Write {
            path: temp.clone(),
            source,
        })?;

        if let Err(source) = fs::rename(&temp, &self.path) {
            let _ = fs::remove_file(&temp);
            return Err(PluginError::Rename {
                path: self.path.clone(),
                source,
            });
        }

        tracing::debug!(
            path = %self.path.display(),
            count = plugins.len(),
            "wrote plugin cache"
        );
        Ok(())
    }

    /// Scan with `scanner` and store the result in this cache.
    pub fn scan_and_cache(&self, scanner: &PluginScanner) -> Result<Vec<PluginInfo>, PluginError> {
        let plugins = scanner.scan();
        self.save(&plugins)?;
        Ok(plugins)
    }

    /// Return cached metadata when available, otherwise scan and update the
    /// cache.  Cache write failures are logged but do not discard scan
    /// results.
    pub fn load_or_scan(&self, scanner: &PluginScanner) -> Vec<PluginInfo> {
        if let Some(plugins) = self.load() {
            return plugins;
        }

        let plugins = scanner.scan();
        if let Err(error) = self.save(&plugins) {
            tracing::warn!(%error, "failed to update plugin cache");
        }
        plugins
    }
}

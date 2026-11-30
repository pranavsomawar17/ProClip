use crate::error::Result;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Maximum number of unpinned temporary history entries to retain.
    pub max_history_entries: usize,
    /// Maximum total bytes of unpinned entries (0 = unlimited).
    pub max_storage_bytes: u64,
    /// Maximum age in days for unpinned entries (0 = unlimited).
    pub max_age_days: u64,
    /// Maximum preview length in characters returned in metadata-first listings.
    pub preview_chars: usize,
    /// Skip storing obvious secrets/tokens (API keys, private keys, password manager hints).
    pub ignore_sensitive: bool,
    /// Application IDs or names to ignore when capturing clipboard changes.
    pub excluded_apps: Vec<String>,
    /// Optional override for SQLite database path.
    pub db_path: Option<PathBuf>,
    /// Optional override for binary blob storage directory (Steps 7-8).
    pub blobs_dir: Option<PathBuf>,
    /// Automatically simulate paste (Ctrl+V) after restoring an entry (Step 10).
    pub auto_paste: bool,
    /// Pluggable paste backend name: "wtype", "ydotool", or "none" (Step 10).
    pub paste_backend: String,
    /// Delay in milliseconds before simulating paste so window focus settles.
    pub paste_delay_ms: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            max_history_entries: 1000,
            max_storage_bytes: 256 * 1024 * 1024, // 256 MiB
            max_age_days: 30,
            preview_chars: 120,
            ignore_sensitive: true,
            excluded_apps: vec![
                "org.keepassxc.KeePassXC".to_string(),
                "Bitwarden".to_string(),
                "1Password".to_string(),
            ],
            db_path: None,
            blobs_dir: None,
            auto_paste: cfg!(windows),
            paste_backend: if cfg!(windows) {
                "win32".to_string()
            } else {
                "wtype".to_string()
            },
            paste_delay_ms: if cfg!(windows) { 80 } else { 50 },
        }
    }
}

impl Config {
    pub fn project_dirs() -> Option<ProjectDirs> {
        ProjectDirs::from("io", "proclip", "proclip")
    }

    pub fn config_path() -> PathBuf {
        if let Some(dirs) = Self::project_dirs() {
            dirs.config_dir().join("config.toml")
        } else {
            PathBuf::from(".config/proclip/config.toml")
        }
    }

    pub fn resolved_db_path(&self) -> PathBuf {
        if let Some(ref p) = self.db_path {
            return p.clone();
        }
        if let Ok(env_path) = std::env::var("PROCLIP_DB_PATH") {
            return PathBuf::from(env_path);
        }
        if let Some(dirs) = Self::project_dirs() {
            dirs.data_local_dir().join("proclip.db")
        } else {
            PathBuf::from("proclip.db")
        }
    }

    pub fn resolved_blobs_dir(&self) -> PathBuf {
        if let Some(ref p) = self.blobs_dir {
            return p.clone();
        }
        if let Some(dirs) = Self::project_dirs() {
            dirs.data_local_dir().join("blobs")
        } else {
            PathBuf::from("blobs")
        }
    }

    pub fn resolved_thumbs_dir(&self) -> PathBuf {
        self.resolved_blobs_dir().join("thumbs")
    }

    pub fn resolved_socket_path(&self) -> PathBuf {
        if let Ok(env_path) = std::env::var("PROCLIP_SOCKET_PATH") {
            return PathBuf::from(env_path);
        }
        if let Ok(runtime_dir) = std::env::var("XDG_RUNTIME_DIR") {
            return PathBuf::from(runtime_dir).join("proclip.sock");
        }
        std::env::temp_dir().join("proclip.sock")
    }

    pub fn load() -> Result<Self> {
        let path = Self::config_path();
        Self::load_from(&path)
    }

    pub fn load_from(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path)?;
        let cfg: Config = toml::from_str(&raw)?;
        Ok(cfg)
    }

    pub fn is_app_excluded(&self, app_id: &str) -> bool {
        let needle = app_id.to_lowercase();
        self.excluded_apps
            .iter()
            .any(|a| a.to_lowercase() == needle)
    }
}

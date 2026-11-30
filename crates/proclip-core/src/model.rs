use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EntryKind {
    Text,
    Html,
    Image,
    Gif,
    Other,
}

impl EntryKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            EntryKind::Text => "text",
            EntryKind::Html => "html",
            EntryKind::Image => "image",
            EntryKind::Gif => "gif",
            EntryKind::Other => "other",
        }
    }

    pub fn from_mime(mime: &str) -> Self {
        let lower = mime.to_ascii_lowercase();
        if lower.starts_with("text/html") {
            EntryKind::Html
        } else if lower.starts_with("text/") || lower == "utf8_string" || lower == "string" {
            EntryKind::Text
        } else if lower.starts_with("image/gif") {
            EntryKind::Gif
        } else if lower.starts_with("image/") {
            EntryKind::Image
        } else {
            EntryKind::Other
        }
    }
}

impl fmt::Display for EntryKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for EntryKind {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "text" => Ok(EntryKind::Text),
            "html" => Ok(EntryKind::Html),
            "image" => Ok(EntryKind::Image),
            "gif" => Ok(EntryKind::Gif),
            "other" => Ok(EntryKind::Other),
            other => Err(format!("unknown entry kind: {other}")),
        }
    }
}

/// Metadata-first representation returned by list/search APIs.
/// Binary payloads are omitted until explicitly requested by ID.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntrySummary {
    pub id: i64,
    pub mime_type: String,
    pub kind: EntryKind,
    pub preview: String,
    pub byte_size: i64,
    pub is_pinned: bool,
    pub pinned_at: Option<i64>,
    pub created_at: i64,
    pub last_used_at: i64,
    pub use_count: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_app: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumb_path: Option<String>,
}

/// Full clipboard entry including text content or blob path.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardEntry {
    pub id: i64,
    pub content_hash: String,
    pub mime_type: String,
    pub kind: EntryKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_content: Option<String>,
    pub preview: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blob_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumb_path: Option<String>,
    pub byte_size: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_app: Option<String>,
    pub is_pinned: bool,
    pub pinned_at: Option<i64>,
    pub created_at: i64,
    pub last_used_at: i64,
    pub use_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InsertOutcome {
    pub id: i64,
    pub deduplicated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoreStats {
    pub temporary_count: i64,
    pub pinned_count: i64,
    pub total_bytes: i64,
    pub private_mode: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ListFilter {
    /// `Some(true)` = permanent only, `Some(false)` = temporary only, `None` = all.
    pub pinned: Option<bool>,
    pub kind: Option<EntryKind>,
    pub limit: usize,
    pub offset: usize,
}

/// Deterministic text expansion shortcut (e.g. `;email` -> `user@example.com`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Expansion {
    pub id: i64,
    pub trigger: String,
    pub replacement: String,
    pub enabled: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Future pluggable backend trait for automatic paste (Section 8).
/// Kept isolated from core storage because Wayland input injection has compositor restrictions.
pub trait PasteBackend {
    fn name(&self) -> &'static str;
    fn trigger_paste(&self) -> crate::error::Result<()>;
}

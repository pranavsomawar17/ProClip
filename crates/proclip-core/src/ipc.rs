use crate::error::{ProClipError, Result};
use crate::model::{ClipboardEntry, EntryKind, EntrySummary, Expansion, StoreStats};
use serde::{Deserialize, Serialize};
#[cfg(unix)]
use std::io::{BufRead, BufReader, Write};
#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::path::Path;
#[cfg(unix)]
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum IpcRequest {
    List {
        pinned: Option<bool>,
        kind: Option<EntryKind>,
        limit: usize,
        offset: usize,
        full: bool,
    },
    Search {
        query: String,
        pinned: Option<bool>,
        kind: Option<EntryKind>,
        limit: usize,
        full: bool,
    },
    Get {
        id: i64,
    },
    Copy {
        id: i64,
        #[serde(default)]
        paste: bool,
    },
    Touch {
        id: i64,
    },
    Pin {
        id: i64,
    },
    Unpin {
        id: i64,
    },
    Delete {
        id: i64,
    },
    Clear {
        include_pinned: bool,
    },
    Private {
        /// `None` queries the current state; `Some(bool)` sets it.
        enabled: Option<bool>,
    },
    Status,
    /// Triggers the daemon to ingest the current Wayland clipboard selection.
    Ingest {
        mime_type: Option<String>,
        payload: Option<Vec<u8>>,
    },
    /// Deterministic text expansion commands (Step 11).
    ExpandAdd {
        trigger: String,
        replacement: String,
    },
    ExpandList {
        only_enabled: bool,
    },
    ExpandRemove {
        trigger: String,
    },
    ExpandToggle {
        trigger: String,
        enabled: bool,
    },
    ExpandTrigger {
        trigger: String,
        #[serde(default)]
        paste: bool,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IpcResponse {
    Summaries { entries: Vec<EntrySummary> },
    FullEntries { entries: Vec<ClipboardEntry> },
    Entry { entry: Box<ClipboardEntry> },
    Expansions { expansions: Vec<Expansion> },
    Expansion { expansion: Box<Expansion> },
    Action { action: String, id: i64 },
    Cleared { removed: usize, included_pinned: bool },
    Private { private_mode: bool },
    Stats { stats: StoreStats },
    Ok,
    Error { message: String },
}

/// Send a single JSON-line IPC request to `proclipd` and read the response.
#[cfg(unix)]
pub fn send_request(socket_path: &Path, request: &IpcRequest) -> Result<IpcResponse> {
    let mut stream = UnixStream::connect(socket_path)
        .map_err(|e| ProClipError::Ipc(format!("connect {}: {e}", socket_path.display())))?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;

    let mut payload = serde_json::to_vec(request)?;
    payload.push(b'\n');
    stream.write_all(&payload)?;
    stream.flush()?;

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    let n = reader.read_line(&mut line)?;
    if n == 0 {
        return Err(ProClipError::Ipc("empty response from daemon".to_string()));
    }
    let resp: IpcResponse = serde_json::from_str(line.trim_end())?;
    Ok(resp)
}

#[cfg(not(unix))]
pub fn send_request(_socket_path: &Path, _request: &IpcRequest) -> Result<IpcResponse> {
    Err(ProClipError::Ipc(
        "Unix domain socket IPC is only supported on Unix platforms".to_string(),
    ))
}

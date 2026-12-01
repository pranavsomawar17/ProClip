use crate::wayland;
use anyhow::{bail, Context, Result};
use proclip_core::store::compute_hash;
use proclip_core::{paste, IpcRequest, IpcResponse, ListFilter, Store};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tracing::{debug, info, warn};

pub struct DaemonState {
    pub store: Mutex<Store>,
    /// Tracks `(content_hash, timestamp)` of the last `proclip copy` restore
    /// so we can suppress the immediate `wl-paste --watch` echo.
    pub last_restored: Mutex<Option<(String, Instant)>>,
}

impl DaemonState {
    pub fn new(store: Store) -> Self {
        Self {
            store: Mutex::new(store),
            last_restored: Mutex::new(None),
        }
    }

    pub fn mark_restored(&self, content_hash: String) {
        if let Ok(mut guard) = self.last_restored.lock() {
            *guard = Some((content_hash, Instant::now()));
        }
    }

    pub fn is_recent_restore(&self, content_hash: &str) -> bool {
        if let Ok(mut guard) = self.last_restored.lock() {
            if let Some((ref hash, ts)) = *guard {
                if ts.elapsed() < Duration::from_secs(2) && hash == content_hash {
                    *guard = None;
                    return true;
                }
            }
        }
        false
    }
}

pub fn run_ipc_server(
    state: Arc<DaemonState>,
    socket_path: PathBuf,
    running: Arc<AtomicBool>,
) -> Result<()> {
    if let Some(parent) = socket_path.parent() {
        fs::create_dir_all(parent)?;
    }
    if socket_path.exists() {
        let _ = fs::remove_file(&socket_path);
    }

    let listener = UnixListener::bind(&socket_path)
        .with_context(|| format!("failed to bind IPC socket {}", socket_path.display()))?;
    listener.set_nonblocking(true)?;
    info!(path = %socket_path.display(), "proclipd IPC server listening");

    while running.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _)) => {
                let st = Arc::clone(&state);
                thread::spawn(move || {
                    if let Err(err) = handle_client(stream, &st) {
                        debug!("IPC client error: {err}");
                    }
                });
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(20));
            }
            Err(err) => {
                warn!("IPC accept error: {err}");
                thread::sleep(Duration::from_millis(50));
            }
        }
    }

    let _ = fs::remove_file(&socket_path);
    Ok(())
}

fn handle_client(mut stream: UnixStream, state: &DaemonState) -> Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;

    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    let n = reader.read_line(&mut line)?;
    if n == 0 {
        return Ok(());
    }

    let response = match serde_json::from_str::<IpcRequest>(line.trim_end()) {
        Ok(req) => dispatch(req, state),
        Err(err) => IpcResponse::Error {
            message: format!("invalid request: {err}"),
        },
    };

    let mut out = serde_json::to_vec(&response)?;
    out.push(b'\n');
    stream.write_all(&out)?;
    stream.flush()?;
    Ok(())
}

fn dispatch(req: IpcRequest, state: &DaemonState) -> IpcResponse {
    match dispatch_inner(req, state) {
        Ok(resp) => resp,
        Err(err) => IpcResponse::Error {
            message: err.to_string(),
        },
    }
}

fn dispatch_inner(req: IpcRequest, state: &DaemonState) -> Result<IpcResponse> {
    match req {
        IpcRequest::List {
            pinned,
            kind,
            limit,
            offset,
            full,
        } => {
            let filter = ListFilter {
                pinned,
                kind,
                limit,
                offset,
            };
            let store = state.store.lock().map_err(|e| anyhow::anyhow!("{e}"))?;
            if full {
                let entries = store.list_full(&filter)?;
                Ok(IpcResponse::FullEntries { entries })
            } else {
                let entries = store.list(&filter)?;
                Ok(IpcResponse::Summaries { entries })
            }
        }
        IpcRequest::Search {
            query,
            pinned,
            kind,
            limit,
            full,
        } => {
            let filter = ListFilter {
                pinned,
                kind,
                limit,
                offset: 0,
            };
            let store = state.store.lock().map_err(|e| anyhow::anyhow!("{e}"))?;
            if full {
                let entries = store.search_full(&query, &filter)?;
                Ok(IpcResponse::FullEntries { entries })
            } else {
                let entries = store.search(&query, &filter)?;
                Ok(IpcResponse::Summaries { entries })
            }
        }
        IpcRequest::Get { id } => {
            let store = state.store.lock().map_err(|e| anyhow::anyhow!("{e}"))?;
            let entry = store.get_entry(id)?;
            Ok(IpcResponse::Entry {
                entry: Box::new(entry),
            })
        }
        IpcRequest::Copy { id, paste: want_paste } => {
            let (entry, cfg) = {
                let store = state.store.lock().map_err(|e| anyhow::anyhow!("{e}"))?;
                (store.get_entry(id)?, store.config().clone())
            };
            let bytes = if let Some(ref text) = entry.text_content {
                text.as_bytes().to_vec()
            } else if let Some(ref blob_path) = entry.blob_path {
                fs::read(blob_path)
                    .with_context(|| format!("failed to read blob {blob_path}"))?
            } else {
                bail!("entry {id} has neither text_content nor blob_path");
            };

            state.mark_restored(entry.content_hash.clone());
            restore_to_wayland(&entry.mime_type, &bytes)?;
            // Normal history & pinned entries only copy; auto-paste is reserved for explicit --paste or Expand.
            if want_paste {
                thread::spawn(move || {
                    if let Err(err) = paste::trigger_auto_paste(&cfg) {
                        warn!("auto-paste failed: {err}");
                    }
                });
            }
            Ok(IpcResponse::Action {
                action: "copied".to_string(),
                id,
            })
        }
        IpcRequest::Pin { id } => {
            let store = state.store.lock().map_err(|e| anyhow::anyhow!("{e}"))?;
            store.pin(id)?;
            Ok(IpcResponse::Action {
                action: "pinned".to_string(),
                id,
            })
        }
        IpcRequest::Unpin { id } => {
            let store = state.store.lock().map_err(|e| anyhow::anyhow!("{e}"))?;
            store.unpin(id)?;
            Ok(IpcResponse::Action {
                action: "unpinned".to_string(),
                id,
            })
        }
        IpcRequest::Delete { id } => {
            let store = state.store.lock().map_err(|e| anyhow::anyhow!("{e}"))?;
            store.delete(id)?;
            Ok(IpcResponse::Action {
                action: "deleted".to_string(),
                id,
            })
        }
        IpcRequest::Clear { include_pinned } => {
            let store = state.store.lock().map_err(|e| anyhow::anyhow!("{e}"))?;
            let removed = store.clear(include_pinned)?;
            Ok(IpcResponse::Cleared {
                removed,
                included_pinned: include_pinned,
            })
        }
        IpcRequest::Private { enabled } => {
            let store = state.store.lock().map_err(|e| anyhow::anyhow!("{e}"))?;
            let private_mode = match enabled {
                Some(b) => {
                    store.set_private_mode(b)?;
                    b
                }
                None => store.is_private_mode()?,
            };
            Ok(IpcResponse::Private { private_mode })
        }
        IpcRequest::Status => {
            let store = state.store.lock().map_err(|e| anyhow::anyhow!("{e}"))?;
            let stats = store.stats()?;
            Ok(IpcResponse::Stats { stats })
        }
        IpcRequest::Ingest { mime_type, payload } => {
            wayland::ingest_via_state(state, mime_type, payload)?;
            Ok(IpcResponse::Ok)
        }
        IpcRequest::ExpandAdd {
            trigger,
            replacement,
        } => {
            let store = state.store.lock().map_err(|e| anyhow::anyhow!("{e}"))?;
            let exp = store.add_expansion(&trigger, &replacement)?;
            Ok(IpcResponse::Expansion {
                expansion: Box::new(exp),
            })
        }
        IpcRequest::ExpandList { only_enabled } => {
            let store = state.store.lock().map_err(|e| anyhow::anyhow!("{e}"))?;
            let expansions = store.list_expansions(only_enabled)?;
            Ok(IpcResponse::Expansions { expansions })
        }
        IpcRequest::ExpandRemove { trigger } => {
            let store = state.store.lock().map_err(|e| anyhow::anyhow!("{e}"))?;
            store.remove_expansion(&trigger)?;
            Ok(IpcResponse::Ok)
        }
        IpcRequest::ExpandToggle { trigger, enabled } => {
            let store = state.store.lock().map_err(|e| anyhow::anyhow!("{e}"))?;
            let exp = store.set_expansion_enabled(&trigger, enabled)?;
            Ok(IpcResponse::Expansion {
                expansion: Box::new(exp),
            })
        }
        IpcRequest::ExpandTrigger {
            trigger,
            paste: want_paste,
        } => {
            let (exp, cfg) = {
                let store = state.store.lock().map_err(|e| anyhow::anyhow!("{e}"))?;
                (store.get_expansion(&trigger)?, store.config().clone())
            };
            if !exp.enabled {
                bail!("expansion '{}' is disabled", exp.trigger);
            }
            let mime = "text/plain;charset=utf-8";
            let hash = compute_hash(mime, exp.replacement.as_bytes());
            state.mark_restored(hash);
            restore_to_wayland(mime, exp.replacement.as_bytes())?;
            if want_paste || cfg.auto_paste {
                thread::spawn(move || {
                    if let Err(err) = paste::trigger_auto_paste(&cfg) {
                        warn!("auto-paste failed: {err}");
                    }
                });
            }
            Ok(IpcResponse::Expansion {
                expansion: Box::new(exp),
            })
        }
    }
}

fn restore_to_wayland(mime_type: &str, bytes: &[u8]) -> Result<()> {
    let mut child = Command::new("wl-copy")
        .arg("--type")
        .arg(mime_type)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .context("failed to run wl-copy (is wl-clipboard installed?)")?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(bytes)?;
    }

    let status = child.wait()?;
    if !status.success() {
        bail!("wl-copy exited with status {status}");
    }
    Ok(())
}

use crate::ipc::DaemonState;
use anyhow::Result;
use proclip_core::store::compute_hash;
use proclip_core::wayland as wl_env;
use proclip_core::{ipc as core_ipc, sensitive, Config, EntryKind, IpcRequest, Store};
use std::io::{self, Read};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use tracing::{debug, info, warn};

const PREFERRED_IMAGE_MIMES: &[&str] = &[
    "image/gif",
    "image/png",
    "image/jpeg",
    "image/jpg",
    "image/webp",
];

const PREFERRED_TEXT_MIMES: &[&str] = &[
    "text/plain;charset=utf-8",
    "text/plain",
    "UTF8_STRING",
    "text/html",
];

/// Supervises `wl-paste --watch <self> --ingest` with zero idle polling and automatic restart.
pub fn run_watch_loop(running: Arc<AtomicBool>) -> Result<()> {
    let self_exe = std::env::current_exe()?;
    let mut backoff_secs = 1u64;

    if let Some(disp) = wl_env::wait_for_wayland_display(&running, Duration::from_secs(30)) {
        info!(wayland_display = %disp, "resolved Wayland compositor socket");
    } else if !running.load(Ordering::SeqCst) {
        return Ok(());
    } else {
        warn!("no active Wayland socket found after 30s; will keep probing in watch loop");
    }

    info!("proclipd started; watching Wayland clipboard via wl-paste --watch");

    if is_gnome_session() && !wl_data_control_supported() {
        info!(
            "GNOME Wayland detected without wlr-data-control; \
             relying on ProClip GNOME Shell extension over IPC"
        );
        while running.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(250));
        }
        info!("proclipd shutting down cleanly");
        return Ok(());
    }

    while running.load(Ordering::SeqCst) {
        let mut cmd = Command::new("wl-paste");
        cmd.arg("--no-newline")
            .arg("--watch")
            .arg(&self_exe)
            .arg("--ingest")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit());
        wl_env::apply_wayland_env(&mut cmd);

        let started_at = Instant::now();
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(err) => {
                warn!("failed to spawn wl-paste (is wl-clipboard installed?): {err}");
                sleep_interruptible(&running, Duration::from_secs(backoff_secs));
                backoff_secs = (backoff_secs * 2).min(15);
                continue;
            }
        };

        // Wait until either wl-paste exits or a shutdown signal arrives.
        loop {
            if !running.load(Ordering::SeqCst) {
                let _ = child.kill();
                let _ = child.wait();
                info!("proclipd shutting down cleanly");
                return Ok(());
            }

            match child.try_wait() {
                Ok(Some(status)) => {
                    if started_at.elapsed() >= Duration::from_secs(2) {
                        backoff_secs = 1;
                    }
                    warn!("wl-paste watcher exited with status {status}; restarting in {backoff_secs}s");
                    break;
                }
                Ok(None) => thread::sleep(Duration::from_millis(200)),
                Err(err) => {
                    warn!("error polling wl-paste child process: {err}");
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
            }
        }

        sleep_interruptible(&running, Duration::from_secs(backoff_secs));
        backoff_secs = (backoff_secs * 2).min(15);
        let _ = wl_env::wait_for_wayland_display(&running, Duration::from_secs(5));
    }

    Ok(())
}

/// Invoked by `wl-paste --watch` on every Wayland clipboard selection change.
/// Sends the event over the daemon's Unix socket when available (fast path, with echo suppression),
/// falling back to direct SQLite access if the daemon socket is not listening.
pub fn ingest_clipboard_event(config: Config) -> Result<()> {
    // Drain stdin so wl-paste does not receive SIGPIPE even if we skip storing.
    let mut stdin_buf = Vec::new();
    let _ = io::stdin().read_to_end(&mut stdin_buf);

    if matches!(
        std::env::var("CLIPBOARD_STATE").ok().as_deref(),
        Some("nil") | Some("clear")
    ) {
        return Ok(());
    }

    let socket_path = config.resolved_socket_path();
    let offered_mimes = list_clipboard_mimes().unwrap_or_default();

    let (mime_type, payload) = match resolve_clipboard_payload(&offered_mimes, stdin_buf) {
        Some(pair) => pair,
        None => return Ok(()),
    };

    if socket_path.exists() {
        let req = IpcRequest::Ingest {
            mime_type: Some(mime_type.clone()),
            payload: Some(payload.clone()),
        };
        if core_ipc::send_request(&socket_path, &req).is_ok() {
            return Ok(());
        }
    }

    // Fallback when daemon socket is unavailable
    let store = Store::open(config)?;
    if store.config().ignore_sensitive && sensitive::has_sensitive_mime(&offered_mimes) {
        return Ok(());
    }
    ingest_into_store(&store, &mime_type, &payload, None)
}

/// Called inside the running daemon via IPC when a clipboard event arrives.
pub fn ingest_via_state(
    state: &DaemonState,
    mime_type: Option<String>,
    payload: Option<Vec<u8>>,
) -> Result<()> {
    let (mime, bytes, offered_mimes) = match (mime_type, payload) {
        (Some(m), Some(b)) if !b.is_empty() => (m, b, Vec::new()),
        _ => {
            let mimes = list_clipboard_mimes().unwrap_or_default();
            match resolve_clipboard_payload(&mimes, Vec::new()) {
                Some((m, b)) => (m, b, mimes),
                None => return Ok(()),
            }
        }
    };

    let content_hash = compute_hash(&mime, &bytes);
    if state.is_recent_restore(&content_hash) {
        debug!(mime = %mime, "suppressing self-triggered clipboard restore echo");
        return Ok(());
    }

    let store = state.store.lock().map_err(|e| anyhow::anyhow!("{e}"))?;
    if !offered_mimes.is_empty()
        && store.config().ignore_sensitive
        && sensitive::has_sensitive_mime(&offered_mimes)
    {
        debug!("sensitive MIME hint detected; skipping entry");
        return Ok(());
    }

    ingest_into_store(&store, &mime, &bytes, None)
}

fn resolve_clipboard_payload(
    offered_mimes: &[String],
    stdin_buf: Vec<u8>,
) -> Option<(String, Vec<u8>)> {
    if let Some(img_mime) = select_image_mime(offered_mimes) {
        if let Ok(bytes) = read_clipboard_mime(&img_mime) {
            if !bytes.is_empty() {
                return Some((img_mime, bytes));
            }
        }
    }

    if let Some(text_mime) = select_text_mime(offered_mimes) {
        if !stdin_buf.is_empty() && text_mime.starts_with("text/plain") {
            return Some((text_mime, stdin_buf));
        }
        if let Ok(bytes) = read_clipboard_mime(&text_mime) {
            if !bytes.is_empty() {
                return Some((text_mime, bytes));
            }
        }
    }

    if !stdin_buf.is_empty() {
        return Some(("text/plain;charset=utf-8".to_string(), stdin_buf));
    }

    debug!("no supported MIME type offered ({:?}); skipping", offered_mimes);
    None
}

fn ingest_into_store(
    store: &Store,
    mime: &str,
    bytes: &[u8],
    source_app: Option<&str>,
) -> Result<()> {
    if store.is_private_mode()? {
        debug!("private mode active; ignoring clipboard event");
        return Ok(());
    }

    let kind = EntryKind::from_mime(mime);
    match kind {
        EntryKind::Image | EntryKind::Gif => {
            let outcome = store.insert_blob(bytes, mime, source_app)?;
            debug!(
                id = outcome.id,
                deduplicated = outcome.deduplicated,
                mime = %mime,
                bytes = bytes.len(),
                "stored binary clipboard entry"
            );
        }
        _ => {
            let Ok(text) = String::from_utf8(bytes.to_vec()) else {
                debug!("clipboard payload is non-UTF-8 ({mime}); storing as blob");
                let outcome = store.insert_blob(bytes, mime, source_app)?;
                debug!(id = outcome.id, mime = %mime, "stored binary clipboard entry");
                return Ok(());
            };
            if text.trim().is_empty() {
                return Ok(());
            }
            if store.config().ignore_sensitive && sensitive::looks_sensitive_text(&text) {
                debug!("sensitive content heuristic matched; skipping entry");
                return Ok(());
            }
            let outcome = store.insert_text(&text, mime, source_app)?;
            debug!(
                id = outcome.id,
                deduplicated = outcome.deduplicated,
                mime = %mime,
                "stored text clipboard entry"
            );
        }
    }
    Ok(())
}

fn list_clipboard_mimes() -> Result<Vec<String>> {
    let mut cmd = Command::new("wl-paste");
    cmd.arg("--list-types");
    wl_env::apply_wayland_env(&mut cmd);
    let output = match wl_env::run_command_with_timeout(&mut cmd, Duration::from_secs(3)) {
        Ok(out) => out,
        Err(err) => {
            warn!("wl-paste --list-types failed or timed out: {err}");
            return Ok(Vec::new());
        }
    };
    if !output.status.success() {
        return Ok(Vec::new());
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(stdout
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(ToString::to_string)
        .collect())
}

fn select_image_mime(offered: &[String]) -> Option<String> {
    for preferred in PREFERRED_IMAGE_MIMES {
        if let Some(found) = offered.iter().find(|m| m.eq_ignore_ascii_case(preferred)) {
            return Some(found.clone());
        }
    }
    offered
        .iter()
        .find(|m| m.to_ascii_lowercase().starts_with("image/"))
        .cloned()
}

fn select_text_mime(offered: &[String]) -> Option<String> {
    for preferred in PREFERRED_TEXT_MIMES {
        if let Some(found) = offered.iter().find(|m| m.eq_ignore_ascii_case(preferred)) {
            return Some(found.clone());
        }
    }
    offered
        .iter()
        .find(|m| m.to_ascii_lowercase().starts_with("text/"))
        .cloned()
}

fn read_clipboard_mime(mime: &str) -> Result<Vec<u8>> {
    let mut cmd = Command::new("wl-paste");
    cmd.arg("--no-newline").arg("--type").arg(mime);
    wl_env::apply_wayland_env(&mut cmd);
    let output = match wl_env::run_command_with_timeout(&mut cmd, Duration::from_secs(3)) {
        Ok(out) => out,
        Err(err) => {
            warn!(mime = %mime, "wl-paste --type timed out or failed: {err}");
            return Ok(Vec::new());
        }
    };
    if !output.status.success() {
        return Ok(Vec::new());
    }
    Ok(output.stdout)
}

fn sleep_interruptible(running: &AtomicBool, duration: Duration) {
    let steps = (duration.as_millis() / 100).max(1);
    for _ in 0..steps {
        if !running.load(Ordering::SeqCst) {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn is_gnome_session() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP")
        .or_else(|_| std::env::var("XDG_SESSION_DESKTOP"))
        .map(|v| v.to_ascii_uppercase().contains("GNOME"))
        .unwrap_or(false)
}

fn wl_data_control_supported() -> bool {
    let mut cmd = Command::new("wl-paste");
    cmd.arg("--list-types");
    wl_env::apply_wayland_env(&mut cmd);
    let Ok(output) = wl_env::run_command_with_timeout(&mut cmd, Duration::from_secs(3)) else {
        return false;
    };
    if output.status.success() {
        return true;
    }
    let stderr = String::from_utf8_lossy(&output.stderr).to_ascii_lowercase();
    !stderr.contains("data-control") && !stderr.contains("not supported")
}

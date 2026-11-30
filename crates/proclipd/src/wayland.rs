use anyhow::{Context, Result};
use proclip_core::{sensitive, Config, Store};
use std::io::{self, Read};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tracing::{debug, info, warn};

const PREFERRED_TEXT_MIMES: &[&str] = &[
    "text/plain;charset=utf-8",
    "text/plain",
    "UTF8_STRING",
    "text/html",
];

/// Supervises `wl-paste --watch <self> --ingest` with zero idle polling and automatic restart.
pub fn run_watch_loop(running: Arc<AtomicBool>) -> Result<()> {
    let self_exe = std::env::current_exe().context("failed to resolve proclipd executable path")?;
    let mut backoff_secs = 1u64;

    info!("proclipd started; watching Wayland clipboard via wl-paste --watch");

    while running.load(Ordering::SeqCst) {
        let mut child = match Command::new("wl-paste")
            .arg("--no-newline")
            .arg("--watch")
            .arg(&self_exe)
            .arg("--ingest")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
        {
            Ok(c) => {
                backoff_secs = 1;
                c
            }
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
    }

    Ok(())
}

/// Invoked by `wl-paste --watch` on every Wayland clipboard selection change.
pub fn ingest_clipboard_event(config: Config) -> Result<()> {
    let store = Store::open(config)?;

    // Drain stdin so wl-paste does not receive SIGPIPE even if we skip storing.
    let mut stdin_buf = Vec::new();
    let _ = io::stdin().read_to_end(&mut stdin_buf);

    if store.is_private_mode()? {
        debug!("private mode active; ignoring clipboard event");
        return Ok(());
    }

    let offered_mimes = list_clipboard_mimes().unwrap_or_default();
    if store.config().ignore_sensitive && sensitive::has_sensitive_mime(&offered_mimes) {
        debug!("sensitive MIME hint detected; skipping entry");
        return Ok(());
    }

    // Select preferred text/HTML MIME type (binary image/GIF support lands in Steps 7-8).
    let selected_mime = select_text_mime(&offered_mimes);
    let (mime, raw_bytes) = match selected_mime {
        Some(mime) => {
            if !stdin_buf.is_empty() && mime.starts_with("text/plain") {
                (mime, stdin_buf)
            } else {
                match read_clipboard_mime(&mime) {
                    Ok(bytes) if !bytes.is_empty() => (mime, bytes),
                    _ => return Ok(()),
                }
            }
        }
        None => {
            if !stdin_buf.is_empty() {
                ("text/plain;charset=utf-8".to_string(), stdin_buf)
            } else {
                debug!("no supported text MIME type offered ({:?}); skipping", offered_mimes);
                return Ok(());
            }
        }
    };

    let Ok(text) = String::from_utf8(raw_bytes) else {
        debug!("clipboard payload is non-UTF-8 binary ({mime}); skipping in text-only stage");
        return Ok(());
    };

    if text.trim().is_empty() {
        return Ok(());
    }

    if store.config().ignore_sensitive && sensitive::looks_sensitive_text(&text) {
        debug!("sensitive content heuristic matched; skipping entry");
        return Ok(());
    }

    let outcome = store.insert_text(&text, &mime, None)?;
    debug!(
        id = outcome.id,
        deduplicated = outcome.deduplicated,
        mime = %mime,
        "stored clipboard entry"
    );
    Ok(())
}

fn list_clipboard_mimes() -> Result<Vec<String>> {
    let output = Command::new("wl-paste")
        .arg("--list-types")
        .output()
        .context("failed to run wl-paste --list-types")?;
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
    let output = Command::new("wl-paste")
        .arg("--no-newline")
        .arg("--type")
        .arg(mime)
        .output()
        .with_context(|| format!("failed to read clipboard MIME {mime}"))?;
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

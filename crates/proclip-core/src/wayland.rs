//! Shared Wayland display discovery, MIME normalization, and `wl-copy` / timeout helpers.

use crate::error::{ProClipError, Result};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// Returns true for primary Wayland compositor socket names like `wayland-0` or `wayland-1`.
/// Excludes `.lock` files and auxiliary sockets such as `wayland-1-awww-daemon.sock`.
pub fn is_valid_wayland_socket_name(name: &str) -> bool {
    name.strip_prefix("wayland-")
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
}

fn runtime_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

#[cfg(unix)]
fn is_socket_live(path: &Path) -> bool {
    std::os::unix::net::UnixStream::connect(path).is_ok()
}

#[cfg(not(unix))]
fn is_socket_live(path: &Path) -> bool {
    path.exists()
}

/// Discovers an active `WAYLAND_DISPLAY` socket in `runtime_dir`.
pub fn resolve_wayland_display_in(runtime_dir: &Path, current: Option<&str>) -> Option<String> {
    if let Some(cur) = current.map(str::trim).filter(|s| !s.is_empty()) {
        let candidate = Path::new(cur);
        let full = if candidate.is_absolute() {
            candidate.to_path_buf()
        } else {
            runtime_dir.join(candidate)
        };
        if full.exists() && is_socket_live(&full) {
            return Some(cur.to_string());
        }
    }

    let entries = fs::read_dir(runtime_dir).ok()?;
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| is_valid_wayland_socket_name(name))
        .collect();
    names.sort();

    for name in names {
        let full = runtime_dir.join(&name);
        if is_socket_live(&full) {
            return Some(name);
        }
    }

    None
}

/// Resolves an active `WAYLAND_DISPLAY` using `XDG_RUNTIME_DIR` and the current environment.
pub fn resolve_wayland_display() -> Option<String> {
    let current = std::env::var("WAYLAND_DISPLAY").ok();
    if let Some(dir) = runtime_dir() {
        return resolve_wayland_display_in(&dir, current.as_deref());
    }
    current.filter(|s| !s.trim().is_empty())
}

/// Waits up to `timeout` (checking `running` so Ctrl+C/SIGTERM stays responsive) for a live
/// Wayland compositor socket when systemd launches a user service before the compositor starts.
pub fn wait_for_wayland_display(running: &AtomicBool, timeout: Duration) -> Option<String> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(disp) = resolve_wayland_display() {
            return Some(disp);
        }
        if !running.load(Ordering::SeqCst) || Instant::now() >= deadline {
            return None;
        }
        thread::sleep(Duration::from_millis(250));
    }
}

/// Injects `WAYLAND_DISPLAY` into a subprocess `Command` when resolved from the session runtime dir.
pub fn apply_wayland_env(cmd: &mut Command) {
    if let Some(disp) = resolve_wayland_display() {
        cmd.env("WAYLAND_DISPLAY", disp);
    }
}

/// Normalizes legacy plain-text MIME types to `text/plain;charset=utf-8` so `wl-copy`
/// advertises standard Wayland text MIME variants (`text/plain;charset=utf-8`, `text/plain`, `UTF8_STRING`).
pub fn normalize_copy_mime(mime_type: &str) -> &str {
    let trimmed = mime_type.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("text/plain")
        || trimmed.eq_ignore_ascii_case("text/plain;charset=utf-8")
        || trimmed.eq_ignore_ascii_case("utf8_string")
        || trimmed.eq_ignore_ascii_case("string")
        || trimmed.eq_ignore_ascii_case("text")
    {
        "text/plain;charset=utf-8"
    } else {
        trimmed
    }
}

/// Restores `bytes` to the Wayland clipboard via `wl-copy`.
pub fn restore_to_wayland(mime_type: &str, bytes: &[u8]) -> Result<()> {
    let effective_mime = normalize_copy_mime(mime_type);
    let mut cmd = Command::new("wl-copy");
    cmd.arg("--type")
        .arg(effective_mime)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    apply_wayland_env(&mut cmd);

    let mut child = cmd.spawn().map_err(|e| {
        ProClipError::Ipc(format!(
            "failed to run wl-copy (is wl-clipboard installed?): {e}"
        ))
    })?;

    let stderr_handle = child.stderr.take().map(|mut err| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = err.read_to_end(&mut buf);
            buf
        })
    });

    if let Some(mut stdin) = child.stdin.take() {
        if let Err(err) = stdin.write_all(bytes) {
            if err.kind() != io::ErrorKind::BrokenPipe {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ProClipError::Ipc(format!(
                    "failed writing clipboard data to wl-copy: {err}"
                )));
            }
        }
    }

    let deadline = Instant::now() + Duration::from_secs(5);
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(ProClipError::Ipc(
                        "wl-copy timed out waiting for Wayland compositor".to_string(),
                    ));
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(err) => {
                return Err(ProClipError::Ipc(format!("failed waiting on wl-copy: {err}")));
            }
        }
    };

    if !status.success() {
        let stderr_msg = stderr_handle
            .and_then(|h| h.join().ok())
            .map(|b| String::from_utf8_lossy(&b).trim().to_string())
            .unwrap_or_default();
        if stderr_msg.is_empty() {
            return Err(ProClipError::Ipc(format!(
                "wl-copy exited with status {status}"
            )));
        }
        return Err(ProClipError::Ipc(format!(
            "wl-copy exited with status {status}: {stderr_msg}"
        )));
    }

    Ok(())
}

/// Runs a `Command` with bounded execution time while draining stdout/stderr without deadlocking.
pub fn run_command_with_timeout(cmd: &mut Command, timeout: Duration) -> io::Result<Output> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn()?;
    let stdout_handle = child.stdout.take().map(|mut out| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = out.read_to_end(&mut buf);
            buf
        })
    });
    let stderr_handle = child.stderr.take().map(|mut err| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = err.read_to_end(&mut buf);
            buf
        })
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait()? {
            Some(st) => break st,
            None => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "subprocess timed out",
                    ));
                }
                thread::sleep(Duration::from_millis(10));
            }
        }
    };

    let stdout = stdout_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    let stderr = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_wayland_socket_name_filters_aux_files() {
        assert!(is_valid_wayland_socket_name("wayland-0"));
        assert!(is_valid_wayland_socket_name("wayland-1"));
        assert!(is_valid_wayland_socket_name("wayland-12"));
        assert!(!is_valid_wayland_socket_name("wayland-"));
        assert!(!is_valid_wayland_socket_name("wayland-1.lock"));
        assert!(!is_valid_wayland_socket_name("wayland-1-awww-daemon.sock"));
        assert!(!is_valid_wayland_socket_name("proclip.sock"));
    }

    #[test]
    fn normalize_copy_mime_upgrades_legacy_text_types() {
        assert_eq!(normalize_copy_mime(""), "text/plain;charset=utf-8");
        assert_eq!(normalize_copy_mime("UTF8_STRING"), "text/plain;charset=utf-8");
        assert_eq!(normalize_copy_mime("STRING"), "text/plain;charset=utf-8");
        assert_eq!(normalize_copy_mime("TEXT"), "text/plain;charset=utf-8");
        assert_eq!(normalize_copy_mime("text/plain"), "text/plain;charset=utf-8");
        assert_eq!(
            normalize_copy_mime("text/plain;charset=utf-8"),
            "text/plain;charset=utf-8"
        );
        assert_eq!(normalize_copy_mime("text/html"), "text/html");
        assert_eq!(normalize_copy_mime("image/png"), "image/png");
    }

    #[cfg(unix)]
    #[test]
    fn resolve_wayland_display_finds_live_socket_and_ignores_stale() {
        use std::os::unix::net::UnixListener;

        let base = std::env::temp_dir().join(format!("proclip_wl_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();

        // Create an auxiliary socket and a stale regular file masquerading as wayland-0
        let _aux = fs::write(base.join("wayland-1-awww-daemon.sock"), b"");
        fs::write(base.join("wayland-0"), b"").unwrap();
        let live_sock = base.join("wayland-1");
        let _listener = UnixListener::bind(&live_sock).unwrap();

        assert_eq!(
            resolve_wayland_display_in(&base, None),
            Some("wayland-1".to_string())
        );
        assert_eq!(
            resolve_wayland_display_in(&base, Some("wayland-0")),
            Some("wayland-1".to_string())
        );
        assert_eq!(
            resolve_wayland_display_in(&base, Some("wayland-1")),
            Some("wayland-1".to_string())
        );

        let _ = fs::remove_dir_all(&base);
    }
}

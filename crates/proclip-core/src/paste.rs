use crate::config::Config;
use crate::error::{ProClipError, Result};
use crate::model::PasteBackend;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

/// Wayland virtual-keyboard paste backend using `wtype`.
pub struct WtypeBackend;

impl PasteBackend for WtypeBackend {
    fn name(&self) -> &'static str {
        "wtype"
    }

    fn trigger_paste(&self) -> Result<()> {
        let mut cmd = Command::new("wtype");
        cmd.args(["-M", "ctrl", "v", "-m", "ctrl"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        crate::wayland::apply_wayland_env(&mut cmd);
        let status = cmd
            .status()
            .map_err(|e| ProClipError::Ipc(format!("failed to run wtype: {e}")))?;
        if !status.success() {
            return Err(ProClipError::Ipc(format!(
                "wtype exited with status {status}"
            )));
        }
        Ok(())
    }
}

/// Linux `uinput` paste backend using `ydotool` (Ctrl+V: keycodes 29=LeftCtrl, 47=V).
pub struct YdotoolBackend;

impl PasteBackend for YdotoolBackend {
    fn name(&self) -> &'static str {
        "ydotool"
    }

    fn trigger_paste(&self) -> Result<()> {
        let status = Command::new("ydotool")
            .args(["key", "29:1", "47:1", "47:0", "29:0"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .status()
            .map_err(|e| ProClipError::Ipc(format!("failed to run ydotool: {e}")))?;
        if !status.success() {
            return Err(ProClipError::Ipc(format!(
                "ydotool exited with status {status}"
            )));
        }
        Ok(())
    }
}

/// No-op backend when auto-paste is disabled.
pub struct NoopBackend;

impl PasteBackend for NoopBackend {
    fn name(&self) -> &'static str {
        "none"
    }

    fn trigger_paste(&self) -> Result<()> {
        Ok(())
    }
}

pub fn resolve_backend(name: &str) -> Box<dyn PasteBackend> {
    match name.trim().to_ascii_lowercase().as_str() {
        "wtype" => Box::new(WtypeBackend),
        "ydotool" => Box::new(YdotoolBackend),
        _ => Box::new(NoopBackend),
    }
}

/// Wait for `config.paste_delay_ms` so focus settles, then trigger the configured backend.
pub fn trigger_auto_paste(config: &Config) -> Result<()> {
    if config.paste_delay_ms > 0 {
        thread::sleep(Duration::from_millis(config.paste_delay_ms));
    }
    let backend = resolve_backend(&config.paste_backend);
    backend.trigger_paste()
}

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod win32;
#[cfg(windows)]
mod app;

#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    app::run()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("proclip-win is a Windows-only GUI binary. Build on Windows with: cargo build --release -p proclip-win");
}

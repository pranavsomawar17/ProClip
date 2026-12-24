#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod win32;
#[cfg(windows)]
mod glass;
#[cfg(windows)]
mod app;

#[cfg(windows)]
fn main() {
    if let Err(err) = app::run() {
        let msg = win32::to_wide(&format!("ProClip failed to start:\n{err}"));
        let title = win32::to_wide("ProClip Error");
        unsafe {
            win32::MessageBoxW(
                std::ptr::null_mut(),
                msg.as_ptr(),
                title.as_ptr(),
                win32::MB_OK | win32::MB_ICONERROR,
            );
        }
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("proclip-win is a Windows-only GUI binary. Build on Windows with: cargo build --release -p proclip-win");
}

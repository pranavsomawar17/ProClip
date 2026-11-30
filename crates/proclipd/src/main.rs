mod ipc;
mod wayland;

use anyhow::Result;
use clap::Parser;
use ipc::DaemonState;
use proclip_core::{Config, Store};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use tracing::warn;
use tracing_subscriber::EnvFilter;

#[derive(Debug, Parser)]
#[command(name = "proclipd", version, about = "ProClip background Wayland clipboard daemon")]
struct Args {
    /// Internal callback mode invoked by `wl-paste --watch` on clipboard updates.
    #[arg(long, hide = true)]
    ingest: bool,
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_target(false)
        .init();

    let args = Args::parse();
    let config = Config::load()?;

    if args.ingest {
        return wayland::ingest_clipboard_event(config);
    }

    let socket_path = config.resolved_socket_path();
    let store = Store::open(config)?;
    let state = Arc::new(DaemonState::new(store));

    let running = Arc::new(AtomicBool::new(true));
    let signal_flag = Arc::clone(&running);
    ctrlc::set_handler(move || {
        signal_flag.store(false, Ordering::SeqCst);
    })?;

    let ipc_state = Arc::clone(&state);
    let ipc_running = Arc::clone(&running);
    let ipc_handle = thread::spawn(move || {
        if let Err(err) = ipc::run_ipc_server(ipc_state, socket_path, ipc_running) {
            warn!("IPC server stopped: {err}");
        }
    });

    let watch_res = wayland::run_watch_loop(running);
    let _ = ipc_handle.join();
    watch_res
}

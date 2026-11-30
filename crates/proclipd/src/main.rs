mod wayland;

use anyhow::Result;
use clap::Parser;
use proclip_core::{Config, Store};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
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

    // Initialize SQLite database eagerly on startup so CLI queries always succeed.
    let _store = Store::open(config)?;

    let running = Arc::new(AtomicBool::new(true));
    let signal_flag = Arc::clone(&running);
    ctrlc::set_handler(move || {
        signal_flag.store(false, Ordering::SeqCst);
    })?;

    wayland::run_watch_loop(running)
}

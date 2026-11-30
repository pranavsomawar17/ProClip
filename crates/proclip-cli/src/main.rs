use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use proclip_core::{
    ipc as core_ipc, Config, EntryKind, EntrySummary, IpcRequest, IpcResponse, ListFilter, Store,
};
use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy, ValueEnum)]
enum OutputFormat {
    Plain,
    Json,
}

#[derive(Debug, Parser)]
#[command(
    name = "proclip",
    version,
    about = "One clipboard engine. Any interface."
)]
struct Cli {
    /// Output format for structured frontend integrations.
    #[arg(long, value_enum, global = true, default_value_t = OutputFormat::Plain)]
    format: OutputFormat,

    /// Bypass daemon IPC socket and open SQLite directly.
    #[arg(long, global = true)]
    direct: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// List temporary clipboard history (most recently used first).
    History {
        #[arg(short, long, default_value_t = 50)]
        limit: usize,
        #[arg(long, default_value_t = 0)]
        offset: usize,
        /// Filter by entry kind (text, html, image, gif, other).
        #[arg(long)]
        kind: Option<EntryKind>,
        /// Include pinned entries alongside temporary history.
        #[arg(long)]
        all: bool,
        /// Include full text_content in JSON output (for launcher preview panes).
        #[arg(long)]
        full: bool,
    },
    /// Search clipboard entries using SQLite FTS5.
    Search {
        query: String,
        #[arg(short, long, default_value_t = 50)]
        limit: usize,
        #[arg(long)]
        kind: Option<EntryKind>,
        /// Search only permanent pinned entries.
        #[arg(long)]
        permanent: bool,
        /// Include full text_content in JSON output (for launcher preview panes).
        #[arg(long)]
        full: bool,
    },
    /// List permanent pinned snippets.
    Permanent {
        #[arg(short, long, default_value_t = 100)]
        limit: usize,
        #[arg(long, default_value_t = 0)]
        offset: usize,
        #[arg(long)]
        kind: Option<EntryKind>,
        /// Include full text_content in JSON output (for launcher preview panes).
        #[arg(long)]
        full: bool,
    },
    /// Print the full content of a single entry by ID (for preview panes or scripts).
    Show { id: i64 },
    /// Pin a clipboard entry so it never expires automatically.
    Pin { id: i64 },
    /// Unpin a permanent entry, returning it to normal history retention.
    Unpin { id: i64 },
    /// Delete a specific entry by stable ID.
    Delete { id: i64 },
    /// Restore a stored entry back to the Wayland clipboard via wl-copy.
    Copy { id: i64 },
    /// Clear temporary clipboard history (preserves pinned entries unless --all is passed).
    Clear {
        /// Also delete permanent pinned entries.
        #[arg(long)]
        all: bool,
    },
    /// Pause or resume clipboard monitoring (private mode).
    Private {
        #[command(subcommand)]
        action: PrivateAction,
    },
    /// Show store statistics and private-mode state.
    Status,
}

#[derive(Debug, Subcommand)]
enum PrivateAction {
    On,
    Off,
    Status,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let config = Config::load()?;
    let socket_path = config.resolved_socket_path();

    let req = to_ipc_request(&cli.command, cli.format);

    if !cli.direct && socket_path.exists() {
        if let Ok(resp) = core_ipc::send_request(&socket_path, &req) {
            return render_ipc_response(resp, cli.format);
        }
    }

    // Fallback: direct SQLite access when daemon IPC is unavailable or --direct is passed.
    let store = Store::open(config)?;
    run_direct(&store, cli.command, cli.format)
}

fn to_ipc_request(cmd: &Commands, format: OutputFormat) -> IpcRequest {
    let want_json = matches!(format, OutputFormat::Json);
    match cmd {
        Commands::History {
            limit,
            offset,
            kind,
            all,
            full,
        } => IpcRequest::List {
            pinned: if *all { None } else { Some(false) },
            kind: *kind,
            limit: *limit,
            offset: *offset,
            full: *full && want_json,
        },
        Commands::Search {
            query,
            limit,
            kind,
            permanent,
            full,
        } => IpcRequest::Search {
            query: query.clone(),
            pinned: if *permanent { Some(true) } else { None },
            kind: *kind,
            limit: *limit,
            full: *full && want_json,
        },
        Commands::Permanent {
            limit,
            offset,
            kind,
            full,
        } => IpcRequest::List {
            pinned: Some(true),
            kind: *kind,
            limit: *limit,
            offset: *offset,
            full: *full && want_json,
        },
        Commands::Show { id } => IpcRequest::Get { id: *id },
        Commands::Pin { id } => IpcRequest::Pin { id: *id },
        Commands::Unpin { id } => IpcRequest::Unpin { id: *id },
        Commands::Delete { id } => IpcRequest::Delete { id: *id },
        Commands::Copy { id } => IpcRequest::Copy { id: *id },
        Commands::Clear { all } => IpcRequest::Clear {
            include_pinned: *all,
        },
        Commands::Private { action } => IpcRequest::Private {
            enabled: match action {
                PrivateAction::On => Some(true),
                PrivateAction::Off => Some(false),
                PrivateAction::Status => None,
            },
        },
        Commands::Status => IpcRequest::Status,
    }
}

fn render_ipc_response(resp: IpcResponse, format: OutputFormat) -> Result<()> {
    match resp {
        IpcResponse::Summaries { entries } => print_summaries(&entries, format),
        IpcResponse::FullEntries { entries } => {
            println!("{}", serde_json::to_string(&entries)?);
            Ok(())
        }
        IpcResponse::Entry { entry } => match format {
            OutputFormat::Json => {
                println!("{}", serde_json::to_string(&entry)?);
                Ok(())
            }
            OutputFormat::Plain => {
                if let Some(text) = entry.text_content {
                    print!("{text}");
                } else {
                    println!("{}", entry.preview);
                }
                Ok(())
            }
        },
        IpcResponse::Action { action, id } => print_action(&action, id, format),
        IpcResponse::Cleared {
            removed,
            included_pinned,
        } => print_cleared(removed, included_pinned, format),
        IpcResponse::Private { private_mode } => print_private(private_mode, format),
        IpcResponse::Stats { stats } => print_stats(&stats, format),
        IpcResponse::Ok => Ok(()),
        IpcResponse::Error { message } => bail!("{message}"),
    }
}

fn run_direct(store: &Store, command: Commands, format: OutputFormat) -> Result<()> {
    match command {
        Commands::History {
            limit,
            offset,
            kind,
            all,
            full,
        } => {
            let filter = ListFilter {
                pinned: if all { None } else { Some(false) },
                kind,
                limit,
                offset,
            };
            if full && matches!(format, OutputFormat::Json) {
                let entries = store.list_full(&filter)?;
                println!("{}", serde_json::to_string(&entries)?);
            } else {
                let entries = store.list(&filter)?;
                print_summaries(&entries, format)?;
            }
        }
        Commands::Search {
            query,
            limit,
            kind,
            permanent,
            full,
        } => {
            let filter = ListFilter {
                pinned: if permanent { Some(true) } else { None },
                kind,
                limit,
                offset: 0,
            };
            if full && matches!(format, OutputFormat::Json) {
                let entries = store.search_full(&query, &filter)?;
                println!("{}", serde_json::to_string(&entries)?);
            } else {
                let entries = store.search(&query, &filter)?;
                print_summaries(&entries, format)?;
            }
        }
        Commands::Permanent {
            limit,
            offset,
            kind,
            full,
        } => {
            let filter = ListFilter {
                pinned: Some(true),
                kind,
                limit,
                offset,
            };
            if full && matches!(format, OutputFormat::Json) {
                let entries = store.list_full(&filter)?;
                println!("{}", serde_json::to_string(&entries)?);
            } else {
                let entries = store.list(&filter)?;
                print_summaries(&entries, format)?;
            }
        }
        Commands::Show { id } => {
            let entry = store.get_entry(id)?;
            match format {
                OutputFormat::Json => {
                    println!("{}", serde_json::to_string(&entry)?);
                }
                OutputFormat::Plain => {
                    if let Some(text) = entry.text_content {
                        print!("{text}");
                    } else {
                        println!("{}", entry.preview);
                    }
                }
            }
        }
        Commands::Pin { id } => {
            store.pin(id)?;
            print_action("pinned", id, format)?;
        }
        Commands::Unpin { id } => {
            store.unpin(id)?;
            print_action("unpinned", id, format)?;
        }
        Commands::Delete { id } => {
            store.delete(id)?;
            print_action("deleted", id, format)?;
        }
        Commands::Copy { id } => {
            let entry = store.get_entry(id)?;
            let bytes = if let Some(ref text) = entry.text_content {
                text.as_bytes().to_vec()
            } else if let Some(ref blob_path) = entry.blob_path {
                fs::read(blob_path)
                    .with_context(|| format!("failed to read blob {blob_path}"))?
            } else {
                bail!("entry {id} has neither text_content nor blob_path");
            };
            restore_to_wayland(&entry.mime_type, &bytes)?;
            print_action("copied", id, format)?;
        }
        Commands::Clear { all } => {
            let removed = store.clear(all)?;
            print_cleared(removed, all, format)?;
        }
        Commands::Private { action } => match action {
            PrivateAction::On => {
                store.set_private_mode(true)?;
                print_private(true, format)?;
            }
            PrivateAction::Off => {
                store.set_private_mode(false)?;
                print_private(false, format)?;
            }
            PrivateAction::Status => {
                let active = store.is_private_mode()?;
                print_private(active, format)?;
            }
        },
        Commands::Status => {
            let stats = store.stats()?;
            print_stats(&stats, format)?;
        }
    }

    Ok(())
}

fn print_summaries(entries: &[EntrySummary], format: OutputFormat) -> Result<()> {
    match format {
        OutputFormat::Json => {
            println!("{}", serde_json::to_string(entries)?);
        }
        OutputFormat::Plain => {
            for e in entries {
                let pin_marker = if e.is_pinned { "*" } else { " " };
                println!("{}\t{}\t{}", e.id, pin_marker, e.preview);
            }
        }
    }
    Ok(())
}

fn print_action(action: &str, id: i64, format: OutputFormat) -> Result<()> {
    match format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string(&serde_json::json!({
                    "action": action,
                    "id": id
                }))?
            );
        }
        OutputFormat::Plain => {
            println!("{action} {id}");
        }
    }
    Ok(())
}

fn print_cleared(removed: usize, included_pinned: bool, format: OutputFormat) -> Result<()> {
    match format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string(&serde_json::json!({
                    "action": "cleared",
                    "removed": removed,
                    "included_pinned": included_pinned
                }))?
            );
        }
        OutputFormat::Plain => {
            println!("Cleared {removed} entries.");
        }
    }
    Ok(())
}

fn print_private(enabled: bool, format: OutputFormat) -> Result<()> {
    match format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string(&serde_json::json!({
                    "private_mode": enabled
                }))?
            );
        }
        OutputFormat::Plain => {
            println!("private mode: {}", if enabled { "on" } else { "off" });
        }
    }
    Ok(())
}

fn print_stats(stats: &proclip_core::StoreStats, format: OutputFormat) -> Result<()> {
    match format {
        OutputFormat::Json => println!("{}", serde_json::to_string_pretty(stats)?),
        OutputFormat::Plain => {
            println!("Temporary entries: {}", stats.temporary_count);
            println!("Permanent entries: {}", stats.pinned_count);
            println!("Total bytes:       {}", stats.total_bytes);
            println!(
                "Private mode:      {}",
                if stats.private_mode { "on" } else { "off" }
            );
        }
    }
    Ok(())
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

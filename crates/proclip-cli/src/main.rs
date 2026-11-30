use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use proclip_core::{
    ipc as core_ipc, paste, Config, EntryKind, EntrySummary, Expansion, IpcRequest, IpcResponse,
    ListFilter, Store,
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
    Copy {
        id: i64,
        /// Also trigger configured auto-paste backend (e.g. wtype) after restoring.
        #[arg(long)]
        paste: bool,
    },
    /// Clear temporary clipboard history (preserves pinned entries unless --all is passed).
    Clear {
        /// Also delete permanent pinned entries.
        #[arg(long)]
        all: bool,
    },
    /// Manage deterministic text expansion shortcuts (e.g. ;email -> user@example.com).
    Expand {
        #[command(subcommand)]
        action: ExpandAction,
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

#[derive(Debug, Subcommand)]
enum ExpandAction {
    /// Add or update a text expansion shortcut.
    Add { trigger: String, replacement: String },
    /// List configured text expansions.
    List {
        /// Include disabled expansions.
        #[arg(long)]
        all: bool,
    },
    /// Remove a text expansion shortcut.
    Remove { trigger: String },
    /// Enable a text expansion shortcut.
    Enable { trigger: String },
    /// Disable a text expansion shortcut.
    Disable { trigger: String },
    /// Copy an expansion's replacement to clipboard (and optionally auto-paste).
    Trigger {
        trigger: String,
        #[arg(long)]
        paste: bool,
    },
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
        Commands::Copy { id, paste } => IpcRequest::Copy {
            id: *id,
            paste: *paste,
        },
        Commands::Clear { all } => IpcRequest::Clear {
            include_pinned: *all,
        },
        Commands::Expand { action } => match action {
            ExpandAction::Add {
                trigger,
                replacement,
            } => IpcRequest::ExpandAdd {
                trigger: trigger.clone(),
                replacement: replacement.clone(),
            },
            ExpandAction::List { all } => IpcRequest::ExpandList {
                only_enabled: !*all,
            },
            ExpandAction::Remove { trigger } => IpcRequest::ExpandRemove {
                trigger: trigger.clone(),
            },
            ExpandAction::Enable { trigger } => IpcRequest::ExpandToggle {
                trigger: trigger.clone(),
                enabled: true,
            },
            ExpandAction::Disable { trigger } => IpcRequest::ExpandToggle {
                trigger: trigger.clone(),
                enabled: false,
            },
            ExpandAction::Trigger { trigger, paste } => IpcRequest::ExpandTrigger {
                trigger: trigger.clone(),
                paste: *paste,
            },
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
        IpcResponse::Expansions { expansions } => print_expansions(&expansions, format),
        IpcResponse::Expansion { expansion } => print_expansion(&expansion, format),
        IpcResponse::Ok => {
            if matches!(format, OutputFormat::Json) {
                println!("{{\"ok\":true}}");
            }
            Ok(())
        }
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
        Commands::Copy { id, paste: want_paste } => {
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
            if want_paste || store.config().auto_paste {
                paste::trigger_auto_paste(store.config())?;
            }
            print_action("copied", id, format)?;
        }
        Commands::Clear { all } => {
            let removed = store.clear(all)?;
            print_cleared(removed, all, format)?;
        }
        Commands::Expand { action } => match action {
            ExpandAction::Add {
                trigger,
                replacement,
            } => {
                let exp = store.add_expansion(&trigger, &replacement)?;
                print_expansion(&exp, format)?;
            }
            ExpandAction::List { all } => {
                let list = store.list_expansions(!all)?;
                print_expansions(&list, format)?;
            }
            ExpandAction::Remove { trigger } => {
                store.remove_expansion(&trigger)?;
                if matches!(format, OutputFormat::Json) {
                    println!("{{\"ok\":true}}");
                } else {
                    println!("removed {trigger}");
                }
            }
            ExpandAction::Enable { trigger } => {
                let exp = store.set_expansion_enabled(&trigger, true)?;
                print_expansion(&exp, format)?;
            }
            ExpandAction::Disable { trigger } => {
                let exp = store.set_expansion_enabled(&trigger, false)?;
                print_expansion(&exp, format)?;
            }
            ExpandAction::Trigger {
                trigger,
                paste: want_paste,
            } => {
                let exp = store.get_expansion(&trigger)?;
                if !exp.enabled {
                    bail!("expansion '{}' is disabled", exp.trigger);
                }
                restore_to_wayland("text/plain;charset=utf-8", exp.replacement.as_bytes())?;
                if want_paste || store.config().auto_paste {
                    paste::trigger_auto_paste(store.config())?;
                }
                print_expansion(&exp, format)?;
            }
        },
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

fn print_expansions(expansions: &[Expansion], format: OutputFormat) -> Result<()> {
    match format {
        OutputFormat::Json => println!("{}", serde_json::to_string(expansions)?),
        OutputFormat::Plain => {
            for e in expansions {
                let state = if e.enabled { "*" } else { "-" };
                println!("{}\t{}\t{}", e.trigger, state, e.replacement);
            }
        }
    }
    Ok(())
}

fn print_expansion(exp: &Expansion, format: OutputFormat) -> Result<()> {
    match format {
        OutputFormat::Json => println!("{}", serde_json::to_string(exp)?),
        OutputFormat::Plain => {
            let state = if exp.enabled { "enabled" } else { "disabled" };
            println!("{} ({state}) -> {}", exp.trigger, exp.replacement);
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

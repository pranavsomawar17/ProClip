use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use proclip_core::{Config, EntryKind, EntrySummary, ListFilter, Store};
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
    },
    /// List permanent pinned snippets.
    Permanent {
        #[arg(short, long, default_value_t = 100)]
        limit: usize,
        #[arg(long, default_value_t = 0)]
        offset: usize,
        #[arg(long)]
        kind: Option<EntryKind>,
    },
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
    let store = Store::open(config)?;

    match cli.command {
        Commands::History {
            limit,
            offset,
            kind,
            all,
        } => {
            let filter = ListFilter {
                pinned: if all { None } else { Some(false) },
                kind,
                limit,
                offset,
            };
            let entries = store.list(&filter)?;
            print_summaries(&entries, cli.format)?;
        }
        Commands::Search {
            query,
            limit,
            kind,
            permanent,
        } => {
            let filter = ListFilter {
                pinned: if permanent { Some(true) } else { None },
                kind,
                limit,
                offset: 0,
            };
            let entries = store.search(&query, &filter)?;
            print_summaries(&entries, cli.format)?;
        }
        Commands::Permanent {
            limit,
            offset,
            kind,
        } => {
            let filter = ListFilter {
                pinned: Some(true),
                kind,
                limit,
                offset,
            };
            let entries = store.list(&filter)?;
            print_summaries(&entries, cli.format)?;
        }
        Commands::Pin { id } => {
            store.pin(id)?;
            print_action("pinned", id, cli.format)?;
        }
        Commands::Unpin { id } => {
            store.unpin(id)?;
            print_action("unpinned", id, cli.format)?;
        }
        Commands::Delete { id } => {
            store.delete(id)?;
            print_action("deleted", id, cli.format)?;
        }
        Commands::Copy { id } => {
            let entry = store.get_entry(id)?;
            let Some(text) = entry.text_content else {
                bail!("entry {id} has no text content (binary restore lands in Steps 7-8)");
            };
            restore_to_wayland(&entry.mime_type, text.as_bytes())?;
            print_action("copied", id, cli.format)?;
        }
        Commands::Clear { all } => {
            let removed = store.clear(all)?;
            match cli.format {
                OutputFormat::Json => {
                    println!(
                        "{}",
                        serde_json::to_string(&serde_json::json!({
                            "action": "cleared",
                            "removed": removed,
                            "included_pinned": all
                        }))?
                    );
                }
                OutputFormat::Plain => {
                    println!("Cleared {removed} entries.");
                }
            }
        }
        Commands::Private { action } => match action {
            PrivateAction::On => {
                store.set_private_mode(true)?;
                print_private(true, cli.format)?;
            }
            PrivateAction::Off => {
                store.set_private_mode(false)?;
                print_private(false, cli.format)?;
            }
            PrivateAction::Status => {
                let active = store.is_private_mode()?;
                print_private(active, cli.format)?;
            }
        },
        Commands::Status => {
            let stats = store.stats()?;
            match cli.format {
                OutputFormat::Json => println!("{}", serde_json::to_string_pretty(&stats)?),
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

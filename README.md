# ProClip

> **One clipboard engine. Any interface.**

Lightweight, fast, UI-independent clipboard engine for Wayland/Linux (Fedora + Hyprland + ML4W).

## What's Implemented (Steps 1–6)

- **`proclip-core`**: SQLite WAL storage, FTS5 full-text search with prefix matching + substring fallback, SHA-256 content deduplication, pinning/permanent snippets, automatic retention cleanup (count, age, and storage size — never expiring pinned entries), sensitive content filtering, and TOML configuration.
- **`proclipd`**: Zero-polling Wayland clipboard daemon supervising `wl-paste --watch` with MIME inspection, password-manager hint filtering (`x-kde-passwordManagerHint`), private mode support, and exponential backoff restart recovery.
- **`proclip-cli` (`proclip`)**: Stable public CLI with `--format plain` (tab-delimited `<id>\t<pin>\t<preview>`) and `--format json` output for Walker, Rofi, Wofi, and custom scripts.

## Prerequisites (Fedora)

```bash
sudo dnf install rust cargo wl-clipboard
```

## Build, Test & Install

```bash
cargo test
cargo build --release

mkdir -p ~/.local/bin
cp target/release/proclip target/release/proclipd ~/.local/bin/
```

## Run as a `systemd` User Service

```bash
mkdir -p ~/.config/systemd/user
cp contrib/proclipd.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now proclipd.service
```

## CLI Quick Reference

```bash
proclip history
proclip history --format json
proclip search "github" --format json
proclip permanent
proclip pin <id>
proclip unpin <id>
proclip delete <id>
proclip copy <id>
proclip clear
proclip private on | off | status
proclip status --format json
```

## Next Roadmap Steps

- **Steps 7–8**: Binary blob storage + thumbnail cache for PNG, JPEG, and animated GIFs (`blob_path` and `thumb_path` columns are already in the schema).
- **Step 9**: Unix domain socket IPC API for sub-millisecond launcher queries.
- **Step 10**: Dedicated Walker and Rofi integration modules.
- **Future**: Pluggable `PasteBackend` (trait already defined in `proclip-core`) and deterministic text expansions (`expansions` table already defined in `schema.sql`).

# ProClip

> **One clipboard engine. Any interface.**

Lightweight, high-performance, UI-independent clipboard engine for Linux / Wayland (optimized for Fedora + Hyprland + ML4W, compatible with Walker, Rofi, and Wofi).

---

## Key Features

- **Core Storage (`proclip-core`)**:
  - SQLite WAL mode with prepared query caching for ultra-low latency.
  - SQLite FTS5 full-text search with prefix matching and substring fallback.
  - SHA-256 content deduplication (updates recency without duplicate entries).
  - Pinning / permanent snippets that are immune to retention cleanup.
  - Smart retention management (entry count, max age, and total byte size).
  - Sensitive content detection (API tokens, private keys, password-manager MIME hints).
  - Binary blob storage with filesystem storage and automatic 128×128 thumbnail generation for PNG, JPEG, WEBP, and animated GIFs.

- **Background Daemon (`proclipd`)**:
  - Zero-polling Wayland clipboard monitoring via `wl-paste --watch`.
  - Self-triggered echo suppression: prevents `proclip copy` from re-ingesting your own clipboard restorations.
  - Multi-MIME type awareness (text, HTML, images, GIFs).
  - Unix domain socket IPC server (`$XDG_RUNTIME_DIR/proclip.sock`) serving sub-millisecond queries to frontends.
  - Private mode to temporarily pause clipboard capture.

- **CLI Interface (`proclip`)**:
  - Sub-millisecond queries via IPC with transparent fallback to SQLite if the daemon is stopped.
  - Structured output (`--format json` and `--format plain`) for frontend integrations.
  - Granular control: history, search, permanent snippets, pin/unpin, delete, copy, and clear.

- **Desktop & Launcher Integrations**:
  - Native Walker / Elephant menus (`menus:proclip` and `menus:proclip_pinned`) with image thumbnail support and context actions (`copy`, `pin`, `unpin`, `delete`).
  - Seamless replacement for `cliphist` in ML4W / Hyprland setups.

---

## Prerequisites (Fedora / Wayland)

```bash
sudo dnf install rust cargo wl-clipboard
```

---

## Build & Install

```bash
# Run test suite
cargo test

# Build optimized release binaries
cargo build --release

# Install binaries to PATH
mkdir -p ~/.local/bin
cp target/release/proclip target/release/proclipd ~/.local/bin/

# Install Walker / Elephant menus (if using Walker/ML4W)
mkdir -p ~/.config/elephant/menus
cp contrib/elephant/proclip.lua contrib/elephant/proclip_pinned.lua ~/.config/elephant/menus/
```

---

## Daemon Setup (systemd User Service)

ProClip runs as a lightweight user systemd service.

```bash
mkdir -p ~/.config/systemd/user
cp contrib/proclipd.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now proclipd.service
```

Check daemon status and IPC socket:
```bash
systemctl --user status proclipd.service
proclip status
```

---

## Hyprland & ML4W Integration

To replace `cliphist` with ProClip in Hyprland / ML4W:

### 1. Disable legacy cliphist in `~/.config/hypr/conf/autostart.lua`
Remove or comment out:
```lua
-- hl.exec_cmd("wl-paste --watch cliphist store")
```
*(Clipboard ingestion is handled automatically by `proclipd.service`)*

### 2. Configure Keybindings in `~/.config/hypr/conf/keybindings/default.lua`
```lua
-- Open temporary clipboard history (SUPER + V)
hl.bind(mainMod .. " + V", hl.dsp.exec_cmd("~/.config/ml4w/scripts/ml4w-cliphist"), { description = "Open clipboard manager" })

-- Open permanent pinned snippets (SUPER + SHIFT + V)
hl.bind(mainMod .. " + SHIFT + V", hl.dsp.exec_cmd("~/.config/ml4w/scripts/ml4w-cliphist p"), { description = "Open pinned snippets" })
```

Reload Hyprland bindings with `SUPER + SHIFT + R`.

---

## CLI Usage Reference

### Viewing History & Search
```bash
# View recent history (plain format: <id>\t<pin>\t<preview>)
proclip history

# Output as JSON (ideal for custom scripts and launchers)
proclip history --format json

# Include full content in JSON output
proclip history --all --full --format json

# Search history using FTS5
proclip search "github"
proclip search "token" --format json

# Filter by type (text, html, image, gif)
proclip history --kind image
```

### Managing Pinned Snippets
```bash
# View permanent pinned snippets
proclip permanent
proclip permanent --format json

# Pin an entry so it never expires automatically
proclip pin <id>

# Unpin an entry (returns to normal history retention)
proclip unpin <id>
```

### Copying & Restoring to Clipboard
```bash
# Restore any text or binary image/GIF entry back to Wayland clipboard
proclip copy <id>

# Inspect full entry text or metadata
proclip show <id>
```

### Deletion & Clearing
```bash
# Delete a specific entry (also cleans up associated image blobs/thumbnails)
proclip delete <id>

# Clear temporary history (preserves pinned snippets)
proclip clear

# Wipe everything including permanent snippets
proclip clear --all
```

### Privacy & Daemon Status
```bash
# Toggle private mode (pauses capturing sensitive data)
proclip private on
proclip private off
proclip private status

# View daemon and database statistics
proclip status
```

---

## Architecture

```
Wayland Compositor (wl-clipboard)
       ▲                     │
       │ wl-copy             │ wl-paste --watch
       │                     ▼
┌──────────────┐     ┌──────────────┐
│  Launcher UI │     │   proclipd   │──► Suppresses restore echo
│(Walker/Rofi) │     │ (Background) │──► Extracts MIME & filters secrets
└──────┬───────┘     └──────┬───────┘
       │                    │
       │ Unix Domain Socket │ SQLite WAL / Blobs
       ▼                    ▼
┌───────────────────────────────────┐
│           proclip-core            │
│  - SQLite (FTS5 search, metadata) │
│  - Filesystem blob & thumb cache  │
│  - IPC Client & Server protocol   │
└───────────────────────────────────┘
```

---

## Next Roadmap Steps

- **Step 10**: Pluggable auto-paste backend (`PasteBackend` trait defined in `proclip-core`).
- **Step 11**: System-wide deterministic text expansion (`expansions` table already in schema, e.g. `;email` → `user@example.com`).

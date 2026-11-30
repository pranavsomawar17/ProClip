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

## Requirements

### Core Engine & Daemon (Required)
- **Rust & Cargo** (stable)
- **Wayland compositor** (Hyprland, Sway, GNOME/KDE Wayland, etc.)
- **`wl-clipboard`** (`wl-paste` and `wl-copy`)

### Optional Enhancements
- **GTK4 GUI (`proclip-ui`)**: `python3`, `python3-gobject` (PyGObject), `gtk4`, and `gtk4-layer-shell`
- **Auto-Paste (`--paste`)**: `wtype` (recommended for Wayland) or `ydotool`
- **Alternative Launchers**: `rofi`, `wofi`, or `walker` + `elephant`

| Distro | Install Command |
| :--- | :--- |
| **Fedora** | `sudo dnf install rust cargo wl-clipboard wtype python3-gobject gtk4 gtk4-layer-shell` |
| **Arch Linux** | `sudo pacman -S rust wl-clipboard wtype python-gobject gtk4 gtk4-layer-shell` |
| **Ubuntu / Debian** | `sudo apt install cargo wl-clipboard wtype python3-gi gir1.2-gtk-4.0 libgtk4-layer-shell0` |

---

## Quick Install (One-Step Script)

```bash
git clone https://github.com/pranavsomawar17/ProClip.git
cd ProClip
chmod +x install.sh
./install.sh
```

`install.sh` runs tests, builds release binaries, installs `proclip`, `proclipd`, and `proclip-ui` (if GTK4 LayerShell is available) to `~/.local/bin/`, and enables `proclipd.service` as a `systemd` user service.

For manual build & install, or full usage instructions (Normal/Pinned modes, `;` text expansions, auto-paste, CLI, and `config.toml`), see **[use.md](use.md)**.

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

## Implemented Roadmap

- **Steps 1–6**: Core SQLite WAL + FTS5 storage, deduplication, pinning, retention, sensitive filtering, Wayland daemon, and CLI.
- **Steps 7–8**: Binary blob storage + 128×128 thumbnail cache for PNG, JPEG, WEBP, and animated GIFs.
- **Step 9**: Unix domain socket IPC (`$XDG_RUNTIME_DIR/proclip.sock`) + `proclip-ui` GTK4 LayerShell frontend.
- **Step 10**: Pluggable auto-paste backend (`wtype` / `ydotool` via `proclip copy <id> --paste` or `auto_paste = true` in `config.toml`).
- **Step 11**: Deterministic text expansions (`proclip expand add ";email" "user@example.com"`, `proclip expand list`, `proclip expand trigger ";email"`, plus `;` lookup in `proclip-ui`).

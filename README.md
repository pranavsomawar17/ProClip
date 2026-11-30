# ProClip 📋⚡

<p align="center">
  <strong>One clipboard engine. Any interface.</strong><br>
  A lightweight, high-performance, UI-independent clipboard manager built in Rust for Linux, Wayland, and cross-platform workflows.
</p>

<p align="center">
  <a href="#-key-features">Key Features</a> •
  <a href="#%EF%B8%8F-gui-overview-proclip-ui">GUI Overview</a> •
  <a href="#-installation-guide-all-platforms">Installation Guide</a> •
  <a href="#-quick-start-hyprland--ml4w">Quick Start</a> •
  <a href="#-text-expansions-proclip-expand">Text Expansions</a> •
  <a href="#%EF%B8%8F-cli-reference">CLI Reference</a> •
  <a href="#%EF%B8%8F-architecture">Architecture</a>
</p>

---

## 🌟 Key Features

- **🚀 Ultra-Fast SQLite WAL & FTS5**: Full-text instant search with prefix matching, BM25 ranking, and substring fallback.
- **📌 Permanent Pinned Snippets**: Mark essential clips as permanent (`SUPER + SHIFT + V`). Pinned clips never expire during retention cleanups.
- **⌨️ Deterministic Text Expansion**: Instant snippet expansion shortcuts (`;email` → `user@example.com`, `;gh` → `github.com/...`).
- **🖼️ Images & Animated GIFs**: First-class support for PNG, JPEG, WEBP, and animated GIFs with automatic 128×128 thumbnail generation.
- **⚡ Sub-Millisecond Unix Socket IPC**: Daemon (`proclipd`) serves queries over local sockets without cold-start overhead.
- **🛡️ Sensitive Content Filtering**: Automatically filters out private keys, password-manager hints (`x-kde-passwordManagerHint`), and API secrets.
- **🎯 Pluggable Auto-Paste Backend**: Supports Wayland virtual keyboard simulation (`wtype` / `ydotool`) with `--paste`.
- **🎨 Custom GTK4 LayerShell UI (`proclip-ui`)**: Snappy, zero-fade popup menu with instant copy on `Enter` and right-click delete.
- **🔄 Universal Integration**: Works with `proclip-ui`, Walker, Rofi, Wofi, or custom CLI scripts.

---

## 🖥️ GUI Overview (`proclip-ui`)

ProClip provides a dedicated, lightweight GTK4 LayerShell GUI that opens instantly with zero animation delay:

| Shortcut | View | Description |
| :--- | :--- | :--- |
| **`SUPER + V`** | **Clipboard History** | Full clipboard history, sorted **latest first**. |
| **`SUPER + SHIFT + V`** | **Pinned Snippets** | Displays only user-pinned permanent items. |
| **`SUPER + V` / `Esc`** | **Toggle Close** | Closes the overlay immediately. |

### GUI Controls
- **`Enter`**: Copy the highlighted item to your clipboard and close immediately.
- **`↑` / `↓`**: Navigate items without losing search focus.
- **Click Pin Icon** or **`Ctrl + P`**: Pin/unpin the selected item directly from the preview pane.
- **Right-Click** or **`Delete`**: Immediately delete the item (and cleans up any image/thumbnail files).
- **Type `;` in Search**: Quick-lookup your text expansion triggers (e.g. `;email`).

---

## 💻 Installation Guide (All Platforms)

ProClip is designed with a modular architecture:
- **`proclip-core` & `proclip` CLI**: Portable Rust library and CLI working on **Linux, macOS, and Windows**.
- **`proclipd` daemon & `proclip-ui`**: Tailored for **Wayland / Linux** compositors (Hyprland, Sway, GNOME Wayland).

---

### 🐧 Linux (Fedora, Arch, Ubuntu, Debian)

#### Option 1: Automatic One-Step Installer (Recommended)
```bash
git clone https://github.com/pranavsomawar17/ProClip.git
cd ProClip
chmod +x install.sh
./install.sh
```
`install.sh` builds optimized release binaries, installs them to `~/.local/bin/`, sets up `proclip-ui`, and enables the `systemd` user service.

#### Option 2: Manual Package Installation

**1. Install system prerequisites:**
- **Fedora**:
  ```bash
  sudo dnf install rust cargo wl-clipboard wtype python3-gobject gtk4 gtk4-layer-shell
  ```
- **Arch Linux**:
  ```bash
  sudo pacman -S rust wl-clipboard wtype python-gobject gtk4 gtk4-layer-shell
  ```
- **Ubuntu / Debian**:
  ```bash
  sudo apt install cargo wl-clipboard wtype python3-gi gir1.2-gtk-4.0 libgtk4-layer-shell0
  ```

**2. Build and install binaries:**
```bash
cargo build --release
mkdir -p ~/.local/bin
cp target/release/proclip target/release/proclipd ~/.local/bin/
install -m 755 contrib/gui/proclip-ui.py ~/.local/bin/proclip-ui
```

**3. Enable background service:**
```bash
mkdir -p ~/.config/systemd/user
cp contrib/proclipd.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now proclipd.service
```

---

### 🪟 Windows Installation (`proclip-win.exe`)

ProClip includes a minimal, zero-dependency native Windows executable (`proclip-win.exe`) that runs silently in the background and binds **`Win + V`** (Clipboard History) and **`Win + Shift + V`** (Pinned Snippets).

#### 1. Disable the Built-In Windows Clipboard Manager (Required for `Win + V`)
Windows 10/11 reserves `Win + V` for its built-in clipboard history. To let ProClip use `Win + V`:
1. Open **Windows Settings** (`Win + I`).
2. Go to **System → Clipboard**.
3. Turn **Clipboard history** **Off**.

*(Optional — if Windows still intercepts `Win + V` after turning off Clipboard history, you can disable the Windows `Win+V` hotkey via PowerShell and sign out/in:)*
```powershell
reg add "HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced" /v DisabledHotkeys /t REG_SZ /d "V" /f
```

#### 2. Download or Build `proclip-win.exe`
- **From GitHub Actions:** Download the `proclip-windows-x86_64` artifact from the latest [CI run](https://github.com/pranavsomawar17/ProClip/actions) (`proclip-win.exe` + `proclip.exe`).
- **Or build from source** (requires [Rust for Windows](https://www.rust-lang.org/tools/install)):
  ```cmd
  git clone https://github.com/pranavsomawar17/ProClip.git
  cd ProClip
  cargo build --release -p proclip-win -p proclip-cli
  ```

#### 3. Run & Auto-Start on Windows
- Double-click `target\release\proclip-win.exe` to start it in the background.
- **Auto-start on login:** Press `Win + R`, type `shell:startup`, press `Enter`, and place a shortcut to `proclip-win.exe` inside that folder.
- **Controls:** `Win + V` (History), `Win + Shift + V` (Pinned), `Enter` (Copy), **Pin** button / `Ctrl + P` (Pin/Unpin), **Right-click** / `Delete` (Delete), `Esc` (Close).

---

### 🍏 macOS Installation

1. Install prerequisites via [Homebrew](https://brew.sh):
   ```bash
   brew install rust
   ```
2. Build the Core & CLI:
   ```bash
   git clone https://github.com/pranavsomawar17/ProClip.git
   cd ProClip
   cargo test -p proclip-core
   cargo build --release -p proclip-cli
   ```
3. Binary located at `target/release/proclip`.

---

## ⚡ Quick Start (Hyprland / ML4W)

In your `~/.config/hypr/conf/keybindings/default.lua` (or `hyprland.conf`):

```lua
-- Open temporary clipboard history (SUPER + V)
hl.bind(mainMod .. " + V", hl.dsp.exec_cmd("proclip-ui"), { description = "Clipboard history" })

-- Open permanent pinned snippets (SUPER + SHIFT + V)
hl.bind(mainMod .. " + SHIFT + V", hl.dsp.exec_cmd("proclip-ui --permanent"), { description = "Pinned snippets" })
```

To ensure instantaneous pop-in with zero fade in Hyprland, add this layer rule:
```lua
hl.layer_rule({ match = { namespace = "proclip" }, no_anim = true })
```

---

## 📝 Text Expansions (`proclip expand`)

Configure reusable snippets and trigger them instantly:

```bash
# Add or update expansions
proclip expand add ";email" "pranav@example.com"
proclip expand add ";gh" "https://github.com/pranavsomawar17"
proclip expand add ";sig" "Best regards,\nPranav"

# List all configured expansions
proclip expand list

# Trigger an expansion (copies to clipboard, optionally auto-pastes)
proclip expand trigger ";email"
proclip expand trigger ";email" --paste

# Remove or toggle expansions
proclip expand disable ";email"
proclip expand enable ";email"
proclip expand remove ";email"
```

---

## 🛠️ CLI Reference

ProClip CLI auto-connects to the daemon's Unix socket for sub-millisecond execution, falling back to direct database access if needed.

```bash
# History & Search
proclip history                         # List latest history items
proclip history --all                   # Include pinned items
proclip history --kind image            # Filter by type: text, html, image, gif
proclip search "query"                  # Full-text search (FTS5)
proclip search "query" --permanent      # Search only pinned items
proclip show <id>                       # Print full text content by ID

# Management
proclip pin <id>                        # Pin item (never expires)
proclip unpin <id>                      # Unpin item
proclip copy <id>                       # Copy item to clipboard
proclip copy <id> --paste               # Copy and simulate paste (wtype)
proclip delete <id>                     # Delete item and cleanup blob/thumb files
proclip clear                           # Clear unpinned items (preserves pinned)
proclip clear --all                     # Wipe everything

# Privacy & Monitoring
proclip private on                      # Pause clipboard capture
proclip private off                     # Resume clipboard capture
proclip status                          # View database count, size & daemon status
```

---

## ⚙️ Configuration (`~/.config/proclip/config.toml`)

Optional configuration file. ProClip runs out-of-the-box with built-in defaults:

```toml
# History retention
max_history_entries = 1000
max_storage_bytes = 268435456           # 256 MiB (0 = unlimited)
max_age_days = 30                       # 0 = unlimited
preview_chars = 120

# Privacy & Security
ignore_sensitive = true                 # Set false to store tokens/API keys
excluded_apps = ["org.keepassxc.KeePassXC", "Bitwarden", "1Password"]

# Auto-Paste (Step 10)
auto_paste = false                      # Simulate Ctrl+V on selection
paste_backend = "wtype"                 # "wtype", "ydotool", or "none"
paste_delay_ms = 50                     # Delay in ms before pasting
```

---

## 🏗️ Architecture

```
                 Wayland Compositor (wl-clipboard / wtype)
                       ▲                         │
           wl-copy /   │                         │ wl-paste --watch
           auto-paste  │                         ▼
               ┌──────────────┐           ┌──────────────┐
               │  proclip-ui  │           │   proclipd   │──► Suppresses echo loops
               │(GTK4 / Rofi) │           │ (Daemon)     │──► MIME inspection & secret filter
               └──────┬───────┘           └──────┬───────┘
                      │                          │
                      │ Unix Socket ($XDG_RUN)   │ SQLite WAL & Blobs
                      ▼                          ▼
               ┌─────────────────────────────────────────┐
               │              proclip-core               │
               │  - SQLite (FTS5 search, metadata)       │
               │  - Filesystem blob & thumbnail storage  │
               │  - Deterministic text expansions        │
               │  - Pluggable PasteBackend trait         │
               └─────────────────────────────────────────┘
```

---

## 📄 Documentation

- Check out **[use.md](use.md)** for an in-depth operational walkthrough and workflow tips.

---

## 📜 License

Distributed under the [MIT License](LICENSE).

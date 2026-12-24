# ProClip 📋⚡

<p align="center">
  <strong>One clipboard engine. Any interface.</strong><br>
  A lightweight, high-performance clipboard manager built in Rust — works on Linux (Wayland), Windows, and macOS.
</p>

<p align="center">
  <a href="#-documentation--repo-index">Index</a> •
  <a href="#-key-features">Key Features</a> •
  <a href="#-installation-guide">Installation</a> •
  <a href="#%EF%B8%8F-gui-overview">GUI Overview</a> •
  <a href="CUSTOMIZE.md">Customize UI</a> •
  <a href="use.md">User Guide</a> •
  <a href="#%EF%B8%8F-architecture">Architecture</a>
</p>

---

## 🗂️ Documentation & Repo Index

```text
ProClip/
├── README.md                 ──► Main overview & installation
│   ├── #linux                ──► Linux one-step installer & packages
│   ├── #windows              ──► Windows GUI setup, hotkeys & Win+V tip
│   ├── #macos                ──► macOS CLI build
│   ├── #gui-overview         ──► Linux & Windows GUI controls
│   ├── #text-expansions      ──► Expand shortcuts (;gmail, ;gh, ;sig)
│   ├── #cli-reference        ──► CLI commands (history, search, pin, copy)
│   └── #configuration        ──► config.toml retention & privacy options
├── use.md                    ──► Detailed daily workflow & Windows usage guide
├── CUSTOMIZE.md              ──► Linux file locations, UI CSS/colors & tweaks
├── install.sh                ──► Linux one-step installer & service setup
└── uninstall.bat             ──► Windows uninstaller script
```

**Quick Jump:**
- **Install:** [Linux](#-linux-fedora-arch-ubuntu-debian) · [Windows](#-windows) · [macOS](#-macos)
- **Guides:** [How to Use (`use.md`)](use.md) · [How to Customize Linux UI (`CUSTOMIZE.md`)](CUSTOMIZE.md) · [Text Expansions](#-text-expansions) · [CLI Reference](#%EF%B8%8F-cli-reference)

---

## 🌟 Key Features

| Feature | Details |
| :--- | :--- |
| 🚀 **SQLite WAL + FTS5** | Instant full-text search with prefix matching, BM25 ranking, and substring fallback |
| 📌 **Pinned Snippets** | Mark essential clips as permanent — they never expire during retention cleanups |
| ⌨️ **Text Expansions** | Instant snippet shortcuts (`;email` → `user@example.com`) |
| 🖼️ **Images & GIFs** | First-class PNG, JPEG, WEBP, animated GIF support with 128×128 thumbnails |
| ⚡ **IPC** | Sub-millisecond Unix socket IPC (Linux) — no cold-start overhead |
| 🛡️ **Privacy** | Automatically filters private keys, password-manager payloads, and API secrets |
| 🎯 **Auto-Paste** | Optional Ctrl+V simulation after copying (`wtype` / `ydotool` on Linux) |
| 🎨 **GTK4 & GNOME Shell UI** | Linux — snappy GTK4 LayerShell popup (wlroots) & native GNOME Shell Extension GUI (GNOME 45–51) |
| 🪟 **Native Win32 GUI** | Windows — curved dark UI, DPI-scaled readable fonts, GIF/image preview, auto-paste & Expand view |
| 🔄 **Universal** | Also works with Walker, Rofi, Wofi, or custom CLI scripts |

---

## 📦 Installation Guide

### 🐧 Linux (Fedora, Arch, Ubuntu, Debian)

#### Option 1: One-Step Installer (Recommended)

```bash
git clone https://github.com/pranavsomawar17/ProClip.git
cd ProClip
chmod +x install.sh
./install.sh
```

The installer builds optimized release binaries, installs them to `~/.local/bin/`, sets up `proclip-ui`, enables the `systemd` user service, and (when GNOME is detected or `--gnome` is passed) installs the GNOME Shell extension into `~/.local/share/gnome-shell/extensions/` for **Extension Manager**.

#### Option 2: GNOME Build & Extension Manager Setup (GNOME 45–51)

GNOME Wayland does not expose `wlr-data-control` or `wlr-layer-shell`, so ProClip includes a native **GNOME Shell Extension** (`contrib/gnome-extension/proclip@pranavsomawar17.github.io`) with a built-in centered popup GUI, top-bar indicator, clipboard capture, `;trigger` auto-paste, and customizable shortcuts via **Extension Manager**.

1. **Build and install into the GNOME extensions folder:**
   ```bash
   git clone https://github.com/pranavsomawar17/ProClip.git
   cd ProClip
   chmod +x install.sh
   ./install.sh --gnome
   ```
   This installs `proclip` / `proclipd` to `~/.local/bin/`, enables `proclipd.service`, and copies the extension (with compiled schemas) to:
   `~/.local/share/gnome-shell/extensions/proclip@pranavsomawar17.github.io/`

   *(To update only the GNOME extension later without rebuilding Rust, run `./install.sh --gnome-ext-only`.)*

2. **Log out and log back in** (required on GNOME Wayland for newly added extensions to load), then open **Extension Manager** and toggle **ProClip Clipboard Manager** **ON** (or run `gnome-extensions enable proclip@pranavsomawar17.github.io`).

3. **Disable GNOME's built-in `Super + V` keybinding:**

   > [!IMPORTANT]
   > GNOME binds `Super + V` to **Show the notification list** by default, which conflicts with ProClip's default `Super + V` shortcut. Disable it before using `Super + V`:
   >
   > - **GNOME Settings:** Open **Settings → Keyboard → View and Customize Shortcuts → System → Show the notification list**, then press **`Backspace`** to disable it.
   > - **Or via terminal:**
   >   ```bash
   >   gsettings set org.gnome.shell.keybindings toggle-message-tray "[]"
   >   ```

4. **Change keybindings anytime in Extension Settings:**
   Open **Extension Manager → ProClip Clipboard Manager → Settings** (or click the **⚙️ gear icon** in the ProClip popup) to change the **Open History**, **Open Pinned**, and **Open Expand** shortcuts by pressing your preferred key combination.

See [contrib/gnome-extension/README.md](contrib/gnome-extension/README.md) for manual install and `extensions.gnome.org` packaging details.

#### Option 3: Manual Installation

**1. Install system prerequisites:**

| Distro | Command |
| :--- | :--- |
| **Fedora** | `sudo dnf install rust cargo wl-clipboard wtype python3-gobject gtk4 gtk4-layer-shell` |
| **Arch** | `sudo pacman -S rust wl-clipboard wtype python-gobject gtk4 gtk4-layer-shell` |
| **Ubuntu/Debian** | `sudo apt install cargo wl-clipboard wtype python3-gi gir1.2-gtk-4.0 libgtk4-layer-shell0` |

**2. Build and install:**

```bash
cargo build --release
mkdir -p ~/.local/bin
cp target/release/proclip target/release/proclipd ~/.local/bin/
install -m 755 contrib/gui/proclip-ui.py ~/.local/bin/proclip-ui
```

**3. Enable the background service:**

```bash
mkdir -p ~/.config/systemd/user
cp contrib/proclipd.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now proclipd.service
```

---

### 🪟 Windows

ProClip includes a **minimal, zero-dependency native Win32 GUI** (`proclip-win.exe`) that runs in the background.

#### Step 1 — Disable Windows Built-in Clipboard History

> [!IMPORTANT]
> Windows has a built-in clipboard manager bound to `Win + V`. To avoid
> conflicts, disable it before using ProClip:
>
> 1. Open **Settings → System → Clipboard**
> 2. Toggle **Clipboard history** to **Off**
>
> This frees up system resources and prevents duplicate history. ProClip
> completely replaces the built-in clipboard manager with better search,
> pinning, and text expansions.

#### Step 2 — Get `proclip-win.exe`

**Option A — Download from CI** (easiest):
1. Go to [**GitHub Actions → latest CI run**](https://github.com/pranavsomawar17/ProClip/actions)
2. Download the `proclip-windows-x86_64` artifact
3. Extract — you get `proclip-win.exe` (GUI) and `proclip.exe` (CLI)

**Option B — Build from source** (requires [Rust](https://www.rust-lang.org/tools/install)):
```cmd
git clone https://github.com/pranavsomawar17/ProClip.git
cd ProClip
cargo build --release -p proclip-win -p proclip-cli
```
Binaries will be in `target\release\`.

#### Step 3 — Run & Auto-Run Silently in Background

1. **Manual launch:** Double-click **`proclip-win.exe`** — it opens the Liquid Glass GUI immediately, and stays running in the background after you press `Esc` or copy an item.
2. **Fast one-click Auto-Start (Recommended):**
   - Open the **`Settings`** tab inside ProClip and select **`Start Silently (Fast)`** in the **Auto-Start** dropdown.
   - This registers `proclip-win.exe --background` in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` so ProClip launches silently and immediately on login without Windows' `shell:startup` idle delay.
3. **Alternative manual shortcut (`shell:startup`):**
   1. Right-click **`proclip-win.exe`** → **Create shortcut** → **Properties**.
   2. Append `--background` to **Target**: `"C:\path\to\proclip-win.exe" --background`
   3. Move the shortcut into `Win + R` → `shell:startup`.

#### Step 4 — Windows Keyboard Shortcuts & Features

| Shortcut / Action | Effect |
| :--- | :--- |
| **`Win + J`** | Open **Clipboard History** (latest first) |
| **`Win + Alt + J`** | Open **Pinned Snippets** |
| **Top tabs (`History` / `Pinned` / `Expand` / `Settings`)** | Switch views, manage `;key \| value` expansions, or pick UI dropdown tweaks & Help |
| **`Enter`** or **Double-click** | Copy item to clipboard (only **Expand** entries auto-paste via `Ctrl+V`) |
| **`Ctrl + P`** or **Pin button** | Pin / Unpin selected item |
| **`Ctrl + E`** or **Expand tab** | Open the **`Key \| Value`** Text Expansion editor & quick-paste list |
| **Right-click** or **`Delete`** | Delete the selected item or expansion |
| **`Esc`** or **Click outside** | Close immediately without disturbing external clicks |

- **Liquid Glass UI & Settings Dropdowns:** Translucent acrylic blur backdrop, vertical glass sheen cards and pills, and dropdown selectors in **Settings** (`Theme`, `Backdrop`, `Text Size`, `Window Size`, `Corners`, `Auto-Start`) that apply immediately without extra clicks.
- **Images & Animated GIFs:** Captured from clipboard (`PNG`, `GIF`, `CF_DIB`/`CF_DIBV5`, or single copied `.gif`/image file), previewed live (with GIF animation), and copied cleanly on Enter/double-click.

#### Uninstalling on Windows

Run `uninstall.bat` from the ProClip folder. It will:
- Stop any running ProClip processes
- Remove auto-start shortcuts
- Optionally delete all ProClip data (history, config)

#### Diagnostic Log

If ProClip fails to start, check the log at:
```
%LOCALAPPDATA%\proclip\proclip-win.log
```

---

### 🍏 macOS

1. Install [Rust](https://www.rust-lang.org/tools/install) (via Homebrew: `brew install rust`)
2. Build:
   ```bash
   git clone https://github.com/pranavsomawar17/ProClip.git
   cd ProClip
   cargo test -p proclip-core
   cargo build --release -p proclip-cli
   ```
3. Binary at `target/release/proclip`.

> [!NOTE]
> macOS currently supports the **CLI only**. A native GUI is planned for a future release.

---

## 🖥️ GUI Overview

### Linux (`proclip-ui` & GNOME Shell Extension)

| Shortcut | View |
| :--- | :--- |
| **`SUPER + V`** | Clipboard History *(customizable in GNOME Extension Settings)* |
| **`SUPER + SHIFT + V`** | Pinned Snippets *(customizable in GNOME Extension Settings)* |
| **`Esc`** | Close |

On **GNOME**, the extension provides both a **top-bar panel icon** and a **centered popup GUI** (`History`, `Pinned`, `Expand`, live preview, `Copy` / `Pin` / `Delete` actions, and a **⚙️ Settings** button to customize keybindings).

### Windows (`proclip-win.exe` — Native Win32)

| Shortcut | View |
| :--- | :--- |
| **`Win + J`** | Clipboard History |
| **`Win + Alt + J`** | Pinned Snippets |
| **`Esc`** | Close |

### GUI Controls (Both Platforms)

- **`Enter`** — Copy the highlighted item and close
- **`↑` / `↓`** — Navigate items
- **Pin Icon** / **`Ctrl + P`** — Pin or unpin the selected item
- **Right-click** / **`Delete`** — Delete the item immediately
- **Type `;` in search** — Quick-lookup text expansion triggers

---

## ⚡ Quick Start (Hyprland / ML4W)

Add these keybindings to `~/.config/hypr/conf/keybindings/default.lua` (or `hyprland.conf`):

```lua
-- Open clipboard history (SUPER + V)
hl.bind(mainMod .. " + V", hl.dsp.exec_cmd("proclip-ui"), { description = "Clipboard history" })

-- Open pinned snippets (SUPER + SHIFT + V)
hl.bind(mainMod .. " + SHIFT + V", hl.dsp.exec_cmd("proclip-ui --permanent"), { description = "Pinned snippets" })
```

For zero-fade pop-in:
```lua
hl.layer_rule({ match = { namespace = "proclip" }, no_anim = true })
```

---

## 📝 Text Expansions

Configure reusable snippets triggered by short prefixes:

```bash
# Add expansions
proclip expand add ";email" "pranav@example.com"
proclip expand add ";gh" "https://github.com/pranavsomawar17"
proclip expand add ";sig" "Best regards,\nPranav"

# List all
proclip expand list

# Trigger (copies to clipboard, optionally auto-pastes)
proclip expand trigger ";email"
proclip expand trigger ";email" --paste

# Manage
proclip expand disable ";email"
proclip expand enable ";email"
proclip expand remove ";email"
```

---

## 🛠️ CLI Reference

```bash
# History & Search
proclip history                         # Latest items
proclip history --all                   # Include pinned
proclip history --kind image            # Filter: text, html, image, gif
proclip search "query"                  # Full-text FTS5 search
proclip search "query" --permanent      # Search pinned only
proclip show <id>                       # Print full content by ID

# Management
proclip pin <id>                        # Pin (never expires)
proclip unpin <id>                      # Unpin
proclip copy <id>                       # Copy to clipboard
proclip copy <id> --paste               # Copy + simulate paste
proclip delete <id>                     # Delete + cleanup blobs
proclip clear                           # Clear unpinned
proclip clear --all                     # Wipe everything

# Privacy
proclip private on                      # Pause capture
proclip private off                     # Resume capture
proclip status                          # DB count, size, daemon status
```

---

## ⚙️ Configuration

**Linux:** `~/.config/proclip/config.toml` &nbsp;|&nbsp; **Windows:** `%APPDATA%\proclip\config.toml`

ProClip works out-of-the-box with built-in defaults. Optional overrides:

```toml
# History retention
max_history_entries = 1000
max_storage_bytes = 268435456           # 256 MiB (0 = unlimited)
max_age_days = 30                       # 0 = unlimited
preview_chars = 120

# Privacy & Security
ignore_sensitive = true                 # false → store tokens/API keys
excluded_apps = ["org.keepassxc.KeePassXC", "Bitwarden", "1Password"]

# Auto-Paste
auto_paste = false                      # Simulate Ctrl+V on selection
paste_backend = "wtype"                 # "wtype", "ydotool", or "none"
paste_delay_ms = 50
```

---

## 🏗️ Architecture

```
                 Wayland Compositor (wl-clipboard / wtype)
                       ▲                         │
           wl-copy /   │                         │ wl-paste --watch
           auto-paste  │                         ▼
               ┌──────────────┐           ┌──────────────┐
               │  proclip-ui  │           │   proclipd   │──► Echo suppression
               │(GTK4 / Rofi) │           │  (Daemon)    │──► MIME + secret filter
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
                                  ▲
                      ┌───────────┴───────────┐
                      │     proclip-win       │
                      │  (Windows Win32 GUI)  │
                      │  Clipboard listener + │
                      │  hotkey-driven popup  │
                      └───────────────────────┘
```

---

## 📋 Requirements Summary

| Component | Linux | Windows | macOS |
| :--- | :--- | :--- | :--- |
| **Rust** | ✅ Required | ✅ Required (to build from source) | ✅ Required |
| **proclip-core** | ✅ | ✅ | ✅ |
| **proclip CLI** | ✅ | ✅ | ✅ |
| **proclipd daemon** | ✅ | ❌ (proclip-win handles it) | ❌ |
| **proclip-ui (GTK4)** | ✅ (wlroots LayerShell & GTK4 fallback) | ❌ (proclip-win replaces it) | ❌ |
| **GNOME Shell Extension** | ✅ (GNOME 45–51 via Extension Manager) | ❌ | ❌ |
| **proclip-win.exe** | ❌ | ✅ | ❌ |
| **wl-clipboard** | ✅ | ❌ | ❌ |
| **wtype** | Optional (for auto-paste) | ❌ | ❌ |

---

## 📄 Documentation

- **[use.md](use.md)** — In-depth operational walkthrough and workflow tips

---

## 📜 License

Distributed under the [MIT License](LICENSE).

Made with ❤️ by [Pranav Somawar](https://github.com/pranavsomawar17)



to do
in windows app add clear glass improve looking
in settings add drop down instead of click and apply 
let user use multiple trigger like ; :
in windows app after restarting it takes 30 to 40 second to start it should be fast 
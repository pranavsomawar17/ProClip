# ProClip 📋⚡

<p align="center">
  <strong>One clipboard engine. Any interface.</strong><br>
  A fast, privacy-first clipboard history manager and text expander built in Rust — designed for Linux (GNOME &amp; Wayland/Hyprland), Windows, and macOS (CLI).
</p>

<p align="center">
  <a href="#-about-proclip">Overview</a> •
  <a href="#-supported-platforms--interfaces">Platforms</a> •
  <a href="#%EF%B8%8F-tech-stack">Tech Stack</a> •
  <a href="#-installation-guide">Installation</a> •
  <a href="#%EF%B8%8F-gui-controls">GUI Controls</a> •
  <a href="#-text-expansions">Text Expansions</a> •
  <a href="#%EF%B8%8F-cli-reference">CLI</a> •
  <a href="#%EF%B8%8F-configuration">Configuration</a>
</p>

**Further Guides:** [User Guide (`use.md`)](use.md) · [UI Customization (`CUSTOMIZE.md`)](CUSTOMIZE.md) · [GNOME Extension Notes](contrib/gnome-extension/README.md)

---

## 🌟 About ProClip

ProClip tracks everything you copy — text, code snippets, links, images, and animated GIFs — indexes it for instant full-text search, and puts your entire history one keyboard shortcut away without cluttering your desktop or leaking secrets.

| Capability | What It Does |
| :--- | :--- |
| 🚀 **Instant Full-Text Search** | SQLite WAL + FTS5 indexing with prefix matching, BM25 ranking, and substring fallback |
| 📌 **Pinned Snippets** | Lock important clips permanently so they never expire during cleanup |
| ⌨️ **Text Expansions (`;` triggers)** | Store reusable shortcuts (e.g. `;gmail` → `example@gmail.com`); selecting an expansion copies & auto-pastes while normal history stays copy-only |
| 🖼️ **Images & Animated GIFs** | Captures PNG, JPEG, WebP, and animated GIFs with thumbnails and aspect-fit image preview |
| 🗑️ **1-Click & Right-Click Delete** | Remove any history entry or expansion instantly with right-click or `Delete` |
| 🛡️ **Privacy Filtering** | Automatically skips password-manager payloads (`KeePassXC`, `Bitwarden`, `1Password`), private keys, and common API tokens |
| 🎨 **Customizable Look** | Multiple themes (`Kanagawa Dark`, `Liquid Glass`, `Midnight Blue`, `Catppuccin Mocha`, `Nord Slate`, `Light Clean`), clean solid or optional translucent glass effects, exact dimensions, borders, and corner radius |

---

## 🧩 Supported Platforms & Interfaces

### 🐧 Linux Background Engine (`proclipd`)
On Linux, **`proclipd`** runs quietly as a user background service (`systemd`). It listens to Wayland clipboard events, deduplicates copied items using content hashes, filters sensitive secrets and restore echoes, generates image thumbnails, manages retention limits, and serves instant queries over a local Unix socket to the GNOME extension, GTK4 UI, and CLI.

### 🫧 GNOME Shell Extension (GNOME 45–51)
A native desktop extension for GNOME Wayland & X11 featuring:
- **Top-bar indicator** and user-configurable global hotkeys (unbound by default per GNOME Extensions review policy; assign `Super + V` / `Super + Shift + V` in **Settings → Shortcuts**).
- Centered popup with **`History`**, **`Pinned`**, and **`Expand`** views, instant search, aspect-fit image previews with pixel resolution, code line numbers, and right-click deletion.
- Organized **4-tab Settings** (**General**, **Shortcuts**, **Appearance** with interactive live preview, and **Layout & Style**).

### ⚡ Hyprland & wlroots Wayland (`proclip-ui`)
A lightweight GTK4 + `gtk4-layer-shell` overlay tuned for wlroots compositors (Hyprland, Sway, River) with zero-animation pop-in, keyboard-first navigation, `;` inline expansion lookup, and clean theme/color overrides.

### 🪟 Windows Native Desktop App (`proclip-win.exe`)
A standalone native Win32 application with built-in background clipboard capture — no Python runtime, daemon setup, or WSL required:
- **Instant pop-in** via `Win + J` (History) and `Win + Alt + J` (Pinned), plus optional silent login autostart (`HKCU\Run --background`).
- **`History`**, **`Pinned`**, **`Expand`**, and **4-category `Settings`** (**Appearance**, **Layout & Shape**, **Clipboard & Expand**, **Shortcuts & Help**).
- Full image & animated GIF preview, `Copy` / `Pin` / `Delete` actions, right-click delete, `;trigger` auto-paste, and choice between crisp matte themes or translucent OS Acrylic Liquid Glass.

### 🍏 macOS & Terminal (`proclip` CLI)
Full command-line access (`proclip`) on Linux, Windows, and macOS for searching history, pinning, copying/pasting, managing `;trigger` expansions, toggling privacy mode, or piping into custom launchers like Rofi, Wofi, or Walker.

---

## 🛠️ Tech Stack

| Layer | Technologies Used |
| :--- | :--- |
| **Core Engine, CLI & Daemon** | Rust, SQLite (`rusqlite` with WAL mode & FTS5), `serde`, `toml`, `sha2`, `image` |
| **Linux Background Capture & IPC** | `proclipd` daemon, Unix Domain Sockets (JSON IPC), `wl-clipboard`, `wtype` / `ydotool`, `systemd` user service |
| **GNOME Extension** | GJS (JavaScript), GNOME Shell Toolkit (`St`, `Clutter`, `St.ImageContent`, `GdkPixbuf`), GTK4 & Libadwaita (`Adw`), GSettings |
| **Hyprland / wlroots UI** | Python 3, PyGObject, GTK4, `gtk4-layer-shell` |
| **Windows Native App** | Pure Win32 API (DPI scaling, DWM window styling, `SetWindowCompositionAttribute` Acrylic backdrop, `WM_CLIPBOARDUPDATE`, `SendInput`) |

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

This builds release binaries (`proclip` and `proclipd`), installs them to `~/.local/bin/`, configures `proclipd.service`, installs `proclip-ui`, and sets up the GNOME extension automatically when GNOME is detected.

#### Option 2: GNOME Setup (Extension Manager)

1. Install and enable the daemon + extension:
   ```bash
   ./install.sh --gnome
   ```
   *(To update only the GNOME extension later without rebuilding Rust, run `./install.sh --gnome-ext-only`.)*

2. **Log out and log back in** once on GNOME Wayland so GNOME Shell discovers the extension, then turn **ProClip Clipboard Manager** **ON** in **Extension Manager** (or run `gnome-extensions enable proclip@pranavsomawar17.github.io`).

3. **Assign your shortcuts (required for `Super + V`):**
   > [!IMPORTANT]
   > Per GNOME Extensions review guidelines, ProClip ships with shortcuts unbound by default. Open **Extension Manager → ProClip → Settings → Shortcuts** to assign **Open History** (e.g. `Super + V`) and **Open Pinned** (e.g. `Super + Shift + V`).
   > If you pick `Super + V`, unbind GNOME's built-in **Show the notification list** in **Settings → Keyboard → View and Customize Shortcuts → System → Show the notification list** (press `Backspace`), or via:
   > ```bash
   > gsettings set org.gnome.shell.keybindings toggle-message-tray "[]"
   > ```

#### Option 3: Hyprland / wlroots Manual Dependencies & Setup

| Distro | Command |
| :--- | :--- |
| **Fedora** | `sudo dnf install rust cargo wl-clipboard wtype python3-gobject gtk4 gtk4-layer-shell` |
| **Arch** | `sudo pacman -S rust wl-clipboard wtype python-gobject gtk4 gtk4-layer-shell` |
| **Ubuntu/Debian** | `sudo apt install cargo wl-clipboard wtype python3-gi gir1.2-gtk-4.0 libgtk4-layer-shell0` |

Build, start `proclipd` (`systemctl --user enable --now proclipd.service`), and bind `SUPER + V` to `proclip-ui` and `SUPER + SHIFT + V` to `proclip-ui --permanent` in your Hyprland config (`layer_rule` `no_anim = true` recommended for `proclip`).

---

### 🪟 Windows

#### Step 1 — Disable Windows Built-in `Win + V` (Recommended)

> [!IMPORTANT]
> Open **Windows Settings → System → Clipboard** and turn **Clipboard history** **Off** to avoid duplicate listeners and hotkey conflicts.

#### Step 2 — Get `proclip-win.exe`

- **Download from CI:** Grab the `proclip-windows-x86_64` artifact from [**GitHub Actions**](https://github.com/pranavsomawar17/ProClip/actions) (`proclip-win.exe` + `proclip.exe`).
- **Or build from source** (requires [Rust](https://www.rust-lang.org/tools/install)):
  ```cmd
  git clone https://github.com/pranavsomawar17/ProClip.git
  cd ProClip
  cargo build --release -p proclip-win -p proclip-cli
  ```

#### Step 3 — Run & Silent Auto-Start

1. Double-click **`proclip-win.exe`** — press `Win + J` anytime to toggle it while it stays resident in the background.
2. Open the **⚙ Settings** tab → **Clipboard & Expand** → set **Auto-Start** to **`Start Silently (Fast)`** so ProClip launches invisibly on login (`HKCU\...\Run --background`).

#### Uninstall & Logs (Windows)
- Run **`uninstall.bat`** to stop ProClip, remove auto-start entries, and optionally clean saved data.
- Diagnostic log: `%LOCALAPPDATA%\proclip\proclip-win.log`.

---

### 🍏 macOS (CLI)

Requires [Rust](https://www.rust-lang.org/tools/install) (`brew install rust`):

```bash
git clone https://github.com/pranavsomawar17/ProClip.git
cd ProClip
cargo build --release -p proclip-cli
```

Binary is output to `target/release/proclip`. *(macOS currently supports the CLI only.)*

---

## 🖥️ GUI Controls

| Platform | History Shortcut | Pinned Shortcut | In-Popup Controls |
| :--- | :--- | :--- | :--- |
| **GNOME Extension** | *(Assign in Settings → Shortcuts)* | *(Assign in Settings → Shortcuts)* | `Enter` Copy · **Right-click / `Del`** Delete · `Ctrl + P` Pin · `Ctrl + E` Expand · `Esc` Close |
| **Hyprland (`proclip-ui`)** | `Super + V` | `Super + Shift + V` | `Enter` Copy · **Right-click / `Del`** Delete · `Ctrl + P` Pin · `Ctrl + E` Expand · `Esc` Close |
| **Windows (`proclip-win.exe`)** | `Win + J` | `Win + Alt + J` | `Enter` / DblClick Copy · **Right-click / `Del`** Delete · `Ctrl + P` Pin · `Ctrl + E` Expand · `Esc` Close |

- Typing **`;`** in search filters matching **Expand** triggers inline for quick auto-paste.
- Clicking anywhere outside the popup dismisses it cleanly without disturbing external window clicks.

---

## 📝 Text Expansions

```bash
# Add expansions
proclip expand add ";email" "pranav@example.com"
proclip expand add ";gh" "https://github.com/pranavsomawar17"
proclip expand add ";sig" "Best regards,\nPranav"

# List / Trigger
proclip expand list
proclip expand trigger ";email" --paste

# Toggle or remove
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

# Privacy & Daemon
proclip private on                      # Pause capture
proclip private off                     # Resume capture
proclip status                          # DB count, size, daemon status
```

---

## ⚙️ Configuration

**Linux:** `~/.config/proclip/config.toml` &nbsp;|&nbsp; **Windows Config:** `%APPDATA%\proclip\config.toml` &nbsp;|&nbsp; **Windows UI Tweaks:** `%LOCALAPPDATA%\proclip\win-ui.conf`

ProClip works out of the box with sensible defaults. Optional `config.toml` overrides:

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
auto_paste = false
paste_backend = "wtype"                 # "wtype", "ydotool", or "none"
paste_delay_ms = 50
```

---

## 📋 Requirements Summary

| Component | Linux (GNOME / Hyprland) | Windows | macOS |
| :--- | :--- | :--- | :--- |
| **Rust** | Required to build from source | Required to build from source (or use CI build) | Required |
| **`proclipd` Daemon** | Included (`systemd` user service) | Built into `proclip-win.exe` | Not needed (CLI) |
| **`proclip` CLI** | Included | Included (`proclip.exe`) | Included |
| **GUI** | GNOME Shell Extension or GTK4 `proclip-ui` | Native `proclip-win.exe` | CLI only |
| **Clipboard Helpers** | `wl-clipboard`, `wtype` *(auto-paste)* | Native Win32 (zero external deps) | — |

---

## 📜 License

Distributed under the [MIT License](LICENSE).

Made with ❤️ by [Pranav Somawar](https://github.com/pranavsomawar17)

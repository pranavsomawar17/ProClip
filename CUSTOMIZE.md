# Customizing ProClip (Linux & Windows)

This guide explains where ProClip stores every file on Linux, how to customize the UI and behavior, and how to apply your changes cleanly.

---

## 1. Where Every Linux File Is Stored

| Component | Path | Purpose |
| :--- | :--- | :--- |
| **CLI Binary** | `~/.local/bin/proclip` | Fast CLI client (history, search, pin, expand) |
| **Background Daemon** | `~/.local/bin/proclipd` | Wayland clipboard watcher & Unix socket server |
| **GTK4 LayerShell GUI** | `~/.local/bin/proclip-ui` | Installed from `contrib/gui/proclip-ui.py` |
| **Config File** | `~/.config/proclip/config.toml` | Retention, privacy rules, paste backend |
| **SQLite Database** | `~/.local/share/proclip/proclip.db` | Clipboard entries, FTS5 search index, expansions |
| **Image / GIF Blobs** | `~/.local/share/proclip/blobs/` | Original PNG/JPEG/GIF payloads & thumbnails (`thumbs/`) |
| **IPC Socket** | `$XDG_RUNTIME_DIR/proclip.sock` | Sub-millisecond daemon socket |
| **Systemd Services** | `~/.config/systemd/user/proclipd.service` & `proclip-ui.service` | User services for `proclipd` and zero-cold-start `proclip-ui --service` |
| **Walker / Elephant Menus** | `~/.config/elephant/menus/proclip*.lua` | Optional Walker menu integration |
| **Theme Colors (Optional)** | `~/.config/walker/colors.css` | Auto-synced by `proclip-ui` if present |

---

## 2. Customizing the Linux GUI (`proclip-ui`)

All visual layout, fonts, colors, and shortcuts live in **`contrib/gui/proclip-ui.py`**.

### Colors & Theme Sync
By default, `load_border_color()` reads `@define-color primary` from `~/.config/walker/colors.css` and applies system theming **only to the outer border**, keeping everything inside on the classic ProClip dark palette.

To change the classic inner colors, edit the hex variables inside `apply_css()` in `contrib/gui/proclip-ui.py`:
```python
surface = "#1f1f28"           # Main inner background
on_surface = "#dcd7ba"        # Text color
surface_container = "#2a2a37" # Cards / input boxes
inner_accent = "#7e9cd8"      # Selection highlight & Pin badge
```

### Window Dimensions & CSS
In `contrib/gui/proclip-ui.py`:
- **Popup size:** `self.set_default_size(860, 520)`
- **Left list pane width:** `list_scroll.set_size_request(380, -1)`
- **Border radius, padding & fonts (`apply_css()`):**
  - `.proclip-root`: `border-radius: 16px; padding: 16px;`
  - `.preview-text`: `font-family: monospace; font-size: 13px;`
  - `.entry-list row`: `border-radius: 10px; padding: 8px 10px;`

### Apply UI Tweaks Immediately
Since `proclip-ui` is Python, no Rust rebuild is needed:
```bash
install -m 755 contrib/gui/proclip-ui.py ~/.local/bin/proclip-ui
```
Press `SUPER + V` to launch your updated UI right away.

---

## 3. Customizing Retention, Privacy & Expansions (`config.toml`)

Create or edit `~/.config/proclip/config.toml`:

```toml
# Retention limits (applies to unpinned history only)
max_history_entries = 1000
max_storage_bytes = 268435456   # 256 MiB (0 = unlimited)
max_age_days = 30               # 0 = unlimited
preview_chars = 120

# Privacy & Security
ignore_sensitive = true         # false to capture tokens / API keys
excluded_apps = ["org.keepassxc.KeePassXC", "Bitwarden", "1Password"]

# Text Expansion Auto-Paste (applies to Expand triggers only)
paste_backend = "wtype"         # "wtype", "ydotool", or "none"
paste_delay_ms = 50
```

After editing `config.toml`, restart the daemon:
```bash
systemctl --user restart proclipd.service
```

---

## 4. Hyprland & Launcher Integration

### Zero-Animation Pop-In
Add to your Hyprland config (`~/.config/hypr/hyprland.conf` or ML4W `default.lua`):
```conf
layerrule = noanim, proclip
```
Or in ML4W Lua:
```lua
hl.layer_rule({ match = { namespace = "proclip" }, no_anim = true })
```

### Keybindings & Pre-Warm on Login
```conf
bind = SUPER, V, exec, proclip-ui
bind = SUPER SHIFT, V, exec, proclip-ui --permanent
# Optional if you don't use systemd user services:
# exec-once = ~/.local/bin/proclip-ui --service
```

### Using Rofi / Walker Instead of GTK4
`contrib/ml4w-cliphist` checks for `proclip-ui` first, and falls back cleanly to Walker (`contrib/elephant/proclip.lua`) or Rofi.

---

## 5. Rebuilding After Source Changes (Rust Core / Daemon / CLI)

Whenever you edit Rust code (`crates/proclip-core`, `proclipd`, `proclip-cli`):
```bash
./install.sh
```
This runs tests, compiles release binaries, stops the daemon safely, installs to `~/.local/bin/`, and restarts `proclipd.service`.

---

## 6. Customizing the Windows UI

On Windows, click the **`Settings`** tab in `proclip-win.exe` and choose directly from the dropdowns (applied and saved automatically):
- **Theme** (`Liquid Obsidian`, `Kanagawa Dark`, `Midnight Blue`, `Nord Slate`, `Catppuccin Mocha`, `Emerald Dark`, `Light Clean`)
- **Backdrop** (`Liquid Glass (Translucent)`, `Frosted Subtle (Crisp)`, `Solid Matte (Opaque)`)
- **Text Size** (`Compact 11pt` through `XL 16pt`)
- **Window Size** (`820x500`, `900x560`, `1040x640`)
- **Corners** (`Curved` or `Square`)
- **Auto-Start** (`Manual Launch` or `Start Silently (Fast)` via `HKCU\...\Run --background`)

Preferences are stored automatically at `%LOCALAPPDATA%\proclip\win-ui.conf`.

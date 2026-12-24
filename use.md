# ProClip User Guide

> **One clipboard engine. Any interface.**

This guide covers everything you need to use **ProClip** in your daily workflow—both through the **GUI** (`SUPER + V` / `SUPER + SHIFT + V`) and the **CLI** (`proclip`).

---

## 1. Modes & Keyboard Shortcuts (Hyprland / ML4W)

| Shortcut | Mode | Description |
| :--- | :--- | :--- |
| **`SUPER + V`** | **Normal Mode** | Opens your full clipboard history (temporary + pinned items), sorted **latest first**. |
| **`SUPER + SHIFT + V`** | **Permanent Mode** | Opens **only your pinned snippets** (immune to automatic expiration). |
| **`SUPER + V` (again) or `Esc`** | **Close** | Instantly closes the open ProClip window. |

---

## 2. Using the GUI (`proclip-ui`)

### Navigation & Copying
- **Type immediately** to search your history (uses SQLite FTS5 prefix & substring search while keeping latest-first order).
- **`↑` / `↓` Arrow Keys**: Move selection up or down while keeping focus in the search bar.
- **`Enter`**: Copy the selected item to your Wayland clipboard and close the GUI immediately.
- **Double-click**: Also copies the selected item and closes.

### Pinning & Permanent Mode
- **Pin / Unpin via Preview**: Click the **Pin icon button** in the top-right of the preview pane (or press **`Ctrl + P`**) to pin or unpin the selected entry.
- Pinned entries show a `📌 Pinned` badge and **never expire** during retention cleanup or `proclip clear`.
- Press **`SUPER + SHIFT + V`** anytime to open Permanent Mode and view only your pinned snippets.
- Unpinning an item in Permanent Mode removes it from the pinned list and returns it to normal temporary history retention.

### Deleting Items
- **Right-click** any item in the list to **delete** it immediately (right-click only deletes—no context menu).
- Or select an item and press the **`Delete`** key.
- Deleting an image or GIF entry also removes its stored blob and thumbnail from disk.

### Images & Animated GIFs
- Copied PNG, JPEG, WEBP, and GIF images are saved automatically on disk with 128×128 thumbnails.
- Selecting an image/GIF shows a live preview in the right pane; pressing `Enter` restores the original binary image/GIF back to your Wayland clipboard.

### Using Text Expansions in the GUI
- Type `;` followed by your shortcut prefix (for example `;email` or `;gh`) in the search bar.
- Matching expansions appear at the top of the list (`;email → user@example.com`).
- Press **`Enter`** to copy the expanded text immediately.

---

## 3. Text Expansion (`proclip expand`)

Deterministic text expansions let you store reusable shortcuts (like `;name`, `;email`, `;gh`, `;addr`, `;sig`) and expand them reliably without AI guesswork.

### Add or Update an Expansion
```bash
proclip expand add ";name" "Pranav"
proclip expand add ";email" "pranav@example.com"
proclip expand add ";gh" "https://github.com/pranavsomawar17"
```
*(Running `add` with an existing trigger updates its replacement and re-enables it.)*

### List Expansions
```bash
# List enabled expansions
proclip expand list

# Include disabled expansions
proclip expand list --all

# JSON output for scripts
proclip expand list --format json
```

### Trigger an Expansion
```bash
# Copy the expansion's replacement to the clipboard
proclip expand trigger ";email"

# Copy AND auto-paste (requires wtype or ydotool)
proclip expand trigger ";email" --paste
```

### Enable, Disable, or Remove
```bash
proclip expand disable ";email"
proclip expand enable ";email"
proclip expand remove ";email"
```

---

## 4. Auto-Paste (`--paste`)

By default, selecting an entry restores it to your clipboard (`wl-copy`). You can also have ProClip simulate `Ctrl+V` into your previously focused window using a pluggable backend (`wtype` on Wayland or `ydotool`).

1. Install `wtype` on Fedora:
   ```bash
   sudo dnf install wtype
   ```
2. Trigger per-command:
   ```bash
   proclip copy <id> --paste
   proclip expand trigger ";sig" --paste
   ```
3. Or enable globally in `~/.config/proclip/config.toml`:
   ```toml
   auto_paste = true
   paste_backend = "wtype"   # "wtype", "ydotool", or "none"
   paste_delay_ms = 50       # wait for window focus to settle
   ```

---

## 5. Complete CLI Reference

All commands talk to `proclipd` over its Unix domain socket (`$XDG_RUNTIME_DIR/proclip.sock`) for sub-millisecond speed, and automatically fall back to direct SQLite access if the daemon is stopped (or if `--direct` is passed).

Add `--format json` to any command for structured JSON output.

### History & Search
```bash
proclip history                              # Latest 50 temporary entries
proclip history --all --limit 100            # Include pinned entries
proclip history --kind image                 # Filter by: text, html, image, gif, other
proclip history --all --full --format json   # Full JSON (includes text_content & blob_path)

proclip search "github"                      # Search temporary + pinned entries
proclip search "api" --permanent             # Search only pinned entries
proclip show <id>                            # Print full content of one entry
```

### Pinning, Copying & Deleting
```bash
proclip permanent                            # List all pinned snippets
proclip pin <id>                             # Pin an entry (never expires)
proclip unpin <id>                           # Return entry to normal retention
proclip copy <id>                            # Restore text or image/GIF to clipboard
proclip copy <id> --paste                    # Restore and trigger auto-paste
proclip delete <id>                          # Delete entry (+ its blob/thumb files)
proclip clear                                # Clear temporary history (keeps pinned)
proclip clear --all                          # Clear EVERYTHING including pinned
```

### Privacy & Status
```bash
proclip private on                           # Pause clipboard capture
proclip private off                          # Resume clipboard capture
proclip private status                       # Check if private mode is active
proclip status                               # Show entry counts, bytes used, private mode
```

---

## 6. Privacy & Sensitive Content Filtering

By default, ProClip protects your privacy in two ways:
1. **Password-manager hints**: Any clipboard event with `x-kde-passwordManagerHint`, `application/x-keepass`, or `application/x-bitwarden` MIME types is ignored.
2. **Token & key heuristics**: Tokens like `ghp_...`, `github_pat_...`, `sk-...`, `AKIA...`, JWTs, and `-----BEGIN ... PRIVATE KEY-----` blocks are automatically skipped so secrets are not written to disk.

### Storing Tokens Anyway (Optional)
If you want ProClip to keep tokens (like GitHub PATs) in history, disable the sensitive filter in `~/.config/proclip/config.toml`:
```toml
ignore_sensitive = false
```
Then restart the daemon:
```bash
systemctl --user restart proclipd.service
```

---

## 7. Configuration (`~/.config/proclip/config.toml`)

All settings are optional; defaults are shown below:

```toml
max_history_entries = 1000
max_storage_bytes = 268435456   # 256 MiB (0 = unlimited)
max_age_days = 30               # 0 = unlimited
preview_chars = 120
ignore_sensitive = true
excluded_apps = ["org.keepassxc.KeePassXC", "Bitwarden", "1Password"]

# Auto-paste (Step 10)
auto_paste = false
paste_backend = "wtype"         # "wtype", "ydotool", or "none"
paste_delay_ms = 50
```

---

## 8. Daemon Management (`systemd` on Linux)

```bash
systemctl --user status proclipd.service proclip-ui.service     # Check daemon & UI service status
systemctl --user restart proclipd.service proclip-ui.service    # Restart after config changes
journalctl --user -u proclipd.service -f                        # Follow daemon logs
```

`proclip-ui.service` starts automatically at login, waits for `WAYLAND_DISPLAY` if needed, and pre-warms the history list and top thumbnails so the first `SUPER + V` after reboot opens immediately. If you don't use systemd, the first `proclip-ui` launch also auto-promotes itself into the resident background service.

---

## 9. Windows Usage (`proclip-win.exe`)

`proclip-win.exe` combines the background clipboard listener and a DPI-scaled **Liquid Glass** Win32 popup UI with **Settings dropdowns**, **image/GIF support**, **click-outside dismissal**, and an **Expand editor**.

### Shortcuts & Controls
| Shortcut / Control | Action |
| :--- | :--- |
| **`Win + J`** | Open **Clipboard History** (or hide if already open) |
| **`Win + Alt + J`** | Open **Pinned Snippets** |
| **`History` / `Pinned` / `Expand` / `Settings`** | Switch view (`Ctrl + E` also opens Expand mode) |
| **`Enter`** / **Double-click** | Copy selected text, image, or GIF (`;` keys like `;mail` also **auto-paste**) |
| **`Ctrl + P`** / **Pin button** | Pin or unpin the selected item |
| **`Right-click`** / **`Delete`** | Delete the selected item or expansion |
| **`Esc`** or **Click outside** | Hide window without disturbing external clicks |

### Expand Mode (`Key | Value`)
Click **`Expand`** in the top bar of `proclip-win.exe`:
- Enter a trigger key (e.g. `;gmail`) and replacement value (`example@gmail.com`) and click **`+ Add`** (or press `Enter`).
- Double-click or press `Enter` on any `;`-prefixed expansion in the list to copy & **auto-paste** its value (`Ctrl+V`). Keys without a leading `;`, clipboard text, images, and GIFs copy to the clipboard without auto-pasting.
- Right-click or press `Delete` to remove an expansion.

### Global Auto-Paste (Optional)
By default on Windows, only `;`-prefixed expansions auto-paste while regular clips/images just copy. To auto-paste everything on Enter/double-click, create `%APPDATA%\proclip\config.toml` with:
```toml
auto_paste = true
```

### Background Autostart & Troubleshooting
- **Fast silent background startup on Windows:** Open **Settings → Auto-Start** inside `proclip-win.exe` and select **`Start Silently (Fast)`** (`HKCU\...\Run` with `--background`), or manually place a `--background` shortcut in `Win + R` → `shell:startup`.
- **Logs:** Startup diagnostics and errors are written to `%LOCALAPPDATA%\proclip\proclip-win.log` (clipboard contents are never logged).
- **Uninstall:** Run `uninstall.bat` to stop ProClip, remove autostart entries, delete binaries, and optionally wipe stored history.

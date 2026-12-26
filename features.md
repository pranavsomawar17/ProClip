# ProClip — Complete Feature Inventory (Personal Reference)

> **One clipboard engine. Any interface.**
> Cross-platform clipboard manager built in Rust (`proclip-core`, `proclipd`, `proclip-cli`, `proclip-win`) with native frontends for Windows, Linux Wayland (GTK4 LayerShell & GNOME Shell 45–51), Walker/Rofi, and CLI.

---

## 1. Core Storage & Search Engine (`proclip-core`)
- **SQLite WAL + FTS5 Backend (`proclip.db`)**:
  - Write-Ahead Logging (`WAL`) with `synchronous=NORMAL` and `5000ms` busy timeout.
  - Fast-path connection initialization: skips redundant `WAL` mode switching and `SCHEMA_SQL` DDL when `schema_version = 1` is already present.
  - Explicit `checkpoint()` (`PRAGMA wal_checkpoint(TRUNCATE)`) for clean shutdown/restart without boot-time WAL recovery.
  - **FTS5 Full-Text Search** (`unicode61 remove_diacritics 2`) with synced insert/update/delete triggers, prefix matching, BM25 ranking, and substring fallback.
- **Deduplication & Ordering**:
  - SHA-256 `(mime_type + payload)` deduplication updates `last_used_at` and `use_count` without creating duplicates or changing pinned status.
  - Strict **latest-first ordering** (`is_pinned` filterable, `last_used_at DESC, id DESC`) — no alphabetical scrambling.
- **Retention & Cleanup**:
  - Configurable `max_history_entries` (default `1000`), `max_storage_bytes` (default `256 MiB`), `max_age_days` (default `30`), and `preview_chars` (`120`).
  - Pinned items never expire during retention pruning; `clear` preserves pinned entries unless `--all` is passed.
- **Images, GIFs & Thumbnails (`imgutil.rs`)**:
  - Binary blob storage (`blobs/`) + auto-generated **128×128 PNG thumbnails** (`thumbs/`).
  - Decodes PNG, JPEG, WEBP, multi-frame **animated GIF** (`MAX_GIF_FRAMES = 120`), and Windows **`CF_DIB` / `CF_DIBV5`** (`BI_RGB` & `BI_BITFIELDS`) -> BGRA frames & PNG/DIB roundtrips.
  - Deleting an entry automatically removes its cached blob and thumbnail files.
- **Privacy & Secret Filtering (`sensitive.rs`)**:
  - **Sensitive MIME filtering**: skips password manager payloads (`x-kde-passwordmanagerhint`, `application/x-keepass`, `application/x-bitwarden`).
  - **Secret content heuristics**: filters PEM private keys, JWT tokens (`eyJ...`), and common token prefixes (`ghp_`, `gho_`, `github_pat_`, `glpat-`, `sk-`, `sk_live_`, `AKIA`, `ASIA`, `xoxb-`, `AIza`, etc.) when `ignore_sensitive = true`.
  - **App exclusions** (`excluded_apps`) and toggleable **Private Mode** (`proclip private on/off`).
- **Deterministic Text Expansions (`expansions`)**:
  - CRUD lifecycle (`add`, `list`, `remove`, `enable`, `disable`, `trigger`) stored in SQLite.
  - **Expand-only Auto-Paste**: triggering `;key` expansions copies the replacement value and simulates `Ctrl+V`; regular History/Pinned items copy only without unexpected pasting.

---

## 2. Linux Wayland Daemon & Unix Socket IPC (`proclipd`)
- **Zero-Polling Clipboard Watcher**:
  - Runs `wl-paste --no-newline --watch proclipd --ingest` on wlroots/Wayland sessions (auto-detects GNOME Wayland without `wlr-data-control` and delegates via IPC to the GNOME Shell extension).
  - Automatic **Wayland display socket discovery & wait** (`wait_for_wayland_display` scanning `$XDG_RUNTIME_DIR/wayland-<digits>`, ignoring `.lock` and auxiliary sockets like `wayland-1-awww-daemon.sock`) so systemd startup before compositor launch never loops on `wayland-0`.
  - Skips `CLIPBOARD_STATE=nil` / `clear`, bounds `wl-paste --list-types` and `wl-paste --type` with **3s subprocess timeouts**, and fixes retry backoff after immediate failures.
- **Sub-Millisecond Unix Socket IPC (`$XDG_RUNTIME_DIR/proclip.sock`)**:
  - Metadata-first `list` / `search` summaries (`full: false`) + on-demand `get` full payload fetch.
  - Built-in self-restore echo suppression (`last_restored` hash window) so restoring an item doesn't re-ingest itself.
  - Normalizes legacy text MIMEs (`UTF8_STRING`, `STRING`, `TEXT`, `text/plain`) to `text/plain;charset=utf-8` on `wl-copy` restore so all Wayland & XWayland apps paste cleanly.
- **Auto-Paste Backends (`paste.rs`)**:
  - Pluggable `wtype` (default on Linux, with Wayland env injection) and `ydotool` (`uinput`) backends with configurable `paste_delay_ms`.
- **Hardened `systemd --user` Units (`proclipd.service`, `proclip-ui.service`)**:
  - Enabled on both `default.target` and `graphical-session.target` with `StartLimitIntervalSec=0` and automatic restart.

---

## 3. Linux GTK4 + LayerShell GUI (`contrib/gui/proclip-ui.py`)
- **Resident Zero-Cold-Start Service (`--service`)**:
  - Pre-import stdlib-only Unix socket trigger (`_try_trigger_service()` over `$XDG_RUNTIME_DIR/proclip-ui.sock` before `import gi`) toggles `proclip-ui.service` immediately.
  - First interactive launch auto-promotes itself to a resident background service if none is active yet.
  - Waits cleanly for `wayland-<digits>` + `Gtk.init_check()` at boot and pre-warms initial history entries & top 10 `Gdk.Texture` thumbnails while hidden.
- **Virtualized List & Visual Polish**:
  - Uses `Gtk.ListView` + `Gio.ListStore` + `Gtk.SignalListItemFactory` row recycling and cached `Gdk.Texture` thumbnails.
  - Classic Kanagawa inner dark palette (`#1f1f28` / `#2a2a37`) with darkened active tab button state; reads only `~/.config/walker/colors.css` `@define-color primary` for the outer border.
  - Click-outside dismissal (`ON_DEMAND` keyboard handoff + focus leave) closes cleanly without disturbing external clicks.
- **Full Interactive Modes**:
  - `History`, `Pinned`, and dedicated `Expand` (`Key | Value` + `+ Add`) tabs; inline `;` search (`⚡ Auto-Paste` badge); right-click or `Delete` removal; `Ctrl+P` pin/unpin; `Ctrl+E` Expand; watermark search tips; live image/text preview pane.

---

## 4. Native GNOME Shell Extension (GNOME 45–51)
Located in `contrib/gnome-extension/proclip@pranavsomawar17.github.io`:
- Native Wayland clipboard capture & restore inside GNOME Shell (works without `wlr-data-control`, `wlr-layer-shell`, or `wlr-virtual-keyboard`), syncing with `proclipd` over `proclip.sock`.
- Top-bar indicator icon + centered modal popup with `History`, `Pinned`, and `Expand` tabs, live preview, 1-click Copy / Pin / Delete buttons, and `;trigger` auto-paste.
- In-app **Settings (`⚙️`) / Extension Manager prefs (`prefs.js`)** to rebind Open History (`Super+V`), Open Pinned (`Super+Shift+V`), and Open Expand shortcuts.

---

## 5. Native Windows GUI (`proclip-win.exe`)
Zero-dependency pure Win32 Rust GUI + background listener:
- **Liquid Glass UI (`glass.rs`, `win32.rs`, `app.rs`)**:
  - OS Acrylic blur backdrop window (`WS_EX_NOACTIVATE | WS_EX_TRANSPARENT` + `SetWindowCompositionAttribute`) layered under a translucent `WS_EX_LAYERED` UI window.
  - Hardware/GDI `msimg32::GradientFill` vertical glass gradients + 1px bright specular top rims across panels, rounded pills, nav tabs, and selected rows.
  - Win11 native rounded corners (`DWMWA_WINDOW_CORNER_PREFERENCE`), dark scrollbars (`DarkMode_Explorer`), `DWMWA_TRANSITIONS_FORCEDISABLED` (`0ms` snap show/hide), and Per-Monitor DPI scaling.
- **Fast Startup & Clean Reboot Recovery**:
  - Registers `Win + J` (History), `Win + Alt + J` (Pinned), and `AddClipboardFormatListener` immediately at launch while opening `Config` + `Store` + initial 50 rows on a background thread (`WM_APP_STORE_READY` + early capture queue).
  - Lazily creates `Expand` and `Settings` controls only when those tabs are opened.
  - Handles `WM_QUERYENDSESSION` / `WM_ENDSESSION` to checkpoint SQLite WAL cleanly on Windows reboot/shutdown.
  - Supports silent `--background` mode + one-click **Auto-Start** (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`) directly in Settings.
- **Settings Dropdowns & Built-In Help**:
  - Owner-drawn Win32 **`COMBOBOX` dropdowns** (apply & save automatically to `%LOCALAPPDATA%\proclip\win-ui.conf`):
    - **Theme** (`Liquid Obsidian`, `Kanagawa Dark`, `Midnight Blue`, `Nord Slate`, `Catppuccin Mocha`, `Emerald Dark`, `Light Clean`)
    - **Backdrop** (`Liquid Glass (Translucent)`, `Frosted Subtle (Crisp)`, `Solid Matte (Opaque)`)
    - **Text Size** (`Compact 11pt`, `Default 12pt`, `Large 14pt`, `XL 16pt`)
    - **Window Size** (`Compact 820x500`, `Default 900x560`, `Wide 1040x640`)
    - **Corners** (`Curved (Rounded)`, `Square (Sharp)`)
    - **Auto-Start** (`Manual Launch`, `Start Silently (Fast)`)
  - Built-in **Help & Shortcuts** viewer + `Reset Defaults` button.
- **Media, Expand & UX**:
  - Captures text, `PNG`, animated `GIF`, single dropped image files (`CF_HDROP`), and `CF_DIB`/`CF_DIBV5`; shows instant 128×128 thumbnails then decodes full-res / animated GIF frames asynchronously off-thread (`WM_APP_PREVIEW_READY`).
  - Dedicated **`Expand`** (`Key | Value` + `+ Add`) tab with `;`-expansion auto-paste via `SendInput`; regular history/pinned items copy only.
  - Click-outside dismissal (`WM_ACTIVATE`), guarded when Settings dropdowns are open.

---

## 6. CLI, Launcher Integrations & Packaging
- **CLI (`proclip`)**: `history`, `search`, `permanent`, `show`, `pin`, `unpin`, `delete`, `copy [--paste]`, `clear [--all]`, `expand (add/list/remove/enable/disable/trigger)`, `private (on/off/status)`, `status`, `--format plain|json`, `--direct`.
- **Launcher Scripts**: Walker / Elephant Lua menus (`contrib/elephant/proclip.lua`, `proclip_pinned.lua`) and Rofi/ML4W integration (`contrib/ml4w-cliphist`, `contrib/hyprland.conf`).
- **One-Step Installer & Uninstaller**:
  - `install.sh` (supports `--gnome`, `--gnome-ext-only`, builds release binaries, installs `proclip`, `proclipd`, `proclip-ui`, systemd units, GNOME extension, and Elephant menus).
  - `uninstall.bat` (stops processes, cleans `shell:startup` shortcut + `HKCU\Run` registry key, removes binaries, optional data wipe).
- **CI/CD (`.github/workflows/ci.yml`)**: Automated cross-platform builds & tests on Ubuntu, macOS, and Windows (including live `proclip-win.exe` startup smoke test & artifact upload).

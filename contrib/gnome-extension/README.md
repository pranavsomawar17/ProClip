# ProClip GNOME Shell Extension (`proclip@pranavsomawar17.github.io`)

Native GNOME Shell 45–51 extension and GUI for **ProClip** (`proclipd`).

Because GNOME Wayland (Mutter) does not expose `wlr-data-control`, `wlr-layer-shell`, or `wlr-virtual-keyboard`, this extension provides:
- **Native GNOME GUI** — centered modal popup with `History`, `Pinned`, and `Expand` tabs, live text/image preview, 1-click Copy / Pin / Delete buttons, and a top-panel indicator icon.
- **Clipboard Capture & Restore** — integrates directly with GNOME Shell's selection & clipboard APIs and syncs with `proclipd` over `$XDG_RUNTIME_DIR/proclip.sock` (with a standalone local fallback if `proclipd` is stopped).
- **Customizable Keybindings** — change **Open History**, **Open Pinned**, and **Open Expand** shortcuts directly in **Extension Manager → ProClip Clipboard Manager → Settings** (or click the **⚙️ gear icon** in the popup).
- **Text Expansion Auto-Paste** — `;trigger` expansions automatically send `Ctrl+V` when enabled.

## Requirements
- **GNOME Shell:** 45, 46, 47, 48, 49, 50, or 51
- **`proclipd` daemon running (recommended):**
  ```bash
  systemctl --user enable --now proclipd.service
  ```

## Install into GNOME Extensions Folder (for Extension Manager)

From the repository root, run:
```bash
./install.sh --gnome
```
(Or `./install.sh --gnome-ext-only` to install/update only the extension.)

This installs the extension into:
`~/.local/share/gnome-shell/extensions/proclip@pranavsomawar17.github.io/`
with compiled GSettings schemas so it appears directly in **Extension Manager**.

### Manual Install via `gnome-extensions`
```bash
cd contrib/gnome-extension/proclip@pranavsomawar17.github.io
gnome-extensions pack --force --extra-source=stylesheet.css
gnome-extensions install --force proclip@pranavsomawar17.github.io.shell-extension.zip
```
Log out and log back in (on GNOME Wayland), then enable it in **Extension Manager** or via CLI:
```bash
gnome-extensions enable proclip@pranavsomawar17.github.io
```

## Important: Disable GNOME's Default `Super + V` Keybinding

GNOME Shell binds `Super + V` to **Show the notification list** (`toggle-message-tray`) by default, which conflicts with ProClip's default `Super + V` shortcut:

- **GNOME Settings:** Open **Settings → Keyboard → View and Customize Shortcuts → System → Show the notification list**, then press **`Backspace`** to disable it.
- **Terminal:**
  ```bash
  gsettings set org.gnome.shell.keybindings toggle-message-tray "[]"
  ```

You can also rebind ProClip's shortcuts at any time in **Extension Manager → ProClip Clipboard Manager → Settings**.

## Packaging for `extensions.gnome.org`
1. Pack the extension (compiles `schemas/gschemas.compiled` inside the zip):
   ```bash
   cd contrib/gnome-extension/proclip@pranavsomawar17.github.io
   gnome-extensions pack --force --extra-source=stylesheet.css
   ```
2. Upload `proclip@pranavsomawar17.github.io.shell-extension.zip` to https://extensions.gnome.org/upload/.

# ProClip GNOME Shell Extension (`proclip@pranavsomawar17.github.io`)

Native GNOME Shell 45–51 extension and GUI for **ProClip** (`proclipd`).

Because GNOME Wayland (Mutter) does not expose `wlr-data-control`, `wlr-layer-shell`, or `wlr-virtual-keyboard`, this extension provides:
- **Native GNOME GUI** — centered modal popup with `History`, `Pinned`, and `Expand` tabs, live text & aspect-fit image preview, right-click to delete, Copy / Pin / Delete buttons, top-panel indicator icon, and customizable themes/layout.
- **Clipboard Access & Storage** — reads clipboard contents locally when enabled and writes user-selected items back upon explicit user action (clicking an item or pressing a user-configured shortcut). Syncs locally with `proclipd` over `$XDG_RUNTIME_DIR/proclip.sock` (with a local standalone fallback if `proclipd` is stopped); never transmits clipboard data over the network.
- **User-Defined Shortcuts** — shortcuts start disabled by default per GNOME Extensions guidelines. Assign **Open History** (`Super+V`), **Open Pinned** (`Super+Shift+V`), and **Open Expand** directly in **Extension Manager → ProClip Clipboard Manager → Settings → Shortcuts** (or click the **⚙️ gear icon** in the popup).
- **Text Expansion Auto-Paste** — `;trigger` expansions send `Ctrl+V` when enabled.

## Requirements
- **GNOME Shell:** 45, 46, 47, 48, 49, 50, or 51
- **`proclipd` daemon (recommended):**
  ```bash
  systemctl --user enable --now proclipd.service
  ```

## Install into GNOME Extensions Folder (for Extension Manager)

From the repository root, run:
```bash
./install.sh --gnome
```
(Or `./install.sh --gnome-ext-only` to install/update only the extension.)

This installs the extension into `~/.local/share/gnome-shell/extensions/proclip@pranavsomawar17.github.io/` with compiled GSettings schemas so it appears directly in **Extension Manager**.

### Manual Install via `gnome-extensions`
```bash
gnome-extensions pack --force --extra-source=stylesheet.css -o contrib/gnome-extension contrib/gnome-extension/proclip@pranavsomawar17.github.io
gnome-extensions install --force contrib/gnome-extension/proclip@pranavsomawar17.github.io.shell-extension.zip
```
Log out and log back in (on GNOME Wayland), then enable it in **Extension Manager** or via CLI:
```bash
gnome-extensions enable proclip@pranavsomawar17.github.io
```

## Assigning `Super + V`

1. Open **Extension Manager → ProClip Clipboard Manager → Settings → Shortcuts** and bind **Open History** to `Super + V` (and **Open Pinned** to `Super + Shift + V`).
2. GNOME binds `Super + V` to **Show the notification list** (`toggle-message-tray`) by default — unbind it in **Settings → Keyboard → View and Customize Shortcuts → System → Show the notification list** (press `Backspace`), or via:
   ```bash
   gsettings set org.gnome.shell.keybindings toggle-message-tray "[]"
   ```

## Packaging & Uploading to `extensions.gnome.org`
1. Pack cleanly into `contrib/gnome-extension/` (does not include `gschemas.compiled` or extra files inside the bundle):
   ```bash
   gnome-extensions pack --force --extra-source=stylesheet.css -o contrib/gnome-extension contrib/gnome-extension/proclip@pranavsomawar17.github.io
   ```
2. Upload `contrib/gnome-extension/proclip@pranavsomawar17.github.io.shell-extension.zip` via https://extensions.gnome.org/upload/ or:
   ```bash
   gnome-extensions upload --accept-tos contrib/gnome-extension/proclip@pranavsomawar17.github.io.shell-extension.zip
   ```

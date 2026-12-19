# ProClip GNOME Shell Extension (`proclip@pranavsomawar17.github.io`)

Native GNOME Shell 45–51 extension for **ProClip** (`proclipd`).  
Because GNOME Wayland (Mutter) does not expose `wlr-data-control`, `wlr-layer-shell`, or `wlr-virtual-keyboard`, this extension handles clipboard capture, global shortcuts (`Super+V` / `Super+Shift+V`), native popup UI, and `;trigger` auto-paste directly inside GNOME Shell while storing everything in `proclipd`.

## Requirements
- **GNOME Shell:** 45, 46, 47, 48, 49, 50, or 51
- **`proclipd` daemon running:**
  ```bash
  systemctl --user enable --now proclipd.service
  ```

## Local Install
Run `./install.sh` from the repository root, or install manually with `gnome-extensions`:
```bash
cd contrib/gnome-extension/proclip@pranavsomawar17.github.io
gnome-extensions pack --force --extra-source=stylesheet.css
gnome-extensions install --force proclip@pranavsomawar17.github.io.shell-extension.zip
```
Log out and log back in (on Wayland), then enable:
```bash
gnome-extensions enable proclip@pranavsomawar17.github.io
```

## Packaging for `extensions.gnome.org`
1. Pack the extension (compiles `schemas/gschemas.compiled` automatically):
   ```bash
   cd contrib/gnome-extension/proclip@pranavsomawar17.github.io
   gnome-extensions pack --force --extra-source=stylesheet.css
   ```
2. Upload the generated `proclip@pranavsomawar17.github.io.shell-extension.zip` to:
   https://extensions.gnome.org/upload/

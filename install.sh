#!/usr/bin/env bash
set -euo pipefail

# ProClip One-Step Installer for Linux (Wayland)
# Installs:
#   - proclip & proclipd -> ~/.local/bin/
#   - proclip-ui (if GTK4 Python bindings are available) -> ~/.local/bin/
#   - systemd user service -> ~/.config/systemd/user/proclipd.service
#   - GNOME Shell extension (auto-detected or --gnome) -> ~/.local/share/gnome-shell/extensions/
#   - Walker/Elephant menus (if ~/.config/elephant/menus exists)

REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="${HOME}/.local/bin"
SYSTEMD_DIR="${HOME}/.config/systemd/user"
ELEPHANT_DIR="${HOME}/.config/elephant/menus"
GNOME_EXT_UUID="proclip@pranavsomawar17.github.io"
GNOME_EXT_SRC="$REPO_DIR/contrib/gnome-extension/$GNOME_EXT_UUID"
GNOME_EXT_DEST="${HOME}/.local/share/gnome-shell/extensions/$GNOME_EXT_UUID"

INSTALL_GNOME=0
GNOME_EXT_ONLY=0

for arg in "$@"; do
    case "$arg" in
        --gnome)
            INSTALL_GNOME=1
            ;;
        --gnome-ext-only)
            INSTALL_GNOME=1
            GNOME_EXT_ONLY=1
            ;;
        -h|--help)
            cat <<'EOF'
Usage: ./install.sh [OPTIONS]

Options:
  --gnome           Force installing the ProClip GNOME Shell extension (also auto-detected)
  --gnome-ext-only  Only install/update the GNOME Shell extension into ~/.local/share/gnome-shell/extensions/
  -h, --help        Show this help message
EOF
            exit 0
            ;;
        *)
            printf '\033[1;31m[proclip]\033[0m Unknown option: %s\n' "$arg" >&2
            exit 1
            ;;
    esac
done

info()  { printf '\033[1;34m[proclip]\033[0m %s\n' "$*"; }
warn()  { printf '\033[1;33m[proclip]\033[0m %s\n' "$*"; }
error() { printf '\033[1;31m[proclip]\033[0m %s\n' "$*" >&2; }

install_gnome_extension() {
    if [ ! -d "$GNOME_EXT_SRC" ]; then
        warn "GNOME extension source directory not found at $GNOME_EXT_SRC"
        return 1
    fi

    info "Installing ProClip GNOME Shell extension to $GNOME_EXT_DEST..."
    mkdir -p "$GNOME_EXT_DEST/schemas"
    cp "$GNOME_EXT_SRC/metadata.json" \
       "$GNOME_EXT_SRC/extension.js" \
       "$GNOME_EXT_SRC/prefs.js" \
       "$GNOME_EXT_SRC/stylesheet.css" \
       "$GNOME_EXT_DEST/"
    cp "$GNOME_EXT_SRC/schemas/"*.gschema.xml "$GNOME_EXT_DEST/schemas/"

    if command -v glib-compile-schemas >/dev/null 2>&1; then
        glib-compile-schemas "$GNOME_EXT_DEST/schemas"
    elif command -v gnome-extensions >/dev/null 2>&1 && [ -f "$REPO_DIR/contrib/gnome-extension/${GNOME_EXT_UUID}.shell-extension.zip" ]; then
        gnome-extensions install --force "$REPO_DIR/contrib/gnome-extension/${GNOME_EXT_UUID}.shell-extension.zip" >/dev/null 2>&1 || true
    else
        warn "glib-compile-schemas not found; install glib2 development tools so GNOME extension settings work."
    fi

    if command -v gnome-extensions >/dev/null 2>&1; then
        gnome-extensions enable "$GNOME_EXT_UUID" >/dev/null 2>&1 || true
    fi

    info "GNOME extension installed to $GNOME_EXT_DEST (ready for Extension Manager)."
    warn "GNOME shortcuts start unbound (per GNOME Extensions guidelines). Set Super+V / Super+Shift+V in Extension Manager -> ProClip -> Settings -> Shortcuts."
    warn "If assigning Super+V, disable GNOME's built-in 'Show the notification list' shortcut in Settings -> Keyboard (or run: gsettings set org.gnome.shell.keybindings toggle-message-tray '[]')."
    warn "If this is a first-time install on GNOME Wayland, log out and log back in for Extension Manager / GNOME Shell to load it."
}

if [ "$GNOME_EXT_ONLY" -eq 1 ]; then
    install_gnome_extension
    exit 0
fi

if ! command -v cargo >/dev/null 2>&1; then
    error "cargo is not installed. Please install Rust & Cargo first (https://rustup.rs or your distro package manager)."
    exit 1
fi

if ! command -v wl-paste >/dev/null 2>&1 || ! command -v wl-copy >/dev/null 2>&1; then
    warn "wl-clipboard (wl-paste / wl-copy) not found. Install it for Wayland clipboard support:"
    warn "  Fedora:        sudo dnf install wl-clipboard"
    warn "  Arch:          sudo pacman -S wl-clipboard"
    warn "  Ubuntu/Debian: sudo apt install wl-clipboard"
fi

info "Running tests..."
(cd "$REPO_DIR" && cargo test --workspace)

info "Building release binaries..."
(cd "$REPO_DIR" && cargo build --release)

mkdir -p "$BIN_DIR"

# Stop running daemon before replacing binary
if command -v systemctl >/dev/null 2>&1 && systemctl --user is-active --quiet proclipd.service 2>/dev/null; then
    info "Stopping running proclipd.service..."
    systemctl --user stop proclipd.service
fi

info "Installing binaries to $BIN_DIR..."
install -m 755 "$REPO_DIR/target/release/proclip" "$BIN_DIR/proclip"
install -m 755 "$REPO_DIR/target/release/proclipd" "$BIN_DIR/proclipd"

# Install optional GTK4 GUI (LayerShell on wlroots, standard GTK4 window on GNOME/other Wayland)
if python3 -c "import gi; gi.require_version('Gtk', '4.0')" 2>/dev/null; then
    info "GTK4 Python bindings detected; installing proclip-ui to $BIN_DIR/proclip-ui..."
    install -m 755 "$REPO_DIR/contrib/gui/proclip-ui.py" "$BIN_DIR/proclip-ui"
else
    warn "GTK4 Python bindings not found; skipping proclip-ui (GNOME extension, CLI & Rofi/Walker still work)."
fi

# Install systemd user services
if command -v systemctl >/dev/null 2>&1; then
    mkdir -p "$SYSTEMD_DIR"
    cp "$REPO_DIR/contrib/proclipd.service" "$SYSTEMD_DIR/proclipd.service"
    if [ -x "$BIN_DIR/proclip-ui" ]; then
        cp "$REPO_DIR/contrib/proclip-ui.service" "$SYSTEMD_DIR/proclip-ui.service"
    fi
    systemctl --user daemon-reload
    systemctl --user reenable proclipd.service >/dev/null 2>&1 || systemctl --user enable proclipd.service
    systemctl --user restart proclipd.service || systemctl --user start proclipd.service
    info "proclipd.service enabled and started."
    if [ -f "$SYSTEMD_DIR/proclip-ui.service" ]; then
        systemctl --user reenable proclip-ui.service >/dev/null 2>&1 || systemctl --user enable proclip-ui.service >/dev/null 2>&1 || true
        if systemctl --user is-active --quiet proclip-ui.service 2>/dev/null; then
            systemctl --user restart proclip-ui.service
        elif [ -n "${WAYLAND_DISPLAY:-}" ] || compgen -G "${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/wayland-[0-9]*" >/dev/null; then
            systemctl --user start proclip-ui.service || true
        fi
        info "proclip-ui.service configured for instant popup toggles."
    fi
fi

# Auto-detect GNOME if --gnome was not explicitly passed
if [ "$INSTALL_GNOME" -eq 0 ]; then
    if command -v gnome-shell >/dev/null 2>&1 || command -v gnome-extensions >/dev/null 2>&1 || [[ "${XDG_CURRENT_DESKTOP:-}" == *GNOME* ]]; then
        INSTALL_GNOME=1
    fi
fi

if [ "$INSTALL_GNOME" -eq 1 ]; then
    install_gnome_extension
fi

# Install Walker/Elephant menus if Elephant is configured
if [ -d "$ELEPHANT_DIR" ]; then
    cp "$REPO_DIR/contrib/elephant/proclip.lua" "$ELEPHANT_DIR/"
    cp "$REPO_DIR/contrib/elephant/proclip_pinned.lua" "$ELEPHANT_DIR/"
    info "Updated Elephant menus in $ELEPHANT_DIR."
fi

echo ""
info "ProClip installed successfully!"
if [[ ":$PATH:" != *":$BIN_DIR:"* ]]; then
    warn "Make sure $BIN_DIR is in your PATH (e.g. export PATH=\"\$HOME/.local/bin:\$PATH\")."
fi
info "Quick check: proclip status"
info "See use.md for GUI shortcuts, text expansions (;email), and CLI usage."

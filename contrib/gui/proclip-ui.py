#!/usr/bin/env python3
"""
ProClip GTK4 + LayerShell GUI frontend.
Talks directly to proclipd over the Unix domain socket for sub-millisecond queries.

Features:
- Instant pop-in / pop-out (resident `--service` mode eliminates Python/GTK4 cold-start).
- Gtk.ListView + Gio.ListStore row recycling + cached Gdk.Texture thumbnails.
- Latest-first ordering (no alphabetical reordering).
- Expand mode (`Key | Value`) + inline `;` search (`⚡ Auto-Paste`); normal/pinned copy only.
- Click outside closes without disturbing external clicks.
"""

import os
import socket
import sys


def _runtime_dir() -> str:
    return os.environ.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}"


def ui_socket_path() -> str:
    return os.path.join(_runtime_dir(), "proclip-ui.sock")


def _try_trigger_service() -> bool:
    """Fast-path: toggle resident `--service` before importing gi/GTK4."""
    if len(sys.argv) > 1 and "--service" in sys.argv:
        return False
    sock_file = ui_socket_path()
    if not os.path.exists(sock_file):
        return False
    cmd = "toggle:pinned\n" if "--permanent" in sys.argv else "toggle:history\n"
    try:
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as s:
            s.settimeout(0.25)
            s.connect(sock_file)
            s.sendall(cmd.encode("utf-8"))
        return True
    except OSError:
        return False


if __name__ == "__main__" and _try_trigger_service():
    raise SystemExit(0)

import argparse  # noqa: E402
import json  # noqa: E402
import re  # noqa: E402
import signal  # noqa: E402
import subprocess  # noqa: E402
import threading  # noqa: E402
import time  # noqa: E402

import gi  # noqa: E402

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
from gi.repository import Gdk, Gio, GLib, GObject, Gtk  # noqa: E402

try:
    gi.require_version("Gtk4LayerShell", "1.0")
    from gi.repository import Gtk4LayerShell  # type: ignore  # noqa: E402
except (ImportError, ValueError):
    Gtk4LayerShell = None  # type: ignore[assignment]


def socket_path() -> str:
    return os.environ.get("PROCLIP_SOCKET_PATH") or os.path.join(
        _runtime_dir(), "proclip.sock"
    )


def pid_file_path() -> str:
    return os.path.join(_runtime_dir(), "proclip-ui.pid")


def toggle_existing_instance() -> bool:
    """If another standalone proclip-ui is already open, kill it and return True."""
    pid_path = pid_file_path()
    if os.path.exists(pid_path):
        try:
            with open(pid_path, "r", encoding="utf-8") as f:
                old_pid = int(f.read().strip())
            if old_pid != os.getpid():
                os.kill(old_pid, signal.SIGTERM)
                try:
                    os.remove(pid_path)
                except OSError:
                    pass
                return True
        except (ValueError, ProcessLookupError, PermissionError, OSError):
            try:
                os.remove(pid_path)
            except OSError:
                pass
    with open(pid_path, "w", encoding="utf-8") as f:
        f.write(str(os.getpid()))
    return False


def cleanup_pid_file() -> None:
    pid_path = pid_file_path()
    try:
        if os.path.exists(pid_path):
            with open(pid_path, "r", encoding="utf-8") as f:
                if f.read().strip() == str(os.getpid()):
                    os.remove(pid_path)
    except OSError:
        pass


def cleanup_ui_socket() -> None:
    try:
        os.remove(ui_socket_path())
    except OSError:
        pass


def ipc_call(payload: dict) -> dict:
    sock_path = socket_path()
    if os.path.exists(sock_path):
        try:
            with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as s:
                s.settimeout(3.0)
                s.connect(sock_path)
                s.sendall((json.dumps(payload) + "\n").encode("utf-8"))
                chunks = []
                while True:
                    data = s.recv(65536)
                    if not data:
                        break
                    chunks.append(data)
                    if b"\n" in data:
                        break
                line = b"".join(chunks).decode("utf-8").strip()
                if line:
                    return json.loads(line)
        except OSError:
            pass
    return {"type": "error", "message": "daemon socket unavailable"}


def cli_fallback(args: list[str]) -> str:
    proclip_bin = os.path.expanduser("~/.local/bin/proclip")
    if not os.path.exists(proclip_bin):
        proclip_bin = "proclip"
    res = subprocess.run([proclip_bin, *args], capture_output=True, text=True, check=False)
    return res.stdout


def fetch_entries(query: str, permanent_only: bool) -> list[dict]:
    results: list[dict] = []
    if query.strip().startswith(";"):
        exp_resp = ipc_call({"cmd": "expand_list", "only_enabled": True})
        if exp_resp.get("type") == "expansions":
            exps = exp_resp.get("expansions", [])
        else:
            exp_out = cli_fallback(["--format", "json", "expand", "list"])
            try:
                exps = json.loads(exp_out) if exp_out.strip() else []
            except json.JSONDecodeError:
                exps = []
        q_lower = query.strip().lower()
        for exp in exps:
            if exp["trigger"].lower().startswith(q_lower):
                results.append(
                    {
                        "id": -1,
                        "is_expansion": True,
                        "trigger": exp["trigger"],
                        "preview": f"{exp['trigger']}  →  {exp['replacement']}",
                        "text_content": exp["replacement"],
                        "mime_type": "text/plain;charset=utf-8",
                        "byte_size": len(exp["replacement"].encode("utf-8")),
                        "last_used_at": exp.get("updated_at", 0),
                        "is_pinned": True,
                        "kind": "text",
                    }
                )

    pinned_filter = True if permanent_only else None
    if query.strip():
        req = {
            "cmd": "search",
            "query": query.strip(),
            "pinned": pinned_filter,
            "kind": None,
            "limit": 100,
            "full": False,
        }
    else:
        req = {
            "cmd": "list",
            "pinned": pinned_filter,
            "kind": None,
            "limit": 50,
            "offset": 0,
            "full": False,
        }

    resp = ipc_call(req)
    if resp.get("type") in ("summaries", "full_entries"):
        return results + resp.get("entries", [])

    # Fallback to CLI
    cli_args = ["--format", "json"]
    if query.strip():
        cli_args += ["search", query.strip(), "--limit", "100"]
        if permanent_only:
            cli_args.append("--permanent")
    elif permanent_only:
        cli_args += ["permanent", "--limit", "50"]
    else:
        cli_args += ["history", "--all", "--limit", "50"]
    out = cli_fallback(cli_args)
    try:
        return results + (json.loads(out) if out.strip() else [])
    except json.JSONDecodeError:
        return results


def fetch_full_entry(entry_id: int) -> dict | None:
    if entry_id <= 0:
        return None
    resp = ipc_call({"cmd": "get", "id": entry_id})
    if resp.get("type") == "entry":
        return resp.get("entry")
    out = cli_fallback(["--format", "json", "show", str(entry_id)])
    try:
        return json.loads(out) if out.strip() else None
    except json.JSONDecodeError:
        return None


def format_relative_time(ms: int) -> str:
    diff = max(0, int(time.time()) - (ms // 1000))
    if diff < 60:
        return f"{diff}s ago"
    if diff < 3600:
        return f"{diff // 60}m ago"
    if diff < 86400:
        return f"{diff // 3600}h ago"
    return f"{diff // 86400}d ago"


def load_border_color() -> str:
    """Read only the accent border color from ML4W/Walker system colors."""
    border = "#7e9cd8"
    css_path = os.path.expanduser("~/.config/walker/colors.css")
    if os.path.exists(css_path):
        try:
            with open(css_path, "r", encoding="utf-8") as f:
                content = f.read()
            m = re.search(r"@define-color\s+primary\s+([^;]+);", content)
            if m:
                border = m.group(1).strip()
        except OSError:
            pass
    return border


class ClipRowItem(GObject.Object):
    """Lightweight GObject wrapper stored inside Gio.ListStore for Gtk.ListView."""

    def __init__(self, data: dict, index: int):
        super().__init__()
        self.data = data
        self.index = index


class ProClipWindow(Gtk.ApplicationWindow):
    def __init__(self, app: Gtk.Application, permanent_only: bool, service_mode: bool = False):
        super().__init__(application=app, title="ProClip")
        self.service_mode = service_mode
        self.permanent_only = permanent_only
        self.view_mode = "pinned" if permanent_only else "history"
        self.entries: list[dict] = []
        self.expansions: list[dict] = []
        self.entry_cache: dict[int, dict] = {}
        self.thumb_cache: dict[str, Gdk.Texture] = {}
        self.selected_entry: dict | None = None
        self.selected_expansion: dict | None = None
        self.search_timeout_id: int | None = None
        self._handoff_timer_id: int | None = None
        self._arm_timer_id: int | None = None
        self._paste_timer_id: int | None = None

        self.uses_layer_shell = bool(Gtk4LayerShell is not None and Gtk4LayerShell.is_supported())
        self._was_focused = False
        self._handoff_done = False
        self._close_on_blur = not self.uses_layer_shell

        if self.uses_layer_shell:
            Gtk4LayerShell.init_for_window(self)
            Gtk4LayerShell.set_namespace(self, "proclip")
            Gtk4LayerShell.set_layer(self, Gtk4LayerShell.Layer.OVERLAY)
            Gtk4LayerShell.set_keyboard_mode(self, Gtk4LayerShell.KeyboardMode.EXCLUSIVE)
        else:
            self.set_decorated(False)

        # === Window Size (adjust popup width and height here) ===
        self.set_default_size(860, 520)
        self.set_resizable(False)
        self.apply_css()

        # Root container
        root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
        root.add_css_class("proclip-root")
        self.set_child(root)

        # Header: Mode Tabs + Search / Expand status
        header = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        root.append(header)

        self.btn_history = Gtk.Button(label="📋 History")
        self.btn_history.add_css_class("tab-button")
        self.btn_history.connect("clicked", lambda _b: self.switch_mode("history"))
        header.append(self.btn_history)

        self.btn_pinned = Gtk.Button(label="📌 Pinned")
        self.btn_pinned.add_css_class("tab-button")
        self.btn_pinned.connect("clicked", lambda _b: self.switch_mode("pinned"))
        header.append(self.btn_pinned)

        self.btn_expand = Gtk.Button(label="⌨️ Expand")
        self.btn_expand.add_css_class("tab-button")
        self.btn_expand.connect("clicked", lambda _b: self.switch_mode("expand"))
        header.append(self.btn_expand)

        self.search_entry = Gtk.SearchEntry()
        self.search_entry.set_hexpand(True)
        self.search_entry.add_css_class("search-input")
        self.search_entry.connect("search-changed", self.on_search_changed)
        header.append(self.search_entry)

        self.exp_status_label = Gtk.Label(
            label="Add ;trigger | value pairs (Enter / DblClick auto-pastes)"
        )
        self.exp_status_label.set_xalign(0.0)
        self.exp_status_label.set_hexpand(True)
        self.exp_status_label.add_css_class("preview-meta")
        self.exp_status_label.set_visible(False)
        header.append(self.exp_status_label)

        # Body stack: "main" (History/Pinned split) vs "expand" (Key|Value editor + list)
        self.body_stack = Gtk.Stack()
        self.body_stack.set_vexpand(True)
        self.body_stack.set_hexpand(True)
        root.append(self.body_stack)

        # Main split: List (left) + Preview (right)
        paned = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        paned.set_vexpand(True)
        self.body_stack.add_named(paned, "main")

        # === List Pane Width (Gtk.ListView recycles row widgets) ===
        self.list_scroll = Gtk.ScrolledWindow()
        self.list_scroll.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
        self.list_scroll.set_size_request(380, -1)
        self.list_scroll.set_vexpand(True)
        self.list_scroll.add_css_class("list-scroll")
        paned.append(self.list_scroll)

        self.list_store = Gio.ListStore.new(ClipRowItem)
        self.selection_model = Gtk.SingleSelection.new(self.list_store)
        self.selection_model.set_autoselect(True)
        self.selection_model.connect("selection-changed", self.on_listview_selection_changed)

        entry_factory = Gtk.SignalListItemFactory()
        entry_factory.connect("setup", self._setup_entry_row)
        entry_factory.connect("bind", self._bind_entry_row)

        self.listview = Gtk.ListView.new(self.selection_model, entry_factory)
        self.listview.set_single_click_activate(False)
        self.listview.add_css_class("entry-list")
        self.listview.connect("activate", self.on_listview_activate)
        self.list_scroll.set_child(self.listview)

        # Right: preview card with pin icon button
        preview_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        preview_box.set_hexpand(True)
        preview_box.set_vexpand(True)
        preview_box.add_css_class("preview-pane")
        paned.append(preview_box)

        preview_header = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        preview_box.append(preview_header)

        self.preview_meta = Gtk.Label(label="No entry selected")
        self.preview_meta.set_xalign(0.0)
        self.preview_meta.set_hexpand(True)
        self.preview_meta.add_css_class("preview-meta")
        preview_header.append(self.preview_meta)

        self.pin_button = Gtk.Button()
        pin_btn_box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=6)
        pin_icon = Gtk.Image.new_from_icon_name("view-pin-symbolic")
        self.pin_label = Gtk.Label(label="Pin")
        pin_btn_box.append(pin_icon)
        pin_btn_box.append(self.pin_label)
        self.pin_button.set_child(pin_btn_box)
        self.pin_button.set_tooltip_text("Pin / Unpin entry (Ctrl+P)")
        self.pin_button.add_css_class("pin-button")
        self.pin_button.set_sensitive(False)
        self.pin_button.connect("clicked", self.on_pin_clicked)
        preview_header.append(self.pin_button)

        self.preview_stack = Gtk.Stack()
        self.preview_stack.set_vexpand(True)
        self.preview_stack.set_hexpand(True)
        preview_box.append(self.preview_stack)

        text_scroll = Gtk.ScrolledWindow()
        text_scroll.set_vexpand(True)
        text_scroll.set_hexpand(True)
        self.preview_text = Gtk.TextView()
        self.preview_text.set_editable(False)
        self.preview_text.set_cursor_visible(False)
        self.preview_text.set_wrap_mode(Gtk.WrapMode.WORD_CHAR)
        self.preview_text.add_css_class("preview-text")
        text_scroll.set_child(self.preview_text)
        self.preview_stack.add_named(text_scroll, "text")

        self.preview_image = Gtk.Picture()
        self.preview_image.set_can_shrink(True)
        self.preview_image.set_content_fit(Gtk.ContentFit.CONTAIN)
        self.preview_stack.add_named(self.preview_image, "image")

        # Expand mode page: Key | Value + Add button + ListView
        expand_page = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
        expand_page.set_vexpand(True)
        expand_page.set_hexpand(True)
        self.body_stack.add_named(expand_page, "expand")

        exp_top = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        exp_top.add_css_class("preview-pane")
        expand_page.append(exp_top)

        self.exp_key_entry = Gtk.Entry()
        self.exp_key_entry.set_placeholder_text("Key (e.g. ;gmail)")
        self.exp_key_entry.set_size_request(210, -1)
        self.exp_key_entry.add_css_class("search-input")
        self.exp_key_entry.connect("activate", self.on_exp_key_activate)
        exp_top.append(self.exp_key_entry)

        pipe_lbl = Gtk.Label(label="|")
        pipe_lbl.add_css_class("preview-meta")
        exp_top.append(pipe_lbl)

        self.exp_val_entry = Gtk.Entry()
        self.exp_val_entry.set_placeholder_text("Value (e.g. example@gmail.com)")
        self.exp_val_entry.set_hexpand(True)
        self.exp_val_entry.add_css_class("search-input")
        self.exp_val_entry.connect("activate", lambda _e: self.add_expansion())
        exp_top.append(self.exp_val_entry)

        exp_add_btn = Gtk.Button(label="+ Add")
        exp_add_btn.add_css_class("tab-button")
        exp_add_btn.add_css_class("active")
        exp_add_btn.connect("clicked", lambda _b: self.add_expansion())
        exp_top.append(exp_add_btn)

        exp_scroll = Gtk.ScrolledWindow()
        exp_scroll.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
        exp_scroll.set_vexpand(True)
        exp_scroll.add_css_class("preview-pane")
        expand_page.append(exp_scroll)

        self.exp_store = Gio.ListStore.new(ClipRowItem)
        self.exp_selection = Gtk.SingleSelection.new(self.exp_store)
        self.exp_selection.set_autoselect(True)
        self.exp_selection.connect("selection-changed", self.on_exp_selection_changed)

        exp_factory = Gtk.SignalListItemFactory()
        exp_factory.connect("setup", self._setup_exp_row)
        exp_factory.connect("bind", self._bind_exp_row)

        self.exp_listview = Gtk.ListView.new(self.exp_selection, exp_factory)
        self.exp_listview.set_single_click_activate(False)
        self.exp_listview.add_css_class("entry-list")
        self.exp_listview.connect("activate", self.on_exp_listview_activate)
        exp_scroll.set_child(self.exp_listview)

        # Footer hint
        self.footer_hint = Gtk.Label()
        self.footer_hint.add_css_class("footer-hint")
        root.append(self.footer_hint)

        # Global key controller (CAPTURE phase so Enter / Up / Down work even in SearchEntry)
        key_ctrl = Gtk.EventControllerKey()
        key_ctrl.set_propagation_phase(Gtk.PropagationPhase.CAPTURE)
        key_ctrl.connect("key-pressed", self.on_key_pressed)
        self.add_controller(key_ctrl)

        # Close cleanly when clicking outside without disturbing the click
        self.focus_ctrl = Gtk.EventControllerFocus()
        self.focus_ctrl.connect("enter", self.on_window_focus_enter)
        self.focus_ctrl.connect("leave", self.on_window_focus_leave)
        self.add_controller(self.focus_ctrl)
        self.connect("notify::is-active", self.on_active_changed)

        if service_mode:
            GLib.idle_add(self._prewarm_cache)
        else:
            self.switch_mode("pinned" if permanent_only else "history")

    def _prewarm_cache(self) -> bool:
        """Pre-populate initial history list and top thumbnails while hidden in --service mode."""
        if self.get_visible():
            return False
        self.switch_mode("history")
        for item in self.entries[:10]:
            tp = item.get("thumb_path")
            if tp:
                self._get_cached_texture(tp)
        return False

    def apply_css(self) -> None:
        # === Theme & Colors ===
        # System color (~/.config/walker/colors.css) is applied only to the outer border.
        border_color = load_border_color()
        surface = "#1f1f28"
        on_surface = "#dcd7ba"
        surface_container = "#2a2a37"
        inner_accent = "#7e9cd8"
        on_inner_accent = "#1f1f28"

        css = f"""
        window {{
            background: transparent;
        }}

        /* === Main Container & Outer Border === */
        .proclip-root {{
            background-color: {surface};
            color: {on_surface};
            border: 2px solid {border_color};
            border-radius: 16px;
            padding: 16px;
        }}

        /* === Mode Tabs (History / Pinned / Expand) === */
        button.tab-button {{
            background-image: none;
            box-shadow: none;
            background-color: #36394d;
            color: {on_surface};
            font-weight: bold;
            padding: 7px 14px;
            border-radius: 10px;
            border: 1px solid #4c506b;
        }}
        button.tab-button:hover {{
            background-color: #41455c;
            color: {on_surface};
        }}
        button.tab-button.active {{
            background-image: none;
            box-shadow: none;
            background-color: #101017;
            color: {on_surface};
            border: 2px solid #06060a;
        }}

        /* === Search & Text Inputs === */
        .search-input {{
            background-color: {surface_container};
            color: {on_surface};
            border: 1px solid alpha({inner_accent}, 0.5);
            border-radius: 10px;
            padding: 6px 10px;
        }}

        /* === History / Expand List Rows === */
        .list-scroll {{
            background: transparent;
        }}
        .entry-list {{
            background: transparent;
        }}
        .entry-list row {{
            border-radius: 10px;
            padding: 8px 10px;
            margin-bottom: 4px;
            color: {on_surface};
        }}
        .entry-list row:hover {{
            background-color: alpha({inner_accent}, 0.18);
        }}
        .entry-list row:selected {{
            background-color: {inner_accent};
            color: {on_inner_accent};
        }}
        .entry-subtext {{
            font-size: 11px;
            opacity: 0.7;
        }}

        /* === Preview Pane & Pin Button === */
        .preview-pane {{
            background-color: {surface_container};
            border-radius: 12px;
            padding: 12px;
        }}
        .preview-meta {{
            font-size: 12px;
            opacity: 0.8;
        }}
        .pin-button {{
            padding: 6px 10px;
            border-radius: 8px;
            background-color: alpha({inner_accent}, 0.18);
            color: {on_surface};
        }}
        .pin-button:hover {{
            background-color: alpha({inner_accent}, 0.35);
        }}
        .pin-button.pinned {{
            background-color: {inner_accent};
            color: {on_inner_accent};
        }}
        .preview-text {{
            background: transparent;
            color: {on_surface};
            font-family: monospace;
            font-size: 13px;
        }}

        /* === Footer Hint === */
        .footer-hint {{
            font-size: 11px;
            opacity: 0.6;
        }}
        """
        provider = Gtk.CssProvider()
        provider.load_from_data(css.encode("utf-8"))
        Gtk.StyleContext.add_provider_for_display(
            Gdk.Display.get_default(),
            provider,
            Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION,
        )

    def _get_cached_texture(self, path: str) -> Gdk.Texture | None:
        tex = self.thumb_cache.get(path)
        if tex is not None:
            return tex
        if not os.path.exists(path):
            return None
        try:
            tex = Gdk.Texture.new_from_filename(path)
            if len(self.thumb_cache) > 200:
                self.thumb_cache.clear()
            self.thumb_cache[path] = tex
            return tex
        except GLib.Error:
            return None

    def _setup_entry_row(self, _factory: Gtk.SignalListItemFactory, list_item: Gtk.ListItem) -> None:
        box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)

        img = Gtk.Image()
        img.set_pixel_size(28)
        img.set_visible(False)
        box.append(img)

        vbox = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
        vbox.set_hexpand(True)
        box.append(vbox)

        title = Gtk.Label()
        title.set_xalign(0.0)
        title.set_ellipsize(3)  # Pango.EllipsizeMode.END
        title.set_max_width_chars(42)
        vbox.append(title)

        sub = Gtk.Label()
        sub.set_xalign(0.0)
        sub.add_css_class("entry-subtext")
        vbox.append(sub)

        right_click = Gtk.GestureClick()
        right_click.set_button(3)
        right_click.connect("pressed", self.on_listview_right_click, list_item)
        box.add_controller(right_click)

        list_item._ui = (img, title, sub)  # type: ignore[attr-defined]
        list_item.set_child(box)

    def _bind_entry_row(self, _factory: Gtk.SignalListItemFactory, list_item: Gtk.ListItem) -> None:
        row_obj: ClipRowItem | None = list_item.get_item()
        if row_obj is None:
            return
        item = row_obj.data
        img, title, sub = list_item._ui  # type: ignore[attr-defined]

        thumb_path = item.get("thumb_path")
        tex = self._get_cached_texture(thumb_path) if thumb_path else None
        if tex is not None:
            img.set_from_paintable(tex)
            img.set_visible(True)
        else:
            img.set_visible(False)

        title.set_text(item.get("preview") or "")
        rel = format_relative_time(item.get("last_used_at", 0))
        if item.get("is_expansion"):
            sub.set_text(f"⚡ Auto-Paste · {item.get('trigger', '')}")
        elif item.get("is_pinned"):
            sub.set_text(f"📌 Pinned · {rel}")
        else:
            sub.set_text(rel)

    def _setup_exp_row(self, _factory: Gtk.SignalListItemFactory, list_item: Gtk.ListItem) -> None:
        lbl = Gtk.Label()
        lbl.set_xalign(0.0)
        lbl.set_ellipsize(3)

        rc = Gtk.GestureClick()
        rc.set_button(3)
        rc.connect("pressed", self.on_exp_listview_right_click, list_item)
        lbl.add_controller(rc)

        list_item._lbl = lbl  # type: ignore[attr-defined]
        list_item.set_child(lbl)

    def _bind_exp_row(self, _factory: Gtk.SignalListItemFactory, list_item: Gtk.ListItem) -> None:
        row_obj: ClipRowItem | None = list_item.get_item()
        if row_obj is None:
            return
        exp = row_obj.data
        rep = exp.get("replacement", "").replace("\r", " ").replace("\n", " ")
        list_item._lbl.set_text(f"{exp.get('trigger', '')}   |   {rep}")  # type: ignore[attr-defined]

    def refresh_entries(self, query: str, preserve_index: int = 0) -> None:
        self.entries = fetch_entries(query, self.permanent_only)
        items = [ClipRowItem(item, idx) for idx, item in enumerate(self.entries)]
        self.list_store.splice(0, self.list_store.get_n_items(), items)

        if self.entries:
            target = min(max(0, preserve_index), len(self.entries) - 1)
            self.selection_model.set_selected(target)
            if target == 0:
                self.list_scroll.get_vadjustment().set_value(0)
            self.listview.scroll_to(target, Gtk.ListScrollFlags.NONE, None)
            self.update_preview(self.entries[target])
        else:
            self.list_scroll.get_vadjustment().set_value(0)
            self.update_preview(None)

    def on_listview_selection_changed(
        self, model: Gtk.SingleSelection, _pos: int, _n_items: int
    ) -> None:
        obj: ClipRowItem | None = model.get_selected_item()
        self.update_preview(obj.data if obj else None)

    def on_listview_activate(self, _lv: Gtk.ListView, position: int) -> None:
        obj: ClipRowItem | None = self.list_store.get_item(position)
        if obj is not None:
            self.selected_entry = obj.data
            self.copy_and_close(obj.data["id"])

    def on_listview_right_click(
        self,
        gesture: Gtk.GestureClick,
        _n_press: int,
        _x: float,
        _y: float,
        list_item: Gtk.ListItem,
    ) -> None:
        gesture.set_state(Gtk.EventSequenceState.CLAIMED)
        obj: ClipRowItem | None = list_item.get_item()
        if obj is not None:
            if obj.data.get("is_expansion"):
                self.delete_expansion(obj.data["trigger"], obj.index)
                if self.view_mode != "expand":
                    self.refresh_entries(self.search_entry.get_text(), preserve_index=obj.index)
            else:
                self.delete_entry(obj.data["id"], obj.index)

    def update_preview(self, item: dict | None) -> None:
        self.selected_entry = item
        if item is None:
            self.preview_meta.set_text("No entries")
            self.pin_button.set_sensitive(False)
            self.pin_button.remove_css_class("pinned")
            self.preview_text.get_buffer().set_text("")
            self.preview_stack.set_visible_child_name("text")
            return

        is_exp = bool(item.get("is_expansion"))
        self.pin_button.set_sensitive(not is_exp)
        if not is_exp and item.get("is_pinned"):
            self.pin_button.add_css_class("pinned")
            self.pin_label.set_text("Pinned")
        else:
            self.pin_button.remove_css_class("pinned")
            self.pin_label.set_text("Pin")

        rel = format_relative_time(item.get("last_used_at", 0))
        mime = item.get("mime_type", "")
        size = item.get("byte_size", 0)
        self.preview_meta.set_text(f"{mime}  •  {size} B  •  {rel}")

        kind = item.get("kind")
        entry_id = item.get("id", -1)
        resolved = item
        if entry_id > 0 and item.get("text_content") is None and item.get("blob_path") is None:
            cached = self.entry_cache.get(entry_id)
            if cached is None:
                cached = fetch_full_entry(entry_id)
                if cached is not None:
                    self.entry_cache[entry_id] = cached
            if cached is not None:
                resolved = cached

        if kind in ("image", "gif") and resolved.get("blob_path") and os.path.exists(resolved["blob_path"]):
            self.preview_image.set_file(Gio.File.new_for_path(resolved["blob_path"]))
            self.preview_stack.set_visible_child_name("image")
        else:
            full_text = resolved.get("text_content") or item.get("preview") or ""
            self.preview_text.get_buffer().set_text(full_text)
            self.preview_stack.set_visible_child_name("text")

    def on_search_changed(self, entry: Gtk.SearchEntry) -> None:
        if self.search_timeout_id is not None:
            GLib.source_remove(self.search_timeout_id)
        query = entry.get_text()
        self.search_timeout_id = GLib.timeout_add(
            40, lambda: self._run_debounced_search(query)
        )

    def _run_debounced_search(self, query: str) -> bool:
        self.search_timeout_id = None
        self.refresh_entries(query)
        return False

    def on_pin_clicked(self, _btn: Gtk.Button) -> None:
        self.toggle_pin_selected()

    def toggle_pin_selected(self) -> None:
        if not self.selected_entry or self.selected_entry.get("is_expansion"):
            return
        entry_id = self.selected_entry["id"]
        is_pinned = self.selected_entry.get("is_pinned", False)
        pos = self.selection_model.get_selected()
        idx = 0 if pos == Gtk.INVALID_LIST_POSITION else pos

        cmd = "unpin" if is_pinned else "pin"
        resp = ipc_call({"cmd": cmd, "id": entry_id})
        if resp.get("type") == "error":
            cli_fallback([cmd, str(entry_id)])

        self.refresh_entries(self.search_entry.get_text(), preserve_index=idx)

    def delete_entry(self, entry_id: int, preserve_index: int) -> None:
        self.entry_cache.pop(entry_id, None)
        resp = ipc_call({"cmd": "delete", "id": entry_id})
        if resp.get("type") == "error":
            cli_fallback(["delete", str(entry_id)])
        self.refresh_entries(self.search_entry.get_text(), preserve_index=preserve_index)

    def _cancel_blur_timers(self) -> None:
        if self._handoff_timer_id is not None:
            GLib.source_remove(self._handoff_timer_id)
            self._handoff_timer_id = None
        if self._arm_timer_id is not None:
            GLib.source_remove(self._arm_timer_id)
            self._arm_timer_id = None

    def _cancel_paste_timer(self) -> None:
        if self._paste_timer_id is not None:
            GLib.source_remove(self._paste_timer_id)
            self._paste_timer_id = None

    def _flush_pending_search(self) -> None:
        if self.search_timeout_id is not None:
            GLib.source_remove(self.search_timeout_id)
            self.search_timeout_id = None
            self.refresh_entries(self.search_entry.get_text())

    def on_window_focus_enter(self, _ctrl: Gtk.EventControllerFocus) -> None:
        self._mark_focused()

    def on_window_focus_leave(self, _ctrl: Gtk.EventControllerFocus) -> None:
        if self._close_on_blur and self._was_focused:
            GLib.idle_add(self._check_blur_close)

    def on_active_changed(self, _win: Gtk.Window, _pspec) -> None:
        if self.is_active():
            self._mark_focused()
        elif self._close_on_blur and self._was_focused:
            GLib.idle_add(self._check_blur_close)

    def _check_blur_close(self) -> bool:
        if self._close_on_blur and self._was_focused:
            if not self.is_active() and not self.focus_ctrl.contains_focus():
                self.close_cleanly()
        return False

    def _mark_focused(self) -> None:
        self._was_focused = True
        if self.uses_layer_shell and not self._handoff_done:
            self._handoff_done = True
            self._handoff_timer_id = GLib.timeout_add(60, self._handoff_to_on_demand)

    def _handoff_to_on_demand(self) -> bool:
        self._handoff_timer_id = None
        if self.uses_layer_shell:
            Gtk4LayerShell.set_keyboard_mode(self, Gtk4LayerShell.KeyboardMode.ON_DEMAND)
        self._arm_timer_id = GLib.timeout_add(50, self._arm_close_on_blur)
        return False

    def _arm_close_on_blur(self) -> bool:
        self._arm_timer_id = None
        still_focused = self.is_active() or self.focus_ctrl.contains_focus()
        if still_focused:
            self._close_on_blur = True
        elif self.uses_layer_shell:
            Gtk4LayerShell.set_keyboard_mode(self, Gtk4LayerShell.KeyboardMode.EXCLUSIVE)
        return False

    def handle_service_command(self, cmd: str) -> bool:
        if cmd == "quit":
            self._cancel_paste_timer()
            cleanup_ui_socket()
            app = self.get_application()
            if app is not None:
                app.quit()
            return False

        want_mode = "pinned" if cmd == "toggle:pinned" else "history"
        if self.get_visible() and self.view_mode == want_mode:
            self.close_cleanly()
            return False

        self._cancel_paste_timer()
        self._cancel_blur_timers()
        self._was_focused = False
        self._handoff_done = False
        self._close_on_blur = not self.uses_layer_shell
        if self.uses_layer_shell:
            Gtk4LayerShell.set_keyboard_mode(self, Gtk4LayerShell.KeyboardMode.EXCLUSIVE)

        if self.search_entry.get_text():
            self.search_entry.set_text("")
        self.switch_mode(want_mode)
        self.present()
        self.search_entry.grab_focus()
        return False

    def close_cleanly(self) -> None:
        self._cancel_blur_timers()
        if self.search_timeout_id is not None:
            GLib.source_remove(self.search_timeout_id)
            self.search_timeout_id = None

        if self.service_mode:
            self._was_focused = False
            self._close_on_blur = False
            self.set_visible(False)
            return

        cleanup_pid_file()
        app = self.get_application()
        if app is not None:
            app.quit()

    def switch_mode(self, mode: str) -> None:
        self.view_mode = mode
        self.permanent_only = mode == "pinned"

        for btn, key in (
            (self.btn_history, "history"),
            (self.btn_pinned, "pinned"),
            (self.btn_expand, "expand"),
        ):
            if mode == key:
                btn.add_css_class("active")
            else:
                btn.remove_css_class("active")

        if mode == "expand":
            self.search_entry.set_visible(False)
            self.exp_status_label.set_visible(True)
            self.body_stack.set_visible_child_name("expand")
            self.footer_hint.set_text(
                "Enter / DblClick: Auto-Paste value   •   Right-click / Del: Remove   •   Ctrl+E: Expand   •   Esc: Close"
            )
            self.refresh_expansions()
            self.exp_key_entry.grab_focus()
        else:
            self.exp_status_label.set_visible(False)
            self.search_entry.set_visible(True)
            self.search_entry.set_placeholder_text(
                "Search pinned snippets... (Enter = Copy, Right-click = Delete, Ctrl+P = Pin)"
                if self.permanent_only
                else "Search clipboard... (Enter = Copy, Right-click = Delete, Ctrl+P = Pin)"
            )
            self.body_stack.set_visible_child_name("main")
            self.footer_hint.set_text(
                "Enter: Copy & Close (;key auto-pastes)   •   ↑/↓: Navigate   •   Ctrl+P: Pin   •   Ctrl+E: Expand   •   Esc: Close"
            )
            self.refresh_entries(self.search_entry.get_text())
            self.search_entry.grab_focus()

    def refresh_expansions(self, preserve_index: int = 0) -> None:
        resp = ipc_call({"cmd": "expand_list", "only_enabled": False})
        if resp.get("type") == "expansions":
            self.expansions = resp.get("expansions", [])
        else:
            out = cli_fallback(["--format", "json", "expand", "list", "--all"])
            try:
                self.expansions = json.loads(out) if out.strip() else []
            except json.JSONDecodeError:
                self.expansions = []

        items = [ClipRowItem(exp, idx) for idx, exp in enumerate(self.expansions)]
        self.exp_store.splice(0, self.exp_store.get_n_items(), items)

        if self.expansions:
            target = min(max(0, preserve_index), len(self.expansions) - 1)
            self.exp_selection.set_selected(target)
            self.selected_expansion = self.expansions[target]
        else:
            self.selected_expansion = None

    def on_exp_key_activate(self, _entry: Gtk.Entry) -> None:
        if not self.exp_val_entry.get_text().strip():
            self.exp_val_entry.grab_focus()
        else:
            self.add_expansion()

    def add_expansion(self) -> None:
        key = self.exp_key_entry.get_text().strip()
        val = self.exp_val_entry.get_text()
        if not key:
            self.exp_status_label.set_text("Please enter a Key (e.g. ;gmail)")
            self.exp_key_entry.grab_focus()
            return
        if not val.strip():
            self.exp_status_label.set_text("Please enter a Value")
            self.exp_val_entry.grab_focus()
            return

        resp = ipc_call({"cmd": "expand_add", "trigger": key, "replacement": val})
        if resp.get("type") == "error":
            cli_fallback(["expand", "add", key, val])

        self.exp_key_entry.set_text("")
        self.exp_val_entry.set_text("")
        self.exp_status_label.set_text(f"Saved '{key}' — Enter / Double-click to auto-paste")
        self.refresh_expansions(0)
        self.exp_key_entry.grab_focus()

    def delete_expansion(self, trigger: str, preserve_index: int) -> None:
        resp = ipc_call({"cmd": "expand_remove", "trigger": trigger})
        if resp.get("type") == "error":
            cli_fallback(["expand", "remove", trigger])
        self.exp_status_label.set_text(f"Removed '{trigger}'")
        self.refresh_expansions(preserve_index)

    def trigger_expansion_and_close(self, trigger: str) -> None:
        self._cancel_blur_timers()
        self._cancel_paste_timer()
        if self.search_timeout_id is not None:
            GLib.source_remove(self.search_timeout_id)
            self.search_timeout_id = None

        self._was_focused = False
        self._close_on_blur = False
        self.set_visible(False)
        ctx = GLib.MainContext.default()
        while ctx.pending():
            ctx.iteration(False)

        def _fire_expand() -> bool:
            self._paste_timer_id = None
            resp = ipc_call({"cmd": "expand_trigger", "trigger": trigger, "paste": True})
            if resp.get("type") == "error":
                cli_fallback(["--direct", "expand", "trigger", trigger, "--paste"])
            if not self.service_mode:
                cleanup_pid_file()
                app = self.get_application()
                if app is not None:
                    app.quit()
            return False

        self._paste_timer_id = GLib.timeout_add(60, _fire_expand)

    def on_exp_selection_changed(
        self, model: Gtk.SingleSelection, _pos: int, _n_items: int
    ) -> None:
        obj: ClipRowItem | None = model.get_selected_item()
        self.selected_expansion = obj.data if obj else None

    def on_exp_listview_activate(self, _lv: Gtk.ListView, position: int) -> None:
        obj: ClipRowItem | None = self.exp_store.get_item(position)
        if obj is not None:
            self.trigger_expansion_and_close(obj.data["trigger"])

    def on_exp_listview_right_click(
        self,
        gesture: Gtk.GestureClick,
        _n_press: int,
        _x: float,
        _y: float,
        list_item: Gtk.ListItem,
    ) -> None:
        gesture.set_state(Gtk.EventSequenceState.CLAIMED)
        obj: ClipRowItem | None = list_item.get_item()
        if obj is not None:
            self.delete_expansion(obj.data["trigger"], obj.index)

    def copy_and_close(self, entry_id: int) -> None:
        item = self.selected_entry
        if item and item.get("is_expansion"):
            self.trigger_expansion_and_close(item["trigger"])
            return
        resp = ipc_call({"cmd": "copy", "id": entry_id, "paste": False})
        if resp.get("type") == "error":
            cli_fallback(["--direct", "copy", str(entry_id)])
        self.close_cleanly()

    def move_selection(self, delta: int) -> None:
        total = self.list_store.get_n_items()
        if total <= 0:
            return
        cur = self.selection_model.get_selected()
        if cur == Gtk.INVALID_LIST_POSITION:
            cur = 0
        nxt = max(0, min(total - 1, cur + delta))
        self.selection_model.set_selected(nxt)
        self.listview.scroll_to(nxt, Gtk.ListScrollFlags.NONE, None)
        self.search_entry.grab_focus()
        self.search_entry.set_position(-1)

    def _move_exp_selection(self, delta: int) -> None:
        total = self.exp_store.get_n_items()
        if total <= 0:
            return
        cur = self.exp_selection.get_selected()
        if cur == Gtk.INVALID_LIST_POSITION:
            cur = 0
        nxt = max(0, min(total - 1, cur + delta))
        self.exp_selection.set_selected(nxt)
        self.exp_listview.scroll_to(nxt, Gtk.ListScrollFlags.NONE, None)

    def on_key_pressed(
        self,
        _ctrl: Gtk.EventControllerKey,
        keyval: int,
        _keycode: int,
        state: Gdk.ModifierType,
    ) -> bool:
        if keyval == Gdk.KEY_Escape:
            self.close_cleanly()
            return True

        ctrl_held = bool(state & Gdk.ModifierType.CONTROL_MASK)
        if ctrl_held and keyval in (Gdk.KEY_e, Gdk.KEY_E):
            self.switch_mode("expand")
            return True

        if self.view_mode == "expand":
            focus_w = self.get_focus()
            in_inputs = focus_w in (
                self.exp_key_entry,
                self.exp_val_entry,
                self.exp_key_entry.get_first_child(),
                self.exp_val_entry.get_first_child(),
            )
            if keyval == Gdk.KEY_Down:
                self._move_exp_selection(1)
                return True
            if keyval == Gdk.KEY_Up:
                self._move_exp_selection(-1)
                return True
            if keyval == Gdk.KEY_Delete and not in_inputs:
                if self.selected_expansion:
                    pos = self.exp_selection.get_selected()
                    idx = 0 if pos == Gtk.INVALID_LIST_POSITION else pos
                    self.delete_expansion(self.selected_expansion["trigger"], idx)
                return True
            if keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter) and not in_inputs:
                if self.selected_expansion:
                    self.trigger_expansion_and_close(self.selected_expansion["trigger"])
                return True
            return False

        if keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter):
            self._flush_pending_search()
            if self.selected_entry:
                self.copy_and_close(self.selected_entry["id"])
            return True

        if keyval == Gdk.KEY_Down:
            self._flush_pending_search()
            self.move_selection(1)
            return True

        if keyval == Gdk.KEY_Up:
            self._flush_pending_search()
            self.move_selection(-1)
            return True

        if keyval == Gdk.KEY_Delete:
            self._flush_pending_search()
            if self.selected_entry:
                pos = self.selection_model.get_selected()
                idx = 0 if pos == Gtk.INVALID_LIST_POSITION else pos
                if self.selected_entry.get("is_expansion"):
                    self.delete_expansion(self.selected_entry["trigger"], idx)
                    self.refresh_entries(self.search_entry.get_text(), preserve_index=idx)
                else:
                    self.delete_entry(self.selected_entry["id"], idx)
            return True

        if ctrl_held and keyval in (Gdk.KEY_p, Gdk.KEY_P):
            self._flush_pending_search()
            self.toggle_pin_selected()
            return True

        return False


def _is_ui_service_alive() -> bool:
    sock_file = ui_socket_path()
    if not os.path.exists(sock_file):
        return False
    try:
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as s:
            s.settimeout(0.25)
            s.connect(sock_file)
        return True
    except OSError:
        return False


def _start_ui_socket_server(win: ProClipWindow) -> bool:
    sock_file = ui_socket_path()
    if _is_ui_service_alive():
        return False
    cleanup_ui_socket()
    srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    srv.bind(sock_file)
    os.chmod(sock_file, 0o600)
    srv.listen(8)

    def serve() -> None:
        while True:
            try:
                conn, _ = srv.accept()
            except OSError:
                break
            with conn:
                try:
                    data = conn.recv(256).decode("utf-8", errors="replace").strip()
                except OSError:
                    data = ""
            if data:
                GLib.idle_add(win.handle_service_command, data)

    t = threading.Thread(target=serve, daemon=True)
    t.start()
    return True


def _ensure_wayland_display(timeout_secs: float = 25.0) -> bool:
    """Wait for Wayland socket and GTK display readiness after reboot."""
    runtime = _runtime_dir()
    deadline = time.monotonic() + timeout_secs
    found = False
    while True:
        disp = os.environ.get("WAYLAND_DISPLAY")
        if disp and os.path.exists(os.path.join(runtime, disp)):
            found = True
        elif os.environ.get("DISPLAY") and not disp:
            found = True
        else:
            try:
                for name in sorted(os.listdir(runtime)):
                    if re.fullmatch(r"wayland-\d+", name):
                        os.environ["WAYLAND_DISPLAY"] = name
                        found = True
                        break
            except OSError:
                pass
        if found:
            break
        if time.monotonic() >= deadline:
            return False
        time.sleep(0.25)

    # Socket can appear briefly before the compositor accepts GTK connections.
    gtk_deadline = min(deadline, time.monotonic() + 5.0)
    while not Gtk.init_check():
        if time.monotonic() >= gtk_deadline:
            return False
        time.sleep(0.2)
    return True


def main() -> int:
    parser = argparse.ArgumentParser(description="ProClip GTK4 LayerShell UI")
    parser.add_argument(
        "--permanent",
        action="store_true",
        help="Show only permanently pinned snippets (SUPER+SHIFT+V)",
    )
    parser.add_argument(
        "--service",
        action="store_true",
        help="Run resident in the background for zero cold-start toggles",
    )
    args, unknown = parser.parse_known_args()

    if not args.service and toggle_existing_instance():
        return 0

    owns_socket = False

    def _cleanup() -> None:
        if owns_socket:
            cleanup_ui_socket()
        cleanup_pid_file()

    if args.service:
        if _is_ui_service_alive():
            return 0
        if not _ensure_wayland_display():
            return 1
        signal.signal(signal.SIGTERM, lambda *_: (_cleanup(), sys.exit(0)))
        signal.signal(signal.SIGINT, lambda *_: (_cleanup(), sys.exit(0)))
        app = Gtk.Application(
            application_id="io.proclip.ui.service",
            flags=Gio.ApplicationFlags.NON_UNIQUE,
        )
    else:
        signal.signal(signal.SIGTERM, lambda *_: (_cleanup(), sys.exit(0)))
        signal.signal(signal.SIGINT, lambda *_: (_cleanup(), sys.exit(0)))
        app = Gtk.Application(
            application_id="io.proclip.ui",
            flags=Gio.ApplicationFlags.NON_UNIQUE,
        )

    def on_activate(gtk_app: Gtk.Application) -> None:
        nonlocal owns_socket
        if args.service:
            win = ProClipWindow(gtk_app, permanent_only=False, service_mode=True)
            if _start_ui_socket_server(win):
                owns_socket = True
                gtk_app.hold()
        else:
            win = ProClipWindow(gtk_app, permanent_only=args.permanent, service_mode=False)
            if _start_ui_socket_server(win):
                owns_socket = True
                win.service_mode = True
                gtk_app.hold()
                cleanup_pid_file()
            win.present()
            win.search_entry.grab_focus()

    app.connect("activate", on_activate)
    try:
        return app.run([sys.argv[0], *unknown])
    finally:
        _cleanup()


if __name__ == "__main__":
    raise SystemExit(main())

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import St from 'gi://St';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';

const IMAGE_MIMES = [
    'image/gif',
    'image/png',
    'image/jpeg',
    'image/jpg',
    'image/webp',
];

const TEXT_MIMES = [
    'text/plain;charset=utf-8',
    'text/plain',
    'UTF8_STRING',
    'STRING',
];

function getSocketPath() {
    return GLib.getenv('PROCLIP_SOCKET_PATH') ||
        GLib.build_filenamev([GLib.get_user_runtime_dir(), 'proclip.sock']);
}

function formatRelativeTime(ms) {
    if (!ms)
        return '';
    const diff = Math.max(0, Math.floor(Date.now() / 1000) - Math.floor(ms / 1000));
    if (diff < 60)
        return `${diff}s ago`;
    if (diff < 3600)
        return `${Math.floor(diff / 60)}m ago`;
    if (diff < 86400)
        return `${Math.floor(diff / 3600)}h ago`;
    return `${Math.floor(diff / 86400)}d ago`;
}

function ipcRequest(payload) {
    return new Promise(resolve => {
        const sockPath = getSocketPath();
        if (!GLib.file_test(sockPath, GLib.FileTest.EXISTS)) {
            resolve({type: 'error', message: 'proclipd socket not found'});
            return;
        }

        const client = new Gio.SocketClient();
        const addr = new Gio.UnixSocketAddress({path: sockPath});
        client.connect_async(addr, null, (_client, res) => {
            let conn;
            try {
                conn = client.connect_finish(res);
            } catch (e) {
                resolve({type: 'error', message: e.message});
                return;
            }

            try {
                const line = `${JSON.stringify(payload)}\n`;
                const out = conn.get_output_stream();
                out.write_all(new TextEncoder().encode(line), null);

                const dataIn = new Gio.DataInputStream({
                    base_stream: conn.get_input_stream(),
                });
                dataIn.read_line_async(GLib.PRIORITY_DEFAULT, null, (_stream, readRes) => {
                    try {
                        const [bytes] = dataIn.read_line_finish_utf8(readRes);
                        conn.close(null);
                        if (!bytes) {
                            resolve({type: 'error', message: 'empty response'});
                            return;
                        }
                        resolve(JSON.parse(bytes));
                    } catch (e) {
                        try {
                            conn.close(null);
                        } catch (_ignore) {
                        }
                        resolve({type: 'error', message: e.message});
                    }
                });
            } catch (e) {
                try {
                    conn.close(null);
                } catch (_ignore) {
                }
                resolve({type: 'error', message: e.message});
            }
        });
    });
}

const ProClipIndicator = GObject.registerClass(
class ProClipIndicator extends PanelMenu.Button {
    _init(extension) {
        super._init(0.0, 'ProClip');
        this._extension = extension;
        this._settings = extension.getSettings();
        this._viewMode = 'history';
        this._entries = [];
        this._expansions = [];
        this._selectedIndex = 0;
        this._searchTimeoutId = 0;
        this._pasteTimeoutId = 0;
        this._ignoreClipboardUntil = 0;
        this._virtualKeyboard = null;

        const icon = new St.Icon({
            icon_name: 'edit-paste-symbolic',
            style_class: 'system-status-icon',
        });
        this.add_child(icon);

        this._buildMenu();
        this._setupClipboardListener();

        this.menu.connect('open-state-changed', (_menu, isOpen) => {
            if (isOpen) {
                this._refreshCurrentView();
                GLib.idle_add(GLib.PRIORITY_DEFAULT, () => {
                    if (this._viewMode === 'expand')
                        this._expKeyEntry.grab_key_focus();
                    else
                        this._searchEntry.grab_key_focus();
                    return GLib.SOURCE_REMOVE;
                });
            }
        });
    }

    _buildMenu() {
        const containerItem = new PopupMenu.PopupBaseMenuItem({
            reactive: false,
            can_focus: false,
        });
        this.menu.addMenuItem(containerItem);

        const root = new St.BoxLayout({
            orientation: Clutter.Orientation.VERTICAL,
            style_class: 'proclip-popup-box',
        });
        containerItem.add_child(root);

        // Tabs row
        const tabsRow = new St.BoxLayout({
            style_class: 'proclip-tabs-row',
            x_expand: true,
        });
        root.add_child(tabsRow);

        this._btnHistory = new St.Button({
            label: 'History',
            style_class: 'proclip-tab-btn active',
        });
        this._btnHistory.connect('clicked', () => this.switchMode('history'));
        tabsRow.add_child(this._btnHistory);

        this._btnPinned = new St.Button({
            label: 'Pinned',
            style_class: 'proclip-tab-btn',
        });
        this._btnPinned.connect('clicked', () => this.switchMode('pinned'));
        tabsRow.add_child(this._btnPinned);

        this._btnExpand = new St.Button({
            label: 'Expand',
            style_class: 'proclip-tab-btn',
        });
        this._btnExpand.connect('clicked', () => this.switchMode('expand'));
        tabsRow.add_child(this._btnExpand);

        const spacer = new St.Widget({x_expand: true});
        tabsRow.add_child(spacer);

        const prefsBtn = new St.Button({
            style_class: 'proclip-icon-btn',
            child: new St.Icon({
                icon_name: 'emblem-system-symbolic',
                icon_size: 16,
            }),
        });
        prefsBtn.connect('clicked', () => {
            this.menu.close();
            this._extension.openPreferences();
        });
        tabsRow.add_child(prefsBtn);

        // Search box (History / Pinned)
        this._searchEntry = new St.Entry({
            hint_text: 'Search clipboard... (;key auto-pastes)',
            style_class: 'proclip-search-entry',
            can_focus: true,
            x_expand: true,
        });
        this._searchEntry.clutter_text.connect('text-changed', () => {
            if (this._searchTimeoutId) {
                GLib.source_remove(this._searchTimeoutId);
                this._searchTimeoutId = 0;
            }
            this._searchTimeoutId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 40, () => {
                this._searchTimeoutId = 0;
                this._refreshEntries();
                return GLib.SOURCE_REMOVE;
            });
        });
        this._searchEntry.clutter_text.connect('key-press-event', (_actor, event) => {
            const sym = event.get_key_symbol();
            if (sym === Clutter.KEY_Down) {
                this._moveSelection(1);
                return Clutter.EVENT_STOP;
            }
            if (sym === Clutter.KEY_Up) {
                this._moveSelection(-1);
                return Clutter.EVENT_STOP;
            }
            if (sym === Clutter.KEY_Return || sym === Clutter.KEY_KP_Enter) {
                if (this._entries.length > 0) {
                    const idx = Math.min(this._selectedIndex, this._entries.length - 1);
                    this._activateEntry(this._entries[idx]);
                }
                return Clutter.EVENT_STOP;
            }
            if (sym === Clutter.KEY_Escape) {
                this.menu.close();
                return Clutter.EVENT_STOP;
            }
            return Clutter.EVENT_PROPAGATE;
        });
        root.add_child(this._searchEntry);

        // Expand form (Expand tab)
        this._expandForm = new St.BoxLayout({
            style_class: 'proclip-expand-form',
            x_expand: true,
            visible: false,
        });
        root.add_child(this._expandForm);

        this._expKeyEntry = new St.Entry({
            hint_text: ';gmail',
            style_class: 'proclip-expand-key',
            can_focus: true,
        });
        this._expandForm.add_child(this._expKeyEntry);

        this._expValEntry = new St.Entry({
            hint_text: 'Replacement value',
            style_class: 'proclip-expand-val',
            can_focus: true,
            x_expand: true,
        });
        this._expValEntry.clutter_text.connect('activate', () => this._addExpansion());
        this._expandForm.add_child(this._expValEntry);

        const expAddBtn = new St.Button({
            label: '+ Add',
            style_class: 'proclip-tab-btn active',
        });
        expAddBtn.connect('clicked', () => this._addExpansion());
        this._expandForm.add_child(expAddBtn);

        // Scrollable list
        this._scrollView = new St.ScrollView({
            style_class: 'proclip-scroll',
            hscrollbar_policy: St.PolicyType.NEVER,
            vscrollbar_policy: St.PolicyType.AUTOMATIC,
            x_expand: true,
        });
        root.add_child(this._scrollView);

        this._listBox = new St.BoxLayout({
            orientation: Clutter.Orientation.VERTICAL,
            style_class: 'proclip-list',
            x_expand: true,
        });
        this._scrollView.set_child(this._listBox);

        this._footerHint = new St.Label({
            text: 'Enter: Copy & Close (;key auto-pastes) • Esc: Close',
            style_class: 'proclip-footer-hint',
        });
        root.add_child(this._footerHint);
    }

    switchMode(mode) {
        this._viewMode = mode;
        this._selectedIndex = 0;

        this._btnHistory.toggle_style_class('active', mode === 'history');
        this._btnPinned.toggle_style_class('active', mode === 'pinned');
        this._btnExpand.toggle_style_class('active', mode === 'expand');

        const isExpand = mode === 'expand';
        this._searchEntry.visible = !isExpand;
        this._expandForm.visible = isExpand;
        this._footerHint.text = isExpand
            ? 'Click: Auto-Paste snippet • Trash: Remove • Esc: Close'
            : 'Enter / Click: Copy & Close (;key auto-pastes) • Esc: Close';

        this._refreshCurrentView();
        if (this.menu.isOpen) {
            if (isExpand)
                this._expKeyEntry.grab_key_focus();
            else
                this._searchEntry.grab_key_focus();
        }
    }

    toggleMode(mode) {
        if (this.menu.isOpen && this._viewMode === mode) {
            this.menu.close();
            return;
        }
        this.switchMode(mode);
        if (!this.menu.isOpen)
            this.menu.open();
    }

    _refreshCurrentView() {
        if (this._viewMode === 'expand')
            this._refreshExpansions();
        else
            this._refreshEntries();
    }

    async _refreshEntries() {
        const query = this._searchEntry.get_text().trim();
        const pinnedFilter = this._viewMode === 'pinned' ? true : null;
        const maxItems = this._settings.get_int('max-items');

        let combined = [];
        if (query.startsWith(';')) {
            const expResp = await ipcRequest({cmd: 'expand_list', only_enabled: true});
            if (expResp.type === 'expansions') {
                const qLower = query.toLowerCase();
                for (const exp of expResp.expansions || []) {
                    if (exp.trigger.toLowerCase().startsWith(qLower)) {
                        combined.push({
                            id: -1,
                            is_expansion: true,
                            trigger: exp.trigger,
                            replacement: exp.replacement,
                            preview: `${exp.trigger}  →  ${exp.replacement}`,
                            last_used_at: exp.updated_at || 0,
                            is_pinned: true,
                        });
                    }
                }
            }
        }

        const req = query
            ? {
                cmd: 'search',
                query,
                pinned: pinnedFilter,
                kind: null,
                limit: maxItems,
                full: false,
            }
            : {
                cmd: 'list',
                pinned: pinnedFilter,
                kind: null,
                limit: maxItems,
                offset: 0,
                full: false,
            };

        const resp = await ipcRequest(req);
        if (resp.type === 'error') {
            this._renderMessage(
                'proclipd is not running.\nStart it with: systemctl --user start proclipd'
            );
            return;
        }

        this._entries = combined.concat(resp.entries || []);
        this._selectedIndex = 0;
        this._renderEntries();
    }

    async _refreshExpansions() {
        const resp = await ipcRequest({cmd: 'expand_list', only_enabled: false});
        if (resp.type === 'error') {
            this._renderMessage(
                'proclipd is not running.\nStart it with: systemctl --user start proclipd'
            );
            return;
        }
        this._expansions = resp.expansions || [];
        this._renderExpansions();
    }

    _renderMessage(msg) {
        this._listBox.destroy_all_children();
        this._listBox.add_child(new St.Label({
            text: msg,
            style_class: 'proclip-empty-label',
        }));
    }

    _moveSelection(delta) {
        if (this._entries.length === 0)
            return;
        this._selectedIndex = Math.max(
            0,
            Math.min(this._entries.length - 1, this._selectedIndex + delta)
        );
        const children = this._listBox.get_children();
        children.forEach((child, idx) => {
            child.toggle_style_class('selected', idx === this._selectedIndex);
        });
    }

    _renderEntries() {
        this._listBox.destroy_all_children();
        if (this._entries.length === 0) {
            this._renderMessage('No clipboard entries');
            return;
        }

        this._entries.forEach((item, idx) => {
            const row = new St.BoxLayout({
                style_class: idx === this._selectedIndex ? 'proclip-row selected' : 'proclip-row',
                x_expand: true,
                reactive: true,
            });

            if (item.thumb_path && GLib.file_test(item.thumb_path, GLib.FileTest.EXISTS)) {
                const gicon = new Gio.FileIcon({file: Gio.File.new_for_path(item.thumb_path)});
                row.add_child(new St.Icon({gicon, icon_size: 28}));
            }

            const textBtn = new St.Button({
                x_expand: true,
                x_align: Clutter.ActorAlign.START,
            });
            const vbox = new St.BoxLayout({
                orientation: Clutter.Orientation.VERTICAL,
                x_expand: true,
            });
            const title = new St.Label({
                text: (item.preview || '').replace(/\s+/g, ' ').slice(0, 72),
                style_class: 'proclip-row-title',
            });
            const rel = formatRelativeTime(item.last_used_at);
            const subText = item.is_expansion
                ? `⚡ Auto-Paste · ${item.trigger}`
                : item.is_pinned
                    ? `📌 Pinned · ${rel}`
                    : rel;
            const sub = new St.Label({
                text: subText,
                style_class: 'proclip-row-sub',
            });
            vbox.add_child(title);
            vbox.add_child(sub);
            textBtn.set_child(vbox);
            textBtn.connect('clicked', () => this._activateEntry(item));
            row.add_child(textBtn);

            if (!item.is_expansion) {
                const pinBtn = new St.Button({
                    style_class: item.is_pinned
                        ? 'proclip-row-action pinned'
                        : 'proclip-row-action',
                    child: new St.Icon({icon_name: 'view-pin-symbolic', icon_size: 14}),
                });
                pinBtn.connect('clicked', async () => {
                    await ipcRequest({
                        cmd: item.is_pinned ? 'unpin' : 'pin',
                        id: item.id,
                    });
                    this._refreshEntries();
                });
                row.add_child(pinBtn);

                const delBtn = new St.Button({
                    style_class: 'proclip-row-action',
                    child: new St.Icon({icon_name: 'user-trash-symbolic', icon_size: 14}),
                });
                delBtn.connect('clicked', async () => {
                    await ipcRequest({cmd: 'delete', id: item.id});
                    this._refreshEntries();
                });
                row.add_child(delBtn);
            }

            this._listBox.add_child(row);
        });
    }

    _renderExpansions() {
        this._listBox.destroy_all_children();
        if (this._expansions.length === 0) {
            this._renderMessage('No expansions yet. Add ;gmail above.');
            return;
        }

        for (const exp of this._expansions) {
            const row = new St.BoxLayout({
                style_class: 'proclip-row',
                x_expand: true,
                reactive: true,
            });

            const textBtn = new St.Button({
                x_expand: true,
                x_align: Clutter.ActorAlign.START,
            });
            const rep = (exp.replacement || '').replace(/\s+/g, ' ').slice(0, 64);
            textBtn.set_child(new St.Label({
                text: `${exp.trigger}   |   ${rep}`,
                style_class: 'proclip-row-title',
            }));
            textBtn.connect('clicked', () => this._activateExpansion(exp));
            row.add_child(textBtn);

            const delBtn = new St.Button({
                style_class: 'proclip-row-action',
                child: new St.Icon({icon_name: 'user-trash-symbolic', icon_size: 14}),
            });
            delBtn.connect('clicked', async () => {
                await ipcRequest({cmd: 'expand_remove', trigger: exp.trigger});
                this._refreshExpansions();
            });
            row.add_child(delBtn);

            this._listBox.add_child(row);
        }
    }

    async _addExpansion() {
        const trigger = this._expKeyEntry.get_text().trim();
        const replacement = this._expValEntry.get_text();
        if (!trigger || !replacement.trim())
            return;
        await ipcRequest({cmd: 'expand_add', trigger, replacement});
        this._expKeyEntry.set_text('');
        this._expValEntry.set_text('');
        this._refreshExpansions();
    }

    async _activateEntry(item) {
        if (item.is_expansion) {
            this._activateExpansion({trigger: item.trigger, replacement: item.replacement});
            return;
        }

        const resp = await ipcRequest({cmd: 'get', id: item.id});
        if (resp.type !== 'entry' || !resp.entry) {
            this.menu.close();
            return;
        }
        const entry = resp.entry;
        this._ignoreClipboardUntil = GLib.get_monotonic_time() + 1500000;

        const clipboard = St.Clipboard.get_default();
        if (entry.text_content !== null && entry.text_content !== undefined) {
            clipboard.set_text(St.ClipboardType.CLIPBOARD, entry.text_content);
        } else if (entry.blob_path && GLib.file_test(entry.blob_path, GLib.FileTest.EXISTS)) {
            const [ok, contents] = GLib.file_get_contents(entry.blob_path);
            if (ok) {
                clipboard.set_content(
                    St.ClipboardType.CLIPBOARD,
                    entry.mime_type || 'image/png',
                    new GLib.Bytes(contents)
                );
            }
        }
        this.menu.close();
    }

    _activateExpansion(exp) {
        this._ignoreClipboardUntil = GLib.get_monotonic_time() + 1500000;
        St.Clipboard.get_default().set_text(St.ClipboardType.CLIPBOARD, exp.replacement);
        this.menu.close();

        if (this._settings.get_boolean('auto-paste-expand')) {
            if (this._pasteTimeoutId) {
                GLib.source_remove(this._pasteTimeoutId);
                this._pasteTimeoutId = 0;
            }
            this._pasteTimeoutId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 80, () => {
                this._pasteTimeoutId = 0;
                this._sendCtrlV();
                return GLib.SOURCE_REMOVE;
            });
        }
    }

    _sendCtrlV() {
        try {
            if (!this._virtualKeyboard) {
                const seat = Clutter.get_default_backend().get_default_seat();
                this._virtualKeyboard = seat.create_virtual_device(
                    Clutter.InputDeviceType.KEYBOARD_DEVICE
                );
            }
            const t = Clutter.get_current_event_time();
            this._virtualKeyboard.notify_keyval(t, Clutter.KEY_Control_L, Clutter.KeyState.PRESSED);
            this._virtualKeyboard.notify_keyval(t, Clutter.KEY_v, Clutter.KeyState.PRESSED);
            this._virtualKeyboard.notify_keyval(t, Clutter.KEY_v, Clutter.KeyState.RELEASED);
            this._virtualKeyboard.notify_keyval(t, Clutter.KEY_Control_L, Clutter.KeyState.RELEASED);
        } catch (e) {
            console.error(`ProClip auto-paste failed: ${e.message}`);
        }
    }

    _setupClipboardListener() {
        const selection = global.display.get_selection();
        this._selectionOwnerId = selection.connect('owner-changed', (_sel, selType, _source) => {
            if (selType !== Meta.SelectionType.SELECTION_CLIPBOARD)
                return;
            if (GLib.get_monotonic_time() < this._ignoreClipboardUntil)
                return;

            const mimes = selection.get_mimetypes(Meta.SelectionType.SELECTION_CLIPBOARD);
            if (!mimes || mimes.length === 0)
                return;

            if (this._settings.get_boolean('capture-images')) {
                const imgMime = IMAGE_MIMES.find(m => mimes.includes(m));
                if (imgMime) {
                    const out = Gio.MemoryOutputStream.new_resizable();
                    selection.transfer_async(
                        Meta.SelectionType.SELECTION_CLIPBOARD,
                        imgMime,
                        -1,
                        out,
                        null,
                        (_s, res) => {
                            try {
                                selection.transfer_finish(res);
                                out.close(null);
                                const bytes = out.steal_as_bytes().get_data();
                                if (bytes && bytes.length > 0) {
                                    ipcRequest({
                                        cmd: 'ingest',
                                        mime_type: imgMime,
                                        payload: Array.from(bytes),
                                    });
                                }
                            } catch (_err) {
                            }
                        }
                    );
                    return;
                }
            }

            if (TEXT_MIMES.some(m => mimes.includes(m))) {
                St.Clipboard.get_default().get_text(St.ClipboardType.CLIPBOARD, (_cb, text) => {
                    if (!text)
                        return;
                    const bytes = new TextEncoder().encode(text);
                    ipcRequest({
                        cmd: 'ingest',
                        mime_type: 'text/plain;charset=utf-8',
                        payload: Array.from(bytes),
                    });
                });
            }
        });
    }

    destroy() {
        if (this._selectionOwnerId) {
            global.display.get_selection().disconnect(this._selectionOwnerId);
            this._selectionOwnerId = 0;
        }
        if (this._searchTimeoutId) {
            GLib.source_remove(this._searchTimeoutId);
            this._searchTimeoutId = 0;
        }
        if (this._pasteTimeoutId) {
            GLib.source_remove(this._pasteTimeoutId);
            this._pasteTimeoutId = 0;
        }
        this._virtualKeyboard = null;
        super.destroy();
    }
});

export default class ProClipExtension extends Extension {
    _releaseConflictingKeybinding() {
        try {
            const historyKeys = this._settings.get_strv('toggle-history-shortcut');
            if (!historyKeys.includes('<Super>v'))
                return;
            const shellSettings = new Gio.Settings({
                schema_id: 'org.gnome.shell.keybindings',
            });
            const current = shellSettings.get_strv('toggle-message-tray');
            if (current.includes('<Super>v')) {
                this._savedTrayShortcuts = current;
                shellSettings.set_strv(
                    'toggle-message-tray',
                    current.filter(k => k !== '<Super>v')
                );
            }
        } catch (e) {
            console.error(`ProClip shortcut conflict check failed: ${e.message}`);
        }
    }

    _restoreConflictingKeybinding() {
        if (!this._savedTrayShortcuts)
            return;
        try {
            const shellSettings = new Gio.Settings({
                schema_id: 'org.gnome.shell.keybindings',
            });
            shellSettings.set_strv('toggle-message-tray', this._savedTrayShortcuts);
        } catch (_e) {
        }
        this._savedTrayShortcuts = null;
    }

    enable() {
        this._settings = this.getSettings();
        this._savedTrayShortcuts = null;
        this._releaseConflictingKeybinding();

        this._indicator = new ProClipIndicator(this);
        Main.panel.addToStatusArea(this.uuid, this._indicator);

        Main.wm.addKeybinding(
            'toggle-history-shortcut',
            this._settings,
            Meta.KeyBindingFlags.NONE,
            Shell.ActionMode.NORMAL | Shell.ActionMode.OVERVIEW,
            () => this._indicator?.toggleMode('history')
        );

        Main.wm.addKeybinding(
            'toggle-pinned-shortcut',
            this._settings,
            Meta.KeyBindingFlags.NONE,
            Shell.ActionMode.NORMAL | Shell.ActionMode.OVERVIEW,
            () => this._indicator?.toggleMode('pinned')
        );
    }

    disable() {
        Main.wm.removeKeybinding('toggle-history-shortcut');
        Main.wm.removeKeybinding('toggle-pinned-shortcut');
        this._restoreConflictingKeybinding();
        if (this._indicator) {
            this._indicator.destroy();
            this._indicator = null;
        }
        this._settings = null;
    }
}

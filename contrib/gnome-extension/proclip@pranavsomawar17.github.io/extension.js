import Clutter from 'gi://Clutter';
import Cogl from 'gi://Cogl';
import GdkPixbuf from 'gi://GdkPixbuf';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Meta from 'gi://Meta';
import Pango from 'gi://Pango';
import Shell from 'gi://Shell';
import St from 'gi://St';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';

function setStyleClass(actor, className, active) {
    if (!actor)
        return;
    if (active)
        actor.add_style_class_name(className);
    else
        actor.remove_style_class_name(className);
}

function scrollActorIntoView(scrollView, actor) {
    try {
        const adjustment = scrollView.vadjustment || scrollView.get_vadjustment?.();
        if (!adjustment)
            return;
        const [value, , , , , pageSize] = adjustment.get_values();
        const box = actor.get_allocation_box();
        let y1 = box.y1;
        let y2 = box.y2;
        let parent = actor.get_parent();
        while (parent && parent !== scrollView) {
            const pbox = parent.get_allocation_box();
            y1 += pbox.y1;
            y2 += pbox.y1;
            parent = parent.get_parent();
        }
        if (y1 < value)
            adjustment.set_value(y1);
        else if (y2 > value + pageSize)
            adjustment.set_value(Math.max(0, y2 - pageSize));
    } catch (_e) {
    }
}

const IMAGE_MIMES = [
    'image/gif',
    'image/png',
    'image/jpeg',
    'image/jpg',
    'image/webp',
];

const TEXT_MIMES = [
    'text/plain;charset=utf-8',
    'text/plain; charset=utf-8',
    'text/plain',
    'UTF8_STRING',
    'STRING',
    'TEXT',
];

function normalizeMime(mime) {
    return (mime || '').toLowerCase().replace(/\s+/g, '');
}

function findMatchingMime(offered, preferred) {
    if (!Array.isArray(offered) || offered.length === 0)
        return null;
    for (const pref of preferred) {
        const normPref = normalizeMime(pref);
        const match = offered.find(m => normalizeMime(m) === normPref);
        if (match)
            return match;
    }
    return null;
}

function findImageMime(offered) {
    return findMatchingMime(offered, IMAGE_MIMES) ||
        (offered || []).find(m => normalizeMime(m).startsWith('image/')) ||
        null;
}

function findTextMime(offered) {
    return findMatchingMime(offered, TEXT_MIMES) ||
        (offered || []).find(m => {
            const n = normalizeMime(m);
            return n.startsWith('text/plain');
        }) ||
        null;
}

function writeAllAsync(outStream, bytes, cancellable = null) {
    return new Promise((resolve, reject) => {
        let offset = 0;
        const writeNext = () => {
            if (offset >= bytes.length) {
                resolve();
                return;
            }
            const slice = offset === 0 ? bytes : bytes.subarray(offset);
            outStream.write_bytes_async(
                new GLib.Bytes(slice),
                GLib.PRIORITY_DEFAULT,
                cancellable,
                (_s, res) => {
                    try {
                        const written = outStream.write_bytes_finish(res);
                        if (written <= 0) {
                            reject(new Error('short write on IPC socket'));
                            return;
                        }
                        offset += written;
                        writeNext();
                    } catch (e) {
                        reject(e);
                    }
                }
            );
        };
        writeNext();
    });
}

function formatBytes(bytes) {
    const n = Number(bytes || 0);
    if (n < 1024)
        return `${n} B`;
    if (n < 1024 * 1024)
        return `${(n / 1024).toFixed(1)} KB`;
    return `${(n / (1024 * 1024)).toFixed(2)} MB`;
}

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

class LocalStore {
    constructor(cancellable = null) {
        this._cancellable = cancellable;
        const dir = GLib.build_filenamev([GLib.get_user_data_dir(), 'proclip']);
        GLib.mkdir_with_parents(dir, 0o700);
        this._file = Gio.File.new_for_path(GLib.build_filenamev([dir, 'gnome-store.json']));
        this._data = {nextId: 1, entries: [], expansions: []};
        this._load();
    }

    _load() {
        this._loadedPromise = new Promise(resolve => {
            this._file.load_contents_async(this._cancellable, (file, res) => {
                try {
                    const [ok, bytes] = file.load_contents_finish(res);
                    if (ok) {
                        const parsed = JSON.parse(new TextDecoder().decode(bytes));
                        if (parsed && Array.isArray(parsed.entries)) {
                            this._data = {
                                nextId: parsed.nextId || 1,
                                entries: parsed.entries,
                                expansions: Array.isArray(parsed.expansions) ? parsed.expansions : [],
                            };
                        }
                    }
                } catch (_e) {
                }
                resolve();
            });
        });
    }

    ready() {
        return this._loadedPromise;
    }

    _save() {
        try {
            const bytes = new GLib.Bytes(new TextEncoder().encode(JSON.stringify(this._data)));
            this._file.replace_contents_bytes_async(
                bytes,
                null,
                false,
                Gio.FileCreateFlags.PRIVATE,
                null,
                (file, res) => {
                    try {
                        file.replace_contents_finish(res);
                    } catch (_e) {
                    }
                }
            );
        } catch (_e) {
        }
    }

    _nextTimestamp(now) {
        const maxTs = this._data.entries.reduce(
            (m, e) => Math.max(m, e.last_used_at || 0),
            0
        );
        return Math.max(now, maxTs + 1);
    }

    handle(req) {
        const now = Date.now();
        switch (req.cmd) {
        case 'ingest': {
            if (req.mime_type && normalizeMime(req.mime_type).startsWith('image/'))
                return {type: 'ok'};
            const text = req.payload
                ? new TextDecoder().decode(new Uint8Array(req.payload))
                : '';
            if (!text || !text.trim())
                return {type: 'ok'};
            const ts = this._nextTimestamp(now);
            const existing = this._data.entries.find(e => e.text_content === text);
            if (existing) {
                existing.last_used_at = ts;
            } else {
                this._data.entries.unshift({
                    id: this._data.nextId++,
                    kind: 'text',
                    mime_type: req.mime_type || 'text/plain;charset=utf-8',
                    preview: text.replace(/\s+/g, ' ').slice(0, 120),
                    text_content: text,
                    byte_size: text.length,
                    is_pinned: false,
                    last_used_at: ts,
                });
                if (this._data.entries.length > 200) {
                    const pinned = this._data.entries.filter(e => e.is_pinned);
                    const unpinned = this._data.entries.filter(e => !e.is_pinned).slice(0, 200);
                    this._data.entries = [...pinned, ...unpinned];
                }
            }
            this._data.entries.sort((a, b) => b.last_used_at - a.last_used_at);
            this._save();
            return {type: 'ok'};
        }
        case 'touch': {
            const entry = this._data.entries.find(e => e.id === req.id);
            if (entry) {
                entry.last_used_at = this._nextTimestamp(now);
                this._data.entries.sort((a, b) => b.last_used_at - a.last_used_at);
                this._save();
            }
            return {type: 'action', action: 'touched', id: req.id};
        }
        case 'list': {
            let list = this._data.entries;
            if (req.pinned === true)
                list = list.filter(e => e.is_pinned);
            return {type: 'summaries', entries: list.slice(0, req.limit || 50)};
        }
        case 'search': {
            const q = (req.query || '').toLowerCase();
            let list = this._data.entries.filter(e =>
                (e.text_content || e.preview || '').toLowerCase().includes(q)
            );
            if (req.pinned === true)
                list = list.filter(e => e.is_pinned);
            return {type: 'summaries', entries: list.slice(0, req.limit || 50)};
        }
        case 'get': {
            const entry = this._data.entries.find(e => e.id === req.id);
            return entry ? {type: 'entry', entry} : {type: 'error', message: 'not found'};
        }
        case 'pin':
        case 'unpin': {
            const entry = this._data.entries.find(e => e.id === req.id);
            if (entry) {
                entry.is_pinned = req.cmd === 'pin';
                this._save();
            }
            return {type: 'action', action: req.cmd, id: req.id};
        }
        case 'delete': {
            this._data.entries = this._data.entries.filter(e => e.id !== req.id);
            this._save();
            return {type: 'action', action: 'deleted', id: req.id};
        }
        case 'expand_list': {
            const list = [...this._data.expansions].sort((a, b) =>
                (a.trigger || '').localeCompare(b.trigger || '')
            );
            return {type: 'expansions', expansions: list};
        }
        case 'expand_add': {
            const idx = this._data.expansions.findIndex(e => e.trigger === req.trigger);
            const item = {
                trigger: req.trigger,
                replacement: req.replacement,
                enabled: true,
                updated_at: now,
            };
            if (idx >= 0)
                this._data.expansions[idx] = item;
            else
                this._data.expansions.unshift(item);
            this._save();
            return {type: 'expansion', expansion: item};
        }
        case 'expand_remove': {
            this._data.expansions = this._data.expansions.filter(e => e.trigger !== req.trigger);
            this._save();
            return {type: 'ok'};
        }
        default:
            return {type: 'error', message: 'unsupported'};
        }
    }
}

async function ipcRequest(payload, localStore = null, cancellable = null) {
    const sockPath = getSocketPath();
    if (!GLib.file_test(sockPath, GLib.FileTest.EXISTS)) {
        if (!localStore)
            return {type: 'error', message: 'proclipd unavailable'};
        await localStore.ready();
        return localStore.handle(payload);
    }

    const resp = await new Promise(resolve => {
        const client = new Gio.SocketClient();
        const addr = new Gio.UnixSocketAddress({path: sockPath});
        client.connect_async(addr, cancellable, async (_client, res) => {
            let conn;
            try {
                conn = client.connect_finish(res);
            } catch (e) {
                resolve({type: 'error', message: e.message, _offline: true});
                return;
            }

            try {
                const line = `${JSON.stringify(payload)}\n`;
                const encoded = new TextEncoder().encode(line);
                await writeAllAsync(conn.get_output_stream(), encoded, cancellable);

                const dataIn = new Gio.DataInputStream({
                    base_stream: conn.get_input_stream(),
                });
                dataIn.read_line_async(GLib.PRIORITY_DEFAULT, cancellable, (_stream, readRes) => {
                    try {
                        const [bytes] = dataIn.read_line_finish_utf8(readRes);
                        conn.close(null);
                        if (!bytes) {
                            resolve({type: 'error', message: 'empty response', _offline: true});
                            return;
                        }
                        resolve(JSON.parse(bytes));
                    } catch (e) {
                        try {
                            conn.close(null);
                        } catch (_ignore) {
                        }
                        resolve({type: 'error', message: e.message, _offline: true});
                    }
                });
            } catch (e) {
                try {
                    conn.close(null);
                } catch (_ignore) {
                }
                resolve({type: 'error', message: e.message, _offline: true});
            }
        });
    });

    if (resp._offline) {
        if (!localStore)
            return {type: 'error', message: resp.message};
        await localStore.ready();
        return localStore.handle(payload);
    }
    return resp;
}

const THEME_CLASSES = ['theme-kanagawa', 'theme-win-glass', 'theme-midnight', 'theme-catppuccin', 'theme-nord', 'theme-light'];
const SIZE_CLASSES = ['size-compact', 'size-default', 'size-large'];
const FONT_CLASSES = ['font-small', 'font-default', 'font-large'];
const CORNER_CLASSES = ['corners-rounded', 'corners-subtle', 'corners-square'];
const THEME_RGB = {
    'win-glass': {bg: [15, 22, 38], border: [120, 175, 248]},
    kanagawa: {bg: [31, 31, 40], border: [126, 156, 216]},
    midnight: {bg: [15, 23, 42], border: [56, 189, 248]},
    catppuccin: {bg: [30, 30, 46], border: [203, 166, 247]},
    nord: {bg: [46, 52, 64], border: [136, 192, 208]},
    light: {bg: [248, 250, 252], border: [37, 99, 235]},
};

const ProClipOverlay = GObject.registerClass(
class ProClipOverlay extends St.Widget {
    _init(extension, localStore, cancellable, onCopyEntry, onTriggerExpansion, onSyncClipboard, onPreparePaste = null) {
        super._init({
            style_class: 'proclip-backdrop',
            reactive: true,
            can_focus: true,
            visible: false,
            layout_manager: new Clutter.FixedLayout(),
        });

        this._extension = extension;
        this._localStore = localStore;
        this._cancellable = cancellable;
        this._destroyed = false;
        this._settings = extension.getSettings();
        this._onCopyEntry = onCopyEntry;
        this._onTriggerExpansion = onTriggerExpansion;
        this._onSyncClipboard = onSyncClipboard;
        this._onPreparePaste = onPreparePaste;

        this._grab = null;
        this._viewMode = 'history';
        this._entries = [];
        this._expansions = [];
        this._selectedIndex = 0;
        this._selectedEntry = null;
        this._entryCache = new Map();
        this._searchTimeoutId = 0;
        this._focusIdleId = 0;
        this._scrollIdleId = 0;
        this._suppressSearchChange = false;
        this._refreshSeq = 0;
        this._refreshPromise = null;
        this._lastPointerX = null;
        this._lastPointerY = null;
        this._suppressHoverUntil = 0;

        this.add_constraint(new Clutter.BindConstraint({
            source: global.stage,
            coordinate: Clutter.BindCoordinate.ALL,
        }));

        this._buildCard();
        this._applyAppearance();

        this._appearanceSignalIds = [
            'changed::theme-preset',
            'changed::popup-size',
            'changed::font-size',
            'changed::corner-style',
            'changed::backdrop-dim',
            'changed::enable-glass',
            'changed::glass-opacity',
            'changed::corner-radius',
            'changed::popup-width',
            'changed::popup-height',
            'changed::list-width',
            'changed::font-size-px',
            'changed::border-width',
            'changed::border-opacity',
            'changed::show-line-numbers',
            'changed::show-brand-title',
            'changed::backdrop-dim-opacity',
        ].map(sig => this._settings.connect(sig, () => this._applyAppearance()));

        this.connect('captured-event', (_actor, event) => {
            if (!this.visible)
                return Clutter.EVENT_PROPAGATE;
            const type = event.type();
            if (type === Clutter.EventType.BUTTON_PRESS || type === Clutter.EventType.TOUCH_BEGIN) {
                const [x, y] = event.get_coords();
                const [cx, cy] = this._card.get_transformed_position();
                const [cw, ch] = this._card.get_transformed_size();
                const inside = x >= cx && x <= cx + cw && y >= cy && y <= cy + ch;
                if (!inside) {
                    this.close();
                    return Clutter.EVENT_STOP;
                }
                return Clutter.EVENT_PROPAGATE;
            }
            if (type === Clutter.EventType.KEY_PRESS)
                return this._handleKeyPress(event);
            return Clutter.EVENT_PROPAGATE;
        });

        Main.uiGroup.add_child(this);
    }

    _ipc(payload) {
        return ipcRequest(payload, this._localStore, this._cancellable);
    }

    _applyAppearance() {
        const theme = this._settings.get_string('theme-preset');
        const size = this._settings.get_string('popup-size');
        const font = this._settings.get_string('font-size');
        const corners = this._settings.get_string('corner-style');
        const dim = this._settings.get_boolean('backdrop-dim');
        const useGlass = theme === 'win-glass' || this._settings.get_boolean('enable-glass');

        const glassOpacity = useGlass
            ? Math.max(0.35, Math.min(1.0, this._settings.get_int('glass-opacity') / 100))
            : 1.0;
        const cornerRadius = this._settings.get_int('corner-radius');
        const listWidth = this._settings.get_int('list-width');
        const fontPx = this._settings.get_int('font-size-px');
        const borderWidth = this._settings.get_int('border-width');
        const borderOpacity = useGlass
            ? Math.max(0.0, Math.min(1.0, this._settings.get_int('border-opacity') / 100))
            : 0.90;
        const dimOpacity = dim ? Math.max(0.0, Math.min(0.8, this._settings.get_int('backdrop-dim-opacity') / 100)) : 0;
        const showBrand = this._settings.get_boolean('show-brand-title');
        const showLines = this._settings.get_boolean('show-line-numbers');

        for (const cls of THEME_CLASSES)
            setStyleClass(this._card, cls, cls === `theme-${theme}`);
        for (const cls of SIZE_CLASSES)
            setStyleClass(this._card, cls, cls === `size-${size}`);
        for (const cls of FONT_CLASSES)
            setStyleClass(this._card, cls, cls === `font-${font}`);
        for (const cls of CORNER_CLASSES)
            setStyleClass(this._card, cls, cls === `corners-${corners}`);
        setStyleClass(this, 'no-dim', !dim);

        const rgbSpec = THEME_RGB[theme] || THEME_RGB.kanagawa;
        const [br, bg, bb] = rgbSpec.bg;
        const [rr, rg, rb] = rgbSpec.border;

        this.style = dim
            ? `background-color: rgba(0, 0, 0, ${dimOpacity.toFixed(2)});`
            : 'background-color: transparent;';

        this._card.style =
            `border-radius: ${cornerRadius}px;` +
            `background-color: rgba(${br}, ${bg}, ${bb}, ${glassOpacity.toFixed(2)});` +
            `border: ${borderWidth}px solid rgba(${rr}, ${rg}, ${rb}, ${borderOpacity.toFixed(2)});` +
            `font-size: ${fontPx}px;`;

        const innerR = Math.max(2, cornerRadius - 4);
        const pillR = Math.max(2, Math.round(cornerRadius * 0.58));

        if (this._listScroll)
            this._listScroll.style = `width: ${listWidth}px;`;
        if (this._previewPane)
            this._previewPane.style = `border-radius: ${innerR}px;`;
        if (this._previewCodeBox)
            this._previewCodeBox.style = `border-radius: ${Math.max(2, innerR - 2)}px;`;
        if (this._previewLabel)
            this._previewLabel.style = `font-size: ${fontPx}px;`;
        if (this._previewLineNums) {
            this._previewLineNums.style = `font-size: ${fontPx}px;`;
            this._previewLineNums.visible = showLines && this._previewLabel.visible;
        }
        if (this._searchEntry)
            this._searchEntry.style = `border-radius: ${pillR}px;`;
        if (this._brandBox)
            this._brandBox.visible = showBrand;

        if (this.visible)
            this._positionCentered();
    }

    _buildCard() {
        this._card = new St.BoxLayout({
            orientation: Clutter.Orientation.VERTICAL,
            style_class: 'proclip-card',
            reactive: true,
        });
        this.add_child(this._card);
        global.focus_manager.add_group(this._card);

        // Header: Brand + Mode Tabs + Search + Settings
        const header = new St.BoxLayout({
            style_class: 'proclip-tabs-row',
            x_expand: true,
        });
        this._card.add_child(header);

        this._brandBox = new St.BoxLayout({
            style_class: 'proclip-brand-box',
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._brandBox.add_child(new St.Icon({
            icon_name: 'edit-paste-symbolic',
            icon_size: 16,
            style_class: 'proclip-brand-icon',
        }));
        this._brandBox.add_child(new St.Label({
            text: 'ProClip',
            style_class: 'proclip-brand-title',
            y_align: Clutter.ActorAlign.CENTER,
        }));
        header.add_child(this._brandBox);

        this._btnHistory = new St.Button({
            label: '📋 History',
            style_class: 'proclip-tab-btn active',
            reactive: true,
            can_focus: true,
            track_hover: true,
        });
        this._btnHistory.connect('clicked', () => this.switchMode('history'));
        header.add_child(this._btnHistory);

        this._btnPinned = new St.Button({
            label: '📌 Pinned',
            style_class: 'proclip-tab-btn',
            reactive: true,
            can_focus: true,
            track_hover: true,
        });
        this._btnPinned.connect('clicked', () => this.switchMode('pinned'));
        header.add_child(this._btnPinned);

        this._btnExpand = new St.Button({
            label: '⌨️ Expand',
            style_class: 'proclip-tab-btn',
            reactive: true,
            can_focus: true,
            track_hover: true,
        });
        this._btnExpand.connect('clicked', () => this.switchMode('expand'));
        header.add_child(this._btnExpand);

        this._searchEntry = new St.Entry({
            hint_text: 'Search clipboard... (;key auto-pastes)',
            style_class: 'proclip-search-entry',
            can_focus: true,
            x_expand: true,
        });
        this._searchEntry.clutter_text.connect('text-changed', () => {
            if (this._suppressSearchChange)
                return;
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
        header.add_child(this._searchEntry);

        this._expandHeaderSpacer = new St.Label({
            text: 'Add ;trigger | value pairs (click or Enter auto-pastes)',
            style_class: 'proclip-preview-meta',
            x_expand: true,
            y_align: Clutter.ActorAlign.CENTER,
            visible: false,
        });
        header.add_child(this._expandHeaderSpacer);

        const prefsBtn = new St.Button({
            style_class: 'proclip-icon-btn',
            reactive: true,
            can_focus: true,
            track_hover: true,
            child: new St.Icon({
                icon_name: 'emblem-system-symbolic',
                icon_size: 16,
            }),
        });
        prefsBtn.connect('clicked', () => {
            this.close();
            this._extension.openPreferences();
        });
        header.add_child(prefsBtn);

        // Main Split Body (Left list + Right preview)
        this._mainBody = new St.BoxLayout({
            style_class: 'proclip-body',
            x_expand: true,
            y_expand: true,
        });
        this._card.add_child(this._mainBody);

        this._listScroll = new St.ScrollView({
            style_class: 'proclip-list-scroll',
            hscrollbar_policy: St.PolicyType.NEVER,
            vscrollbar_policy: St.PolicyType.AUTOMATIC,
            y_expand: true,
        });
        this._mainBody.add_child(this._listScroll);

        this._listBox = new St.BoxLayout({
            orientation: Clutter.Orientation.VERTICAL,
            style_class: 'proclip-list',
            x_expand: true,
        });
        this._listScroll.set_child(this._listBox);

        // Right Preview Pane
        this._previewPane = new St.BoxLayout({
            orientation: Clutter.Orientation.VERTICAL,
            style_class: 'proclip-preview-pane',
            x_expand: true,
            y_expand: true,
        });
        this._mainBody.add_child(this._previewPane);

        const previewHeader = new St.BoxLayout({
            style_class: 'proclip-preview-header',
            x_expand: true,
        });
        this._previewPane.add_child(previewHeader);

        this._previewMeta = new St.Label({
            text: 'No entry selected',
            style_class: 'proclip-preview-meta',
            x_expand: true,
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._previewMeta.clutter_text.ellipsize = Pango.EllipsizeMode.END;
        previewHeader.add_child(this._previewMeta);

        this._copyBtn = new St.Button({
            label: '📋 Copy',
            style_class: 'proclip-action-btn',
            reactive: true,
            can_focus: true,
            track_hover: true,
        });
        this._copyBtn.connect('clicked', () => this._activateSelected());
        previewHeader.add_child(this._copyBtn);

        this._pinBtn = new St.Button({
            label: '📌 Pin',
            style_class: 'proclip-action-btn',
            reactive: true,
            can_focus: true,
            track_hover: true,
        });
        this._pinBtn.connect('clicked', () => this._togglePinSelected());
        previewHeader.add_child(this._pinBtn);

        this._delBtn = new St.Button({
            label: '🗑 Delete',
            style_class: 'proclip-action-btn',
            reactive: true,
            can_focus: true,
            track_hover: true,
        });
        this._delBtn.connect('clicked', () => this._deleteSelected());
        previewHeader.add_child(this._delBtn);

        this._previewCodeBox = new St.BoxLayout({
            orientation: Clutter.Orientation.VERTICAL,
            style_class: 'proclip-preview-code-box',
            x_expand: true,
            y_expand: true,
        });
        this._previewPane.add_child(this._previewCodeBox);

        this._previewScroll = new St.ScrollView({
            hscrollbar_policy: St.PolicyType.NEVER,
            vscrollbar_policy: St.PolicyType.AUTOMATIC,
            x_expand: true,
            y_expand: true,
        });
        this._previewCodeBox.add_child(this._previewScroll);

        this._previewContent = new St.BoxLayout({
            orientation: Clutter.Orientation.HORIZONTAL,
            style: 'spacing: 12px;',
            x_expand: true,
            y_expand: true,
        });
        this._previewScroll.set_child(this._previewContent);

        this._previewLineNums = new St.Label({
            text: '1',
            style_class: 'proclip-preview-linenums',
            y_align: Clutter.ActorAlign.START,
        });
        this._previewContent.add_child(this._previewLineNums);

        this._previewLabel = new St.Label({
            text: '',
            style_class: 'proclip-preview-text',
            x_expand: true,
            x_align: Clutter.ActorAlign.FILL,
            y_align: Clutter.ActorAlign.START,
        });
        this._previewLabel.clutter_text.single_line_mode = false;
        this._previewLabel.clutter_text.ellipsize = Pango.EllipsizeMode.NONE;
        this._previewLabel.clutter_text.line_wrap = true;
        this._previewLabel.clutter_text.line_wrap_mode = Pango.WrapMode.WORD_CHAR;
        this._previewContent.add_child(this._previewLabel);

        this._previewImageActor = new Clutter.Actor({
            x_expand: true,
            y_expand: true,
            x_align: Clutter.ActorAlign.FILL,
            y_align: Clutter.ActorAlign.FILL,
            content_gravity: Clutter.ContentGravity.RESIZE_ASPECT,
        });
        this._previewImageWrap = new St.Bin({
            style_class: 'proclip-preview-image-wrap',
            x_expand: true,
            y_expand: true,
            x_align: Clutter.ActorAlign.FILL,
            y_align: Clutter.ActorAlign.FILL,
            visible: false,
            child: this._previewImageActor,
        });
        this._previewCodeBox.add_child(this._previewImageWrap);

        // Expand Page
        this._expandBody = new St.BoxLayout({
            orientation: Clutter.Orientation.VERTICAL,
            style_class: 'proclip-body',
            x_expand: true,
            y_expand: true,
            visible: false,
        });
        this._card.add_child(this._expandBody);

        const expForm = new St.BoxLayout({
            style_class: 'proclip-expand-form',
            x_expand: true,
        });
        this._expandBody.add_child(expForm);

        this._expKeyEntry = new St.Entry({
            hint_text: ';gmail',
            style_class: 'proclip-expand-key',
            can_focus: true,
        });
        this._expKeyEntry.clutter_text.connect('activate', () => {
            this._expValEntry.grab_key_focus();
        });
        expForm.add_child(this._expKeyEntry);

        this._expValEntry = new St.Entry({
            hint_text: 'example@gmail.com',
            style_class: 'proclip-expand-val',
            can_focus: true,
            x_expand: true,
        });
        this._expValEntry.clutter_text.connect('activate', () => this._addExpansion());
        expForm.add_child(this._expValEntry);

        const expAddBtn = new St.Button({
            label: '+ Add',
            style_class: 'proclip-tab-btn active',
            reactive: true,
            can_focus: true,
            track_hover: true,
        });
        expAddBtn.connect('clicked', () => this._addExpansion());
        expForm.add_child(expAddBtn);

        this._expScroll = new St.ScrollView({
            hscrollbar_policy: St.PolicyType.NEVER,
            vscrollbar_policy: St.PolicyType.AUTOMATIC,
            x_expand: true,
            y_expand: true,
        });
        this._expandBody.add_child(this._expScroll);

        this._expListBox = new St.BoxLayout({
            orientation: Clutter.Orientation.VERTICAL,
            style_class: 'proclip-list',
            x_expand: true,
        });
        this._expScroll.set_child(this._expListBox);

        // Footer hint
        this._footerHint = new St.Label({
            text: '↑/↓: Select  •  Enter: Copy (;key auto-pastes)  •  Right-click / Del: Delete  •  Ctrl+P: Pin  •  Esc: Close',
            style_class: 'proclip-footer-hint',
        });
        this._card.add_child(this._footerHint);
    }

    _positionCentered() {
        const monitor = Main.layoutManager.currentMonitor || Main.layoutManager.primaryMonitor;
        if (!monitor)
            return;
        const targetW = this._settings.get_int('popup-width');
        const targetH = this._settings.get_int('popup-height');
        const cardW = Math.min(targetW, Math.max(360, monitor.width - 32));
        const cardH = Math.min(targetH, Math.max(280, monitor.height - 32));
        this._card.set_size(cardW, cardH);
        this._card.set_position(
            monitor.x + Math.max(16, Math.floor((monitor.width - cardW) / 2)),
            monitor.y + Math.max(16, Math.floor((monitor.height - cardH) / 2))
        );
    }

    _focusTarget(actor) {
        if (this._focusIdleId) {
            GLib.source_remove(this._focusIdleId);
            this._focusIdleId = 0;
        }
        actor.grab_key_focus();
        this._focusIdleId = GLib.idle_add(GLib.PRIORITY_DEFAULT, () => {
            this._focusIdleId = 0;
            if (this.visible)
                actor.grab_key_focus();
            return GLib.SOURCE_REMOVE;
        });
    }

    _resetListScroll() {
        try {
            const adjustment = this._listScroll?.vadjustment || this._listScroll?.get_vadjustment?.();
            adjustment?.set_value(0);
        } catch (_e) {
        }
    }

    open(mode = 'history') {
        this._applyAppearance();
        this._positionCentered();
        if (this._searchTimeoutId) {
            GLib.source_remove(this._searchTimeoutId);
            this._searchTimeoutId = 0;
        }
        if (this._searchEntry.get_text()) {
            this._suppressSearchChange = true;
            this._searchEntry.set_text('');
            this._suppressSearchChange = false;
        }
        this._entryCache.clear();
        try {
            const [px, py] = global.get_pointer();
            this._lastPointerX = px;
            this._lastPointerY = py;
        } catch (_e) {
            this._lastPointerX = null;
            this._lastPointerY = null;
        }
        this._suppressHoverUntil = GLib.get_monotonic_time() + 150000;
        this._resetListScroll();
        this._onPreparePaste?.();

        this.visible = true;
        if (!this._grab)
            this._grab = Main.pushModal(this, {actionMode: Shell.ActionMode.POPUP});

        this.switchMode(mode);

        if (this._onSyncClipboard) {
            this._onSyncClipboard().then(changed => {
                if (changed && this.visible && this._viewMode !== 'expand') {
                    const keepIdx = this._searchEntry.get_text().trim() ? 0 : this._selectedIndex;
                    this._refreshEntries(keepIdx);
                }
            }).catch(() => {});
        }
    }

    refreshIfOpen() {
        if (this.visible && this._viewMode !== 'expand')
            this._refreshEntries(this._selectedIndex);
    }

    close() {
        if (!this.visible)
            return;
        if (this._searchTimeoutId) {
            GLib.source_remove(this._searchTimeoutId);
            this._searchTimeoutId = 0;
        }
        if (this._focusIdleId) {
            GLib.source_remove(this._focusIdleId);
            this._focusIdleId = 0;
        }
        if (this._scrollIdleId) {
            GLib.source_remove(this._scrollIdleId);
            this._scrollIdleId = 0;
        }
        if (this._grab) {
            Main.popModal(this._grab);
            this._grab = null;
        }
        this.visible = false;
    }

    toggle(mode = 'history') {
        if (this.visible && this._viewMode === mode)
            this.close();
        else if (this.visible)
            this.switchMode(mode);
        else
            this.open(mode);
    }

    switchMode(mode) {
        this._viewMode = mode;
        this._selectedIndex = 0;

        setStyleClass(this._btnHistory, 'active', mode === 'history');
        setStyleClass(this._btnPinned, 'active', mode === 'pinned');
        setStyleClass(this._btnExpand, 'active', mode === 'expand');

        const isExpand = mode === 'expand';
        this._searchEntry.visible = !isExpand;
        this._expandHeaderSpacer.visible = isExpand;
        this._mainBody.visible = !isExpand;
        this._expandBody.visible = isExpand;

        this._footerHint.text = isExpand
            ? 'Click: Auto-Paste snippet  •  Right-click / Trash: Remove  •  Esc: Close'
            : '↑/↓: Select  •  Enter: Copy (;key auto-pastes)  •  Right-click / Del: Delete  •  Ctrl+P: Pin  •  Esc: Close';

        if (isExpand) {
            this._refreshExpansions();
            this._focusTarget(this._expKeyEntry);
        } else {
            this._resetListScroll();
            this._refreshEntries(0);
            this._focusTarget(this._searchEntry);
        }
    }

    async _flushPendingSearch() {
        if (this._searchTimeoutId) {
            GLib.source_remove(this._searchTimeoutId);
            this._searchTimeoutId = 0;
            await this._refreshEntries(0);
        } else if (this._refreshPromise) {
            await this._refreshPromise;
        }
    }

    _handleKeyPress(event) {
        const sym = event.get_key_symbol();
        const ctrl = Boolean(event.get_state() & Clutter.ModifierType.CONTROL_MASK);

        if (sym === Clutter.KEY_Escape) {
            this.close();
            return Clutter.EVENT_STOP;
        }
        if (ctrl && (sym === Clutter.KEY_e || sym === Clutter.KEY_E)) {
            this.switchMode('expand');
            return Clutter.EVENT_STOP;
        }
        if (this._viewMode === 'expand')
            return Clutter.EVENT_PROPAGATE;

        if (sym === Clutter.KEY_Down || sym === Clutter.KEY_KP_Down) {
            this._flushPendingSearch().then(() => {
                if (this.visible && this._viewMode !== 'expand')
                    this._moveSelection(1);
            }).catch(() => {});
            return Clutter.EVENT_STOP;
        }
        if (sym === Clutter.KEY_Up || sym === Clutter.KEY_KP_Up) {
            this._flushPendingSearch().then(() => {
                if (this.visible && this._viewMode !== 'expand')
                    this._moveSelection(-1);
            }).catch(() => {});
            return Clutter.EVENT_STOP;
        }
        if (sym === Clutter.KEY_Return || sym === Clutter.KEY_KP_Enter || sym === Clutter.KEY_ISO_Enter) {
            this._activateSelected();
            return Clutter.EVENT_STOP;
        }
        if (ctrl && (sym === Clutter.KEY_p || sym === Clutter.KEY_P)) {
            this._flushPendingSearch().then(() => {
                if (this.visible && this._viewMode !== 'expand')
                    this._togglePinSelected();
            }).catch(() => {});
            return Clutter.EVENT_STOP;
        }
        if (sym === Clutter.KEY_Delete && this._searchEntry.get_text() === '') {
            this._deleteSelected();
            return Clutter.EVENT_STOP;
        }
        return Clutter.EVENT_PROPAGATE;
    }

    _refreshEntries(preserveIndex = 0) {
        const seq = ++this._refreshSeq;
        const runner = (async () => {
            const query = this._searchEntry.get_text().trim();
            const pinnedFilter = this._viewMode === 'pinned' ? true : null;
            const maxItems = this._settings.get_int('max-items');

            const combined = [];
            if (query.startsWith(';')) {
                const expResp = await this._ipc({cmd: 'expand_list', only_enabled: true});
                if (seq !== this._refreshSeq || this._destroyed)
                    return;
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
                                text_content: exp.replacement,
                                mime_type: 'text/plain;charset=utf-8',
                                byte_size: exp.replacement.length,
                                last_used_at: exp.updated_at || 0,
                                is_pinned: true,
                            });
                        }
                    }
                }
            }

            const req = query
                ? {cmd: 'search', query, pinned: pinnedFilter, kind: null, limit: maxItems, full: false}
                : {cmd: 'list', pinned: pinnedFilter, kind: null, limit: maxItems, offset: 0, full: false};

            const resp = await this._ipc(req);
            if (seq !== this._refreshSeq || this._destroyed)
                return;
            if (resp.type === 'error') {
                this._entries = [];
                this._renderListMessage(
                    this._listBox,
                    'proclipd is not running.\nStart it with: systemctl --user start proclipd'
                );
                this._updatePreview(null);
                return;
            }

            this._entries = combined.concat(resp.entries || []);
            this._selectedIndex = this._entries.length > 0
                ? Math.min(Math.max(0, preserveIndex), this._entries.length - 1)
                : 0;
            this._renderEntries();
        })();

        this._refreshPromise = runner.finally(() => {
            if (this._refreshPromise === runner)
                this._refreshPromise = null;
        });
        return this._refreshPromise;
    }

    _renderListMessage(box, msg) {
        box.destroy_all_children();
        box.add_child(new St.Label({
            text: msg,
            style_class: 'proclip-empty-label',
        }));
    }

    _renderEntries() {
        this._suppressHoverUntil = GLib.get_monotonic_time() + 80000;
        this._listBox.destroy_all_children();
        if (this._selectedIndex === 0)
            this._resetListScroll();
        if (this._entries.length === 0) {
            this._renderListMessage(this._listBox, 'No clipboard entries');
            this._updatePreview(null);
            return;
        }

        this._entries.forEach((item, idx) => {
            const row = new St.Button({
                style_class: idx === this._selectedIndex ? 'proclip-row selected' : 'proclip-row',
                reactive: true,
                can_focus: false,
                track_hover: true,
                x_expand: true,
                x_align: Clutter.ActorAlign.FILL,
            });

            const hbox = new St.BoxLayout({x_expand: true, style: 'spacing: 8px;'});
            const isMedia = item.kind === 'image' || item.kind === 'gif';
            const thumbFile = [item.thumb_path, item.blob_path].find(
                p => p && GLib.file_test(p, GLib.FileTest.EXISTS)
            );
            if (thumbFile) {
                hbox.add_child(new St.Icon({
                    gicon: new Gio.FileIcon({file: Gio.File.new_for_path(thumbFile)}),
                    icon_size: 28,
                    style_class: 'proclip-row-thumb',
                }));
            } else if (isMedia) {
                hbox.add_child(new St.Icon({
                    icon_name: 'image-x-generic-symbolic',
                    icon_size: 24,
                    style_class: 'proclip-row-thumb',
                }));
            }

            const vbox = new St.BoxLayout({
                orientation: Clutter.Orientation.VERTICAL,
                x_expand: true,
            });
            const titleLabel = new St.Label({
                text: (item.preview || '').replace(/\s+/g, ' ').slice(0, 80),
                style_class: 'proclip-row-title',
                x_expand: true,
                x_align: Clutter.ActorAlign.START,
            });
            titleLabel.clutter_text.ellipsize = Pango.EllipsizeMode.END;
            vbox.add_child(titleLabel);

            const rel = formatRelativeTime(item.last_used_at);
            const subText = item.is_expansion
                ? `⚡ Auto-Paste · ${item.trigger}`
                : item.is_pinned
                    ? `📌 Pinned · ${rel}`
                    : rel;
            const subLabel = new St.Label({
                text: subText,
                style_class: 'proclip-row-sub',
                x_expand: true,
                x_align: Clutter.ActorAlign.START,
            });
            subLabel.clutter_text.ellipsize = Pango.EllipsizeMode.END;
            vbox.add_child(subLabel);
            hbox.add_child(vbox);
            row.set_child(hbox);

            row.connect('motion-event', (_actor, event) => {
                const [px, py] = event.get_coords();
                if (this._lastPointerX === null || this._lastPointerY === null) {
                    this._lastPointerX = px;
                    this._lastPointerY = py;
                    return Clutter.EVENT_PROPAGATE;
                }
                const moved = Math.abs(px - this._lastPointerX) > 4 ||
                    Math.abs(py - this._lastPointerY) > 4;
                if (!moved)
                    return Clutter.EVENT_PROPAGATE;
                this._lastPointerX = px;
                this._lastPointerY = py;
                if (GLib.get_monotonic_time() < this._suppressHoverUntil)
                    return Clutter.EVENT_PROPAGATE;
                if (this._selectedIndex !== idx)
                    this._selectIndex(idx);
                return Clutter.EVENT_PROPAGATE;
            });
            row.connect('button-press-event', (_actor, event) => {
                if (event.get_button() === 3) {
                    this._selectIndex(idx);
                    this._deleteAtIndex(idx);
                    return Clutter.EVENT_STOP;
                }
                return Clutter.EVENT_PROPAGATE;
            });
            row.connect('clicked', () => {
                this._selectedIndex = idx;
                this._activateItem(item);
            });
            this._listBox.add_child(row);
        });

        if (this._scrollIdleId) {
            GLib.source_remove(this._scrollIdleId);
            this._scrollIdleId = 0;
        }
        this._scrollIdleId = GLib.idle_add(GLib.PRIORITY_DEFAULT, () => {
            this._scrollIdleId = 0;
            if (!this.visible)
                return GLib.SOURCE_REMOVE;
            if (this._selectedIndex === 0) {
                this._resetListScroll();
            } else {
                const targetChild = this._listBox.get_children()[this._selectedIndex];
                if (targetChild)
                    scrollActorIntoView(this._listScroll, targetChild);
            }
            return GLib.SOURCE_REMOVE;
        });

        this._updatePreview(this._entries[this._selectedIndex]);
    }

    _moveSelection(delta) {
        if (this._entries.length === 0)
            return;
        const next = Math.max(0, Math.min(this._entries.length - 1, this._selectedIndex + delta));
        this._selectIndex(next);
    }

    _selectIndex(idx) {
        this._selectedIndex = idx;
        const children = this._listBox.get_children();
        children.forEach((child, i) => {
            setStyleClass(child, 'selected', i === idx);
        });
        if (children[idx])
            scrollActorIntoView(this._listScroll, children[idx]);
        this._updatePreview(this._entries[idx] || null);
    }

    async _updatePreview(item) {
        this._selectedEntry = item;
        if (!item) {
            this._previewMeta.text = 'No entry selected';
            this._copyBtn.visible = false;
            this._pinBtn.visible = false;
            this._delBtn.visible = false;
            this._previewImageWrap.visible = false;
            this._previewScroll.visible = true;
            this._previewLabel.visible = true;
            this._previewLabel.text = '';
            this._previewLineNums.visible = false;
            return;
        }

        const isExp = Boolean(item.is_expansion);
        const isImg = !isExp && (item.kind === 'image' || item.kind === 'gif');
        this._copyBtn.visible = true;
        this._copyBtn.label = isExp ? '⚡ Paste' : '📋 Copy';
        this._pinBtn.visible = !isExp;
        this._delBtn.visible = !isExp;
        this._pinBtn.label = item.is_pinned ? '📌 Pinned' : '📌 Pin';
        setStyleClass(this._pinBtn, 'pinned', Boolean(item.is_pinned));

        const rel = formatRelativeTime(item.last_used_at);
        const mime = item.mime_type || 'text/plain';
        const size = item.byte_size ?? 0;
        const sizeStr = formatBytes(size);

        const setPreviewText = text => {
            const safe = text || '';
            this._previewImageWrap.visible = false;
            this._previewScroll.visible = true;
            this._previewLabel.visible = true;
            this._previewLabel.text = safe;
            const lines = safe.split('\n');
            const lineCount = lines.length;
            this._previewLineNums.text = lines
                .slice(0, 200)
                .map((_, idx) => String(idx + 1))
                .join('\n');
            this._previewLineNums.visible = this._settings.get_boolean('show-line-numbers');
            if (!isExp) {
                const suffix = lineCount === 1 ? '1 line' : `${lineCount} lines`;
                this._previewMeta.text = `${mime}  •  ${sizeStr}  •  ${suffix}  •  ${rel}`;
            }
        };

        const setPreviewImage = async imgPath => {
            this._previewScroll.visible = false;
            this._previewLabel.visible = false;
            this._previewLineNums.visible = false;
            this._previewImageWrap.visible = true;
            this._previewMeta.text = `${mime}  •  ${sizeStr}  •  ${rel}`;
            try {
                const file = Gio.File.new_for_path(imgPath);
                const [, rawW, rawH] = await new Promise((resolve, reject) => {
                    GdkPixbuf.Pixbuf.get_file_info_async(file, this._cancellable, (_src, res) => {
                        try {
                            resolve(GdkPixbuf.Pixbuf.get_file_info_finish(res));
                        } catch (err) {
                            reject(err);
                        }
                    });
                });
                if (this._destroyed || this._selectedEntry !== item)
                    return;

                const stream = await new Promise((resolve, reject) => {
                    file.read_async(GLib.PRIORITY_DEFAULT, this._cancellable, (f, res) => {
                        try {
                            resolve(f.read_finish(res));
                        } catch (err) {
                            reject(err);
                        }
                    });
                });
                const targetMax = Math.min(Math.max(rawW || 1200, rawH || 1200, 120), 1400);
                const pixbuf = await new Promise((resolve, reject) => {
                    GdkPixbuf.Pixbuf.new_from_stream_at_scale_async(
                        stream,
                        targetMax,
                        targetMax,
                        true,
                        this._cancellable,
                        (_src, res) => {
                            try {
                                resolve(GdkPixbuf.Pixbuf.new_from_stream_finish(res));
                            } catch (err) {
                                reject(err);
                            }
                        }
                    );
                });
                try {
                    stream.close(null);
                } catch (_e) {
                }
                if (this._destroyed || this._selectedEntry !== item)
                    return;

                const coglContext = global.stage.context.get_backend().get_cogl_context();
                const content = St.ImageContent.new_with_preferred_size(pixbuf.width, pixbuf.height);
                content.set_bytes(
                    coglContext,
                    pixbuf.read_pixel_bytes(),
                    pixbuf.get_has_alpha() ? Cogl.PixelFormat.RGBA_8888 : Cogl.PixelFormat.RGB_888,
                    pixbuf.width,
                    pixbuf.height,
                    pixbuf.rowstride
                );
                this._previewImageActor.content = content;
                if (this._previewImageWrap.get_child() !== this._previewImageActor)
                    this._previewImageWrap.set_child(this._previewImageActor);
                if (rawW > 0 && rawH > 0)
                    this._previewMeta.text = `${mime}  •  ${rawW}×${rawH}  •  ${sizeStr}  •  ${rel}`;
            } catch (_e) {
                if (this._destroyed || this._cancellable?.is_cancelled() || this._selectedEntry !== item)
                    return;
                const cache = St.TextureCache.get_default();
                const scaleFactor = St.ThemeContext.get_for_stage(global.stage).scale_factor;
                const resourceScale = this._previewImageWrap.get_resource_scale();
                const tex = cache.load_file_async(
                    Gio.File.new_for_path(imgPath),
                    -1,
                    -1,
                    scaleFactor,
                    resourceScale
                );
                this._previewImageWrap.set_child(tex);
            }
        };

        this._previewMeta.text = isExp
            ? `⚡ Auto-Paste · ${item.trigger}`
            : `${mime}  •  ${sizeStr}  •  ${rel}`;

        if (isImg) {
            const quickImg = [item.blob_path, item.thumb_path].find(
                p => p && GLib.file_test(p, GLib.FileTest.EXISTS)
            );
            if (quickImg)
                setPreviewImage(quickImg);
            else {
                this._previewScroll.visible = false;
                this._previewImageWrap.visible = true;
            }
        } else {
            setPreviewText(item.text_content || item.preview || '');
        }

        let resolved = item;
        if (item.id > 0 && item.text_content === undefined && !item.blob_path) {
            if (this._entryCache.has(item.id)) {
                resolved = this._entryCache.get(item.id);
            } else {
                try {
                    const resp = await this._ipc({cmd: 'get', id: item.id});
                    if (resp.type === 'entry' && resp.entry) {
                        resolved = resp.entry;
                        if (this._entryCache.size > 100)
                            this._entryCache.clear();
                        this._entryCache.set(item.id, resolved);
                    }
                } catch (_e) {
                }
            }
            if (this._selectedEntry !== item)
                return;
        }

        if (resolved.kind === 'image' || resolved.kind === 'gif') {
            const imgPath = [resolved.blob_path, resolved.thumb_path].find(
                p => p && GLib.file_test(p, GLib.FileTest.EXISTS)
            );
            if (imgPath)
                setPreviewImage(imgPath);
            else
                setPreviewText('[Image file unavailable]');
        } else {
            setPreviewText(resolved.text_content || item.preview || '');
        }
    }

    async _bumpEntryToTop(entry) {
        if (!entry || entry.id <= 0)
            return;
        const resp = await this._ipc({cmd: 'touch', id: entry.id});
        if (resp?.type === 'error' &&
            String(resp.message || '').includes('unknown variant') &&
            entry.text_content !== null &&
            entry.text_content !== undefined) {
            const payload = Array.from(new TextEncoder().encode(entry.text_content));
            await this._ipc({
                cmd: 'ingest',
                mime_type: entry.mime_type || 'text/plain;charset=utf-8',
                payload,
            });
        }
    }

    async _activateItem(item) {
        if (!item)
            return;
        if (item.is_expansion) {
            this.close();
            this._onTriggerExpansion({trigger: item.trigger, replacement: item.replacement});
            return;
        }
        const entry = this._entryCache.get(item.id) ||
            (await this._ipc({cmd: 'get', id: item.id})).entry;
        this.close();
        if (entry) {
            this._onCopyEntry(entry);
            this._bumpEntryToTop(entry).catch(() => {});
        }
    }

    async _activateSelected() {
        await this._flushPendingSearch();
        if (!this.visible || this._viewMode === 'expand')
            return;
        const item = this._entries[this._selectedIndex];
        await this._activateItem(item);
    }

    async _togglePinSelected() {
        const item = this._entries[this._selectedIndex];
        if (!item || item.is_expansion)
            return;
        await this._ipc({cmd: item.is_pinned ? 'unpin' : 'pin', id: item.id});
        this._entryCache.delete(item.id);
        await this._refreshEntries(this._selectedIndex);
        if (this.visible && this._viewMode !== 'expand')
            this._searchEntry.grab_key_focus();
    }

    async _deleteSelected() {
        await this._deleteAtIndex(this._selectedIndex);
    }

    async _deleteAtIndex(idx) {
        const item = this._entries[idx];
        if (!item)
            return;
        if (item.is_expansion) {
            await this._ipc({cmd: 'expand_remove', trigger: item.trigger});
        } else {
            await this._ipc({cmd: 'delete', id: item.id});
            this._entryCache.delete(item.id);
        }
        await this._refreshEntries(idx);
        if (this.visible && this._viewMode !== 'expand')
            this._searchEntry.grab_key_focus();
    }

    async _refreshExpansions() {
        const resp = await this._ipc({cmd: 'expand_list', only_enabled: false});
        if (resp.type === 'error') {
            this._renderListMessage(
                this._expListBox,
                'proclipd is not running.\nStart it with: systemctl --user start proclipd'
            );
            return;
        }
        this._expansions = resp.expansions || [];
        this._expListBox.destroy_all_children();
        if (this._expansions.length === 0) {
            this._renderListMessage(this._expListBox, 'No expansions yet. Add ;gmail above.');
            return;
        }

        for (const exp of this._expansions) {
            const row = new St.BoxLayout({
                style_class: 'proclip-row',
                x_expand: true,
            });
            const btn = new St.Button({
                x_expand: true,
                x_align: Clutter.ActorAlign.START,
                child: new St.Label({
                    text: `${exp.trigger}   |   ${(exp.replacement || '').replace(/\s+/g, ' ').slice(0, 72)}`,
                    style_class: 'proclip-row-title',
                }),
            });
            const delExpansion = async () => {
                await this._ipc({cmd: 'expand_remove', trigger: exp.trigger});
                this._refreshExpansions();
            };
            btn.connect('button-press-event', (_actor, event) => {
                if (event.get_button() === 3) {
                    delExpansion();
                    return Clutter.EVENT_STOP;
                }
                return Clutter.EVENT_PROPAGATE;
            });
            btn.connect('clicked', () => {
                this.close();
                this._onTriggerExpansion(exp);
            });
            row.add_child(btn);

            const delBtn = new St.Button({
                style_class: 'proclip-action-btn',
                child: new St.Icon({icon_name: 'user-trash-symbolic', icon_size: 14}),
            });
            delBtn.connect('clicked', delExpansion);
            row.add_child(delBtn);

            this._expListBox.add_child(row);
        }
    }

    async _addExpansion() {
        const trigger = this._expKeyEntry.get_text().trim();
        const replacement = this._expValEntry.get_text();
        if (!trigger || !replacement.trim())
            return;
        await this._ipc({cmd: 'expand_add', trigger, replacement});
        this._expKeyEntry.set_text('');
        this._expValEntry.set_text('');
        this._refreshExpansions();
        this._expKeyEntry.grab_key_focus();
    }

    destroy() {
        this._destroyed = true;
        this.close();
        if (this._appearanceSignalIds && this._settings) {
            for (const id of this._appearanceSignalIds)
                this._settings.disconnect(id);
            this._appearanceSignalIds = [];
        }
        if (this._previewImageActor)
            this._previewImageActor.content = null;
        try {
            global.focus_manager.remove_group?.(this._card);
        } catch (_e) {
        }
        this._entryCache.clear();
        Main.uiGroup.remove_child(this);
        super.destroy();
    }
});

const ProClipIndicator = GObject.registerClass(
class ProClipIndicator extends PanelMenu.Button {
    _init(extension, localStore, cancellable) {
        super._init(0.0, 'ProClip', true);
        this._extension = extension;
        this._localStore = localStore;
        this._cancellable = cancellable;
        this._settings = extension.getSettings();
        this._pasteTimeoutIds = new Set();
        this._restoredText = null;
        this._restoredBlobLen = -1;
        this._restoredUntil = 0;
        this._pendingIngest = null;
        this._virtualKeyboard = null;

        this.add_child(new St.Icon({
            icon_name: 'edit-paste-symbolic',
            style_class: 'system-status-icon',
        }));

        this._overlay = new ProClipOverlay(
            extension,
            localStore,
            cancellable,
            entry => this._copyEntryToClipboard(entry),
            exp => this._triggerExpansion(exp),
            () => this._syncClipboardOnOpen(),
            () => this._ensureVirtualKeyboard()
        );

        this.visible = this._settings.get_boolean('show-indicator');
        this._showIndicatorId = this._settings.connect('changed::show-indicator', () => {
            this.visible = this._settings.get_boolean('show-indicator');
        });

        this.connect('button-press-event', () => {
            if (this._overlay.visible)
                this._overlay.close();
            else
                this._overlay.open('history');
            return Clutter.EVENT_STOP;
        });

        this._setupClipboardListener();
    }

    toggleMode(mode) {
        this._overlay.toggle(mode);
    }

    _markRestored(text, blobLen = -1) {
        this._restoredText = text;
        this._restoredBlobLen = blobLen;
        this._restoredUntil = GLib.get_monotonic_time() + 1500000;
    }

    _isRestoredEcho(text, blobLen = -1) {
        if (GLib.get_monotonic_time() >= this._restoredUntil)
            return false;
        if (text !== null && this._restoredText !== null && text === this._restoredText) {
            this._restoredText = null;
            return true;
        }
        if (blobLen >= 0 && this._restoredBlobLen === blobLen) {
            this._restoredBlobLen = -1;
            return true;
        }
        return false;
    }

    _copyEntryToClipboard(entry) {
        const clipboard = St.Clipboard.get_default();
        if (entry.text_content !== null && entry.text_content !== undefined) {
            this._markRestored(entry.text_content, -1);
            clipboard.set_text(St.ClipboardType.CLIPBOARD, entry.text_content);
        } else if (entry.blob_path) {
            const file = Gio.File.new_for_path(entry.blob_path);
            file.load_contents_async(this._cancellable, (f, res) => {
                try {
                    const [ok, contents] = f.load_contents_finish(res);
                    if (ok && contents && contents.length > 0) {
                        this._markRestored(null, contents.length);
                        clipboard.set_content(
                            St.ClipboardType.CLIPBOARD,
                            entry.mime_type || 'image/png',
                            new GLib.Bytes(contents)
                        );
                    }
                } catch (_e) {
                }
            });
        }
    }

    _clearPasteTimers() {
        for (const id of this._pasteTimeoutIds)
            GLib.source_remove(id);
        this._pasteTimeoutIds.clear();
    }

    _schedulePasteStep(delayMs, fn) {
        const id = GLib.timeout_add(GLib.PRIORITY_DEFAULT, delayMs, () => {
            this._pasteTimeoutIds.delete(id);
            if (!this._cancellable?.is_cancelled())
                fn();
            return GLib.SOURCE_REMOVE;
        });
        this._pasteTimeoutIds.add(id);
    }

    _ensureVirtualKeyboard() {
        if (this._virtualKeyboard)
            return this._virtualKeyboard;
        try {
            const seat = Clutter.get_default_backend().get_default_seat();
            this._virtualKeyboard = seat.create_virtual_device(
                Clutter.InputDeviceType.KEYBOARD_DEVICE
            );
        } catch (e) {
            console.error(`ProClip virtual keyboard init failed: ${e.message}`);
        }
        return this._virtualKeyboard;
    }

    _triggerExpansion(exp) {
        this._markRestored(exp.replacement, -1);
        St.Clipboard.get_default().set_text(St.ClipboardType.CLIPBOARD, exp.replacement);

        if (this._settings.get_boolean('auto-paste-expand')) {
            this._clearPasteTimers();
            const needWarmup = !this._virtualKeyboard;
            this._ensureVirtualKeyboard();
            const initialDelay = needWarmup ? 170 : 140;
            this._schedulePasteStep(initialDelay, () => this._waitModifiersAndSendCtrlV(0));
        }
    }

    _waitModifiersAndSendCtrlV(attempt) {
        try {
            const [, , mods] = global.get_pointer();
            const blockingMods =
                Clutter.ModifierType.SHIFT_MASK |
                Clutter.ModifierType.MOD1_MASK |
                Clutter.ModifierType.MOD4_MASK |
                Clutter.ModifierType.SUPER_MASK |
                Clutter.ModifierType.META_MASK;
            if ((mods & blockingMods) && attempt < 4) {
                this._schedulePasteStep(40, () => this._waitModifiersAndSendCtrlV(attempt + 1));
                return;
            }
        } catch (_e) {
        }
        this._sendCtrlV();
    }

    _sendCtrlV() {
        try {
            const vkbd = this._ensureVirtualKeyboard();
            if (!vkbd)
                return;
            vkbd.notify_keyval(GLib.get_monotonic_time(), Clutter.KEY_Control_L, Clutter.KeyState.PRESSED);
            this._schedulePasteStep(15, () => {
                if (!this._virtualKeyboard)
                    return;
                this._virtualKeyboard.notify_keyval(GLib.get_monotonic_time(), Clutter.KEY_v, Clutter.KeyState.PRESSED);
                this._schedulePasteStep(15, () => {
                    if (!this._virtualKeyboard)
                        return;
                    this._virtualKeyboard.notify_keyval(GLib.get_monotonic_time(), Clutter.KEY_v, Clutter.KeyState.RELEASED);
                    this._schedulePasteStep(15, () => {
                        this._virtualKeyboard?.notify_keyval(GLib.get_monotonic_time(), Clutter.KEY_Control_L, Clutter.KeyState.RELEASED);
                    });
                });
            });
        } catch (e) {
            console.error(`ProClip auto-paste failed: ${e.message}`);
        }
    }

    _transferSelectionBytes(selection, mime) {
        return new Promise(resolve => {
            const out = Gio.MemoryOutputStream.new_resizable();
            selection.transfer_async(
                Meta.SelectionType.SELECTION_CLIPBOARD,
                mime,
                -1,
                out,
                this._cancellable,
                (_s, res) => {
                    try {
                        selection.transfer_finish(res);
                        out.close(null);
                        const bytes = out.steal_as_bytes().get_data();
                        resolve(bytes && bytes.length > 0 ? bytes : null);
                    } catch (_err) {
                        try {
                            out.close(null);
                        } catch (_ignore) {
                        }
                        resolve(null);
                    }
                }
            );
        });
    }

    _getClipboardTextFallback() {
        return new Promise(resolve => {
            St.Clipboard.get_default().get_text(St.ClipboardType.CLIPBOARD, (_cb, text) => {
                resolve(text || null);
            });
        });
    }

    // Clipboard writes during _captureClipboard only ingest locally or to the user's proclipd socket.
    async _captureClipboard({fromOpen = false} = {}) {
        if (this._cancellable?.is_cancelled())
            return false;
        const selection = global.display.get_selection();
        const mimes = selection.get_mimetypes(Meta.SelectionType.SELECTION_CLIPBOARD) || [];
        const textMime = findTextMime(mimes);
        const imgMime = this._settings.get_boolean('capture-images') ? findImageMime(mimes) : null;

        if (imgMime && !textMime) {
            const bytes = await this._transferSelectionBytes(selection, imgMime);
            if (!bytes || bytes.length === 0 || this._cancellable?.is_cancelled())
                return false;
            if (this._isRestoredEcho(null, bytes.length))
                return false;
            await ipcRequest({
                cmd: 'ingest',
                mime_type: imgMime,
                payload: Array.from(bytes),
            }, this._localStore, this._cancellable);
            if (!fromOpen && !this._cancellable?.is_cancelled())
                this._overlay?.refreshIfOpen();
            return true;
        }

        let text = null;
        if (textMime) {
            const bytes = await this._transferSelectionBytes(selection, textMime);
            if (bytes && bytes.length > 0)
                text = new TextDecoder('utf-8', {fatal: false}).decode(bytes);
        }
        if (!text && !this._cancellable?.is_cancelled())
            text = await this._getClipboardTextFallback();

        if (!text || !text.trim() || this._cancellable?.is_cancelled())
            return false;
        if (this._isRestoredEcho(text, -1))
            return false;

        if (fromOpen && this._overlay?._entries?.length > 0) {
            const top = this._overlay._entries[0];
            if (top.preview === text.replace(/\s+/g, ' ').slice(0, 120) &&
                top.byte_size === new TextEncoder().encode(text).length) {
                return false;
            }
        }

        const payload = Array.from(new TextEncoder().encode(text));
        await ipcRequest({
            cmd: 'ingest',
            mime_type: 'text/plain;charset=utf-8',
            payload,
        }, this._localStore, this._cancellable);
        if (!fromOpen && !this._cancellable?.is_cancelled())
            this._overlay?.refreshIfOpen();
        return true;
    }

    async _syncClipboardOnOpen() {
        if (this._pendingIngest) {
            try {
                await this._pendingIngest;
            } catch (_e) {
            }
        }
        return this._captureClipboard({fromOpen: true});
    }

    _setupClipboardListener() {
        const selection = global.display.get_selection();
        this._selectionOwnerId = selection.connect('owner-changed', (_sel, selType, source) => {
            if (selType !== Meta.SelectionType.SELECTION_CLIPBOARD)
                return;
            if (!source)
                return;

            const task = this._captureClipboard({fromOpen: false}).catch(e => {
                console.error(`ProClip clipboard capture failed: ${e.message}`);
                return false;
            });
            this._pendingIngest = task;
            task.finally(() => {
                if (this._pendingIngest === task)
                    this._pendingIngest = null;
            });
        });
    }

    destroy() {
        if (this._showIndicatorId && this._settings) {
            this._settings.disconnect(this._showIndicatorId);
            this._showIndicatorId = 0;
        }
        if (this._selectionOwnerId) {
            global.display.get_selection().disconnect(this._selectionOwnerId);
            this._selectionOwnerId = 0;
        }
        this._clearPasteTimers();
        if (this._overlay) {
            this._overlay.destroy();
            this._overlay = null;
        }
        this._virtualKeyboard = null;
        super.destroy();
    }
});

export default class ProClipExtension extends Extension {
    enable() {
        this._cancellable = new Gio.Cancellable();
        this._settings = this.getSettings();
        this._localStore = new LocalStore(this._cancellable);

        this._indicator = new ProClipIndicator(this, this._localStore, this._cancellable);
        Main.panel.addToStatusArea(this.uuid, this._indicator);

        const actionModes =
            Shell.ActionMode.NORMAL |
            Shell.ActionMode.OVERVIEW |
            Shell.ActionMode.POPUP |
            Shell.ActionMode.SYSTEM_MODAL;

        Main.wm.addKeybinding(
            'toggle-history-shortcut',
            this._settings,
            Meta.KeyBindingFlags.IGNORE_AUTOREPEAT,
            actionModes,
            () => this._indicator?.toggleMode('history')
        );

        Main.wm.addKeybinding(
            'toggle-pinned-shortcut',
            this._settings,
            Meta.KeyBindingFlags.IGNORE_AUTOREPEAT,
            actionModes,
            () => this._indicator?.toggleMode('pinned')
        );

        Main.wm.addKeybinding(
            'toggle-expand-shortcut',
            this._settings,
            Meta.KeyBindingFlags.IGNORE_AUTOREPEAT,
            actionModes,
            () => this._indicator?.toggleMode('expand')
        );
    }

    disable() {
        this._cancellable?.cancel();
        this._cancellable = null;
        Main.wm.removeKeybinding('toggle-history-shortcut');
        Main.wm.removeKeybinding('toggle-pinned-shortcut');
        Main.wm.removeKeybinding('toggle-expand-shortcut');
        if (this._indicator) {
            this._indicator.destroy();
            this._indicator = null;
        }
        this._localStore = null;
        this._settings = null;
    }
}

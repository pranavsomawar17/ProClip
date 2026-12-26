import Adw from 'gi://Adw';
import Gdk from 'gi://Gdk';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Gtk from 'gi://Gtk';

import {ExtensionPreferences} from 'resource:///org/gnome/Shell/Extensions/js/extensions/prefs.js';

const MODIFIER_KEYVALS = new Set([
    Gdk.KEY_Shift_L,
    Gdk.KEY_Shift_R,
    Gdk.KEY_Control_L,
    Gdk.KEY_Control_R,
    Gdk.KEY_Alt_L,
    Gdk.KEY_Alt_R,
    Gdk.KEY_Meta_L,
    Gdk.KEY_Meta_R,
    Gdk.KEY_Super_L,
    Gdk.KEY_Super_R,
    Gdk.KEY_Hyper_L,
    Gdk.KEY_Hyper_R,
    Gdk.KEY_Caps_Lock,
    Gdk.KEY_Shift_Lock,
    Gdk.KEY_Num_Lock,
    Gdk.KEY_Scroll_Lock,
    Gdk.KEY_ISO_Level3_Shift,
    Gdk.KEY_ISO_Level5_Shift,
]);

function isFunctionKey(keyval) {
    return keyval >= Gdk.KEY_F1 && keyval <= Gdk.KEY_F24;
}

export default class ProClipPreferences extends ExtensionPreferences {
    fillPreferencesWindow(window) {
        const settings = this.getSettings();
        const signalIds = [];

        const page = new Adw.PreferencesPage({
            title: 'General',
            icon_name: 'edit-paste-symbolic',
        });
        window.add(page);

        const behaviorGroup = new Adw.PreferencesGroup({
            title: 'Clipboard & Expand',
            description: 'Requires proclipd running in the background (systemctl --user start proclipd).',
        });
        page.add(behaviorGroup);

        const maxItemsRow = new Adw.SpinRow({
            title: 'Maximum items shown',
            subtitle: 'Number of clipboard entries displayed in the popup list',
            adjustment: new Gtk.Adjustment({
                lower: 10,
                upper: 200,
                step_increment: 5,
                value: settings.get_int('max-items'),
            }),
        });
        settings.bind('max-items', maxItemsRow, 'value', Gio.SettingsBindFlags.DEFAULT);
        behaviorGroup.add(maxItemsRow);

        const autoPasteRow = new Adw.SwitchRow({
            title: 'Auto-paste Expand snippets',
            subtitle: 'Send Ctrl+V automatically when selecting a ;trigger expansion (History/Pinned remain copy-only)',
        });
        settings.bind('auto-paste-expand', autoPasteRow, 'active', Gio.SettingsBindFlags.DEFAULT);
        behaviorGroup.add(autoPasteRow);

        const captureImagesRow = new Adw.SwitchRow({
            title: 'Capture images',
            subtitle: 'Save PNG, JPEG, GIF, and WebP clipboard images to proclipd',
        });
        settings.bind('capture-images', captureImagesRow, 'active', Gio.SettingsBindFlags.DEFAULT);
        behaviorGroup.add(captureImagesRow);

        const shortcutsGroup = new Adw.PreferencesGroup({
            title: 'Keyboard Shortcuts',
            description: 'Click a row to press a new shortcut. If using Super+V, disable GNOME\'s built-in "Show the notification list" shortcut in Settings → Keyboard.',
        });
        page.add(shortcutsGroup);

        shortcutsGroup.add(this._makeShortcutRow(
            window,
            settings,
            signalIds,
            'toggle-history-shortcut',
            'Open History',
            'Toggle the ProClip clipboard history popup'
        ));
        shortcutsGroup.add(this._makeShortcutRow(
            window,
            settings,
            signalIds,
            'toggle-pinned-shortcut',
            'Open Pinned',
            'Toggle ProClip pinned snippets'
        ));
        shortcutsGroup.add(this._makeShortcutRow(
            window,
            settings,
            signalIds,
            'toggle-expand-shortcut',
            'Open Expand',
            'Toggle the ProClip text expansion editor'
        ));

        // ── Page 2: Appearance ──────────────────────────────────────────
        const appearancePage = new Adw.PreferencesPage({
            title: 'Appearance',
            icon_name: 'preferences-desktop-theme-symbolic',
        });
        window.add(appearancePage);

        const lookGroup = new Adw.PreferencesGroup({
            title: 'Look & Feel',
            description: 'Theme preset and quick presets (fine-tune exact pixels and opacity below).',
        });
        appearancePage.add(lookGroup);

        lookGroup.add(this._makeChoiceRow(
            settings,
            signalIds,
            'theme-preset',
            'Color theme',
            'Color palette for the popup window and selection highlight',
            [
                {value: 'win-glass', label: 'Windows Liquid Glass'},
                {value: 'kanagawa', label: 'Kanagawa Dark'},
                {value: 'midnight', label: 'Midnight Blue'},
                {value: 'catppuccin', label: 'Catppuccin Mocha'},
                {value: 'nord', label: 'Nord Slate'},
                {value: 'light', label: 'Light Clean'},
            ]
        ));

        lookGroup.add(this._makeChoiceRow(
            settings,
            signalIds,
            'popup-size',
            'Size preset',
            'Quick window dimension presets (overrides width/height below when changed)',
            [
                {value: 'compact', label: 'Compact (680 × 420)'},
                {value: 'default', label: 'Default (900 × 540)'},
                {value: 'large', label: 'Large (1080 × 660)'},
            ],
            val => {
                if (val === 'compact') {
                    settings.set_int('popup-width', 680);
                    settings.set_int('popup-height', 420);
                    settings.set_int('list-width', 260);
                } else if (val === 'large') {
                    settings.set_int('popup-width', 1080);
                    settings.set_int('popup-height', 660);
                    settings.set_int('list-width', 400);
                } else {
                    settings.set_int('popup-width', 900);
                    settings.set_int('popup-height', 540);
                    settings.set_int('list-width', 340);
                }
            }
        ));

        lookGroup.add(this._makeChoiceRow(
            settings,
            signalIds,
            'corner-style',
            'Corner preset',
            'Quick border-radius presets (or dial exact pixel radius below)',
            [
                {value: 'rounded', label: 'Curved Liquid Glass (18 px)'},
                {value: 'subtle', label: 'Subtle (8 px)'},
                {value: 'square', label: 'Square (0 px)'},
            ],
            val => {
                if (val === 'square')
                    settings.set_int('corner-radius', 0);
                else if (val === 'subtle')
                    settings.set_int('corner-radius', 8);
                else
                    settings.set_int('corner-radius', 18);
            }
        ));

        lookGroup.add(this._makeChoiceRow(
            settings,
            signalIds,
            'font-size',
            'Text preset',
            'Quick typography size presets (or set exact px below)',
            [
                {value: 'small', label: 'Small (11 px)'},
                {value: 'default', label: 'Default (13 px)'},
                {value: 'large', label: 'Large (16 px)'},
            ],
            val => {
                if (val === 'small')
                    settings.set_int('font-size-px', 11);
                else if (val === 'large')
                    settings.set_int('font-size-px', 16);
                else
                    settings.set_int('font-size-px', 13);
            }
        ));

        this._addWindowsPreviewGroup(appearancePage, settings, signalIds, window);

        const glassGroup = new Adw.PreferencesGroup({
            title: 'Liquid Glass & Transparency',
            description: 'Control glass surface opacity, frosted rim highlight, and background dim.',
        });
        appearancePage.add(glassGroup);

        glassGroup.add(this._makeScaleRow(
            settings,
            signalIds,
            'glass-opacity',
            'Glass opacity',
            'Surface opacity of the Liquid Glass card (35% airy glass to 100% solid matte)',
            35,
            100,
            1,
            v => `${v}%`
        ));

        const borderWidthRow = new Adw.SpinRow({
            title: 'Outer border width (px)',
            subtitle: 'Thickness of the glowing outer glass frame (0–4 px)',
            adjustment: new Gtk.Adjustment({
                lower: 0,
                upper: 4,
                step_increment: 1,
                value: settings.get_int('border-width'),
            }),
        });
        settings.bind('border-width', borderWidthRow, 'value', Gio.SettingsBindFlags.DEFAULT);
        glassGroup.add(borderWidthRow);

        glassGroup.add(this._makeScaleRow(
            settings,
            signalIds,
            'border-opacity',
            'Border & rim glow opacity',
            'Intensity of the glass border and inner edge highlight',
            0,
            100,
            5,
            v => `${v}%`
        ));

        const backdropDimRow = new Adw.SwitchRow({
            title: 'Dim background behind popup',
            subtitle: 'Darken the desktop behind ProClip to boost Liquid Glass contrast',
        });
        settings.bind('backdrop-dim', backdropDimRow, 'active', Gio.SettingsBindFlags.DEFAULT);
        glassGroup.add(backdropDimRow);

        const dimOpacityRow = this._makeScaleRow(
            settings,
            signalIds,
            'backdrop-dim-opacity',
            'Background dim darkness',
            'How much to darken the wallpaper/desktop behind the popup',
            0,
            80,
            5,
            v => `${v}%`
        );
        dimOpacityRow.sensitive = settings.get_boolean('backdrop-dim');
        signalIds.push(settings.connect('changed::backdrop-dim', () => {
            dimOpacityRow.sensitive = settings.get_boolean('backdrop-dim');
        }));
        glassGroup.add(dimOpacityRow);

        const shapeGroup = new Adw.PreferencesGroup({
            title: 'Shape & Dimensions',
            description: 'Exact numeric pixel controls for corners, popup dimensions, list column, and font.',
        });
        appearancePage.add(shapeGroup);

        shapeGroup.add(this._makeScaleRow(
            settings,
            signalIds,
            'corner-radius',
            'Corner radius (px)',
            'Exact border radius of the popup frame and inner cards (0–36 px)',
            0,
            36,
            1,
            v => `${v} px`
        ));

        const popupWidthRow = new Adw.SpinRow({
            title: 'Popup width (px)',
            subtitle: 'Total width of the centered ProClip overlay (560–1360 px)',
            adjustment: new Gtk.Adjustment({
                lower: 560,
                upper: 1360,
                step_increment: 20,
                value: settings.get_int('popup-width'),
            }),
        });
        settings.bind('popup-width', popupWidthRow, 'value', Gio.SettingsBindFlags.DEFAULT);
        shapeGroup.add(popupWidthRow);

        const popupHeightRow = new Adw.SpinRow({
            title: 'Popup height (px)',
            subtitle: 'Total height of the centered ProClip overlay (340–900 px)',
            adjustment: new Gtk.Adjustment({
                lower: 340,
                upper: 900,
                step_increment: 20,
                value: settings.get_int('popup-height'),
            }),
        });
        settings.bind('popup-height', popupHeightRow, 'value', Gio.SettingsBindFlags.DEFAULT);
        shapeGroup.add(popupHeightRow);

        const listWidthRow = new Adw.SpinRow({
            title: 'List column width (px)',
            subtitle: 'Width of the left clipboard history list column (220–560 px)',
            adjustment: new Gtk.Adjustment({
                lower: 220,
                upper: 560,
                step_increment: 10,
                value: settings.get_int('list-width'),
            }),
        });
        settings.bind('list-width', listWidthRow, 'value', Gio.SettingsBindFlags.DEFAULT);
        shapeGroup.add(listWidthRow);

        const fontSizePxRow = new Adw.SpinRow({
            title: 'Text size (px)',
            subtitle: 'Font size for list entries and preview text (10–20 px)',
            adjustment: new Gtk.Adjustment({
                lower: 10,
                upper: 20,
                step_increment: 1,
                value: settings.get_int('font-size-px'),
            }),
        });
        settings.bind('font-size-px', fontSizePxRow, 'value', Gio.SettingsBindFlags.DEFAULT);
        shapeGroup.add(fontSizePxRow);

        const visibilityGroup = new Adw.PreferencesGroup({
            title: 'Elements & Visibility',
        });
        appearancePage.add(visibilityGroup);

        const showBrandRow = new Adw.SwitchRow({
            title: 'Show ProClip header badge',
            subtitle: 'Display the ProClip icon and title pill on the left of the header bar',
        });
        settings.bind('show-brand-title', showBrandRow, 'active', Gio.SettingsBindFlags.DEFAULT);
        visibilityGroup.add(showBrandRow);

        const showLineNumsRow = new Adw.SwitchRow({
            title: 'Show code line numbers',
            subtitle: 'Render numbered lines beside multi-line text in the right preview pane',
        });
        settings.bind('show-line-numbers', showLineNumsRow, 'active', Gio.SettingsBindFlags.DEFAULT);
        visibilityGroup.add(showLineNumsRow);

        const showIndicatorRow = new Adw.SwitchRow({
            title: 'Show top bar icon',
            subtitle: 'Display the ProClip clipboard button in the GNOME top panel',
        });
        settings.bind('show-indicator', showIndicatorRow, 'active', Gio.SettingsBindFlags.DEFAULT);
        visibilityGroup.add(showIndicatorRow);

        const resetGroup = new Adw.PreferencesGroup();
        appearancePage.add(resetGroup);

        const resetRow = new Adw.ActionRow({
            title: 'Reset appearance to defaults',
            subtitle: 'Restore default theme, transparency, corner radius, dimensions, and elements',
        });
        const resetAppearanceBtn = new Gtk.Button({
            label: 'Reset',
            valign: Gtk.Align.CENTER,
            css_classes: ['destructive-action'],
        });
        resetAppearanceBtn.connect('clicked', () => {
            for (const k of [
                'theme-preset',
                'popup-size',
                'font-size',
                'corner-style',
                'glass-opacity',
                'corner-radius',
                'popup-width',
                'popup-height',
                'list-width',
                'font-size-px',
                'border-width',
                'border-opacity',
                'show-line-numbers',
                'show-brand-title',
                'show-indicator',
                'backdrop-dim',
                'backdrop-dim-opacity',
            ])
                settings.reset(k);
        });
        resetRow.add_suffix(resetAppearanceBtn);
        resetGroup.add(resetRow);

        window.connect('close-request', () => {
            for (const id of signalIds)
                settings.disconnect(id);
            signalIds.length = 0;
            return false;
        });
    }

    _addWindowsPreviewGroup(appearancePage, settings, signalIds, window) {
        const previewGroup = new Adw.PreferencesGroup({
            title: 'Live Liquid Glass Preview',
            description: 'Interactive mockup reflecting all transparency, radius, dimension, border, and element settings above & below.',
        });
        appearancePage.add(previewGroup);

        const sizeReadout = new Gtk.Label({
            label: '900 × 540 px  •  82% glass  •  18 px radius',
            xalign: 0,
            css_classes: ['dim-label', 'caption'],
        });
        previewGroup.set_header_suffix(sizeReadout);

        const stage = new Gtk.Box({
            orientation: Gtk.Orientation.VERTICAL,
            margin_top: 8,
            css_classes: ['proclip-win-stage'],
        });
        previewGroup.add(stage);

        const card = new Gtk.Box({
            orientation: Gtk.Orientation.VERTICAL,
            spacing: 10,
            css_classes: ['proclip-win-card'],
        });
        stage.append(card);

        // Top nav: ProClip brand + History/Pinned/Expand pills + Search + Settings gear
        const header = new Gtk.Box({
            orientation: Gtk.Orientation.HORIZONTAL,
            spacing: 6,
        });
        card.append(header);

        const brandBox = new Gtk.Box({
            orientation: Gtk.Orientation.HORIZONTAL,
            spacing: 6,
            valign: Gtk.Align.CENTER,
            css_classes: ['proclip-win-brand'],
        });
        brandBox.append(new Gtk.Image({
            icon_name: 'edit-copy-symbolic',
            pixel_size: 15,
        }));
        brandBox.append(new Gtk.Label({
            label: 'ProClip',
            css_classes: ['proclip-win-brand-title'],
        }));
        header.append(brandBox);

        let activeTab = 'history';
        let selectedRowIdx = 0;

        const tabButtons = {};
        for (const [key, label] of [
            ['history', 'History'],
            ['pinned', 'Pinned'],
            ['expand', 'Expand'],
        ]) {
            const btn = new Gtk.Button({
                label,
                css_classes: ['proclip-win-tab'],
            });
            header.append(btn);
            tabButtons[key] = btn;
        }

        const searchPill = new Gtk.Label({
            label: 'Search clipboard... (;key auto-pastes)',
            xalign: 0,
            hexpand: true,
            ellipsize: 3,
            css_classes: ['proclip-win-input'],
        });
        header.append(searchPill);

        const settingsGearBtn = new Gtk.Button({
            icon_name: 'emblem-system-symbolic',
            tooltip_text: 'Preview Windows Settings dropdowns',
            css_classes: ['proclip-win-gear'],
        });
        header.append(settingsGearBtn);
        tabButtons.settings = settingsGearBtn;

        const bodyStack = new Gtk.Stack({
            transition_type: Gtk.StackTransitionType.CROSSFADE,
            transition_duration: 120,
        });
        card.append(bodyStack);

        // ── History / Pinned view ──
        const mainSplit = new Gtk.Box({
            orientation: Gtk.Orientation.HORIZONTAL,
            spacing: 10,
        });
        bodyStack.add_named(mainSplit, 'main');

        const listCard = new Gtk.Box({
            orientation: Gtk.Orientation.VERTICAL,
            spacing: 5,
            width_request: 230,
            css_classes: ['proclip-win-panel'],
        });
        mainSplit.append(listCard);

        const previewCard = new Gtk.Box({
            orientation: Gtk.Orientation.VERTICAL,
            spacing: 8,
            hexpand: true,
            css_classes: ['proclip-win-panel'],
        });
        mainSplit.append(previewCard);

        const previewHead = new Gtk.Box({
            orientation: Gtk.Orientation.HORIZONTAL,
            spacing: 6,
        });
        previewCard.append(previewHead);

        const previewMeta = new Gtk.Label({
            label: 'text/plain; charset=utf-8  •  120 B  •  4 lines',
            xalign: 0,
            hexpand: true,
            ellipsize: 3,
            css_classes: ['proclip-win-muted'],
        });
        previewHead.append(previewMeta);

        const previewCopyBtn = new Gtk.Button({
            label: 'Copy',
            css_classes: ['proclip-win-action'],
        });
        const previewPinBtn = new Gtk.Button({
            label: 'Pin',
            css_classes: ['proclip-win-action'],
        });
        const previewDelBtn = new Gtk.Button({
            label: 'Delete',
            css_classes: ['proclip-win-action'],
        });
        previewHead.append(previewCopyBtn);
        previewHead.append(previewPinBtn);
        previewHead.append(previewDelBtn);

        const previewCodeBox = new Gtk.Box({
            orientation: Gtk.Orientation.HORIZONTAL,
            spacing: 10,
            vexpand: true,
            css_classes: ['proclip-win-codebox'],
        });
        previewCard.append(previewCodeBox);

        const previewLineNums = new Gtk.Label({
            label: '1\n2\n3\n4',
            xalign: 1,
            yalign: 0,
            css_classes: ['proclip-win-linenums'],
        });
        previewCodeBox.append(previewLineNums);

        const previewBody = new Gtk.Label({
            label: 'git clone https://github.com/pranavsomawar17/ProClip.git\ncd ProClip\nchmod +x install.sh\n./install.sh --gnome',
            xalign: 0,
            yalign: 0,
            wrap: true,
            hexpand: true,
            vexpand: true,
            css_classes: ['proclip-win-mono'],
        });
        previewCodeBox.append(previewBody);

        const sampleRows = [
            {
                title: 'git clone https://github.com/pranavsomawar17/ProClip.git',
                sub: '1s ago',
                meta: 'text/plain; charset=utf-8  •  120 B  •  4 lines',
                pinned: false,
                body: 'git clone https://github.com/pranavsomawar17/ProClip.git\ncd ProClip\nchmod +x install.sh\n./install.sh --gnome',
            },
            {
                title: 'npm start',
                sub: '6m ago',
                meta: 'text/plain; charset=utf-8  •  9 B  •  1 line',
                pinned: false,
                body: 'npm start',
            },
            {
                title: 'ssh-ed25519 AAAA...proclip-demo',
                sub: 'Pinned • 31m ago',
                meta: 'text/plain; charset=utf-8  •  34 B  •  1 line',
                pinned: true,
                body: 'ssh-ed25519 AAAA...proclip-demo',
            },
            {
                title: 'Image 1864x56 · 58.8 KB',
                sub: '15h ago',
                meta: 'image/png  •  58.8 KB',
                pinned: false,
                body: '[Liquid Glass Image / GIF Preview]',
            },
        ];

        const rowButtons = [];
        const renderRows = () => {
            const rows = activeTab === 'pinned' ? sampleRows.filter(r => r.pinned) : sampleRows;
            if (selectedRowIdx >= rows.length)
                selectedRowIdx = 0;

            for (let i = 0; i < sampleRows.length; i++) {
                const btn = rowButtons[i];
                const item = rows[i];
                if (!item) {
                    btn.visible = false;
                    continue;
                }
                btn.visible = true;
                const box = btn.get_child();
                if (box instanceof Gtk.Box) {
                    const tLbl = box.get_first_child();
                    const sLbl = tLbl?.get_next_sibling();
                    if (tLbl instanceof Gtk.Label)
                        tLbl.label = item.title;
                    if (sLbl instanceof Gtk.Label)
                        sLbl.label = item.sub;
                }
                if (i === selectedRowIdx) {
                    btn.add_css_class('active');
                    previewMeta.label = item.meta;
                    previewBody.label = item.body;
                    const lines = Math.max(1, item.body.split('\n').length);
                    previewLineNums.label = Array.from({length: lines}, (_, idx) => String(idx + 1)).join('\n');
                    previewPinBtn.label = item.pinned ? 'Unpin' : 'Pin';
                    if (item.pinned)
                        previewPinBtn.add_css_class('pinned');
                    else
                        previewPinBtn.remove_css_class('pinned');
                } else {
                    btn.remove_css_class('active');
                }
                if (item.pinned)
                    btn.add_css_class('pinned-item');
                else
                    btn.remove_css_class('pinned-item');
            }
        };

        for (let i = 0; i < sampleRows.length; i++) {
            const rowInner = new Gtk.Box({
                orientation: Gtk.Orientation.VERTICAL,
                spacing: 2,
            });
            rowInner.append(new Gtk.Label({
                label: sampleRows[i].title,
                xalign: 0,
                ellipsize: 3,
                css_classes: ['proclip-win-row-title'],
            }));
            rowInner.append(new Gtk.Label({
                label: sampleRows[i].sub,
                xalign: 0,
                ellipsize: 3,
                css_classes: ['proclip-win-row-sub'],
            }));
            const rBtn = new Gtk.Button({
                child: rowInner,
                css_classes: ['proclip-win-row'],
            });
            rBtn.connect('clicked', () => {
                selectedRowIdx = i;
                renderRows();
            });
            listCard.append(rBtn);
            rowButtons.push(rBtn);
        }

        let copyTimerId = 0;
        previewCopyBtn.connect('clicked', () => {
            if (copyTimerId) {
                GLib.source_remove(copyTimerId);
                copyTimerId = 0;
            }
            previewCopyBtn.label = 'Copied!';
            copyTimerId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 900, () => {
                copyTimerId = 0;
                previewCopyBtn.label = 'Copy';
                return GLib.SOURCE_REMOVE;
            });
        });
        previewPinBtn.connect('clicked', () => {
            const rows = activeTab === 'pinned' ? sampleRows.filter(r => r.pinned) : sampleRows;
            const cur = rows[selectedRowIdx];
            if (cur) {
                cur.pinned = !cur.pinned;
                cur.sub = cur.pinned ? 'Pinned • just now' : '1m ago';
                renderRows();
            }
        });

        // ── Expand view ──
        const expandPage = new Gtk.Box({
            orientation: Gtk.Orientation.VERTICAL,
            spacing: 8,
        });
        bodyStack.add_named(expandPage, 'expand');

        const expBar = new Gtk.Box({
            orientation: Gtk.Orientation.HORIZONTAL,
            spacing: 6,
            css_classes: ['proclip-win-panel'],
        });
        expandPage.append(expBar);

        expBar.append(new Gtk.Label({
            label: ';gmail',
            xalign: 0,
            width_request: 90,
            css_classes: ['proclip-win-input'],
        }));
        expBar.append(new Gtk.Label({
            label: '|',
            css_classes: ['proclip-win-muted'],
        }));
        expBar.append(new Gtk.Label({
            label: 'example@gmail.com',
            xalign: 0,
            hexpand: true,
            css_classes: ['proclip-win-input'],
        }));
        expBar.append(new Gtk.Label({
            label: '+ Add',
            css_classes: ['proclip-win-pill-accent'],
        }));

        const expList = new Gtk.Box({
            orientation: Gtk.Orientation.VERTICAL,
            spacing: 4,
            css_classes: ['proclip-win-panel'],
        });
        expandPage.append(expList);
        for (const [idx, line] of [
            ';gmail   |   example@gmail.com',
            ';gh      |   https://github.com/pranavsomawar17',
            ';sig     |   Best regards, Pranav',
        ].entries()) {
            const lbl = new Gtk.Label({
                label: line,
                xalign: 0,
                css_classes: idx === 0 ? ['proclip-win-row', 'active'] : ['proclip-win-row'],
            });
            expList.append(lbl);
        }

        // ── Settings view ──
        const settingsSplit = new Gtk.Box({
            orientation: Gtk.Orientation.HORIZONTAL,
            spacing: 10,
        });
        bodyStack.add_named(settingsSplit, 'settings');

        const setLeft = new Gtk.Box({
            orientation: Gtk.Orientation.VERTICAL,
            spacing: 6,
            width_request: 260,
            css_classes: ['proclip-win-panel'],
        });
        settingsSplit.append(setLeft);

        setLeft.append(new Gtk.Label({
            label: 'Appearance & Liquid Glass (Windows dropdowns)',
            xalign: 0,
            css_classes: ['proclip-win-muted'],
        }));

        const dropdownValueLabels = {};
        for (const [key, title, val] of [
            ['theme', 'Theme', 'Liquid Obsidian'],
            ['opacity', 'Transparency', '82% (Liquid Glass)'],
            ['corners', 'Corner Radius', '18 px (Curved)'],
            ['font', 'Text Size', '13 px (Default)'],
            ['size', 'Window Size', '900 × 540'],
            ['autostart', 'Auto-Start', 'Start Silently (Fast)'],
        ]) {
            const row = new Gtk.Box({
                orientation: Gtk.Orientation.HORIZONTAL,
                spacing: 6,
            });
            row.append(new Gtk.Label({
                label: title,
                xalign: 0,
                width_request: 90,
            }));
            const comboFace = new Gtk.Box({
                orientation: Gtk.Orientation.HORIZONTAL,
                spacing: 6,
                hexpand: true,
                css_classes: ['proclip-win-combo'],
            });
            const vLbl = new Gtk.Label({
                label: val,
                xalign: 0,
                hexpand: true,
                ellipsize: 3,
            });
            comboFace.append(vLbl);
            comboFace.append(new Gtk.Label({label: '▾'}));
            row.append(comboFace);
            setLeft.append(row);
            dropdownValueLabels[key] = vLbl;
        }

        const setRight = new Gtk.Box({
            orientation: Gtk.Orientation.VERTICAL,
            spacing: 6,
            hexpand: true,
            css_classes: ['proclip-win-panel'],
        });
        settingsSplit.append(setRight);
        setRight.append(new Gtk.Label({
            label: 'Help & Shortcuts',
            xalign: 0,
            css_classes: ['proclip-win-title'],
        }));
        setRight.append(new Gtk.Label({
            label: '• Win + J         : Open Clipboard History\n• Win + Alt + J   : Open Pinned Snippets\n• Expand          : ;key auto-pastes (Ctrl+V)\n• Auto-Start      : HKCU\\Run --background',
            xalign: 0,
            yalign: 0,
            wrap: true,
            css_classes: ['proclip-win-mono'],
        }));

        const footerHint = new Gtk.Label({
            label: '↑/↓ Select   •   Enter Copy (;key auto-pastes)   •   Ctrl+P Pin   •   Ctrl+E Expand   •   Esc Close',
            xalign: 0,
            ellipsize: 3,
            css_classes: ['proclip-win-muted'],
        });
        card.append(footerHint);

        const switchPreviewTab = tab => {
            activeTab = tab;
            for (const [k, btn] of Object.entries(tabButtons)) {
                if (k === tab)
                    btn.add_css_class('active');
                else
                    btn.remove_css_class('active');
            }
            if (tab === 'history' || tab === 'pinned') {
                bodyStack.set_visible_child_name('main');
                searchPill.visible = true;
                searchPill.label = tab === 'pinned'
                    ? 'Search pinned snippets... (;key auto-pastes)'
                    : 'Search clipboard... (;key auto-pastes)';
                renderRows();
            } else if (tab === 'expand') {
                bodyStack.set_visible_child_name('expand');
                searchPill.visible = false;
            } else {
                bodyStack.set_visible_child_name('settings');
                searchPill.visible = false;
            }
        };

        for (const [k, btn] of Object.entries(tabButtons))
            btn.connect('clicked', () => switchPreviewTab(k));

        const cssProvider = new Gtk.CssProvider();
        const display = Gdk.Display.get_default();
        if (display)
            Gtk.StyleContext.add_provider_for_display(display, cssProvider, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION);

        const palMap = {
            'win-glass': {
                name: 'Liquid Obsidian',
                bgTop: [17, 25, 42], bgBot: [10, 15, 28],
                panel: [24, 34, 56], input: [14, 21, 37], btn: [28, 39, 63],
                borderRgb: [56, 189, 248], accentTop: '#38bdf8', accentBot: '#0284c7',
                fg: '#e8f1ff', darkFg: '#f8fcff', muted: '#8ba3c7', gold: '#fbbf24',
                rimRgb: [186, 230, 253], codeBg: [8, 12, 24],
            },
            kanagawa: {
                name: 'Kanagawa Dark',
                bgTop: [31, 31, 40], bgBot: [20, 20, 28],
                panel: [42, 42, 55], input: [26, 26, 36], btn: [52, 54, 72],
                borderRgb: [126, 156, 216], accentTop: '#7e9cd8', accentBot: '#5c7cb8',
                fg: '#dcd7ba', darkFg: '#181822', muted: '#9399b2', gold: '#e6c384',
                rimRgb: [255, 255, 255], codeBg: [20, 20, 28],
            },
            midnight: {
                name: 'Midnight Blue',
                bgTop: [15, 23, 42], bgBot: [10, 15, 30],
                panel: [30, 41, 59], input: [18, 26, 44], btn: [51, 65, 85],
                borderRgb: [56, 189, 248], accentTop: '#38bdf8', accentBot: '#0284c7',
                fg: '#e2e8f0', darkFg: '#ffffff', muted: '#94a3b8', gold: '#facc15',
                rimRgb: [255, 255, 255], codeBg: [9, 14, 26],
            },
            catppuccin: {
                name: 'Catppuccin Mocha',
                bgTop: [30, 30, 46], bgBot: [20, 20, 34],
                panel: [49, 50, 68], input: [26, 28, 44], btn: [69, 71, 90],
                borderRgb: [180, 190, 254], accentTop: '#b4befe', accentBot: '#8996dc',
                fg: '#cdd6f4', darkFg: '#181825', muted: '#a6adc8', gold: '#f9e2af',
                rimRgb: [255, 255, 255], codeBg: [18, 18, 30],
            },
            nord: {
                name: 'Nord Slate',
                bgTop: [46, 52, 64], bgBot: [34, 39, 50],
                panel: [59, 66, 82], input: [42, 48, 60], btn: [67, 76, 94],
                borderRgb: [136, 192, 208], accentTop: '#88c0d0', accentBot: '#6199aa',
                fg: '#eceff4', darkFg: '#242933', muted: '#a3aec0', gold: '#ebcb8b',
                rimRgb: [255, 255, 255], codeBg: [30, 35, 44],
            },
            light: {
                name: 'Light Clean',
                bgTop: [244, 246, 250], bgBot: [228, 234, 244],
                panel: [255, 255, 255], input: [235, 239, 246], btn: [226, 232, 242],
                borderRgb: [59, 130, 246], accentTop: '#3b82f6', accentBot: '#2563eb',
                fg: '#181e2a', darkFg: '#ffffff', muted: '#646e82', gold: '#b4640a',
                rimRgb: [255, 255, 255], codeBg: [240, 244, 250],
            },
        };

        const updatePreviewStyle = () => {
            const themeKey = settings.get_string('theme-preset');
            const p = palMap[themeKey] || palMap['win-glass'];
            const opacityPct = settings.get_int('glass-opacity');
            const radiusPx = settings.get_int('corner-radius');
            const popupW = settings.get_int('popup-width');
            const popupH = settings.get_int('popup-height');
            const listW = settings.get_int('list-width');
            const fontPx = settings.get_int('font-size-px');
            const borderW = settings.get_int('border-width');
            const borderOpacityPct = settings.get_int('border-opacity');
            const showBrand = settings.get_boolean('show-brand-title');
            const showLineNums = settings.get_boolean('show-line-numbers');
            const dimOn = settings.get_boolean('backdrop-dim');
            const dimPct = settings.get_int('backdrop-dim-opacity');

            const alpha = Math.max(0.35, Math.min(1.0, opacityPct / 100.0));
            const borderAlpha = Math.max(0.0, Math.min(1.0, borderOpacityPct / 100.0));
            const dimAlpha = dimOn ? (dimPct / 100.0) * 0.55 : 0.0;

            const rOuter = radiusPx;
            const rInner = Math.max(0, Math.round(radiusPx * 0.68));
            const rBtn = Math.max(0, Math.round(radiusPx * 0.55));
            const previewListW = Math.max(160, Math.min(310, Math.round((listW / Math.max(560, popupW)) * 590)));
            const previewBodyH = Math.max(170, Math.min(340, Math.round(popupH * 0.42)));

            brandBox.visible = showBrand;
            previewLineNums.visible = showLineNums;
            listCard.width_request = previewListW;
            mainSplit.height_request = previewBodyH;

            sizeReadout.label = `${popupW} × ${popupH} px  •  ${opacityPct}% glass  •  ${radiusPx} px radius`;

            dropdownValueLabels.theme.label = p.name;
            dropdownValueLabels.opacity.label = `${opacityPct}% (Liquid Glass)`;
            dropdownValueLabels.corners.label = `${radiusPx} px`;
            dropdownValueLabels.font.label = `${fontPx} px`;
            dropdownValueLabels.size.label = `${popupW} × ${popupH} (list ${listW})`;

            const rgba = (arr, a) => `rgba(${arr[0]}, ${arr[1]}, ${arr[2]}, ${a.toFixed(2)})`;
            const panelAlpha = Math.min(0.98, alpha + 0.04);
            const borderColor = rgba(p.borderRgb, borderAlpha);
            const rimColor = rgba(p.rimRgb, borderAlpha * 0.55);
            const rowSubColor = rgba(p.borderRgb, 0.24);
            const isLight = themeKey === 'light';
            const rowBg = isLight ? 'rgba(255, 255, 255, 0.65)' : 'rgba(30, 44, 72, 0.46)';
            const rowBorder = isLight ? 'rgba(59, 130, 246, 0.22)' : 'rgba(148, 178, 224, 0.20)';

            const css = `
                .proclip-win-stage {
                    border-radius: 16px;
                    padding: 18px;
                    background: linear-gradient(135deg,
                        rgba(${Math.round(43 * (1 - dimAlpha))}, ${Math.round(58 * (1 - dimAlpha))}, ${Math.round(118 * (1 - dimAlpha))}, 1) 0%,
                        rgba(${Math.round(78 * (1 - dimAlpha))}, ${Math.round(36 * (1 - dimAlpha))}, ${Math.round(104 * (1 - dimAlpha))}, 1) 50%,
                        rgba(${Math.round(24 * (1 - dimAlpha))}, ${Math.round(86 * (1 - dimAlpha))}, ${Math.round(114 * (1 - dimAlpha))}, 1) 100%);
                }
                .proclip-win-card {
                    border-radius: ${rOuter}px;
                    padding: 14px;
                    background: linear-gradient(180deg, ${rgba(p.bgTop, alpha)} 0%, ${rgba(p.bgBot, Math.min(1.0, alpha + 0.04))} 100%);
                    border: ${borderW}px solid ${borderColor};
                    color: ${p.fg};
                    box-shadow: 0 18px 42px rgba(0, 0, 0, 0.55), inset 0 1px 0 ${rimColor};
                    font-size: ${fontPx}px;
                }
                .proclip-win-brand {
                    padding: 4px 8px;
                }
                .proclip-win-brand-title {
                    font-weight: 800;
                    font-size: ${fontPx + 3}px;
                    color: ${p.fg};
                }
                .proclip-win-panel {
                    border-radius: ${rInner}px;
                    padding: 9px;
                    background: ${rgba(p.panel, panelAlpha * 0.72)};
                    border: 1px solid ${rowSubColor};
                    box-shadow: inset 0 1px 0 ${rimColor};
                }
                .proclip-win-codebox {
                    border-radius: ${Math.max(4, rInner - 3)}px;
                    padding: 10px 12px;
                    background: ${rgba(p.codeBg, Math.min(0.95, alpha + 0.06))};
                    border: 1px solid ${rowBorder};
                }
                .proclip-win-linenums {
                    font-family: monospace;
                    font-size: ${Math.max(9, fontPx - 1)}px;
                    color: ${p.muted};
                    padding-right: 6px;
                    border-right: 1px solid ${rowBorder};
                }
                .proclip-win-input, .proclip-win-combo {
                    border-radius: ${rBtn}px;
                    padding: 6px 10px;
                    background: ${rgba(p.input, 0.84)};
                    border: 1px solid ${rowBorder};
                    color: ${p.fg};
                    box-shadow: inset 0 1px 0 ${rimColor};
                }
                .proclip-win-tab, .proclip-win-gear, .proclip-win-action {
                    border-radius: ${rBtn}px;
                    padding: 5px 11px;
                    font-weight: 600;
                    background: ${rgba(p.btn, 0.78)};
                    color: ${p.fg};
                    border: 1px solid ${rowBorder};
                    box-shadow: inset 0 1px 0 ${rimColor};
                }
                .proclip-win-action.pinned {
                    color: ${p.gold};
                    border-color: ${borderColor};
                }
                .proclip-win-tab.active, .proclip-win-gear.active, .proclip-win-pill-accent {
                    border-radius: ${rBtn}px;
                    padding: 5px 11px;
                    font-weight: bold;
                    background: linear-gradient(180deg, ${p.accentTop} 0%, ${p.accentBot} 100%);
                    color: ${p.darkFg};
                    border: 1px solid ${p.accentTop};
                    box-shadow: 0 0 14px ${rgba(p.borderRgb, 0.40)}, inset 0 1px 0 rgba(255,255,255,0.45);
                }
                .proclip-win-row {
                    border-radius: ${Math.max(4, rBtn)}px;
                    padding: 7px 10px;
                    background: ${rowBg};
                    color: ${p.fg};
                    border: 1px solid ${rowBorder};
                    box-shadow: none;
                }
                .proclip-win-row-title {
                    font-size: ${fontPx}px;
                }
                .proclip-win-row-sub {
                    font-size: ${Math.max(9, fontPx - 2)}px;
                    color: ${p.muted};
                }
                .proclip-win-row.pinned-item .proclip-win-row-sub {
                    color: ${p.gold};
                }
                .proclip-win-row.active {
                    background: linear-gradient(180deg, ${p.accentTop} 0%, ${p.accentBot} 100%);
                    color: ${p.darkFg};
                    font-weight: bold;
                    border: 1px solid ${p.accentTop};
                    box-shadow: 0 0 16px ${rgba(p.borderRgb, 0.42)}, inset 0 1px 0 rgba(255,255,255,0.40);
                }
                .proclip-win-row.active .proclip-win-row-sub {
                    color: ${p.darkFg};
                    opacity: 0.88;
                }
                .proclip-win-muted {
                    font-size: ${Math.max(10, fontPx - 1)}px;
                    color: ${p.muted};
                }
                .proclip-win-title {
                    font-weight: bold;
                    font-size: ${fontPx + 1}px;
                    color: ${p.fg};
                }
                .proclip-win-mono {
                    font-family: monospace;
                    font-size: ${fontPx}px;
                    color: ${p.fg};
                }
            `;
            cssProvider.load_from_string(css, -1);
        };

        for (const k of [
            'theme-preset',
            'glass-opacity',
            'corner-radius',
            'popup-width',
            'popup-height',
            'list-width',
            'font-size-px',
            'border-width',
            'border-opacity',
            'show-line-numbers',
            'show-brand-title',
            'backdrop-dim',
            'backdrop-dim-opacity',
        ])
            signalIds.push(settings.connect(`changed::${k}`, updatePreviewStyle));

        window.connect('close-request', () => {
            if (copyTimerId) {
                GLib.source_remove(copyTimerId);
                copyTimerId = 0;
            }
            if (display)
                Gtk.StyleContext.remove_provider_for_display(display, cssProvider);
            return false;
        });

        switchPreviewTab('history');
        updatePreviewStyle();
    }

    _makeScaleRow(settings, signalIds, key, title, subtitle, lower, upper, step, formatFn) {
        const current = settings.get_int(key);
        const adjustment = new Gtk.Adjustment({
            lower,
            upper,
            step_increment: step,
            page_increment: step * 5,
            value: current,
        });

        const row = new Adw.ActionRow({
            title,
            subtitle,
        });

        const suffixBox = new Gtk.Box({
            orientation: Gtk.Orientation.HORIZONTAL,
            spacing: 8,
            valign: Gtk.Align.CENTER,
        });

        const scale = new Gtk.Scale({
            orientation: Gtk.Orientation.HORIZONTAL,
            adjustment,
            draw_value: false,
            digits: 0,
            width_request: 170,
            valign: Gtk.Align.CENTER,
        });

        const valLabel = new Gtk.Label({
            label: formatFn(current),
            width_chars: 7,
            xalign: 1,
            valign: Gtk.Align.CENTER,
            css_classes: ['dim-label', 'numeric'],
        });

        suffixBox.append(scale);
        suffixBox.append(valLabel);
        row.add_suffix(suffixBox);

        let updating = false;
        scale.connect('value-changed', () => {
            if (updating)
                return;
            const rounded = Math.round(scale.get_value());
            valLabel.label = formatFn(rounded);
            if (settings.get_int(key) !== rounded) {
                updating = true;
                settings.set_int(key, rounded);
                updating = false;
            }
        });

        const sigId = settings.connect(`changed::${key}`, () => {
            const val = settings.get_int(key);
            valLabel.label = formatFn(val);
            if (!updating && Math.round(scale.get_value()) !== val) {
                updating = true;
                scale.set_value(val);
                updating = false;
            }
        });
        signalIds.push(sigId);

        return row;
    }

    _makeChoiceRow(settings, signalIds, key, title, subtitle, options, onSelect = null) {
        const model = Gtk.StringList.new(options.map(o => o.label));
        const current = settings.get_string(key);
        const initialIdx = Math.max(0, options.findIndex(o => o.value === current));

        const row = new Adw.ComboRow({
            title,
            subtitle,
            model,
            selected: initialIdx,
        });

        let updating = false;
        row.connect('notify::selected', () => {
            if (updating)
                return;
            const opt = options[row.get_selected()];
            if (opt) {
                settings.set_string(key, opt.value);
                if (onSelect)
                    onSelect(opt.value);
            }
        });

        const sigId = settings.connect(`changed::${key}`, () => {
            const val = settings.get_string(key);
            const idx = options.findIndex(o => o.value === val);
            if (idx >= 0 && row.get_selected() !== idx) {
                updating = true;
                row.set_selected(idx);
                updating = false;
            }
        });
        signalIds.push(sigId);

        return row;
    }

    _makeShortcutRow(parentWindow, settings, signalIds, key, title, subtitle) {
        const row = new Adw.ActionRow({
            title,
            subtitle,
            activatable: true,
        });

        const suffixBox = new Gtk.Box({
            orientation: Gtk.Orientation.HORIZONTAL,
            spacing: 6,
            valign: Gtk.Align.CENTER,
        });

        const shortcutLabel = new Gtk.ShortcutLabel({
            accelerator: settings.get_strv(key)[0] || '',
            disabled_text: 'Disabled',
            valign: Gtk.Align.CENTER,
        });
        suffixBox.append(shortcutLabel);

        const editBtn = new Gtk.Button({
            icon_name: 'document-edit-symbolic',
            tooltip_text: 'Type accelerator manually (e.g. <Super>v)',
            valign: Gtk.Align.CENTER,
            css_classes: ['flat'],
        });
        editBtn.connect('clicked', () => {
            this._openManualShortcutDialog(parentWindow, settings, key, title);
        });
        suffixBox.append(editBtn);

        const resetBtn = new Gtk.Button({
            icon_name: 'edit-undo-symbolic',
            tooltip_text: 'Reset to default shortcut',
            valign: Gtk.Align.CENTER,
            css_classes: ['flat'],
        });
        resetBtn.connect('clicked', () => {
            settings.reset(key);
        });
        suffixBox.append(resetBtn);

        row.add_suffix(suffixBox);
        row.connect('activated', () => {
            this._openCaptureShortcutDialog(parentWindow, settings, key, title);
        });

        const sigId = settings.connect(`changed::${key}`, () => {
            shortcutLabel.set_accelerator(settings.get_strv(key)[0] || '');
        });
        signalIds.push(sigId);

        return row;
    }

    _openCaptureShortcutDialog(parentWindow, settings, key, title) {
        const dialog = new Adw.Window({
            title: `Set Shortcut: ${title}`,
            modal: true,
            transient_for: parentWindow,
            default_width: 400,
            default_height: 220,
            resizable: false,
        });

        const root = new Gtk.Box({
            orientation: Gtk.Orientation.VERTICAL,
            spacing: 0,
        });
        dialog.set_content(root);

        const headerBar = new Adw.HeaderBar({
            show_end_title_buttons: true,
            show_start_title_buttons: false,
        });
        root.append(headerBar);

        const body = new Gtk.Box({
            orientation: Gtk.Orientation.VERTICAL,
            spacing: 12,
            margin_top: 24,
            margin_bottom: 24,
            margin_start: 24,
            margin_end: 24,
            valign: Gtk.Align.CENTER,
            vexpand: true,
        });
        root.append(body);

        body.append(new Gtk.Image({
            icon_name: 'preferences-desktop-keyboard-shortcuts-symbolic',
            pixel_size: 48,
        }));

        const prompt = new Gtk.Label({
            label: `Press new shortcut for "${title}"`,
            css_classes: ['title-3'],
            wrap: true,
            justify: Gtk.Justification.CENTER,
        });
        body.append(prompt);

        const hint = new Gtk.Label({
            label: 'Press Esc to cancel  •  Backspace to disable',
            css_classes: ['dim-label'],
            wrap: true,
            justify: Gtk.Justification.CENTER,
        });
        body.append(hint);

        let inhibitedSurface = null;
        dialog.connect('map', () => {
            try {
                const surface = dialog.get_surface();
                if (surface && typeof surface.inhibit_system_shortcuts === 'function') {
                    surface.inhibit_system_shortcuts(null);
                    inhibitedSurface = surface;
                }
            } catch (_e) {
            }
        });

        const restoreShortcuts = () => {
            if (inhibitedSurface) {
                try {
                    inhibitedSurface.restore_system_shortcuts();
                } catch (_e) {
                }
                inhibitedSurface = null;
            }
        };

        dialog.connect('close-request', () => {
            restoreShortcuts();
            return false;
        });

        const keyCtrl = new Gtk.EventControllerKey({
            propagation_phase: Gtk.PropagationPhase.CAPTURE,
        });
        keyCtrl.connect('key-pressed', (_ctrl, keyval, _keycode, state) => {
            if (MODIFIER_KEYVALS.has(keyval))
                return Gdk.EVENT_STOP;

            const mods = state & Gtk.accelerator_get_default_mod_mask();
            const lowerKeyval = Gdk.keyval_to_lower(keyval);

            if (lowerKeyval === Gdk.KEY_Escape && mods === 0) {
                restoreShortcuts();
                dialog.close();
                return Gdk.EVENT_STOP;
            }

            if (lowerKeyval === Gdk.KEY_BackSpace && mods === 0) {
                settings.set_strv(key, []);
                restoreShortcuts();
                dialog.close();
                return Gdk.EVENT_STOP;
            }

            if (mods === 0 && !isFunctionKey(lowerKeyval)) {
                hint.set_text('Include a modifier like Super, Ctrl, or Alt (or Esc to cancel)');
                return Gdk.EVENT_STOP;
            }

            if (!Gtk.accelerator_valid(lowerKeyval, mods)) {
                hint.set_text('That key combination cannot be used as a shortcut');
                return Gdk.EVENT_STOP;
            }

            const accel = Gtk.accelerator_name(lowerKeyval, mods);
            if (!accel) {
                hint.set_text('Unable to encode shortcut; try another combination');
                return Gdk.EVENT_STOP;
            }

            settings.set_strv(key, [accel]);
            restoreShortcuts();
            dialog.close();
            return Gdk.EVENT_STOP;
        });
        dialog.add_controller(keyCtrl);

        dialog.present();
    }

    _openManualShortcutDialog(parentWindow, settings, key, title) {
        const dialog = new Adw.Window({
            title: `Edit Shortcut: ${title}`,
            modal: true,
            transient_for: parentWindow,
            default_width: 420,
            default_height: 200,
            resizable: false,
        });

        const root = new Gtk.Box({
            orientation: Gtk.Orientation.VERTICAL,
            spacing: 0,
        });
        dialog.set_content(root);

        const headerBar = new Adw.HeaderBar();
        root.append(headerBar);

        const body = new Gtk.Box({
            orientation: Gtk.Orientation.VERTICAL,
            spacing: 12,
            margin_top: 18,
            margin_bottom: 18,
            margin_start: 18,
            margin_end: 18,
        });
        root.append(body);

        const current = settings.get_strv(key)[0] || '';
        const entry = new Gtk.Entry({
            text: current,
            placeholder_text: 'e.g. <Super>v or <Super><Shift>v (empty = disabled)',
            hexpand: true,
        });
        body.append(entry);

        const errorLabel = new Gtk.Label({
            label: 'GTK accelerator format: <Super>v, <Control><Alt>v, <Super><Shift>v',
            css_classes: ['dim-label'],
            xalign: 0,
            wrap: true,
        });
        body.append(errorLabel);

        const btnBox = new Gtk.Box({
            orientation: Gtk.Orientation.HORIZONTAL,
            spacing: 8,
            halign: Gtk.Align.END,
        });
        body.append(btnBox);

        const cancelBtn = new Gtk.Button({label: 'Cancel'});
        cancelBtn.connect('clicked', () => dialog.close());
        btnBox.append(cancelBtn);

        const saveBtn = new Gtk.Button({
            label: 'Save',
            css_classes: ['suggested-action'],
        });
        const trySave = () => {
            const val = entry.get_text().trim();
            if (!val) {
                settings.set_strv(key, []);
                dialog.close();
                return;
            }
            const [ok, keyval, mods] = Gtk.accelerator_parse(val);
            if (!ok || !keyval || !Gtk.accelerator_valid(keyval, mods)) {
                errorLabel.set_text('Invalid accelerator. Example: <Super>v or <Control><Shift>v');
                return;
            }
            const canonical = Gtk.accelerator_name(keyval, mods) || val;
            settings.set_strv(key, [canonical]);
            dialog.close();
        };
        saveBtn.connect('clicked', trySave);
        entry.connect('activate', trySave);
        btnBox.append(saveBtn);

        dialog.present();
        entry.grab_focus();
    }
}

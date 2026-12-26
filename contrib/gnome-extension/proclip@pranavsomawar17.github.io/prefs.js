import Adw from 'gi://Adw';
import Gdk from 'gi://Gdk';
import Gio from 'gi://Gio';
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
            description: 'Customize the ProClip popup GUI colors, size, typography, and corners.',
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
            'Popup size',
            'Dimensions of the centered clipboard popup',
            [
                {value: 'compact', label: 'Compact (640 × 400)'},
                {value: 'default', label: 'Default (760 × 470)'},
                {value: 'large', label: 'Large (920 × 560)'},
            ]
        ));

        lookGroup.add(this._makeChoiceRow(
            settings,
            signalIds,
            'font-size',
            'Text size',
            'Font size for clipboard list entries and preview text',
            [
                {value: 'small', label: 'Small'},
                {value: 'default', label: 'Default'},
                {value: 'large', label: 'Large'},
            ]
        ));

        lookGroup.add(this._makeChoiceRow(
            settings,
            signalIds,
            'corner-style',
            'Corner style',
            'Border radius of the popup card and inner controls',
            [
                {value: 'rounded', label: 'Rounded'},
                {value: 'subtle', label: 'Subtle'},
                {value: 'square', label: 'Square'},
            ]
        ));

        this._addWindowsPreviewGroup(appearancePage, settings, signalIds, window);

        const visibilityGroup = new Adw.PreferencesGroup({
            title: 'Visibility',
        });
        appearancePage.add(visibilityGroup);

        const showIndicatorRow = new Adw.SwitchRow({
            title: 'Show top bar icon',
            subtitle: 'Display the ProClip clipboard button in the GNOME top panel',
        });
        settings.bind('show-indicator', showIndicatorRow, 'active', Gio.SettingsBindFlags.DEFAULT);
        visibilityGroup.add(showIndicatorRow);

        const backdropDimRow = new Adw.SwitchRow({
            title: 'Dim background behind popup',
            subtitle: 'Subtly darken the screen behind the centered ProClip card',
        });
        settings.bind('backdrop-dim', backdropDimRow, 'active', Gio.SettingsBindFlags.DEFAULT);
        visibilityGroup.add(backdropDimRow);

        const resetGroup = new Adw.PreferencesGroup();
        appearancePage.add(resetGroup);

        const resetRow = new Adw.ActionRow({
            title: 'Reset appearance to defaults',
            subtitle: 'Restore default Kanagawa Dark theme, size, corners, and visibility',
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
                'show-indicator',
                'backdrop-dim',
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
            title: 'Windows UI Preview',
            description: 'Interactive preview of the Windows (proclip-win.exe) Liquid Glass UI and Settings dropdowns. Syncs with Color theme, Text size, and Corners above.',
        });
        appearancePage.add(previewGroup);

        const backdropOptions = [
            {label: 'Liquid Glass (Translucent)', alpha: 0.86},
            {label: 'Frosted Subtle (Crisp)', alpha: 0.94},
            {label: 'Solid Matte (Opaque)', alpha: 1.0},
        ];
        const backdropModel = Gtk.StringList.new(backdropOptions.map(b => b.label));
        const backdropRow = new Adw.ComboRow({
            title: 'Windows Backdrop Preview',
            subtitle: 'Preview translucent Acrylic/Layered opacity on the Windows popup',
            model: backdropModel,
            selected: 0,
        });
        previewGroup.add(backdropRow);

        const stage = new Gtk.Box({
            orientation: Gtk.Orientation.VERTICAL,
            margin_top: 10,
            css_classes: ['proclip-win-stage'],
        });
        previewGroup.add(stage);

        const card = new Gtk.Box({
            orientation: Gtk.Orientation.VERTICAL,
            spacing: 10,
            css_classes: ['proclip-win-card'],
        });
        stage.append(card);

        // Top nav tabs + search pill
        const header = new Gtk.Box({
            orientation: Gtk.Orientation.HORIZONTAL,
            spacing: 6,
        });
        card.append(header);

        let activeTab = 'history';
        let selectedRowIdx = 0;

        const tabButtons = {};
        for (const [key, label] of [
            ['history', 'History'],
            ['pinned', 'Pinned'],
            ['expand', 'Expand'],
            ['settings', 'Settings'],
        ]) {
            const btn = new Gtk.Button({
                label,
                css_classes: ['proclip-win-tab'],
            });
            header.append(btn);
            tabButtons[key] = btn;
        }

        const searchPill = new Gtk.Label({
            label: 'Search Clipboard... (Enter = Copy, Ctrl+P = Pin)',
            xalign: 0,
            hexpand: true,
            ellipsize: 3,
            css_classes: ['proclip-win-input'],
        });
        header.append(searchPill);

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
            spacing: 4,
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
            spacing: 8,
        });
        previewCard.append(previewHead);

        const previewMeta = new Gtk.Label({
            label: 'text/plain;charset=utf-8  •  38 B  •  Copy only',
            xalign: 0,
            hexpand: true,
            ellipsize: 3,
            css_classes: ['proclip-win-muted'],
        });
        previewHead.append(previewMeta);

        const previewPinBtn = new Gtk.Label({
            label: 'Pin',
            css_classes: ['proclip-win-pill-accent'],
        });
        previewHead.append(previewPinBtn);

        const previewBody = new Gtk.Label({
            label: 'https://github.com/pranavsomawar17/ProClip',
            xalign: 0,
            yalign: 0,
            wrap: true,
            vexpand: true,
            css_classes: ['proclip-win-mono'],
        });
        previewCard.append(previewBody);

        const sampleRows = [
            {
                text: 'https://github.com/pranavsomawar17/ProClip',
                meta: 'text/plain;charset=utf-8  •  44 B  •  Copy only',
                pinned: false,
                body: 'https://github.com/pranavsomawar17/ProClip',
            },
            {
                text: '[PIN] pranav@example.com',
                meta: 'text/plain;charset=utf-8  •  18 B  •  Copy only',
                pinned: true,
                body: 'pranav@example.com',
            },
            {
                text: '[PIN] ssh-ed25519 AAAA...proclip-demo',
                meta: 'text/plain;charset=utf-8  •  34 B  •  Copy only',
                pinned: true,
                body: 'ssh-ed25519 AAAA...proclip-demo',
            },
            {
                text: 'Screenshot 1920x1080 (PNG)',
                meta: 'image/png  •  184 KB  •  Copy only',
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
                btn.label = item.text;
                if (i === selectedRowIdx) {
                    btn.add_css_class('active');
                    previewMeta.label = item.meta;
                    previewBody.label = item.body;
                    previewPinBtn.label = item.pinned ? 'Pinned' : 'Pin';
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
            const rBtn = new Gtk.Button({
                label: sampleRows[i].text,
                css_classes: ['proclip-win-row'],
            });
            const child = rBtn.get_child();
            if (child instanceof Gtk.Label) {
                child.xalign = 0;
                child.ellipsize = 3;
            }
            rBtn.connect('clicked', () => {
                selectedRowIdx = i;
                renderRows();
            });
            listCard.append(rBtn);
            rowButtons.push(rBtn);
        }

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
            width_request: 255,
            css_classes: ['proclip-win-panel'],
        });
        settingsSplit.append(setLeft);

        setLeft.append(new Gtk.Label({
            label: 'Appearance & UI (applies immediately)',
            xalign: 0,
            css_classes: ['proclip-win-muted'],
        }));

        const dropdownValueLabels = {};
        for (const [key, title, val] of [
            ['theme', 'Theme', 'Liquid Obsidian'],
            ['backdrop', 'Backdrop', 'Liquid Glass (Translucent)'],
            ['font', 'Text Size', 'Default (12pt)'],
            ['size', 'Window Size', 'Default (900x560)'],
            ['corners', 'Corners', 'Curved (Rounded)'],
            ['autostart', 'Auto-Start', 'Start Silently (Fast)'],
        ]) {
            const row = new Gtk.Box({
                orientation: Gtk.Orientation.HORIZONTAL,
                spacing: 6,
            });
            row.append(new Gtk.Label({
                label: title,
                xalign: 0,
                width_request: 82,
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
            label: 'Enter / DblClick: Copy (;expand auto-pastes)  •  Ctrl+P: Pin  •  Esc: Close',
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
                    ? 'Search pinned snippets... (Enter = Copy)'
                    : 'Search Clipboard... (Enter = Copy, Ctrl+P = Pin)';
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
                bgTop: [24, 28, 42], bgBot: [13, 15, 24],
                panel: [33, 38, 54], input: [24, 28, 40], btn: [42, 47, 66],
                border: '#7aa8f8', accentTop: '#7aa8f8', accentBot: '#5282dc',
                fg: '#ecf1fa', darkFg: '#0e121c', muted: '#9aa6c2', gold: '#f4d080',
                rim: 'rgba(255,255,255,0.22)',
            },
            kanagawa: {
                name: 'Kanagawa Dark',
                bgTop: [31, 31, 40], bgBot: [20, 20, 28],
                panel: [42, 42, 55], input: [36, 36, 48], btn: [52, 54, 72],
                border: '#7e9cd8', accentTop: '#7e9cd8', accentBot: '#5c7cb8',
                fg: '#dcd7ba', darkFg: '#181822', muted: '#9399b2', gold: '#e6c384',
                rim: 'rgba(255,255,255,0.18)',
            },
            midnight: {
                name: 'Midnight Blue',
                bgTop: [15, 23, 42], bgBot: [10, 15, 30],
                panel: [30, 41, 59], input: [22, 32, 50], btn: [51, 65, 85],
                border: '#38bdf8', accentTop: '#38bdf8', accentBot: '#0284c7',
                fg: '#e2e8f0', darkFg: '#0f172a', muted: '#94a3b8', gold: '#facc15',
                rim: 'rgba(255,255,255,0.20)',
            },
            catppuccin: {
                name: 'Catppuccin Mocha',
                bgTop: [30, 30, 46], bgBot: [20, 20, 34],
                panel: [49, 50, 68], input: [36, 39, 58], btn: [69, 71, 90],
                border: '#b4befe', accentTop: '#b4befe', accentBot: '#8996dc',
                fg: '#cdd6f4', darkFg: '#181825', muted: '#a6adc8', gold: '#f9e2af',
                rim: 'rgba(255,255,255,0.18)',
            },
            nord: {
                name: 'Nord Slate',
                bgTop: [46, 52, 64], bgBot: [34, 39, 50],
                panel: [59, 66, 82], input: [52, 58, 72], btn: [67, 76, 94],
                border: '#88c0d0', accentTop: '#88c0d0', accentBot: '#6199aa',
                fg: '#eceff4', darkFg: '#242933', muted: '#a3aec0', gold: '#ebcb8b',
                rim: 'rgba(255,255,255,0.18)',
            },
            light: {
                name: 'Light Clean',
                bgTop: [244, 246, 250], bgBot: [228, 234, 244],
                panel: [255, 255, 255], input: [235, 239, 246], btn: [226, 232, 242],
                border: '#3b82f6', accentTop: '#3b82f6', accentBot: '#2563eb',
                fg: '#181e2a', darkFg: '#ffffff', muted: '#646e82', gold: '#b4640a',
                rim: 'rgba(255,255,255,0.85)',
            },
        };

        const updatePreviewStyle = () => {
            const themeKey = settings.get_string('theme-preset');
            const cornerKey = settings.get_string('corner-style');
            const fontKey = settings.get_string('font-size');
            const p = palMap[themeKey] || palMap['win-glass'];
            const backdrop = backdropOptions[backdropRow.get_selected()] || backdropOptions[0];
            const alpha = backdrop.alpha;

            const rOuter = cornerKey === 'square' ? 3 : cornerKey === 'subtle' ? 9 : 16;
            const rInner = cornerKey === 'square' ? 2 : cornerKey === 'subtle' ? 7 : 12;
            const fontPx = fontKey === 'small' ? 11 : fontKey === 'large' ? 14 : 12;

            dropdownValueLabels.theme.label = p.name;
            dropdownValueLabels.backdrop.label = backdrop.label;
            dropdownValueLabels.font.label = fontKey === 'small' ? 'Compact (11pt)' : fontKey === 'large' ? 'Large (14pt)' : 'Default (12pt)';
            dropdownValueLabels.corners.label = cornerKey === 'square' ? 'Square (Sharp)' : 'Curved (Rounded)';

            const rgba = (arr, a) => `rgba(${arr[0]}, ${arr[1]}, ${arr[2]}, ${a})`;
            const panelAlpha = Math.min(1.0, alpha + 0.04);

            const css = `
                .proclip-win-stage {
                    border-radius: 14px;
                    padding: 16px;
                    background: linear-gradient(135deg, #2b3a67 0%, #492857 48%, #1d4e5f 100%);
                }
                .proclip-win-card {
                    border-radius: ${rOuter}px;
                    padding: 14px;
                    background: linear-gradient(180deg, ${rgba(p.bgTop, alpha)} 0%, ${rgba(p.bgBot, alpha)} 100%);
                    border: 2px solid ${p.border};
                    color: ${p.fg};
                    box-shadow: 0 14px 34px rgba(0, 0, 0, 0.50), inset 0 1px 0 ${p.rim};
                    font-size: ${fontPx}px;
                }
                .proclip-win-panel {
                    border-radius: ${rInner}px;
                    padding: 10px;
                    background: ${rgba(p.panel, panelAlpha)};
                    border: 1px solid rgba(130, 148, 184, 0.32);
                    box-shadow: inset 0 1px 0 ${p.rim};
                }
                .proclip-win-input, .proclip-win-combo {
                    border-radius: ${Math.max(2, rInner - 2)}px;
                    padding: 5px 9px;
                    background: ${rgba(p.input, 0.94)};
                    border: 1px solid rgba(130, 148, 184, 0.40);
                    color: ${p.fg};
                    box-shadow: inset 0 1px 0 ${p.rim};
                }
                .proclip-win-tab {
                    border-radius: ${Math.max(2, rInner - 1)}px;
                    padding: 5px 11px;
                    font-weight: bold;
                    background: ${rgba(p.btn, 0.92)};
                    color: ${p.fg};
                    border: 1px solid rgba(130, 148, 184, 0.35);
                    box-shadow: inset 0 1px 0 ${p.rim};
                }
                .proclip-win-tab.active, .proclip-win-pill-accent {
                    border-radius: ${Math.max(2, rInner - 1)}px;
                    padding: 5px 11px;
                    font-weight: bold;
                    background: linear-gradient(180deg, ${p.accentTop} 0%, ${p.accentBot} 100%);
                    color: ${p.darkFg};
                    border: 1px solid ${p.border};
                    box-shadow: inset 0 1px 0 rgba(255,255,255,0.45);
                }
                .proclip-win-row {
                    border-radius: ${Math.max(2, rInner - 3)}px;
                    padding: 6px 9px;
                    background: transparent;
                    color: ${p.fg};
                    border: none;
                    box-shadow: none;
                }
                .proclip-win-row.pinned-item {
                    color: ${p.gold};
                }
                .proclip-win-row.active {
                    background: linear-gradient(180deg, ${p.accentTop} 0%, ${p.accentBot} 100%);
                    color: ${p.darkFg};
                    font-weight: bold;
                    box-shadow: inset 0 1px 0 rgba(255,255,255,0.40);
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

        for (const k of ['theme-preset', 'corner-style', 'font-size']) {
            signalIds.push(settings.connect(`changed::${k}`, updatePreviewStyle));
        }
        backdropRow.connect('notify::selected', updatePreviewStyle);

        window.connect('close-request', () => {
            if (display)
                Gtk.StyleContext.remove_provider_for_display(display, cssProvider);
            return false;
        });

        switchPreviewTab('history');
        updatePreviewStyle();
    }

    _makeChoiceRow(settings, signalIds, key, title, subtitle, options) {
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
            if (opt)
                settings.set_string(key, opt.value);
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

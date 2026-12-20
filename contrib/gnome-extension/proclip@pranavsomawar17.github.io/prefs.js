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

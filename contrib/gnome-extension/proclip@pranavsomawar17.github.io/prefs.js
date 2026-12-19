import Adw from 'gi://Adw';
import Gio from 'gi://Gio';
import Gtk from 'gi://Gtk';

import {ExtensionPreferences} from 'resource:///org/gnome/Shell/Extensions/js/extensions/prefs.js';

export default class ProClipPreferences extends ExtensionPreferences {
    fillPreferencesWindow(window) {
        const settings = this.getSettings();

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
            title: 'Shortcuts',
            description: 'GTK accelerator format (e.g. <Super>v, <Super><Shift>v, <Alt>j)',
        });
        page.add(shortcutsGroup);

        shortcutsGroup.add(this._makeShortcutRow(
            settings,
            'toggle-history-shortcut',
            'Open History'
        ));
        shortcutsGroup.add(this._makeShortcutRow(
            settings,
            'toggle-pinned-shortcut',
            'Open Pinned'
        ));
    }

    _makeShortcutRow(settings, key, title) {
        const current = settings.get_strv(key)[0] || '';
        const row = new Adw.EntryRow({
            title,
            text: current,
            show_apply_button: true,
        });
        row.connect('apply', () => {
            const val = row.get_text().trim();
            settings.set_strv(key, val ? [val] : []);
        });
        return row;
    }
}

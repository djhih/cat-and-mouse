// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
// The settings window. Same entries as on the page for KDE; limits and defaults come from the schema.
import Adw from 'gi://Adw';
import Gdk from 'gi://Gdk';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Gtk from 'gi://Gtk';

import {ExtensionPreferences} from 'resource:///org/gnome/Shell/Extensions/js/extensions/prefs.js';

import {CUSTOM, loadCore, lookOf, parseColor, readConfig} from './config.js';
import {Pose} from './core.js';
import {ACTS, Picture, Stage, dot, portrait} from './preview.js';
import {T} from './strings.js';

const COAT = 60, ROW = 44;   // room for pictures

class Page {
    constructor(window, settings, core) {
        this._window = window;
        this._settings = settings;
        this._core = core;
        this._config = readConfig(settings);
        this._stage = new Stage(core, () => this._config);
        this._pictures = [this._stage];
        settings.connect('changed', () => {
            this._config = readConfig(settings);
            this._pictures.forEach(picture => picture.queue_draw());
        });

        this._page('looks', 'applications-graphics-symbolic', [this._preview(), this._dot(), this._cat()]);
        this._page('reactions', 'input-mouse-symbolic', [this._reactions()]);
        this._page('compatibility', 'preferences-system-symbolic', [this._system()]);
    }

    _page(title, icon_name, groups) {
        const page = new Adw.PreferencesPage({title: T[title], icon_name});
        groups.forEach(group => page.add(group));
        this._window.add(page);
    }

    _group(rows, options = {}) {
        const group = new Adw.PreferencesGroup(options);
        rows.forEach(row => group.add(row));
        return group;
    }

    _picture(room, make) {
        const picture = new Picture(room, make);
        this._pictures.push(picture);
        return picture;
    }

    /** In the chosen coat unless another one is given. */
    _portrait(pose, room = ROW, coat = undefined) {
        return this._picture(room, size => portrait(this._core, lookOf(this._config, coat), pose, size));
    }

    // ---- Rows

    _switch(key, picture = null) {
        const [title, subtitle] = T[key], row = new Adw.SwitchRow({title, subtitle});
        if (picture)
            row.add_prefix(picture);
        this._settings.bind(key, row, 'active', Gio.SettingsBindFlags.DEFAULT);
        return row;
    }

    _limits(key) {
        const [, [lower, upper]] = this._settings.settings_schema.get_key(key).get_range().recursiveUnpack();
        return {lower, upper};
    }

    _slider(key) {
        const row = new Adw.ActionRow({title: T[key]}), adjustment = new Gtk.Adjustment({...this._limits(key), step_increment: 1, page_increment: 5});
        const scale = new Gtk.Scale({adjustment, hexpand: true, width_request: 200, valign: Gtk.Align.CENTER});
        const label = new Gtk.Label({width_chars: 8, xalign: 1, css_classes: ['numeric', 'dim-label']});
        const show = () => (label.label = T.pixels(Math.round(adjustment.value)));
        adjustment.connect('value-changed', show);
        scale.update_property([Gtk.AccessibleProperty.LABEL], [T[key]]);
        this._settings.bind(key, adjustment, 'value', Gio.SettingsBindFlags.DEFAULT);
        show();
        // Scrolling through the page must not change the sliders on the way.
        const controllers = scale.observe_controllers();
        for (let i = controllers.get_n_items() - 1; i >= 0; i--) {
            if (controllers.get_item(i) instanceof Gtk.EventControllerScroll)
                scale.remove_controller(controllers.get_item(i));
        }
        row.add_suffix(scale);
        row.add_suffix(label);
        return row;
    }

    _color(key) {
        const button = new Gtk.ColorDialogButton({dialog: new Gtk.ColorDialog({with_alpha: false}), valign: Gtk.Align.CENTER, tooltip_text: T[key]});
        const show = () => {
            const number = parseColor(this._settings.get_string(key)), rgba = new Gdk.RGBA({alpha: 1});
            [rgba.red, rgba.green, rgba.blue] = [16, 8, 0].map(shift => (number >> shift & 255) / 255);
            if (!button.rgba?.equal(rgba))
                button.rgba = rgba;
        };
        show();
        button.connect('notify::rgba', ({rgba}) => {
            const text = `#${[rgba.red, rgba.green, rgba.blue].map(part => Math.round(part * 255).toString(16).padStart(2, '0')).join('')}`;
            if (text !== this._settings.get_string(key))
                this._settings.set_string(key, text);
        });
        this._settings.connect(`changed::${key}`, show);
        return button;
    }

    // ---- Groups

    _preview() {
        const buttons = new Gtk.FlowBox({
            selection_mode: Gtk.SelectionMode.NONE, min_children_per_line: 6, max_children_per_line: 6, homogeneous: true, column_spacing: 4, row_spacing: 4,
        });
        const chips = ACTS.map((_, i) => {
            const chip = new Gtk.ToggleButton({label: T.acts[i], css_classes: ['flat', 'caption']});
            chip.connect('clicked', () => {
                chips.forEach(other => (other.active = other === chip && chip.active));
                this._stage.perform(chip.active ? i : -1);
            });
            buttons.append(chip);
            return chip;
        });
        const box = new Gtk.Box({orientation: Gtk.Orientation.VERTICAL, spacing: 4, css_classes: ['card'], overflow: Gtk.Overflow.HIDDEN});
        box.append(this._stage);
        buttons.margin_start = buttons.margin_end = buttons.margin_bottom = 8;
        box.append(buttons);
        return this._group([box], GLib.getenv('XDG_SESSION_TYPE') === 'x11' ? {description: T.onlyWayland} : {});
    }

    _dot() {
        const picture = this._picture(ROW, size => dot(this._core, this._config, this._config.dotSize * size / ROW));
        const size = this._slider('dot-size'), color = new Adw.ActionRow({title: T['dot-color']});
        color.add_suffix(this._color('dot-color'));
        for (const row of [size, color])   // grey without a dot
            this._settings.bind('show-dot', row, 'sensitive', Gio.SettingsBindFlags.GET | Gio.SettingsBindFlags.NO_SENSITIVITY);
        return this._group([this._switch('show-dot', picture), size, color, this._switch('show-shapes')], {title: T.dot});
    }

    _cat() {
        const style = new Adw.ComboRow({title: T.style, model: Gtk.StringList.new(T.styles)});
        this._settings.bind('style', style, 'selected', Gio.SettingsBindFlags.DEFAULT);

        const grid = new Gtk.Grid({column_homogeneous: true, row_homogeneous: true, column_spacing: 6, row_spacing: 6, margin_top: 8, margin_bottom: 8, margin_start: 8, margin_end: 8});
        const tiles = T.coats.map((name, i) => {
            const box = new Gtk.Box({orientation: Gtk.Orientation.VERTICAL, spacing: 4, margin_top: 6, margin_bottom: 4});
            box.append(this._portrait(Pose.IDLE, COAT, i));
            box.append(new Gtk.Label({label: name}));
            const tile = new Gtk.ToggleButton({child: box, css_classes: ['flat']});
            tile.update_property([Gtk.AccessibleProperty.LABEL], [`${T.coat}: ${name}`]);
            tile.connect('toggled', () => tile.active && this._settings.set_int('palette', i));
            grid.attach(tile, i % 4, i >> 2, 1, 1);
            return tile;
        });
        tiles.slice(1).forEach(tile => tile.set_group(tiles[0]));
        // The colours of a custom coat take the free eighth place next to its tile, so nothing has to move for them.
        const colors = new Gtk.Grid({row_spacing: 4, column_spacing: 8, halign: Gtk.Align.CENTER, valign: Gtk.Align.CENTER});
        ['fur-color', 'patch-color', 'eye-color'].forEach((key, i) => {
            colors.attach(new Gtk.Label({label: T[key], xalign: 1}), 0, i, 1, 1);
            colors.attach(this._color(key), 1, i, 1, 1);
        });
        grid.attach(colors, 3, 1, 1, 1);
        const choose = () => {
            const coat = this._settings.get_int('palette');
            tiles[coat].active = true;
            colors.visible = coat === CUSTOM;
        };
        this._settings.connect('changed::palette', choose);
        choose();
        const row = new Adw.PreferencesRow({title: T.coat, child: grid, activatable: false});
        return this._group([style, row, this._slider('size')], {title: T.cat});
    }

    _reactions() {
        const rows = [
            ['react-clicks', Pose.SWAT_LEFT], ['react-scroll', Pose.ROLL], ['react-shake', Pose.SPIN_FALL], ['react-purr', Pose.PURR],
            ['react-volume', Pose.MEOW], ['react-busy', Pose.LOAD],
        ].map(([key, pose]) => this._switch(key, this._portrait(pose)));
        const [title, subtitle] = T['sleep-after'];
        const sleep = new Adw.SpinRow({title, subtitle, adjustment: new Gtk.Adjustment({...this._limits('sleep-after'), step_increment: 5, page_increment: 60})});
        sleep.add_prefix(this._portrait(Pose.SLEEP));
        const unit = new Gtk.Label({css_classes: ['dim-label']}), show = () => (unit.label = sleep.value ? T.unit : T.never);
        sleep.connect('notify::value', show);
        sleep.add_suffix(unit);
        this._settings.bind('sleep-after', sleep, 'value', Gio.SettingsBindFlags.DEFAULT);
        show();
        return this._group([...rows, sleep]);
    }

    _system() {
        const [title, subtitle] = T.restore, restore = new Adw.ActionRow({title, subtitle}), button = new Gtk.Button({label: T.restoreButton, valign: Gtk.Align.CENTER});
        button.connect('clicked', () => this._settings.settings_schema.list_keys().forEach(key => this._settings.reset(key)));
        restore.add_suffix(button);
        return this._group([this._switch('pause-in-fullscreen', this._portrait(Pose.SLEEP)), this._shortcut(), restore]);
    }

    _shortcut() {
        const [title, subtitle] = T['toggle-shortcut'], row = new Adw.ActionRow({title, subtitle, activatable: true});
        const label = new Gtk.ShortcutLabel({disabled_text: T.noShortcut, valign: Gtk.Align.CENTER}), show = () => (label.accelerator = this._settings.get_strv('toggle-shortcut')[0] ?? '');
        this._settings.connect('changed::toggle-shortcut', show);
        show();
        row.add_suffix(label);
        row.connect('activated', () => this._askKeys());
        return row;
    }

    _askKeys() {
        const page = new Adw.StatusPage({title: T.pressKeys, description: T.pressHelp, icon_name: 'preferences-desktop-keyboard-shortcuts-symbolic'});
        const dialog = new Adw.Dialog({child: page, content_width: 360, content_height: 330, title: T.pressKeys});
        const keys = new Gtk.EventControllerKey({propagation_phase: Gtk.PropagationPhase.CAPTURE});
        keys.connect('key-pressed', (_, key, code, state) => {
            const modifiers = state & Gtk.accelerator_get_default_mod_mask(), plain = !modifiers;
            const functional = key >= Gdk.KEY_F1 && key <= Gdk.KEY_F35;
            if (plain && key === Gdk.KEY_Escape) {
                dialog.close();
            } else if (plain && key === Gdk.KEY_BackSpace) {
                this._settings.set_strv('toggle-shortcut', []);
                dialog.close();
            } else if (Gtk.accelerator_valid(key, modifiers) && (functional || modifiers & ~Gdk.ModifierType.SHIFT_MASK)) {
                this._settings.set_strv('toggle-shortcut', [Gtk.accelerator_name(Gdk.keyval_to_lower(key), modifiers)]);
                dialog.close();
            }
            return Gdk.EVENT_STOP;
        });
        dialog.add_controller(keys);
        dialog.present(this._window);
    }
}

export default class CatAndMousePreferences extends ExtensionPreferences {
    fillPreferencesWindow(window) {
        window.set_default_size(720, 820);
        window.set_search_enabled(true);
        window._catAndMouse = new Page(window, this.getSettings(), loadCore(this.dir));   // lives as long as the window
    }
}

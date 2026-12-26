// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
// What the extension and its settings window share: the core, and the settings as plain values.
import GLib from 'gi://GLib';

import {Core} from './core.js';

export const CUSTOM = 6;   // coat with colours of its own; the others are in the core

/** @param {Gio.File} directory - of the extension */
export function loadCore(directory) {
    const [, bytes] = directory.get_child('catcore.wasm').load_contents(null);
    return new Core(new WebAssembly.Instance(new WebAssembly.Module(bytes), {}).exports, () => GLib.get_monotonic_time() / 1000);
}

export function parseColor(text) {
    return /^#[0-9a-f]{6}$/i.test(text) ? parseInt(text.slice(1), 16) : 0;
}

/** @param {Gio.Settings} settings */
export function readConfig(settings) {
    const config = {};
    for (const name of settings.settings_schema.list_keys())
        config[name.replace(/-(.)/g, (_, letter) => letter.toUpperCase())] = settings.get_value(name).recursiveUnpack();
    return config;
}

/** The look of a coat, as Core.render() takes it. */
export function lookOf(config, coat = config.palette) {
    return {
        inked: config.style === 1, coat,
        colors: coat === CUSTOM ? [config.furColor, config.patchColor, config.eyeColor].map(parseColor) : null,
    };
}

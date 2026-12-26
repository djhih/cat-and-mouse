// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
// Replaces the pointer with a cat. The core decides what the cat does and draws it; everything here is about GNOME.
//
// This runs inside the shell, so the real pointer has to come back whatever happens: every function that the shell calls
// is guarded, and any error ends in stop(). If the shell itself ends, the hiding ends with it. On the lock screen the
// shell switches all extensions off.
import Clutter from 'gi://Clutter';
import Cogl from 'gi://Cogl';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import St from 'gi://St';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as Volume from 'resource:///org/gnome/shell/ui/status/volume.js';

import {loadCore, lookOf, parseColor, readConfig} from './config.js';
import {CANVAS} from './core.js';
import {Kind} from './cursors.js';
import {Pointer} from './pointer.js';
import {T} from './strings.js';

const Hand = {MOUSE: 0, TOUCH: 1, PEN: 2};
const BUTTONS = {[Clutter.BUTTON_PRIMARY]: 1, [Clutter.BUTTON_SECONDARY]: 2, [Clutter.BUTTON_MIDDLE]: 4};
const OTHER_BUTTON = 8;
const SMOOTH = 20;      // ms; anything quicker is a smooth movement
const EARLY = 8;        // ms; then it does not miss the next frame of the screen, but skips some of 120 and more per second
const CAPTURED = 3;     // movements in a row that do not move the pointer

/** A square picture at a place on the screen. */
class Layer {
    #actor = new Clutter.Actor({visible: false});
    #content = St.ImageContent.new_with_preferred_size(1, 1);   // it is stretched to the size of the actor anyway
    #key = null;

    constructor(parent) {
        this.#actor.set_content(this.#content);
        parent.add_child(this.#actor);
    }

    /**
     * x, y and size are in units of the stage.
     *
     * @param {string} key - of the picture; draw() is only called for a new one
     * @param {Function} draw - returns `pixels` x `pixels` premultiplied B, G, R, A
     */
    show(key, draw, pixels, size, x, y) {
        if (key !== this.#key) {
            // Unlike set_bytes(), this leaves nothing behind that waits for the garbage collection.
            const layout = [draw(), Cogl.PixelFormat.BGRA_8888_PRE, pixels, pixels, 4 * pixels];
            if (this.#content.set_data.length > layout.length)   // since GNOME 48
                layout.unshift(global.stage.get_context().get_backend().get_cogl_context());
            this.#content.set_data(...layout);
            this.#key = key;
        }
        this.#actor.set_size(size, size);
        this.#actor.set_translation(x, y, 0);   // unlike a position, this needs no new layout
        this.#actor.show();
    }

    hide() {
        this.#actor.hide();
    }

    /** The next picture is a new one, whatever its key. */
    forget() {
        this.#key = null;
    }
}

class Cat {
    #settings;
    #config;
    #fail;
    #undo = [];
    #later = 0;
    #timer = 0;

    #core;
    #root = new Clutter.Actor({visible: false});
    #cat = new Layer(this.#root);
    #dot = new Layer(this.#root);
    #pointer = new Pointer(work => this.#guard(work), event => this.#input(event), () => this.#update());

    #enabled = true;    // the shortcut
    #hand = Hand.MOUSE;
    #stuck = 0;         // movements that went nowhere
    #active = false;
    #x = 0;             // of the pointer, in units of the stage
    #y = 0;
    #monitor = null;
    #theme = St.ThemeContext.get_for_stage(global.stage);
    #factor = 1;        // stage units per logical pixel: more than 1 only if the interface is enlarged by a whole number
    #shown = null;      // what the core said last

    constructor(extension, fail) {
        this.#fail = fail;
        this.#settings = extension.getSettings();
        this.#core = loadCore(extension.dir);
    }

    start() {
        global.stage.add_child(this.#root);   // above everything else, also menus and the overview
        this.#connect(this.#settings, 'changed', () => this.#configure());
        this.#connect(Main.layoutManager, 'monitors-changed', () => this.#measure());
        this.#connect(this.#theme, 'notify::scale-factor', () => this.#measure());
        this.#connect(global.display, 'in-fullscreen-changed', () => this.#update());
        this.#connect(Main.overview, 'showing', () => this.#update());
        this.#connect(Main.overview, 'hidden', () => this.#update());
        this.#connect(Main.screenshotUI, 'notify::visible', () => this.#update());
        this.#connect(St.Settings.get(), 'notify::magnifier-active', () => this.#update());
        this.#watchVolume();
        const tracker = Shell.WindowTracker.get_default();
        this.#connect(tracker, 'startup-sequence-changed', () => this.#update());
        this.#undo.push(() => Main.wm.removeKeybinding('toggle-shortcut'));
        Main.wm.addKeybinding('toggle-shortcut', this.#settings, Meta.KeyBindingFlags.IGNORE_AUTOREPEAT, Shell.ActionMode.ALL, this.#guard(() => {
            this.#enabled = !this.#enabled;
            this.#update();
        }));
        this.#configure();
        this.#measure();
        this.#pointer.start();
    }

    /** Also after an error at any point, so every step has to work without the others. The pointer comes first. */
    stop() {
        const steps = [
            () => this.#pointer.stop(this.#hand === Hand.MOUSE),
            () => this.#setActive(false),
            ...this.#undo.reverse(),
            () => this.#root.destroy(),
        ];
        this.#undo = [];
        for (const step of steps) {
            try {
                step();
            } catch (error) {
                logError(error, 'catandmouse');
            }
        }
    }

    #guard(work) {
        return (...args) => {
            try {
                return work(...args);
            } catch (error) {
                this.#fail(error);
                return undefined;
            }
        };
    }

    #connect(emitter, signal, handler) {
        const id = emitter.connect(signal, this.#guard(handler));
        this.#undo.push(() => emitter.disconnect(id));
    }

    #configure() {
        const config = this.#config = readConfig(this.#settings);
        this.#core.configure({
            size: config.size, sleepAfter: config.sleepAfter, clicks: config.reactClicks, scroll: config.reactScroll,
            shake: config.reactShake, purr: config.reactPurr, volume: config.reactVolume, busy: config.reactBusy,
        });
        this.#cat.forget();
        this.#dot.forget();
        this.#update();
    }

    #watchVolume() {
        const control = Volume.getMixerControl();
        let drop = () => {};
        const watch = () => {
            drop();
            const stream = control.get_default_sink();
            const loudness = () => stream.is_muted ? 0 : stream.volume / control.get_vol_max_norm();
            let last = stream ? loudness() : 0;
            const changed = this.#guard(() => {
                const now = loudness();
                if (now === last)
                    return;
                last = now;
                this.#core.volumeChanged(now);
                this.#queueDraw();
            });
            const ids = stream ? ['notify::volume', 'notify::is-muted'].map(signal => stream.connect(signal, changed)) : [];
            drop = () => ids.forEach(id => stream.disconnect(id));
        };
        this.#connect(control, 'default-sink-changed', watch);
        this.#undo.push(() => drop());
        watch();
    }

    // ---- When

    #measure() {
        this.#monitor = null;
        this.#factor = this.#theme.scale_factor;
        [this.#x, this.#y] = global.get_pointer();
        this.#core.reset(...this.#spot);   // this was no movement of the user, so the cat does not run there but is there
        this.#update();
    }

    /** The pointer in logical pixels, as the core counts. */
    get #spot() {
        return [this.#x / this.#factor, this.#y / this.#factor];
    }

    #contains({x, y, width, height}) {
        return this.#x >= x && this.#x < x + width && this.#y >= y && this.#y < y + height;
    }

    /** The reason to show the ordinary pointer, if there is one. */
    get #pause() {
        const reasons = {
            'switched off': !this.#enabled,
            'touch screen': this.#hand === Hand.TOUCH,
            'tablet': this.#hand === Hand.PEN,
            'pointer captured': this.#stuck >= CAPTURED,
            'screenshot': Main.screenshotUI.visible,
            'magnifier': St.Settings.get().magnifier_active,
            'fullscreen window': this.#config.pauseInFullscreen && this.#monitor?.inFullscreen && !Main.overview.visible,
            'no screen': !this.#monitor,
        };
        return Object.keys(reasons).find(name => reasons[name]) ?? '';
    }

    #update() {
        if (!this.#monitor || !this.#contains(this.#monitor))
            this.#monitor = Main.layoutManager.monitors.find(monitor => this.#contains(monitor)) ?? this.#monitor ?? Main.layoutManager.primaryMonitor;
        const paused = this.#pause !== '', {kind} = this.#pointer;
        // Special shapes are the real pointer. If a program hides its pointer, ours stays hidden too: nothing is to be
        // seen either way, and no arrow flashes up when it comes back.
        this.#pointer.hide(!paused && !(kind === Kind.SPECIAL && this.#config.showShapes), this.#hand === Hand.MOUSE);
        this.#setActive(!paused && kind !== Kind.HIDDEN);
        if (this.#active) {
            this.#core.setBusy(kind === Kind.BUSY || Shell.WindowTracker.get_default().get_startup_sequences().some(start => !start.get_completed()));
            this.#queueDraw();
        }
    }

    #setActive(active) {
        if (active === this.#active)
            return;
        this.#active = active;
        // Mutter hands fullscreen windows directly to the screen without looking at what is above them.
        const change = active ? 'disable_unredirect' : 'enable_unredirect';
        if (global.compositor[change])
            global.compositor[change]();
        else
            Meta[`${change}_for_display`](global.display);   // before GNOME 48
        this.#root.visible = active;
        if (active)
            this.#core.reset(...this.#spot);
        else
            this.#cancel();
    }

    #input(event) {
        const type = event.type(), {MOTION, BUTTON_PRESS, BUTTON_RELEASE, SCROLL, TOUCH_BEGIN} = Clutter.EventType;
        if (type !== MOTION && type !== BUTTON_PRESS && type !== BUTTON_RELEASE && type !== SCROLL && type !== TOUCH_BEGIN)
            return;
        const hand = type === TOUCH_BEGIN ? Hand.TOUCH : event.get_device_tool() ? Hand.PEN : Hand.MOUSE;
        let news = hand !== this.#hand;
        this.#hand = hand;
        if (type === MOTION && hand === Hand.MOUSE)
            news = this.#move(...event.get_coords()) || news;
        if (news)
            this.#update();
        if (!this.#active)
            return;
        if (type === MOTION)
            this.#core.moved(...this.#spot);
        else if (type !== SCROLL)
            this.#core.button(BUTTONS[event.get_button()] ?? OTHER_BUTTON, type === BUTTON_PRESS);
        else if (event.get_scroll_direction() === Clutter.ScrollDirection.SMOOTH)   // comes along with every other direction
            this.#scroll(event);
        this.#queueDraw();
    }

    #scroll(event) {
        const unit = event.get_scroll_source() === Clutter.ScrollSource.WHEEL ? 15 : 10;
        event.get_scroll_delta().forEach((delta, vertical) => {
            if (delta)
                this.#core.scrolled(vertical === 1, delta * unit);
        });
    }

    /** True if this can change whether the cat is shown. */
    #move(x, y) {
        // A program that captures the pointer gets its movements, but the pointer stays where it is. That also happens at
        // the edges of the screen, though.
        const {x: left, y: top, width, height} = this.#monitor ?? {};
        const edge = x <= left + 1 || y <= top + 1 || x >= left + width - 2 || y >= top + height - 2;
        const before = this.#stuck;
        this.#stuck = x === this.#x && y === this.#y && !edge ? before + 1 : 0;
        this.#x = x;
        this.#y = y;
        return this.#stuck === CAPTURED || before >= CAPTURED && this.#stuck === 0 || !this.#monitor || !this.#contains(this.#monitor);
    }

    // ---- Drawing

    /** For bug reports and the tests. */
    get state() {
        const {pose, spinner, loudness, next} = this.#shown ?? {};
        return {
            active: this.#active, pause: this.#pause, kind: Object.keys(Kind)[this.#pointer.kind], pose, spinner, loudness,
            pointer: [this.#x, this.#y], waiting: this.#later ? 0 : this.#timer ? next : -1,
        };
    }

    #cancel() {
        if (this.#later)
            global.compositor.get_laters().remove(this.#later);
        if (this.#timer)
            GLib.source_remove(this.#timer);
        this.#later = this.#timer = 0;
    }

    /** Just before the next frame of the screen, however many movements there are until then. */
    #queueDraw() {
        if (!this.#active || this.#later)
            return;
        this.#later = global.compositor.get_laters().add(Meta.LaterType.BEFORE_REDRAW, this.#guard(() => {
            this.#later = 0;
            this.#draw();
            return GLib.SOURCE_REMOVE;
        }));
    }

    #draw() {
        const {size, dotSize, dotColor, showDot, showShapes} = this.#config;
        const now = this.#shown = this.#core.advance();

        // Pictures have the resolution of the screen and are placed on whole physical pixels. Pointer position and anchor
        // are rounded separately, so the cat cannot jitter against the dot on a fractional scale.
        const {x: left, y: top, geometry_scale: scale} = this.#monitor, factor = this.#factor;
        const density = scale / factor;   // physical pixels per unit of the stage
        const place = (layer, key, draw, pixels, x, y, anchorX, anchorY) => layer.show(`${key} ${pixels}`, draw, pixels, pixels / density,
            left + (Math.round((x - left) * density) - anchorX) / density, top + (Math.round((y - top) * density) - anchorY) / density);

        const pixels = Math.round(size * scale);
        place(this.#cat, now.key, () => this.#core.render(now, lookOf(this.#config), pixels), pixels,
            now.x * factor, now.y * factor, Math.round(now.anchorX * pixels / CANVAS), Math.round(now.anchorY * pixels / CANVAS));

        if (showDot && !(showShapes && this.#pointer.kind === Kind.SPECIAL)) {
            const across = Math.round(dotSize * scale) | 1;   // odd, so that there is a middle pixel to put on the hotspot
            place(this.#dot, 'dot', () => this.#core.renderDot(parseColor(dotColor), across), across, this.#x, this.#y, across >> 1, across >> 1);
        } else {
            this.#dot.hide();
        }

        if (this.#timer)
            GLib.source_remove(this.#timer);
        this.#timer = 0;
        if (now.next >= 0) {
            this.#timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, Math.max(1, now.next > SMOOTH ? now.next : now.next - EARLY), this.#guard(() => {
                this.#timer = 0;
                this.#queueDraw();
                return GLib.SOURCE_REMOVE;
            }));
        }
    }
}

export default class CatAndMouseExtension extends Extension {
    enable() {
        if (Meta.is_wayland_compositor?.() === false)   // on X11 the shell never learns about clicks in windows
            throw new Error(T.onlyWayland);
        try {
            this._cat = new Cat(this, error => this.#fail(error));
            this._cat.start();
        } catch (error) {
            this.disable();
            throw error;
        }
    }

    disable() {
        this._cat?.stop();
        this._cat = null;
    }

    /** Switches the extension off until the next login. The Extensions app shows the error. */
    #fail(error) {
        if (!this._cat)
            return;   // one error can lead to more
        this.disable();
        Main.extensionManager.logExtensionError(this.uuid, error);
    }
}

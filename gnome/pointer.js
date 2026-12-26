// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
// The real pointer: hides it, listens to it and finds out what it means at the moment.
import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';

import {Classifier, Kind, LIMIT} from './cursors.js';

const AGAIN = 250;   // ms between two looks at pictures with the same measures: moving ones change up to 60 times per second

export class Pointer {
    #tracker = global.backend.get_cursor_tracker?.() ?? Meta.CursorTracker.get_for_display(global.display);
    #seat = (global.stage.get_context?.().get_backend() ?? Clutter.get_default_backend()).get_default_seat();
    #idle = global.backend.get_core_idle_monitor();
    #classifier = new Classifier();
    #guard;
    #onInput;
    #onKind;
    #signals = [];
    #watch = 0;
    #hidden = false;
    #wanted = false;    // the same, but not while blinking
    #blinking = null;   // ends it
    #looking = false;
    #seen = {measures: '', at: 0};
    #timer = 0;

    kind = Kind.ARROW;

    /**
     * @param {Function} guard - wraps every function that the shell calls
     * @param {Function} onInput - gets every Clutter.Event of the user
     * @param {Function} onKind - called when `kind` has changed
     */
    constructor(guard, onInput, onKind) {
        this.#guard = guard;
        this.#onInput = onInput;
        this.#onKind = onKind;
    }

    start() {
        this.#connect('cursor-changed', () => this.#look());
        // Until GNOME 48, Mutter shows the pointer again at every movement. The magnifier of the shell does the same.
        if (!this.#tracker.inhibit_cursor_visibility) {
            this.#connect('visibility-changed', () => {
                if (this.#hidden && this.#tracker.get_pointer_visible())
                    this.#tracker.set_pointer_visible(false);
            });
        }
        this.#listen();
        this.#look();
    }

    /** @param {boolean} visible - whether the pointer is to be seen afterwards; not after the use of a touch screen */
    stop(visible) {
        this.#wanted = false;
        this.#apply(false, visible);
        this.#blinking?.();
        this.#onKind = this.#onInput = () => {};
        this.#signals.forEach(id => this.#tracker.disconnect(id));
        if (this.#watch)
            this.#idle.remove_watch(this.#watch);
        if (this.#timer)
            GLib.source_remove(this.#timer);
        this.#signals = [];
        this.#watch = this.#timer = 0;
    }

    /** @param {boolean} visible - for the way back, as in stop() */
    hide(hidden, visible = true) {
        this.#wanted = hidden;
        if (!this.#blinking)
            this.#apply(hidden, visible);
    }

    /** The only place that hides the pointer. Since GNOME 49 Mutter counts these calls, so they have to balance. */
    #apply(hidden, visible = true) {
        if (hidden === this.#hidden)
            return;
        this.#hidden = hidden;
        const counted = this.#tracker.inhibit_cursor_visibility;
        if (hidden) {
            this.#seat.inhibit_unfocus();   // or no program would get any input while the pointer is hidden
            if (counted)
                this.#tracker.inhibit_cursor_visibility();
            else
                this.#tracker.set_pointer_visible(false);
        } else {
            if (counted)
                this.#tracker.uninhibit_cursor_visibility();
            else
                this.#tracker.set_pointer_visible(visible);
            this.#seat.uninhibit_unfocus();
        }
    }

    /**
     * Xwayland sends the next picture of a pointer only after Mutter has reported the last one as painted, and Mutter
     * does not do that for a hidden pointer. X11 programs would be stuck with one shape for ever. So every new picture is
     * shown while one frame is made. Where the graphics card draws the pointer it is gone again before the screen shows
     * it; without such help, as in virtual machines, it can be seen for that one frame.
     */
    #blink() {
        const [x, y] = global.get_pointer(), under = global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, x, y);
        if (this.#blinking || !this.#hidden || !global.window_group.contains(under))
            return;
        const laters = global.compositor.get_laters();
        const later = laters.add(Meta.LaterType.BEFORE_REDRAW, this.#guard(() => {
            this.#apply(false);
            return GLib.SOURCE_REMOVE;
        }));
        const painted = global.stage.connect('after-update', this.#guard((_, view) => {
            const {x: left, y: top, width, height} = view.layout;
            if (!this.#hidden && x >= left && x < left + width && y >= top && y < top + height) {
                this.#blinking();
                this.#apply(this.#wanted);
            }
        }));
        this.#blinking = () => {
            laters.remove(later);
            global.stage.disconnect(painted);
            this.#blinking = null;
        };
    }

    /**
     * While the pointer is over a window, its input goes to the program, and neither the stage nor event filters of
     * extensions get to see it. But before that Mutter notes that the user is active, and calls everybody who waits for
     * this, right in the middle of the handling of the event. Works only once each time.
     */
    #listen() {
        this.#watch = this.#idle.add_user_active_watch(this.#guard(() => {
            this.#listen();
            const event = Clutter.get_current_event();
            if (event)
                this.#onInput(event);
        }));
    }

    #connect(signal, handler) {
        this.#signals.push(this.#tracker.connect(signal, this.#guard(handler)));
    }

    #setKind(kind) {
        if (kind === this.kind)
            return;
        this.kind = kind;
        this.#onKind();
    }

    #look() {
        if (this.#looking || this.#timer)
            return;   // looks again afterwards
        const sprite = this.#tracker.get_sprite();
        if (!sprite) {
            this.#seen.measures = '';
            this.#setKind(Kind.HIDDEN);
            return;
        }
        const width = sprite.get_width(), height = sprite.get_height(), measures = [width, height, ...this.#tracker.get_hot()].join();
        const wait = measures === this.#seen.measures ? this.#seen.at + AGAIN - GLib.get_monotonic_time() / 1000 : 0;
        if (wait > 0) {
            this.#timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, wait, this.#guard(() => {
                this.#timer = 0;
                this.#look();
                return GLib.SOURCE_REMOVE;
            }));
            return;
        }
        this.#seen = {measures, at: GLib.get_monotonic_time() / 1000};
        if (width > LIMIT || height > LIMIT) {
            this.#setKind(Kind.SPECIAL);
            return;
        }
        // Scripts cannot read textures. The only way to the pixels is this function for screenshots, which also makes a
        // PNG file of them, in another thread. Nobody needs that.
        this.#looking = true;
        let changed = false;
        const id = this.#tracker.connect('cursor-changed', () => (changed = true));
        const stream = Gio.MemoryOutputStream.new_resizable();
        Shell.Screenshot.composite_to_stream(sprite, 0, 0, width, height, 1, null, 0, 0, 1, stream, this.#guard((_, result) => {
            this.#looking = false;
            this.#tracker.disconnect(id);
            let kind = Kind.SPECIAL;   // stays visible, so nothing is lost if this fails
            try {
                const pixbuf = Shell.Screenshot.composite_to_stream_finish(result);
                kind = this.#classifier.classify(premultiplied(pixbuf), width, height, Meta.prefs_get_cursor_theme());
            } catch (error) {
                console.warn(`catandmouse: cannot read the pointer: ${error.message}`);
            }
            if (!changed)
                this.#setKind(kind);
            else if (this.#signals.length)
                this.#look();
            if (!this.#looking)
                this.#blink();
        }));
    }
}

/** From the R, G, B, A of a pixbuf to premultiplied B, G, R, A without padding. */
function premultiplied(pixbuf) {
    const {width, height, rowstride} = pixbuf, from = pixbuf.get_pixels(), to = new Uint8Array(4 * width * height);
    for (let y = 0; y < height; y++) {
        for (let x = 0; x < width; x++) {
            const i = y * rowstride + 4 * x, o = 4 * (y * width + x), alpha = from[i + 3];
            to[o] = from[i + 2] * alpha / 255;
            to[o + 1] = from[i + 1] * alpha / 255;
            to[o + 2] = from[i] * alpha / 255;
            to[o + 3] = alpha;
        }
    }
    return to;
}

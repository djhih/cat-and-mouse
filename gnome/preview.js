// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
// The cats of the settings window, drawn by the same core as the real one.
import Gdk from 'gi://Gdk';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Graphene from 'gi://Graphene';
import Gtk from 'gi://Gtk';

import {lookOf, parseColor} from './config.js';
import {CANVAS, Pose} from './core.js';
import {T} from './strings.js';

// What the buttons below the stage play, again and again, and what the cat does by itself.
export const ACTS = [
    [Pose.WALK], [Pose.RUN], [Pose.SWAT_LEFT, Pose.SWAT_RIGHT, Pose.BOTH_PAWS], [Pose.DRAG], [Pose.ROLL], [Pose.LOAD],
    [Pose.STRETCH], [Pose.PURR], [Pose.SPIN_FALL], [Pose.MEOW], [Pose.SIT], [Pose.LIE_DOWN, Pose.SLEEP, Pose.SLEEP, Pose.WAKE_UP],
];
const QUIET = [Pose.IDLE, Pose.STRETCH, Pose.IDLE, Pose.WALK, Pose.SIT, Pose.PURR];
const TELLING = {[Pose.ROLL]: 1, [Pose.SWAT_LEFT]: 2, [Pose.SPIN_FALL]: 16};   // the frame that shows best what a pose is about
const LOOP = 2600, REST = 700;     // ms: how long a pose runs on, and how long the last frame of others stays
const TABLE = [130, 40];           // radii of the turntable
const KEPT = 200;                  // textures; a quiet day needs 150

/** A part of a square picture, or all of it. */
function texture(pixels, size, [x, y, width, height] = [0, 0, size, size]) {
    const part = pixels.subarray(4 * (y * size + x), 4 * (y + height) * size);
    return Gdk.MemoryTexture.new(width, height, Gdk.MemoryFormat.B8G8R8A8_PREMULTIPLIED, new GLib.Bytes(part), 4 * size);
}

/** @param {number} across - pixels; made odd as on the screen, where the dot needs a middle pixel */
export function dot(core, config, across) {
    const pixels = Math.round(across) | 1;
    return texture(core.renderDot(parseColor(config.dotColor), pixels), pixels);
}

/** x, y, width and height of what is clearly visible. */
function outline(pixels, size, top = 0) {
    let [left, right, first, last] = [size, 0, size, 0];
    for (let y = top; y < size; y++) {
        for (let x = 0; x < size; x++) {
            if (pixels[4 * (y * size + x) + 3] > 127)
                [left, right, first, last] = [Math.min(left, x), Math.max(right, x), Math.min(first, y), y];
        }
    }
    return [left, first, right - left + 1, last - first + 1];
}

/** One still cat, cut to its outline. As large as fits, but a curled up one must not look larger than a standing one. */
export function portrait(core, look, pose, room) {
    const spec = {pose, frame: TELLING[pose] ?? 3}, [, , width, height] = outline(core.render(spec, look, CANVAS), CANVAS);
    const size = Math.round(CANVAS * room / Math.max(74, width, height)), pixels = core.render(spec, look, size);
    return texture(pixels, size, outline(pixels, size));
}

const pixelsPerUnit = widget => widget.get_native()?.get_surface()?.get_scale() ?? widget.scale_factor;

/** A picture in the resolution of the screen. */
export const Picture = GObject.registerClass(class CatPicture extends Gtk.Widget {
    /** @param {number} room - width and height; `make(size)` returns a texture for a square of `size` pixels */
    constructor(room, make) {
        super({width_request: room, height_request: room, valign: Gtk.Align.CENTER, halign: Gtk.Align.CENTER});
        this._room = room;
        this._make = make;
    }

    vfunc_snapshot(snapshot) {
        const scale = pixelsPerUnit(this), picture = this._make(Math.round(this._room * scale));
        const width = picture.get_width() / scale, height = picture.get_height() / scale;
        snapshot.append_texture(picture, new Graphene.Rect().init(
            Math.round((this.get_width() - width) / 2 * scale) / scale, Math.round((this.get_height() - height) / 2 * scale) / scale, width, height));
    }
});

/** A large cat on a turntable and one in its real size, both with the dot. */
export const Stage = GObject.registerClass(class CatStage extends Gtk.Widget {
    constructor(core, config) {
        super({height_request: 250, hexpand: true, focusable: true, tooltip_text: T.drag, accessible_role: Gtk.AccessibleRole.IMG});
        this.update_property([Gtk.AccessibleProperty.LABEL], [T.stage]);
        this.set_cursor_from_name('grab');
        this._core = core;
        this._config = config;
        this._textures = new Map();
        this._act = -1;
        this._step = this._frame = this._timer = 0;
        this._angle = -45;   // of the turntable in degrees, 45 for each direction

        const drag = new Gtk.GestureDrag();
        drag.connect('drag-begin', () => (this._from = this._angle));
        drag.connect('drag-update', (_, dx) => this._turn(this._from - dx * 180 / (2 * TABLE[0])));   // the front follows the hand
        drag.connect('drag-end', () => this._turn(Math.round(this._angle / 45) * 45));
        this.add_controller(drag);
        const keys = new Gtk.EventControllerKey();
        keys.connect('key-pressed', (_, key) => {
            const by = {[Gdk.KEY_Left]: 45, [Gdk.KEY_Right]: -45}[key];
            if (by)
                this._turn(this._angle + by);
            return !!by;
        });
        this.add_controller(keys);
        this.connect('map', () => this._start());
        this.connect('unmap', () => this._stop());
    }

    /** Repeats an entry of ACTS, or -1 for a quiet day. */
    perform(act) {
        this._act = act;
        this._step = this._frame = 0;
        if (this.get_mapped())
            this._start();
        this.queue_draw();
    }

    get _poses() {
        return ACTS[this._act] ?? QUIET;
    }

    _turn(degrees) {
        this._angle = degrees;
        this.queue_draw();
    }

    _stop() {
        if (this._timer)
            GLib.source_remove(this._timer);
        this._timer = 0;
    }

    _start() {
        this._stop();
        this._timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, this._core.timing(this._poses[this._step]).ms, () => this._tick());
    }

    _tick() {
        const pose = this._poses[this._step], {frames, ms, loops} = this._core.timing(pose);
        this._frame++;
        if (this._frame * ms >= (loops ? LOOP : frames * ms + REST)) {
            this._step = (this._step + 1) % this._poses.length;
            if (this._poses[this._step] !== pose || !loops)   // otherwise it would stumble
                this._frame = 0;
            this._timer = 0;
            this._start();
            this.queue_draw();
            return GLib.SOURCE_REMOVE;
        }
        if (loops || this._frame < frames)
            this.queue_draw();
        return GLib.SOURCE_CONTINUE;
    }

    /** What draw() returned for an equal `spec`. Textures that are thrown away can fill hundreds of MB until JavaScript frees them. */
    _texture(spec, draw) {
        const key = JSON.stringify(spec);
        if (!this._textures.has(key)) {
            if (this._textures.size >= KEPT)
                this._textures.clear();
            this._textures.set(key, draw());
        }
        return this._textures.get(key);
    }

    /** Where the paws stand on the canvas. It depends on the direction, because the cat makes room for the pointer. */
    _footing(facing) {
        const pixels = this._core.render({pose: Pose.IDLE, facing}, {inked: false, coat: 1}, CANVAS), [, first, , height] = outline(pixels, CANVAS);
        const bottom = first + height - 1, [left, , width] = outline(pixels, CANVAS, bottom - 13);
        return [left + width / 2, bottom - 6];
    }

    /** The cat and the dot next to it, with the same rounding as on the screen. */
    _drawCat(snapshot, x, y, size, scale, facing) {
        const config = this._config(), look = lookOf(config), pixels = Math.round(size * scale), left = Math.round(x * scale), top = Math.round(y * scale);
        const pose = this._poses[this._step], {frames, loops} = this._core.timing(pose);
        const cat = {pose, frame: loops ? this._frame % frames : Math.min(this._frame, frames - 1), facing};
        const append = (picture, column, row) => snapshot.append_texture(picture, new Graphene.Rect().init(column / scale, row / scale, picture.get_width() / scale, picture.get_height() / scale));
        append(this._texture([cat, look, pixels], () => texture(this._core.render(cat, look, pixels), pixels)), left, top);
        if (!config.showDot)
            return;
        const across = config.dotSize * size / config.size * scale, mark = this._texture([config.dotColor, across], () => dot(this._core, config, across));
        const half = mark.get_width() >> 1, [anchorX, anchorY] = this._core.anchor(facing);
        append(mark, left + Math.round(anchorX * pixels / CANVAS) - half, top + Math.round(anchorY * pixels / CANVAS) - half);
    }

    vfunc_snapshot(snapshot) {
        const width = this.get_width(), height = this.get_height(), scale = pixelsPerUnit(this), {size, dotSize} = this._config();
        const {red, green, blue} = this.get_color(), [rx, ry] = TABLE, x = width / 2, y = height - ry - 12;
        const context = snapshot.append_cairo(new Graphene.Rect().init(0, 0, width, height));
        const disc = (alpha, cx, cy, radiusX, radiusY) => {
            context.setSourceRGBA(red, green, blue, alpha);
            context.save();
            context.translate(cx, cy);
            context.scale(radiusX, radiusY);
            context.arc(0, 0, 1, 0, 2 * Math.PI);
            context.restore();
            context.fill();
        };
        disc(0.10, x, y + 6, rx, ry);
        disc(0.10, x, y, rx, ry);
        for (let i = 0; i < 8; i++) {   // a mark for each direction; they turn with the table
            const angle = (180 + this._angle + 45 * i) * Math.PI / 180;
            disc(0.25, x + Math.cos(angle) * rx * 0.88, y + Math.sin(angle) * ry * 0.88, 4, 1.6);
        }
        context.$dispose();   // GTK waits for that

        const facing = (Math.round(this._angle / 45) % 8 + 8) % 8, [footX, footY] = this._footing(facing);
        // The large cat also grows a little with the size, so that the slider can be seen to work here too.
        const large = Math.min(170 + 0.4 * size, 80 * size / dotSize);
        this._drawCat(snapshot, x - footX * large / CANVAS, y - footY * large / CANVAS, large, scale, facing);
        const label = this.create_pango_layout(T.realSize), [, line] = label.get_pixel_size(), color = this.get_color();
        color.alpha *= 0.6;
        snapshot.save();
        snapshot.translate(new Graphene.Point({x: 12, y: 8}));
        snapshot.append_layout(label, color);
        snapshot.restore();
        this._drawCat(snapshot, 12 - size * 0.1, 12 + line, size, scale, facing);   // most pictures are empty at the left edge
    }
});

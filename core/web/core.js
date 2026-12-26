// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
// The core as WebAssembly, for GNOME Shell and for the settings page of the other programs. build.sh makes catcore.wasm.
// Structures are passed by address and i64 as BigInt; they have to match ../src/lib.rs. An error in the core ends in an
// exception here; its state is unusable afterwards, so drop the object.
export const CANVAS = 96;
export const Pose = {
    IDLE: 0, WALK: 1, RUN: 2, SIT: 3, LOAD: 4, LIE_DOWN: 5, SLEEP: 6, WAKE_UP: 7, SWAT_LEFT: 8, SWAT_RIGHT: 9, BOTH_PAWS: 10,
    DRAG: 11, SPIN_FALL: 12, PURR: 13, STRETCH: 14, MEOW: 15, ROLL: 16,
};

const PAGE = 65536;
// Places in our own page of the memory, for arguments and results.
const SETTINGS = 0, OUTPUT = 64, FRAME = 192, PALETTE = 256, RESULT = 320;

export class Core {
    #c;
    #now;
    #core;
    #page;
    #data;
    #room = {address: 0, bytes: 0};   // for pictures

    /**
     * @param {WebAssembly.Exports} exports - of catcore.wasm
     * @param {() => number} now - monotonic milliseconds
     */
    constructor(exports, now = () => performance.now()) {
        this.#c = exports;
        this.#now = () => BigInt(Math.trunc(now()));
        this.#page = this.#reserve(PAGE);
        this.#core = this.#c.cat_new();
        this.#check(this.#core);
    }

    /** New memory that the allocator of the core knows nothing about. */
    #reserve(bytes) {
        return this.#c.memory.grow(Math.ceil(bytes / PAGE)) * PAGE;
    }

    #check(good) {
        if (!good)
            throw new Error('the core has failed');
    }

    /** A view of our page. Whenever the memory grows, older views of it become useless. */
    get #view() {
        if (this.#data?.buffer !== this.#c.memory.buffer)
            this.#data = new DataView(this.#c.memory.buffer);
        return this.#data;
    }

    configure({size, sleepAfter, clicks, scroll, shake, purr, volume, busy}) {
        const address = this.#page + SETTINGS, view = this.#view;
        view.setInt32(address, size, true);
        view.setInt32(address + 4, sleepAfter * 1000, true);
        [clicks, scroll, shake, purr, volume, busy].forEach((on, i) => view.setUint8(address + 8 + i, on ? 1 : 0));
        this.#check(this.#c.cat_set_settings(this.#core, address));
    }

    reset(x, y) {
        this.#check(this.#c.cat_reset(this.#core, x, y, this.#now()));
    }

    moved(x, y) {
        this.#check(this.#c.cat_pointer_moved(this.#core, x, y, false, this.#now()));
    }

    /** @param {number} button - 1 left, 2 right, 4 middle, others above */
    button(button, pressed) {
        this.#check(this.#c.cat_button(this.#core, button, pressed, this.#now()));
    }

    /** @param {number} delta - about 15 for one notch of a wheel */
    scrolled(vertical, delta) {
        this.#check(this.#c.cat_scrolled(this.#core, vertical, delta, this.#now()));
    }

    volumeChanged(fraction) {
        this.#check(this.#c.cat_volume_changed(this.#core, fraction, this.#now()));
    }

    setBusy(busy) {
        this.#check(this.#c.cat_set_busy(this.#core, busy, this.#now()));
    }

    /**
     * What the cat does now: a picture for render(), where to put it, and `next`, the ms until something changes without
     * any input (-1 for never). Pictures with equal keys are equal, as long as look and size stay the same.
     */
    advance() {
        const address = this.#page + OUTPUT;
        this.#check(this.#c.cat_advance(this.#core, this.#now(), address));
        const view = this.#view, integer = at => view.getInt32(address + at, true), double = at => view.getFloat64(address + at, true);
        return {
            pose: integer(0), frame: integer(4), facing: integer(8), spinner: integer(12), loudness: double(16), tail: double(24),
            key: view.getBigUint64(address + 32, true), x: double(40), y: double(48), anchorX: double(56), anchorY: double(64), next: integer(72),
        };
    }

    /**
     * The pixels of a square picture, premultiplied B, G, R, A. They are only valid until the next call.
     *
     * @param {{inked: boolean, coat: number, colors?: number[]}} look - colors: fur, patch and eyes of a coat of one's own
     */
    render({pose, frame = 0, facing = 0, spinner = -1, loudness = 0.8, tail = 0}, {inked, coat, colors}, size) {
        const address = this.#page + FRAME, palette = this.#page + PALETTE, view = this.#view;
        [pose, frame, facing, spinner].forEach((value, i) => view.setInt32(address + 4 * i, value, true));
        view.setFloat64(address + 16, loudness, true);
        view.setFloat64(address + 24, tail, true);
        this.#c.cat_palette(palette, coat, inked);
        colors?.forEach((color, i) => view.setUint32(palette + 4 * i, color, true));
        return this.#picture(size, out => this.#c.cat_render(this.#core, address, palette, size, out));
    }

    renderDot(color, size) {
        return this.#picture(size, out => this.#c.cat_render_dot(this.#core, color, size, out));
    }

    #picture(size, draw) {
        const bytes = 4 * size * size;
        if (this.#room.bytes < bytes)
            this.#room = {address: this.#reserve(bytes), bytes: Math.ceil(bytes / PAGE) * PAGE};
        const {address} = this.#room;
        this.#check(draw(address));
        return new Uint8Array(this.#c.memory.buffer, address, bytes);
    }

    /** ms: how long one frame is shown. */
    timing(pose) {
        const address = this.#page + RESULT;
        this.#c.cat_timing(address, pose);
        return {frames: this.#view.getInt32(address, true), ms: this.#view.getInt32(address + 4, true), loops: this.#view.getUint8(address + 8) !== 0};
    }

    /** The spot of the canvas that belongs on the pointer. */
    anchor(facing) {
        const address = this.#page + RESULT;
        this.#c.cat_anchor(address, facing);
        return [this.#view.getFloat64(address, true), this.#view.getFloat64(address + 8, true)];
    }
}

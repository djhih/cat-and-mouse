// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
// Tells what a pointer means. Mutter only gives out its picture, so that is compared with the pictures of the theme.
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

export const Kind = {ARROW: 0, BUSY: 1, SPECIAL: 2, HIDDEN: 3};

// All common shapes, not just arrow and busy ones: many are an arrow with a small addition, and only the comparison with
// all of them tells which one is meant. Behind each the names that older themes use.
const SHAPES = `default left_ptr arrow|progress left_ptr_watch half-busy|wait watch|context-menu|help question_arrow|pointer hand2 hand1|cell plus
crosshair cross|text xterm|vertical-text|alias link dnd-link|copy dnd-copy|move dnd-move|no-drop dnd-no-drop|not-allowed crossed_circle|grab openhand
grabbing closedhand|all-scroll fleur|zoom-in|zoom-out|ew-resize sb_h_double_arrow|ns-resize sb_v_double_arrow|nesw-resize fd_double_arrow
nwse-resize bd_double_arrow|col-resize split_h|row-resize split_v|e-resize right_side|w-resize left_side|n-resize top_side|s-resize bottom_side
ne-resize top_right_corner|nw-resize top_left_corner|se-resize bottom_right_corner|sw-resize bottom_left_corner`.split(/[|\n]/).map(names => names.split(' '));

const KINDS = {default: Kind.ARROW, progress: Kind.BUSY, wait: Kind.BUSY};
const FALLBACK = 'Adwaita';
const NOMINAL = [24, 48];   // sizes of the pictures to compare with; the small ones of a theme are often drawn differently
const FRAMES = 6;       // of a moving picture are enough
const CELLS = 16;       // width and height of a thumbnail
export const LIMIT = 512;      // larger pictures are not looked at, because a program can send any size

/** The visible part of a picture at one fixed size, so that it can be recognised at any scale and with any margin. Null
 *  if nothing is visible. Pixels are premultiplied B, G, R, A without padding. */
function thumbnail(pixels, width, height) {
    let left = width, right = -1, top = height, bottom = -1;
    for (let y = 0, i = 3; y < height; y++) {
        for (let x = 0; x < width; x++, i += 4) {
            if (pixels[i] > 32) {
                left = Math.min(left, x);
                right = Math.max(right, x);
                top = Math.min(top, y);
                bottom = y;
            }
        }
    }
    if (right < 0)
        return null;
    const samples = CELLS * 4, cells = new Float32Array(CELLS * CELLS * 4);
    for (let y = 0; y < samples; y++) {
        const row = top + Math.floor((y + 0.5) * (bottom - top + 1) / samples);
        for (let x = 0; x < samples; x++) {
            const from = 4 * (row * width + left + Math.floor((x + 0.5) * (right - left + 1) / samples)), to = 4 * ((y >> 2) * CELLS + (x >> 2));
            for (let channel = 0; channel < 4; channel++)
                cells[to + channel] += pixels[from + channel];
        }
    }
    return cells;
}

/** 0 for equal thumbnails, 1 for pictures without anything in common. */
function difference(a, b) {
    let sum = 0, total = 1;
    for (let i = 0; i < a.length; i++) {
        sum += Math.abs(a[i] - b[i]);
        total += a[i] + b[i];
    }
    return sum / total;
}

const nearest = (pictures, size) => pictures.reduce((best, p) => Math.abs(p.nominal - size) < Math.abs(best - size) ? p.nominal : best, Infinity);

/** The thumbnails in a file of libXcursor: a table of contents, then a header and the pixels of each picture. */
function readFile(path) {
    const stream = Gio.File.new_for_path(path).read(null);
    const read = (at, bytes) => {
        stream.seek(at, GLib.SeekType.SET, null);
        const {buffer, byteOffset, byteLength} = stream.read_bytes(bytes, null).toArray();
        return new DataView(buffer, byteOffset, byteLength);
    };
    try {
        const header = read(0, 16);
        if (header.getUint32(0, true) !== 0x72756358)   // "Xcur"
            return [];
        const table = read(header.getUint32(4, true), 12 * Math.min(header.getUint32(12, true), 4096));
        const pictures = [];
        for (let i = 0; i + 12 <= table.byteLength; i += 12) {
            if (table.getUint32(i, true) === 0xfffd0002)
                pictures.push({nominal: table.getUint32(i + 4, true), at: table.getUint32(i + 8, true)});
        }
        const found = [];
        for (const nominal of new Set(NOMINAL.map(size => nearest(pictures, size)))) {
            const wanted = pictures.filter(p => p.nominal === nominal), step = Math.max(1, wanted.length / FRAMES);
            for (let i = 0; i < wanted.length; i += step) {
                const {at} = wanted[Math.floor(i)], size = read(at + 16, 8), width = size.getUint32(0, true), height = size.getUint32(4, true);
                if (width > LIMIT || height > LIMIT)
                    continue;
                const {buffer, byteOffset, byteLength} = read(at + 36, 4 * width * height);
                if (byteLength === 4 * width * height)
                    found.push(thumbnail(new Uint8Array(buffer, byteOffset, byteLength), width, height));
            }
        }
        return found.filter(cells => cells);
    } finally {
        stream.close(null);
    }
}

/** Looks for a shape in the theme and in those it is based on, in the same places as libXcursor. */
function findFile(theme, names, depth = 0) {
    const places = [`${GLib.get_home_dir()}/.icons`, GLib.get_user_data_dir(), ...GLib.get_system_data_dirs()].map((dir, i) => i ? `${dir}/icons` : dir);
    for (const name of names) {
        const path = places.map(place => `${place}/${theme}/cursors/${name}`).find(file => GLib.file_test(file, GLib.FileTest.EXISTS));
        if (path)
            return path;
    }
    for (const place of depth < 4 ? places : []) {
        const index = `${place}/${theme}/index.theme`;
        if (!GLib.file_test(index, GLib.FileTest.EXISTS))
            continue;
        const [, parents] = /^Inherits\s*=\s*(.+)$/m.exec(new TextDecoder().decode(GLib.file_get_contents(index)[1])) ?? [null, ''];
        for (const parent of parents.split(/[,;:\s]+/).filter(name => name && name !== theme)) {
            const path = findFile(parent, names, depth + 1);
            if (path)
                return path;
        }
    }
    return null;
}

export class Classifier {
    #theme = null;
    #known = [];

    /** Programs in a sandbox often do not find the user's theme and use the one of GNOME. */
    #learn(theme) {
        this.#theme = theme;
        this.#known = [];
        for (const name of new Set([theme, FALLBACK])) {
            for (const names of SHAPES) {
                try {
                    const path = findFile(name, names);
                    for (const cells of path ? readFile(path) : [])
                        this.#known.push({kind: KINDS[names[0]] ?? Kind.SPECIAL, cells});
                } catch (error) {   // one damaged file
                    console.warn(`catandmouse: ${names[0]} of the pointer theme ${name}: ${error.message}`);
                }
            }
        }
    }

    /** `pixels` are premultiplied B, G, R, A; `theme` is the name of the pointer theme in use. */
    classify(pixels, width, height, theme) {
        const picture = thumbnail(pixels, width, height);
        if (!picture)
            return Kind.HIDDEN;   // older programs hide their pointer with a transparent picture
        if (theme !== this.#theme)
            this.#learn(theme);
        // The same picture at another size differs by up to 0.1 in Adwaita and Yaru, two shapes by 0.27 or more. (Adwaita's
        // "move" is the arrow itself.) A picture that is not from the theme at all is farther away from everything.
        let closest = 0.2, kind = Kind.SPECIAL;
        for (const known of this.#known) {
            const distance = difference(picture, known.cells);
            if (distance < closest)
                [closest, kind] = [distance, known.kind];
        }
        return kind;
    }
}

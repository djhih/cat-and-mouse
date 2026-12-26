#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
"""Makes icon.icns from the drawing of the core. Only needed again when the cat looks different.

    cargo build --release -p catcore
    desktop/macos/icon.py target/release/libcatcore.so      (libcatcore.dylib on a Mac)
"""
import ctypes
import struct
import sys
import zlib
from pathlib import Path


class Frame(ctypes.Structure):
    _fields_ = [(n, ctypes.c_int32) for n in ("pose", "frame", "facing", "spinner")] + [(n, ctypes.c_double) for n in ("loudness", "tail")]


class Palette(ctypes.Structure):
    _fields_ = [(n, ctypes.c_uint32) for n in ("fur", "patch", "eye", "outline")] + [("inked", ctypes.c_bool)]


SIT, DOWN, BLACK = 3, 6, 1
# Apple's grid: a rounded square of 824 in a picture of 1024, with a radius of 185. Everything outside is empty.
MARGIN, RADIUS = 100 / 1024, 185 / 1024
TOP, BOTTOM = (0xff, 0xe9, 0xbf), (0xf6, 0xb7, 0x4e)
CAT = 1.25                                        # size of the cat's canvas, as a part of the picture
MIDDLE, HEAD = 48 / 96, 10 / 96                   # where the head is on that canvas
KINDS = {b"ic11": 32, b"ic12": 64, b"ic07": 128, b"ic13": 256, b"ic08": 256, b"ic14": 512, b"ic09": 512, b"ic10": 1024}


def draw(core, size):
    side = round(size * CAT)
    cat = (ctypes.c_uint32 * (side * side))()
    if not core.cat_render(core.cat_new(), Frame(SIT, 0, DOWN, -1, 0, 0), core.cat_palette(BLACK, False), side, cat):
        sys.exit("the core cannot draw this")
    left, top = round(size / 2 - MIDDLE * side), round(size * 0.2 - HEAD * side)
    half, radius = size / 2 - MARGIN * size, RADIUS * size
    rows = []
    for y in range(size):
        row = bytearray(1)                        # filter: none
        share = min(max((y / size - MARGIN) / (1 - 2 * MARGIN), 0), 1)
        ground = [a + (b - a) * share for a, b in zip(TOP, BOTTOM)]
        dy = max(abs(y + 0.5 - size / 2) - half + radius, 0)
        for x in range(size):
            dx = max(abs(x + 0.5 - size / 2) - half + radius, 0)
            inside = min(max(radius + 0.5 - (dx * dx + dy * dy) ** 0.5, 0), 1)
            cx, cy = x - left, y - top
            pixel = cat[cy * side + cx] if 0 <= cx < side and 0 <= cy < side else 0
            clear = 1 - (pixel >> 24) / 255
            row += bytes(round((pixel >> shift & 255) + c * clear) for shift, c in zip((16, 8, 0), ground)) + bytes([round(inside * 255)])
        rows.append(bytes(row))
    return b"".join(rows)


def png(core, size):
    chunk = lambda name, data: struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))
    header = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(draw(core, size), 9)) + chunk(b"IEND", b"")


def main():
    core = ctypes.CDLL(str(Path(sys.argv[1]).resolve()))
    core.cat_new.restype = ctypes.c_void_p
    core.cat_palette.restype, core.cat_palette.argtypes = Palette, [ctypes.c_uint32, ctypes.c_bool]
    core.cat_render.restype = ctypes.c_bool
    core.cat_render.argtypes = [ctypes.c_void_p, Frame, Palette, ctypes.c_uint32, ctypes.c_void_p]
    pictures = {size: png(core, size) for size in set(KINDS.values())}
    body = b"".join(kind + struct.pack(">I", 8 + len(pictures[size])) + pictures[size] for kind, size in KINDS.items())
    Path(__file__).with_name("icon.icns").write_bytes(b"icns" + struct.pack(">I", 8 + len(body)) + body)


main()

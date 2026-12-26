# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
"""Draws the icons of the program with the core itself.
usage: cargo build --release -p catcore && python3 make_icons.py path/to/libcatcore.so   (needs Pillow)"""
import ctypes, os, sys
from PIL import Image

SIT, DOWN_LEFT, BLACK = 3, 7, 1   # Pose, Facing and the default palette


class Frame(ctypes.Structure):
    _fields_ = [(name, ctypes.c_int32) for name in ("pose", "frame", "facing", "spinner")] + [("loudness", ctypes.c_double), ("tail", ctypes.c_double)]


class Palette(ctypes.Structure):
    _fields_ = [(name, ctypes.c_uint32) for name in ("fur", "patch", "eye", "outline")] + [("inked", ctypes.c_bool)]


core = ctypes.CDLL(os.path.abspath(sys.argv[1]))
core.cat_new.restype = ctypes.c_void_p
core.cat_palette.restype = Palette
core.cat_render.argtypes = [ctypes.c_void_p, Frame, Palette, ctypes.c_uint32, ctypes.c_void_p]
core.cat_render.restype = ctypes.c_bool
cat = core.cat_new()


def draw(size):
    pixels = ctypes.create_string_buffer(size * size * 4)
    assert core.cat_render(cat, Frame(SIT, 0, DOWN_LEFT, -1, 0, 0), core.cat_palette(BLACK, False), size, pixels)
    return Image.frombuffer("RGBa", (size, size), pixels.raw, "raw", "BGRa", 0, 1).convert("RGBA")


# The cat does not fill its square: cut it out and draw it as large as the icon allows.
probe = draw(960).getbbox()
part = max(probe[2] - probe[0], probe[3] - probe[1]) / 960
for size in (16, 24, 32, 48, 64, 128, 256):
    picture = draw(int(size / part))
    left, top, right, bottom = picture.getbbox()
    icon = Image.new("RGBA", (size, size))
    icon.alpha_composite(picture.crop((left, top, min(right, left + size), min(bottom, top + size))), ((size - min(right - left, size)) // 2, (size - min(bottom - top, size)) // 2))
    folder = os.path.join(os.path.dirname(os.path.abspath(__file__)), "icons", f"{size}x{size}")
    os.makedirs(folder, exist_ok=True)
    icon.save(os.path.join(folder, "catandmouse.png"), optimize=True)

#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
"""Starts and kills the program on a Mac and looks whether the pointer is there afterwards.

    macos.py OUT "Cat and Mouse.app"       needs pyobjc-framework-Quartz; leaves pictures in OUT

Written without a Mac at hand, for the runners of GitHub. What such a computer does not allow is reported as "not
tested" and is no failure; everything about the pointer coming back is."""
import ctypes
import subprocess
import sys
import time
from pathlib import Path

import Quartz

OUT, APP = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
PROGRAM = APP / "Contents/MacOS/catandmouse"
graphics = ctypes.CDLL("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics")
failures = []


def run(*command): return subprocess.run([*map(str, command)], capture_output=True, text=True, timeout=60)


def until(condition, seconds=10.0):
    end = time.time() + seconds
    while not (result := condition()) and time.time() < end:
        time.sleep(0.1)
    return result


def check(name, good, detail=""):
    print(f"{'ok  ' if good else 'FAIL'} {name}{'' if good else f'   {detail}'}", flush=True)
    if not good:
        failures.append(name)


def cannot(name, reason): print(f"::warning::not tested: {name} ({reason})", flush=True)
def picture(name): run("screencapture", "-x", "-C", OUT / f"{name}.png")   # -C: with the pointer
def pointer_visible(): return graphics.CGCursorIsVisible() != 0


def windows(process):
    """Width, height and level of what the process has on the screen."""
    everything = Quartz.CGWindowListCopyWindowInfo(Quartz.kCGWindowListOptionOnScreenOnly, Quartz.kCGNullWindowID) or []
    mine = [window for window in everything if window["kCGWindowOwnerPID"] == process.pid]
    return [(window["kCGWindowBounds"]["Width"], window["kCGWindowBounds"]["Height"], window["kCGWindowLayer"]) for window in mine]


def pictures(process): return [w for w in windows(process) if w[0] == w[1] and w[2] > 100]   # above the menus


def move():
    for i in range(30):
        at = (300 + 4 * i, 300 + 2 * i)
        Quartz.CGEventPost(Quartz.kCGHIDEventTap, Quartz.CGEventCreateMouseEvent(None, Quartz.kCGEventMouseMoved, at, 0))   # may need a permission
        time.sleep(0.01)
    Quartz.CGWarpMouseCursorPosition((420, 360))


def start(*arguments): return subprocess.Popen([PROGRAM, *arguments], stderr=open(OUT / "program.txt", "a"))


OUT.mkdir(parents=True, exist_ok=True)
print(run("sw_vers").stdout, run("lipo", "-archs", PROGRAM).stdout)
signature = run("codesign", "--verify", "--strict", "--verbose=2", APP)
check("the signature fits", signature.returncode == 0, signature.stderr)
check("the pointer is there before", pointer_visible())
picture("before")

for name, end in [("killed", subprocess.Popen.kill), ("ended", subprocess.Popen.terminate)]:
    cat = start()
    time.sleep(3)
    check("the program runs", cat.poll() is None, cat.returncode)
    move()
    alive = until(lambda: len(pictures(cat)) == 2)
    time.sleep(1)
    picture(f"cat, later {name}")
    check("cat and dot are on the screen", alive, windows(cat))
    if pointer_visible():
        cannot("whether the pointer was hidden", "it is visible beside the cat, or the system only tells its owner; see the picture")
    if name == "killed":
        time.sleep(20)   # asleep by now
        print(run("ps", "-o", "pid,%cpu,time,rss,command", "-p", cat.pid).stdout)
    end(cat)
    cat.wait(10)
    seen = until(pointer_visible, 3)
    if not seen:
        print("     the pointer is not back at once; moving the mouse")
        move()
    check(f"{name}: the pointer is back", until(pointer_visible, 3))
    picture(name)

page = start("--settings")
check("the settings open a window", until(lambda: [w for w in windows(page) if w[2] == 0], 20), windows(page))
time.sleep(5)
picture("settings")
page.kill()

print(f"{len(failures)} failed" if failures else "all good")
sys.exit(bool(failures))

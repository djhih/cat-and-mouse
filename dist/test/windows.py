#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
"""Starts, uses, kills, installs and removes the program, and looks what the cat does and whether the pointer is there
afterwards.

    windows.py OUT PROBE.exe PROGRAM.exe [SETUP.exe]      PROBE is made from desktop/windows/test/probe.rs

For the runners of GitHub, not for your own computer: it moves the pointer, changes the resolution, deletes the settings of
the cat, removes an installed one, closes all windows of Edge, and locks the screen at the end. Needs Pillow for the pictures
that it leaves in OUT."""
import ctypes
import os
import re
import shutil
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

from PIL import ImageChops, ImageGrab

OUT, PROBE, PROGRAM = Path(sys.argv[1]).resolve(), *(Path(name).resolve() for name in sys.argv[2:4])
SETUP = Path(sys.argv[4]).resolve() if len(sys.argv) > 4 else None
LIST = r"HKCU\Software\Microsoft\Windows\CurrentVersion"
failures = []


def run(*command, seconds=90):
    """What a Windows program prints."""
    with open(OUT / "last.txt", "w+b") as file:   # a pipe would be kept open by everything that the program starts
        subprocess.run([*map(str, command)], stdout=file, stderr=subprocess.DEVNULL, timeout=seconds)
        file.seek(0)
        return file.read().decode(errors="replace")


def start(*command):
    subprocess.Popen([*map(str, command)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def until(condition, seconds=15.0):
    end = time.time() + seconds
    while not (result := condition()) and time.time() < end:
        time.sleep(0.1)
    return result


def check(name, good, detail=""):
    print(f"{'ok  ' if good else 'FAIL'} {name}{'' if good else f'   {detail}'}", flush=True)
    if not good:
        failures.append(name)
        print("     the window under the pointer:", run(PROBE, "under").strip())   # another one than ours may have appeared
        picture(f"FAILED {re.sub('[^a-z0-9 ]', '', name.lower())}")
    return good


def cannot(name, reason):
    print(f"::warning::not tested: {name} ({reason})", flush=True)


def windows(): return [line.split() for line in run(PROBE, "windows").splitlines()]
def cat(): return next((row[1] for row in windows() if row[0] == "CatAndMouse"), None)   # its process
def shown(): return [row for row in windows() if row[0] == "CatAndMouseLayer" and row[6] == "1"]
def processes(): return run("tasklist").count("catandmouse.exe")
def arrow(): return run(PROBE, "arrow").strip()
def query(key, name): return run("reg", "query", rf"{LIST}\{key}", "/v", name)
def folder(variable): return Path(os.environ[variable])


def picture(name): ImageGrab.grab().save(OUT / f"{name}.png")


def awake(name):
    """Moves the mouse until the cat is there. False if this computer does not let it out."""
    for _ in range(20):
        run(PROBE, "hand", *["7", "3"] * 15, *["-7", "-3"] * 15)
        if shown():   # without the dot if the pointer happens to be over text
            time.sleep(1)
            picture(name)
            check(f"{name}: the arrow is hidden", until(lambda: arrow() == "blank"), arrow())
            return True
    picture(name)
    return False


def back(name): check(f"{name}: the pointer is there", until(lambda: arrow() == "visible"), arrow())


def try_program():
    back("before")
    start(PROGRAM)
    check("the program runs", until(cat))
    if not awake("cat"):
        flags, *_, remote = run(PROBE, "pointer").split()
        cannot("cat and hidden arrow", "remote session" if remote != "0" else f"the system shows no pointer, flags {flags}")
    print(run("powershell", "-NoProfile", "-Command", "Get-Process catandmouse | Format-Table Id, CPU, WorkingSet64, PrivateMemorySize64"))
    guards = 'Get-CimInstance Win32_Process -Filter "Name=\'catandmouse.exe\'" | Where-Object CommandLine -like "*--watch*" | ForEach-Object ProcessId'
    guard = lambda: run("powershell", "-NoProfile", "-Command", guards).split()
    if before := guard():
        run("taskkill", "/F", "/PID", before[0])
        check("a new guard takes over", until(lambda: guard() not in ([], before)), guard())
        check("and the arrow is hidden again", until(lambda: arrow() == "blank"), arrow())
    run("taskkill", "/F", "/PID", cat())
    check("killed: it is gone", until(lambda: not cat() and not shown()), windows())
    back("killed")

    start(PROGRAM)
    until(cat)
    awake("again")
    run("taskkill", "/F", "/IM", PROGRAM.name)   # with its guard
    print(f"     cat and guard killed together: the arrow is {arrow()}")
    run(PROGRAM, "--quit")
    back("--quit after that")

    start(PROGRAM)
    until(cat)
    awake("once more")
    run(PROGRAM, "--quit")
    check("--quit: it is gone", until(lambda: not cat(), 1), windows())
    back("--quit")


def try_setup():
    place = folder("LOCALAPPDATA") / "Programs/CatAndMouse"
    installed, menu = place / "catandmouse.exe", folder("APPDATA") / "Microsoft/Windows/Start Menu/Programs/Cat and Mouse"
    run(SETUP, "/S")
    check("installed", installed.is_file() and (place / "uninstall.exe").is_file(), sorted(place.glob("*")))
    check("it is in the start menu", len(list(menu.glob("*.lnk"))) == 2, sorted(menu.glob("*")))
    check("Windows knows it as an installed program", "CatAndMouse" in query(r"Uninstall\CatAndMouse", "UninstallString"))
    check("it does not start by itself", not cat())

    start(installed)
    first = until(cat)
    awake("installed")
    start(installed, "--settings")   # keeps the file in use as well
    time.sleep(3)
    run(SETUP, "/S")
    check("updated while it was running, and it runs again", until(lambda: cat() not in (None, first)), (first, cat()))
    awake("updated")

    run("reg", "add", rf"{LIST}\Run", "/v", "CatAndMouse", "/d", f'"{installed}"', "/f")
    run(place / "uninstall.exe", "/S")
    check("removed", until(lambda: not place.exists()), sorted(place.glob("*")))
    check("nothing runs any more", until(lambda: not processes()), run("tasklist"))
    back("removed")
    check("nothing is left in the start menu", until(lambda: not menu.exists()), sorted(menu.glob("*")))
    check("Windows has forgotten it", "CatAndMouse" not in query(r"Uninstall\CatAndMouse", "UninstallString") + query("Run", "CatAndMouse"))


class Window:
    """A window of another program with a certain pointer: see probe.rs."""
    def __init__(self, kind, *place):
        self.process = subprocess.Popen([PROBE, "show", kind, *map(str, place)], stdout=subprocess.PIPE, text=True)
        self.process.stdout.readline()
    def __enter__(self): return self
    def __exit__(self, *_):
        self.process.kill()
        self.process.wait()
        time.sleep(0.3)


def pictures():
    """Place and width of what can be seen of the cat."""
    return {"cat" if int(row[4]) > 40 else "dot": tuple(map(int, row[2:5])) for row in shown()}


def pointer(): return tuple(map(int, run(PROBE, "pointer").split()[1:3]))
def visible(number): return run(PROBE, "arrow", number).strip() == "visible"
def sees(*names): return until(lambda: sorted(pictures()) == sorted(names), 6)
def mouse(*steps): run(PROBE, "mouse", *steps)
def by_hand(*steps): run(PROBE, "hand", *(value for step in steps for value in step))


def wander(x, y):
    run(PROBE, "warp", x, y)
    by_hand(*[(4, 1)] * 12)


def try_behaviour():
    """Everything happens above a window of our own, as others may write something at any time."""
    TEXT, HAND, WAIT = 32513, 32649, 32514
    settings = folder("APPDATA") / "catandmouse/settings.txt"
    def configure(text):
        settings.parent.mkdir(exist_ok=True)
        new = settings.with_suffix(".test")
        new.write_text(text)
        new.replace(settings)
    configure("SleepAfter=3\n")
    print("     resolution:", run(PROBE, "screen", 1920, 1080).strip(), ImageGrab.grab().size)
    paper = Window("plain", 60, 60, 1100, 800)
    start(PROGRAM)
    until(cat)
    wander(400, 400)
    if not check("above another program: cat and dot", sees("cat", "dot"), (windows(), run(PROBE, "pointer"))):
        picture("nothing")
        return paper.process.kill()

    def centre(what): return tuple(what[i] + what[2] // 2 for i in (0, 1))
    def dot_fits(): return "dot" in pictures() and centre(pictures()["dot"]) == pointer()
    check("the middle of the dot is on the pointer", until(dot_fits), (pictures(), pointer()))
    until(lambda: max(abs(a - b) for a, b in zip(centre(pictures()["cat"]), pointer())) < 100)
    check("the cat has come along", max(abs(a - b) for a, b in zip(centre(pictures()["cat"]), pointer())) < 100, (pictures(), pointer()))

    def reaction(name, act, wait=0.15, pause=1.5):
        box = (250, 250, 750, 600)
        before = ImageGrab.grab(box)
        act()
        time.sleep(wait)
        after = ImageGrab.grab(box)
        after.save(OUT / f"does {name}.png")
        check(f"reaction: {name}", ImageChops.difference(before.convert("RGB"), after.convert("RGB")).getbbox())
        time.sleep(pause)
    at = pointer()
    reaction("left click", lambda: mouse("2", 0, "4", 0))
    reaction("right click", lambda: mouse("8", 0, "10", 0))
    reaction("scroll", lambda: mouse(*["800", -120] * 5))
    def drag():
        mouse("2", 0)
        by_hand(*[(4, 1)] * 10)
    reaction("drag", drag, pause=0)
    held = ImageGrab.grab((250, 250, 750, 600)).convert("RGB")
    mouse("4", 0)
    time.sleep(0.6)
    difference = ImageChops.difference(held, ImageGrab.grab((250, 250, 750, 600)).convert("RGB")).getbbox()
    check("holds on until the button is released", difference and difference[2] - difference[0] > 20, difference)
    time.sleep(1)
    reaction("shake", lambda: by_hand(*([(25, 0)] * 6 + [(-25, 0)] * 6) * 5), 0.3)
    run(PROBE, "warp", *at)
    time.sleep(6)
    reaction("sleep", lambda: None, 1)
    reaction("volume", lambda: run(PROBE, "send", 0x8001, 400, 0))   # as volume.rs does it; there are no speakers here

    # Pointers of other programs
    box = (500, 300, 400, 300)
    with Window("text", *box):
        wander(600, 400)
        check("above text: the cat alone, beside the real pointer", sees("cat") and visible(TEXT) and arrow() == "blank", (pictures(), visible(TEXT), arrow()))
        picture("above text")
        configure("SleepAfter=3\nShowShapes=false\n")
        check("unless the user wants the dot there as well", sees("cat", "dot") and until(lambda: not visible(TEXT)) and not visible(HAND), (pictures(), visible(TEXT)))
        configure("SleepAfter=3\n")
        check("and back", sees("cat") and until(lambda: visible(TEXT)) and arrow() == "blank", (pictures(), visible(TEXT), arrow()))
    with Window("hand", *box):
        wander(600, 400)
        check("above a link: the same", sees("cat") and visible(HAND), pictures())
    with Window("wait", *box):
        wander(600, 400)
        check("a program is busy: cat and dot, no hourglass", sees("cat", "dot") and not visible(WAIT), (pictures(), visible(WAIT)))
        time.sleep(1)
        picture("busy")
    with Window("hidden", *box):
        wander(600, 400)
        check("a program hides its pointer: no cat", sees(), pictures())
    wander(400, 400)
    check("and comes back", sees("cat", "dot"), pictures())
    with Window("clip", *box):
        wander(600, 400)
        check("a game holds the pointer: no cat, the arrow is there", sees() and until(lambda: arrow() == "visible"), (pictures(), arrow()))
        run(PROBE, "free")
    wander(400, 400)
    check("and comes back after the game", sees("cat", "dot") and until(lambda: arrow() == "blank"), (pictures(), arrow()))
    width, height = ImageGrab.grab().size
    with Window("plain", 0, 0, width, height):
        check("steps aside for a fullscreen program", sees() and until(lambda: arrow() == "visible"), (pictures(), arrow()))
        configure("SleepAfter=3\nPauseInFullscreen=false\n")
        wander(400, 400)
        check("unless the user wants it there", sees("cat", "dot"), pictures())
        configure("SleepAfter=3\n")
        check("and aside again", sees(), pictures())
    wander(400, 400)
    check("and comes back after the film", sees("cat", "dot") and until(lambda: arrow() == "blank"), (pictures(), arrow()))
    with Window("topmost", 350, 350, 300, 200):
        wander(400, 400)
        sees("cat", "dot")
        order = lambda: [row[0] for row in windows() if row[0] in ("CatAndMouseLayer", "Probe") and row[6] == "1"][:3]
        check("above windows that come later and want to be on top", until(lambda: order() == ["CatAndMouseLayer", "CatAndMouseLayer", "Probe"]), order())
    # And above those that were there already, or that do not look like windows. The layers come first from the top.
    top = lambda name: until(lambda: [row[0] for row in windows() if row[0] in ("CatAndMouseLayer", name) and row[6] == "1"][:3] == ["CatAndMouseLayer"] * 2 + [name], 5)
    with Window("later", *box):
        wander(600, 400)
        time.sleep(3)
        check("above a window that becomes topmost under the pointer", top("Probe"), windows())
    with Window("list", *box):
        run(PROBE, "warp", 700, 400)
        by_hand(*[(2, 1)] * 6)
        check("above the opened list of a combo box", top("ComboLBox"), windows())
        picture("list")

    # The start menu lies above everything that programs may show, so the cat could not be seen there.
    run(PROBE, "keys", 0x5b)
    time.sleep(2)
    wander(960 if sys.getwindowsversion().build >= 22000 else 300, 700)
    check("start menu: no cat, the arrow is there", sees() and until(lambda: arrow() == "visible"), (pictures(), arrow()))
    picture("start menu")
    run(PROBE, "keys", 0x1b)
    wander(400, 400)
    check("comes back after the start menu", sees("cat", "dot") and until(lambda: arrow() == "blank"), (pictures(), arrow()))

    # What the user changes in the system
    run(PROBE, "reload")
    check("hides the pointer again when the user has chosen others", until(lambda: arrow() == "blank"), arrow())
    small = pictures()["cat"][2]
    paper.process.kill()   # Windows makes it larger as well, until it is a fullscreen program
    paper = Window("plain", 60, 60, 600, 450)
    for steps in range(1, 4):
        error, least, now, most = map(int, run(PROBE, "scale", steps).split())
        if error or now != steps:
            cannot(f"scale {steps}", f"error {error}, {least} to {most}, now {now}")
            break
        larger = small * (100 + 25 * steps) // 100
        wander(400, 400)
        check(f"a scale of {100 + 25 * steps} %: larger", until(lambda: pictures().get("cat", (0, 0, 0))[2] == larger), (pictures(), larger))
        check(f"a scale of {100 + 25 * steps} %: in the right place", until(dot_fits), (pictures(), pointer()))
        picture(f"scale {100 + 25 * steps}")
    run(PROBE, "scale", 0)
    wander(400, 400)
    check("and back to 100 %", until(lambda: pictures().get("cat", (0, 0, 0))[2] == small), pictures())
    run(PROBE, "screen", 1280, 720)
    wander(400, 400)
    check("another resolution", sees("cat", "dot") and until(dot_fits), (pictures(), pointer()))
    run(PROBE, "screen", 1920, 1080)

    # Icon and menu
    def menus(): return [row for row in windows() if row[0] == "#32768" and row[6] == "1" and row[1] == cat()]
    def press(x, y, *buttons):
        run(PROBE, "warp", x, y)
        by_hand((1, 0), (-1, 0))
        time.sleep(0.6)
        mouse(*buttons)
    def icon_menu():
        """As the user gets it. Windows puts new icons away, where they can only be seen after a click on the arrow there."""
        for _ in range(3):
            error, left, top, right, bottom = map(int, run(PROBE, "icon").split())
            print(f"     the icon: error {error}, place {left, top, right, bottom}")
            press((left + right) // 2, (top + bottom) // 2, "8", 0, "10", 0)
            if menu := until(menus, 3):
                return menu
            picture("no menu yet")
            run(PROBE, "keys", 0x1b)
            time.sleep(0.5)
            press((left + right) // 2, (top + bottom) // 2, "2", 0, "4", 0)
            time.sleep(1.5)
    def choose(entry, name="", menu=None):
        menu = menu or icon_menu()
        if not menu:
            cannot("the menu at its icon", "Windows does not show the icon")
            run(PROBE, "tray", 0x8000, 500 << 16 | 700, 0x7b)   # as the taskbar tells that the menu is wanted
            menu = until(menus)
        if menu:
            left, top, across, down = map(int, menu[0][2:6])
            press(left + across // 2, top + 3 + (down - 13) * (2 * entry - 1) // 8, *["2", 0, "4", 0] if name is None else [])   # four entries and a line
            if name:
                picture(name)
            if name is not None:
                mouse("2", 0, "4", 0)
            until(lambda: not menus())
        return menu
    check("it has a menu", choose(2, "menu"), windows())
    check("menu: pause", sees() and until(lambda: arrow() == "visible"), (pictures(), arrow()))
    time.sleep(1)
    work = int(run(PROBE, "work", cat(), 4))
    check("paused, it does nothing at all", work <= 1, work)
    run(PROBE, "tray", 0x8000, 500 << 16 | 700, 0x401)   # Enter on the icon arrives twice
    run(PROBE, "tray", 0x8000, 500 << 16 | 700, 0x401)
    choose(2, "", until(menus))
    time.sleep(1)
    check("Enter on the icon opens one menu, not two", not menus())
    wander(400, 400)
    check("menu: go on", sees("cat", "dot") and until(lambda: arrow() == "blank"), (pictures(), arrow()))
    choose(3, "menu, going on")
    check("menu: start when signing in", until(lambda: str(PROGRAM).lower() in query("Run", "CatAndMouse").lower()), query("Run", "CatAndMouse"))
    choose(3)
    check("menu: do not", until(lambda: "REG_SZ" not in query("Run", "CatAndMouse")), query("Run", "CatAndMouse"))

    # The settings page, in a window of Edge
    choose(1)
    note = settings.with_name("settings-page.txt")
    if not check("menu: settings", until(note.exists, 20)):
        start(PROGRAM)   # a second start opens them as well
        check("a second start opens the settings", until(note.exists, 20))
    browser = lambda: [row for row in windows() if row[0] == "Chrome_WidgetWin_1" and row[6] == "1"]
    check("they have a window", until(browser, 40), windows())
    time.sleep(8)
    picture("settings")
    url = note.read_text().strip()
    size = lambda: pictures().get("cat", (0, 0, 0))[2]
    urllib.request.urlopen(urllib.request.Request(url + "settings", b"SleepAfter=3\nSize=100\n", {"Origin": url.rsplit("/", 2)[0]}), timeout=5).read()
    wander(400, 400)
    check("a change there reaches the cat", until(lambda: size() == 100), pictures())
    run("taskkill", "/IM", "msedge.exe")   # politely, as with the button of the window
    check("the page ends with its window", until(lambda: not note.exists(), 30), browser())
    run("taskkill", "/F", "/IM", "msedge.exe")

    # The user deletes the settings while the cat runs. "Delete" only moves the folder to the recycle bin.
    away = settings.parent.with_name("catandmouse away")
    settings.parent.rename(away)
    start(PROGRAM, "--settings")
    if until(note.exists, 20):
        url = note.read_text().strip()
        urllib.request.urlopen(urllib.request.Request(url + "settings", b"SleepAfter=3\nSize=110\n", {"Origin": url.rsplit("/", 2)[0]}), timeout=5).read()
    check("hears of new settings after the old ones were thrown away", until(lambda: size() == 110), pictures())
    time.sleep(6)   # until the page is there: without one, they would wait for it for two minutes
    run("taskkill", "/F", "/IM", "msedge.exe")
    until(lambda: not note.exists(), 30)
    shutil.rmtree(away)

    # A long day in short: the numbers may go up a little, but not with every change
    run(PROBE, "warp", 400, 400)
    objects = lambda: tuple(map(int, run(PROBE, "objects", cat()).split()))
    before = objects()
    for number in range(40):
        configure(f"SleepAfter=3\nShowShapes={'false' if number % 2 else 'true'}\nSize={60 + number}\nDotSize={5 + number % 20}\n")
        by_hand(*[(3, 0), (-3, 0)] * 4)
    configure("SleepAfter=3\n")
    time.sleep(1)
    after = objects()
    print(f"     graphic objects and windows: {before}, after many changes {after}")
    check("keeps nothing that it does not need", all(b - a <= 5 for a, b in zip(before, after)), (before, after))
    hand = subprocess.Popen([PROBE, "hand", *(["2", "0"] * 100 + ["-2", "0"] * 100) * 5])
    moving = int(run(PROBE, "work", cat(), 6)) / 1000
    hand.wait()
    time.sleep(6)
    asleep = int(run(PROBE, "work", cat(), 8)) / 1000
    print(f"     processor: moving {moving:.1%} of one core, asleep {asleep:.1%}")
    check("asleep, it does next to nothing", asleep < 0.02, asleep)

    run(PROBE, "send", 0x16, 1, 0)   # the user signs out
    check("signing out: the pointer is back before Windows gets its answer", arrow() == "visible", arrow())
    check("signing out: ends", until(lambda: not processes()), run("tasklist"))
    run(PROGRAM, "--quit")
    back("after all this")
    check("and the other pointers", visible(TEXT) and visible(HAND) and visible(WAIT))
    paper.process.kill()
    settings.unlink()


def try_lock():
    """The real lock screen. Nobody can unlock it here, so this is the last test."""
    start(PROGRAM)
    until(cat)
    if not awake("before locking"):
        return cannot("lock screen", "no cat")
    ctypes.windll.user32.LockWorkStation()
    check("locked: no cat, the arrow is there", until(lambda: not shown() and arrow() == "visible", 20), (pictures(), arrow()))
    run(PROGRAM, "--quit")
    back("--quit while locked")


OUT.mkdir(parents=True, exist_ok=True)
for program in ("WWAHost.exe", "UserOOBEBroker.exe"):   # on a new Windows 11, its questions fill the screen
    run("taskkill", "/F", "/IM", program)
run(PROBE, "keys", 0x1b)   # and then its start menu is open
time.sleep(1)
try:
    try_program()
    try_behaviour()
    if SETUP:
        try_setup()
    picture("end")
    try_lock()
finally:
    run(PROGRAM, "--quit")
print(f"{len(failures)} failed" if failures else "all good")
sys.exit(bool(failures))

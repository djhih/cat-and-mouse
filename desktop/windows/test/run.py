#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
"""Runs inside the container of run.sh: the real program under Wine on a virtual screen, moved about with xdotool.

Two things are different from Windows. Wine cannot replace the pointers of the system, so the real arrow stays visible;
what can be checked is that the program asks for it, as Wine writes that to its log. And the arrow has another handle in
every program, so the cat takes the arrow of other programs for a special shape. Therefore most tests are made with
ShowShapes=false, where the dot is always there."""
import os, re, signal, subprocess, sys, tempfile, time, urllib.request
from pathlib import Path
from PIL import Image, ImageChops, ImageGrab

OUT = Path(sys.argv[1])
EXE, PROBE = OUT / "catandmouse.exe", OUT / "probe.exe"
SETTINGS = None   # known when Wine is set up
failures = []


def sh(*command):
    # To a file: programs that Wine leaves running in the background would keep a pipe open for ever.
    with tempfile.TemporaryFile("w+", errors="replace") as out:
        subprocess.run(command, stdout=out, stderr=subprocess.DEVNULL, timeout=60)
        out.seek(0)
        return out.read()


def check(name, good, detail=""):
    print(f"{'ok  ' if good else 'FAIL'} {name}{'' if good else f'   {detail}'}", flush=True)
    if not good:
        failures.append(name)


def until(condition, seconds=5.0):
    end = time.time() + seconds
    while True:
        result = condition()
        if result or time.time() > end:
            return result
        time.sleep(0.05)


def windows():
    """The two pictures: {'cat': (x, y, width), 'dot': ...}, only those that are visible, and all windows from the top."""
    rows = [line.split() for line in sh("wine", str(PROBE), "windows").splitlines()]
    layers = [row for row in rows if row[0] == "CatAndMouseLayer" and row[6] == "1"]
    found = {}
    for row in layers:
        found["cat" if int(row[4]) > 40 else "dot"] = tuple(map(int, row[2:5]))
    return found, [row[0] for row in rows if row[6] == "1"], rows


def shown(): return sorted(windows()[0])
def move(x, y): sh("xdotool", "mousemove", str(x), str(y))   # as if a program did it


def by_hand(*steps):
    sh("wine", str(PROBE), "hand", *(str(value) for step in steps for value in step))   # Wine makes no raw input of xdotool's moves


def wander(x, y):
    move(x, y)
    by_hand(*[(6, 2)] * 11)


def picture(name=None, box=None):
    image = ImageGrab.grab(box, xdisplay=os.environ["DISPLAY"]).convert("RGB")
    if name:
        image.save(OUT / f"{name}.png")
    return image


def processes(argument=None):
    """Linux process numbers of the cat, by their arguments."""
    found = []
    for folder in Path("/proc").glob("[0-9]*"):
        try:
            words = (folder / "cmdline").read_bytes().decode(errors="replace").split("\0")
        except OSError:
            continue
        if words[0].endswith("catandmouse.exe") and (words[1] if len(words) > 1 else "") == (argument or ""):
            found.append(int(folder.name))
    return found


def cpu(pid):
    fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")


def log(): return (OUT / "wine.log").read_text(errors="replace")
def calls(what): return len(re.findall(what, log()))


WAITS, DRAWN = r"Call \w+\.MsgWaitForMultipleObjectsEx", r"Call \w+\.(UpdateLayeredWindow|SetWindowPos)\("
def hidden(): return calls("SetSystemCursor \\(")          # how often Windows was asked to replace a pointer
def restored(): return calls("SystemParametersInfo \\(87,")   # and to load the real ones again
def send(message, w=0, l=0): sh("wine", str(PROBE), "send", str(message), str(w), str(l))


def start(*arguments):
    return subprocess.Popen(["wine", str(EXE), *arguments], stdout=subprocess.DEVNULL, stderr=open(OUT / "wine.log", "a"))


class Probe:
    """A window of another program."""
    def __init__(self, kind, x=500, y=300, w=300, h=200):
        self.process = subprocess.Popen(["wine", str(PROBE), "show", kind, *map(str, (x, y, w, h))], stdout=subprocess.PIPE, stderr=open(OUT / "probe.log", "a"), text=True)
        self.process.stdout.readline()
    def __enter__(self): return self
    def __exit__(self, *_):
        self.process.kill()
        self.process.wait()
        time.sleep(0.4)
        sh("xdotool", "click", "1")   # or Wine would not notice that the pointer is above another window now


def choose(item, name=None):
    """An entry of the menu, by its height in it."""
    move(13, 40)
    time.sleep(0.3)
    sh("xdotool", "click", "3")
    menu = until(lambda: next((row for row in windows()[2] if row[0] == "#32768"), None))
    move(38, 40 + item)
    time.sleep(1)
    picture(name, (0, 0, 300, 160))
    visible = shown()
    sh("xdotool", "click", "1")
    time.sleep(0.5)
    return menu, visible


def configure(text):
    new = SETTINGS.with_suffix(".new")
    new.write_text(text)
    new.replace(SETTINGS)


def main():
    global SETTINGS
    sh("wineboot", "-i")
    appdata = sh("wine", "cmd", "/c", "echo %APPDATA%").strip()
    SETTINGS = Path(sh("winepath", "-u", appdata).strip()) / "catandmouse" / "settings.txt"
    SETTINGS.parent.mkdir(parents=True, exist_ok=True)
    configure("ShowShapes=false\nSleepAfter=3\n")
    sh("wine", "reg", "add", r"HKCU\Software\Wine\Debug", "/v", "RelayInclude", "/d",
       "user32.MsgWaitForMultipleObjectsEx;user32.UpdateLayeredWindow;user32.SetWindowPos", "/f")   # what to write to the log
    Probe("desktop", 0, 60, 1280, 740)   # Wine has none outside of its windows; above is its notification area

    move(300, 300)
    start()
    check("cat and dot appear", until(lambda: shown() == ["cat", "dot"], 20), windows())
    check("the guard is there", until(lambda: processes("--watch")))
    check("nothing else is left of its start", not processes("--guard"))
    main_id = processes()[0]

    # Places
    wander(300, 300)
    time.sleep(2.5)
    at = (300 + 11 * 6, 300 + 11 * 2)
    found = windows()[0]
    dot = found.get("dot", (0, 0, 0))
    check("the middle of the dot is on the pointer", (dot[0] + dot[2] // 2, dot[1] + dot[2] // 2) == at, (dot, at))
    check("the cat has come along", "cat" in found and abs(found["cat"][0] - at[0]) < 100 and abs(found["cat"][1] - at[1]) < 100, (found, at))
    order = windows()[2]
    check("the windows let clicks through and never get the focus", all(int(row[7], 16) & 0x80800a8 == 0x80800a8 for row in order if row[0] == "CatAndMouseLayer"), order)
    picture("1-standing", (200, 200, 520, 440))

    # Reactions
    def reaction(name, act, box=(200, 200, 520, 440), wait=0.12):
        before = picture(None, box)
        act()
        time.sleep(wait)
        after = picture(name, box)
        difference = ImageChops.difference(before, after).getbbox()
        check(f"reaction: {name}", difference is not None)
        time.sleep(1.2)
    reaction("2-left-click", lambda: sh("xdotool", "click", "1"))
    reaction("3-right-click", lambda: sh("xdotool", "click", "3"))
    reaction("4-scroll", lambda: sh("xdotool", "click", "--repeat", "4", "--delay", "20", "5"))
    def drag():
        sh("xdotool", "mousedown", "1")
        by_hand(*[(6, 2)] * 6)
    reaction("5-drag", drag)
    sh("xdotool", "mouseup", "1")
    move(*at)
    def shake():
        by_hand(*([(40, 0)] * 6 + [(-40, 0)] * 6) * 5)
    reaction("6-shake", shake, (100, 150, 800, 480), 0.3)
    move(*at)
    time.sleep(6.5)
    reaction("7-asleep", lambda: None, wait=1.0)
    reaction("8-volume", lambda: send(0x8000 + 1, 400))   # as volume.rs does it

    # Work. Wine and the virtual screen are slower than Windows, so only the order of magnitude counts.
    before = cpu(main_id)
    time.sleep(5)
    idle = (cpu(main_id) - before) / 5
    before, begin, drawn = cpu(main_id), time.time(), calls(DRAWN)
    sh("xdotool", *"mousemove_relative 1 0 sleep 0.001".split() * 500, *"mousemove_relative -- -1 0 sleep 0.001".split() * 500)
    took = time.time() - begin
    moving, drawn = (cpu(main_id) - before) / took, (calls(DRAWN) - drawn) / took
    memory = {line.split(":")[0]: line.split()[1] for line in Path(f"/proc/{main_id}/status").read_text().splitlines() if line.startswith("Rss")}
    print(f"     processor while asleep {idle:.1%}, moving {moving:.1%}; memory {memory} kB")
    check("asleep, it does next to nothing", idle < 0.02, idle)
    check("a fast mouse does not make it draw more often than the screen shows", 20 < drawn < 160, drawn)   # cat and dot
    time.sleep(6)
    before = calls(WAITS), calls(DRAWN)
    time.sleep(5)
    waits, frames = calls(WAITS) - before[0], calls(DRAWN) - before[1]
    check("asleep, it wakes up for new pictures only", 10 < waits < 40 and waits <= frames + 6, (waits, frames))

    # Other programs
    move(400, 200)
    time.sleep(0.5)
    configure("ShowShapes=true\n")
    check("no dot beside a special shape", until(lambda: shown() == ["cat"]), windows()[0])
    configure("ShowShapes=false\n")
    for kind, expected in [("plain", ["cat", "dot"]), ("hidden", []), ("clip", [])]:
        with Probe(kind):
            wander(600, 380)
            check(f"above a window with this pointer: {kind}", until(lambda: shown() == expected), (windows()[0], expected))
        wander(300, 300)
        check(f"and afterwards: {kind}", until(lambda: shown() == ["cat", "dot"]), windows()[0])
    with Probe("plain", 0, 0, 1280, 800):
        check("steps aside for a fullscreen program", until(lambda: not shown()), windows()[0])
    wander(300, 300)
    check("and comes back", until(lambda: shown() == ["cat", "dot"]))
    with Probe("topmost", 250, 250, 300, 200):
        wander(300, 300)
        until(shown)
        order = [name for name in windows()[1] if name in ("CatAndMouseLayer", "Probe")]
        check("above windows that come later and want to be on top", order == ["CatAndMouseLayer", "CatAndMouseLayer", "Probe"], order)
        picture("9-topmost", (200, 200, 600, 500))

    # Settings
    configure("ShowShapes=false\nSize=120\nPalette=2\nDotSize=21\n")
    check("follows the settings file", until(lambda: windows()[0].get("cat", (0, 0, 0))[2] == 120), windows()[0])
    time.sleep(0.5)
    picture("10-settings", (200, 200, 600, 500))
    configure("ShowShapes=false\n")

    # Wine never tells about the volume, only that somebody wants to know. What happens then is tested in volume.rs.
    asked = lambda: [calls(f"AEV_{what}ControlChangeNotify stub") for what in ("Register", "Unregister")]
    check("wants to know about the volume", asked() == [1, 0], asked())
    speakers = re.findall(r"Render\\(\{[-\w]+\})\s*$", sh("wine", "reg", "query", r"HKLM\Software\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render"), re.M)
    sh("wine", "reg", "add", r"HKCU\Software\Wine\Drivers\winepulse.drv", "/v", "DefaultOutput", "/d", "{0.0.0.00000000}." + speakers[0], "/f")
    check("and about that of other speakers, once they are in use", until(lambda: asked() == [2, 1]), (asked(), speakers))

    # What the system tells
    def gone_and_back(name, leave, back):
        before = hidden(), restored()
        leave()
        check(f"{name}: steps aside", until(lambda: not shown()), windows()[0])
        check(f"{name}: the pointer is back", restored() > before[1] and hidden() == before[0], (before, hidden(), restored()))
        back()
        check(f"{name}: comes again", until(lambda: shown() == ["cat", "dot"]) and hidden() > before[0], windows()[0])
    toggle = lambda: send(0x8000 + 3)
    gone_and_back("lock screen", lambda: send(0x2b1, 7), lambda: send(0x2b1, 8))
    before = hidden()
    send(0x1a, 0x57)
    check("hides the pointer again when the user has chosen others", until(lambda: hidden() > before), hidden())
    gone_and_back("pause", toggle, toggle)
    toggle()
    until(lambda: not shown())
    before = cpu(main_id)
    time.sleep(3)
    check("paused, it does nothing at all", cpu(main_id) - before <= 0.01, cpu(main_id) - before)
    toggle()
    until(shown)

    # The menu
    autostart = lambda: "catandmouse.exe" in sh("wine", "reg", "query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run")
    menu, visible = choose(48, "11-menu")
    check("the cat goes on above the menu", menu and visible == ["cat", "dot"], (menu, visible))
    check("menu: start when signing in", autostart())
    choose(48, "12-menu")
    check("menu: do not", not autostart())
    choose(30)
    check("menu: pause", until(lambda: not shown()), windows()[0])
    choose(30, "13-menu")
    check("menu: go on", until(shown))
    (OUT / "url").unlink(missing_ok=True)
    choose(12)
    check("menu: settings", until(lambda: (OUT / "url").exists() and processes("--settings"), 15))
    url = (OUT / "url").read_text().strip()
    origin = url.rsplit("/", 2)[0]
    page = urllib.request.urlopen(url, timeout=5).read()
    urllib.request.urlopen(urllib.request.Request(url + "settings", b"Size=100\n", {"Origin": origin}), timeout=5).read()
    check("a change on the settings page reaches the cat", len(page) > 1000 and until(lambda: windows()[0].get("cat", (0, 0, 0))[2] == 100), windows()[0])
    os.kill(processes("--settings")[0], signal.SIGKILL)

    # The end, in several ways
    guard, before = processes("--watch")[0], restored()
    os.kill(guard, signal.SIGKILL)
    check("the pointer is back without a guard", until(lambda: restored() > before))
    check("until there is a new one", until(lambda: processes("--watch") and processes("--watch") != [guard]))
    before = restored()
    os.kill(main_id, signal.SIGKILL)
    check("the pointer is back after the cat was killed", until(lambda: restored() > before))
    check("and nothing is left", until(lambda: not processes("--watch") and not processes() and not shown()))
    start()
    check("starts again", until(lambda: shown() == ["cat", "dot"] and processes("--watch"), 20))
    main_id = processes()[0]
    (OUT / "url").unlink(missing_ok=True)
    second = start()
    check("a second start opens the settings", until(lambda: (OUT / "url").exists(), 15) and "127.0.0.1" in (OUT / "url").read_text())
    check("and there is still only one cat", len([row for row in windows()[2] if row[0] == "CatAndMouse"]) == 1)
    second.kill()
    second.wait()
    choose(75)
    check("menu: quit", until(lambda: not processes() and not processes("--watch")), (processes(), processes("--watch")))
    start()
    until(lambda: shown() == ["cat", "dot"] and processes("--watch"), 20)
    before = restored()
    sh("wine", str(EXE), "--quit")
    check("--quit ends everything", until(lambda: not processes() and not processes("--watch")), (processes(), processes("--watch")))
    check("and the pointer is back", restored() > before)
    start()
    until(lambda: shown() == ["cat", "dot"] and processes("--watch"), 20)
    before = restored()
    send(0x16, 1)
    check("logging out: the pointer is back before Windows gets its answer", restored() > before)
    check("logging out: ends", until(lambda: not processes() and not processes("--watch")), (processes(), processes("--watch")))

    # A screen with 150 %
    configure("ShowShapes=false\n")
    sh("wine", "reg", "add", r"HKCU\Control Panel\Desktop", "/v", "LogPixels", "/t", "REG_DWORD", "/d", "144", "/f")
    sh("wineserver", "-k")
    time.sleep(1)
    Probe("desktop", 0, 60, 1280, 740)
    move(400, 300)
    start()
    until(lambda: shown() == ["cat", "dot"], 20)
    found = windows()[0]
    check("larger pictures on a screen with a larger scale", found["cat"][2] == 108 and found["dot"][2] == 15, found)
    check("and still in the right place", (found["dot"][0] + 7, found["dot"][1] + 7) == (400, 300), found)
    sh("wine", str(EXE), "--quit")
    sh("wine", "reg", "delete", r"HKCU\Control Panel\Desktop", "/v", "LogPixels", "/f")

    print(f"{len(failures)} failed" if failures else "all good")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
"""Starts the program on a Mac, uses the mouse, looks what the cat does, and whether the pointer is there afterwards.

    macos.py OUT "Cat and Mouse.app"       needs pyobjc-framework-Quartz; leaves pictures in OUT

For the runners of GitHub, not for your own computer: it deletes the settings of the cat and closes TextEdit. What a computer
does not allow is reported as "not tested" and is no failure; everything about the pointer coming back is."""
import ctypes
import re
import shutil
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

import AppKit
import Quartz

failures = []


def run(*command, seconds=60): return subprocess.run([*map(str, command)], capture_output=True, text=True, timeout=seconds)


def until(condition, seconds=10.0):
    end = time.time() + seconds
    while not (result := condition()) and time.time() < end:
        time.sleep(0.1)
    return result


def check(name, good, detail=""):
    print(f"{'ok  ' if good else 'FAIL'} {name}{'' if good else f'   {detail}'}", flush=True)
    if not good:
        failures.append(name)
        print("     in front:", front())   # another program than the one that is needed may be there
        picture(f"FAILED {re.sub('[^a-z0-9 ]', '', name.lower())}")
    return good


def front():
    """Name and number of the program in front."""
    AppKit.NSRunLoop.currentRunLoop().runUntilDate_(AppKit.NSDate.dateWithTimeIntervalSinceNow_(0.01))   # or it would not hear of changes
    program = AppKit.NSWorkspace.sharedWorkspace().frontmostApplication()
    return (program.localizedName(), program.processIdentifier()) if program else ("nothing", 0)


def cannot(name, reason): print(f"::warning::not tested: {name} ({reason})", flush=True)


# ---- another program with a certain pointer: macos.py --window KIND X Y W H ----

def other_program(kind, x, y, w, h):
    app = AppKit.NSApplication.sharedApplication()
    app.setActivationPolicy_(AppKit.NSApplicationActivationPolicyRegular)
    cursor = {"text": AppKit.NSCursor.IBeamCursor, "link": AppKit.NSCursor.pointingHandCursor}.get(kind, AppKit.NSCursor.arrowCursor)()

    class View(AppKit.NSView):
        def resetCursorRects(self): self.addCursorRect_cursor_(self.bounds(), cursor)
        def isFlipped(self): return True

    height = AppKit.NSScreen.screens()[0].frame().size.height
    style = AppKit.NSWindowStyleMaskTitled | AppKit.NSWindowStyleMaskResizable
    window = AppKit.NSWindow.alloc().initWithContentRect_styleMask_backing_defer_(((x, height - y - h), (w, h)), style, AppKit.NSBackingStoreBuffered, False)
    window.setContentView_(View.alloc().initWithFrame_(((0, 0), (w, h))))
    window.setBackgroundColor_(AppKit.NSColor.whiteColor())
    window.setCollectionBehavior_(AppKit.NSWindowCollectionBehaviorFullScreenPrimary)
    window.makeKeyAndOrderFront_(None)
    app.activateIgnoringOtherApps_(True)
    if kind == "fullscreen":
        window.performSelector_withObject_afterDelay_("toggleFullScreen:", None, 0.5)
    if kind == "hidden":
        AppKit.NSCursor.performSelector_withObject_afterDelay_("hide", None, 0.5)
    if kind == "notice":
        import CoreFoundation
        CoreFoundation.CFUserNotificationDisplayNotice(0, 0, None, None, None, "A question of the system", "It lies above everything.", "OK")
    print("ready", flush=True)
    app.run()


class Window:
    def __init__(self, kind, x, y, w, h):
        self.process = subprocess.Popen([sys.executable, __file__, "--window", kind, *map(str, (x, y, w, h))], stdout=subprocess.PIPE, text=True)
        self.process.stdout.readline()
        for _ in range(5):   # only the program in front decides about the pointer, and a slow computer takes its time
            time.sleep(1)
            click((x + 40, y + 60))
            if until(lambda: front()[1] == self.process.pid, 3):
                break
        else:
            print(f"     the window for \"{kind}\" did not come to the front; there is {front()}")
        time.sleep(0.5)
    def __enter__(self): return self
    def __exit__(self, *_):
        self.process.kill()
        self.process.wait()
        time.sleep(1)


if sys.argv[1] == "--window":
    other_program(sys.argv[2], *map(int, sys.argv[3:]))
    sys.exit()

# ---- eyes and hands ----

OUT, APP = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
PROGRAM = APP / "Contents/MacOS/catandmouse"
SETTINGS = Path.home() / "Library/Application Support/catandmouse/settings.txt"
graphics = ctypes.CDLL("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics")


def picture(name, *options): run("screencapture", "-x", "-C", *options, OUT / f"{name}.png")   # -C: with the pointer
def pointer_visible(): return graphics.CGCursorIsVisible() != 0


def windows(process):
    """Place, size and level of what the process has on the screen, from front to back."""
    everything = Quartz.CGWindowListCopyWindowInfo(Quartz.kCGWindowListOptionOnScreenOnly, Quartz.kCGNullWindowID) or []
    mine = [window for window in everything if window["kCGWindowOwnerPID"] == process.pid]
    return [(*(window["kCGWindowBounds"][name] for name in ("X", "Y", "Width", "Height")), window["kCGWindowLayer"]) for window in mine]


def pictures(process):
    """Of the cat and the dot: their squares."""
    return {"cat" if w > 40 else "dot": (x, y, w) for x, y, w, h, level in windows(process) if w == h and level >= 1000}


def pointer():
    at = Quartz.CGEventGetLocation(Quartz.CGEventCreate(None))
    return at.x, at.y


def post(kind, at, button=0, delta=(0, 0), clicks=1):
    event = Quartz.CGEventCreateMouseEvent(None, kind, at, button)
    Quartz.CGEventSetIntegerValueField(event, Quartz.kCGMouseEventDeltaX, delta[0])
    Quartz.CGEventSetIntegerValueField(event, Quartz.kCGMouseEventDeltaY, delta[1])
    Quartz.CGEventPost(Quartz.kCGHIDEventTap, event)
    time.sleep(0.01)


def by_hand(*steps, kind=Quartz.kCGEventMouseMoved):
    for dx, dy in steps:
        x, y = pointer()
        post(kind, (x + dx, y + dy), delta=(dx, dy))


def wander(x, y):
    Quartz.CGWarpMouseCursorPosition((x, y))
    time.sleep(0.05)
    by_hand(*[(4, 1)] * 12)


def click(at):
    post(Quartz.kCGEventMouseMoved, at)
    time.sleep(0.2)
    post(Quartz.kCGEventLeftMouseDown, at)
    post(Quartz.kCGEventLeftMouseUp, at)


def system_pointer():
    """What the pointer of the system looks like, for the messages."""
    AppKit.NSApplication.sharedApplication()   # there are no cursors without
    now = AppKit.NSCursor.currentSystemCursor()
    names = {"arrow": AppKit.NSCursor.arrowCursor(), "text": AppKit.NSCursor.IBeamCursor(), "link": AppKit.NSCursor.pointingHandCursor()}
    spot = lambda cursor: (tuple(cursor.hotSpot()), tuple(cursor.image().size()))
    return "none" if now is None else next((name for name, cursor in names.items() if cursor and spot(cursor) == spot(now)), spot(now))


def start(*arguments): return subprocess.Popen([PROGRAM, *arguments], stderr=open(OUT / "program.txt", "a"))


def configure(text):
    new = SETTINGS.with_suffix(".test")
    new.write_text(text)
    new.replace(SETTINGS)
    by_hand((1, 0), (-1, 0))   # the program looks at the file when the mouse is used
    time.sleep(0.3)
    by_hand((1, 0), (-1, 0))


def script(text):
    answer = run("osascript", "-e", text)
    return answer.stdout.strip() if answer.returncode == 0 else "error: " + answer.stderr.strip()


# ---- the tests ----

def try_pictures():
    """Whether a picture of the screen shows a pointer that was hidden. This one is hidden by the program in front, as Apple
    wants it."""
    with Window("hidden", 200, 200, 400, 300):
        by_hand((3, 0))
        time.sleep(1)
        picture("hidden by the program in front")
        print("     hidden by the program in front; the system says", "visible" if pointer_visible() else "hidden")
    by_hand((3, 0))


def try_ends():
    """However it ends, the pointer is back."""
    signature = run("codesign", "--verify", "--strict", "--verbose=2", APP)
    check("the signature fits", signature.returncode == 0, signature.stderr)
    check("the pointer is there before", pointer_visible())
    for name, end in [("killed", subprocess.Popen.kill), ("ended", subprocess.Popen.terminate), ("killed after a busy day", subprocess.Popen.kill)]:
        cat = start()
        time.sleep(2)
        check("the program runs", cat.poll() is None, cat.returncode)
        wander(420, 360)
        check("cat and dot are on the screen", until(lambda: len(pictures(cat)) == 2), windows(cat))
        picture(f"cat, later {name}")
        if "busy" in name:   # above the Dock and with every other program in front, the system shows the pointer by itself
            width, height = AppKit.NSScreen.screens()[0].frame().size
            for program in ("Dock", "Finder", "Dock", "System Events") * 2:
                if program == "Dock":
                    wander(int(width / 2) - 50, int(height) - 35)
                else:
                    script(f'tell application "{program}" to activate')
                time.sleep(0.6)
                wander(420, 360)
            time.sleep(1)
        if not until(lambda: not pointer_visible(), 3):
            cannot("whether the pointer was hidden", "it is visible beside the cat, or the system only tells its owner; see the picture")
        end(cat)
        cat.wait(10)
        if not until(pointer_visible, 3):
            print("     the pointer is not back at once; moving the mouse")
            by_hand((3, 0))
        check(f"{name}: the pointer is back", until(pointer_visible, 3))
    check("nothing was written to the log", not (OUT / "program.txt").read_text(), (OUT / "program.txt").read_text())


def try_behaviour():
    configure("SleepAfter=3\n")
    width, height = AppKit.NSScreen.screens()[0].frame().size
    cat = start()
    paper = Window("plain", 40, 80, int(width) - 80, int(height) - 200)
    wander(400, 400)
    def sees(*names): return until(lambda: sorted(pictures(cat)) == sorted(names), 6)
    def hidden(): return until(lambda: not pointer_visible(), 3)
    def back(): return until(pointer_visible, 3)
    def state(): return pictures(cat), pointer(), "visible" if pointer_visible() else "hidden", system_pointer()
    check("above another program: cat and dot, no pointer", sees("cat", "dot") and hidden(), state())

    def dot_fits():
        # The window has whole points and one more, so its middle is a little beside.
        x, y, side = pictures(cat).get("dot", (0, 0, 0))
        return max(abs(x + side / 2 - pointer()[0]), abs(y + side / 2 - pointer()[1])) <= 1.5
    check("the middle of the dot is on the pointer", until(dot_fits), state())
    def near(): return "cat" in pictures(cat) and max(abs(pictures(cat)["cat"][i] + pictures(cat)["cat"][2] / 2 - pointer()[i]) for i in (0, 1)) < 100
    check("the cat has come along", until(near), state())

    def reaction(name, act, wait=0.1, pause=1.5):
        def soon(delay):   # taking a picture takes some time, more on one computer than on another
            return subprocess.Popen(["/bin/sh", "-c", f'sleep {delay}; screencapture -x -C -R 250,250,500,350 "$0"', OUT / f"does {name} {delay}.png"])
        picture("before", "-R", "250,250,500,350")
        taken = [soon(0.1 + i / 5) for i in range(3)]
        act()
        for picture_taken in taken + [soon(wait + i / 8) for i in range(4)]:
            picture_taken.wait(20)
        check(f"reaction: {name}", any((OUT / "before.png").read_bytes() != file.read_bytes() for file in OUT.glob(f"does {name} *.png")))
        time.sleep(pause)
    at = pointer()
    def press(down, up, button=0):
        for _ in range(5):   # each reaction is short
            post(down, at, button)
            post(up, at, button)
            time.sleep(0.15)
    reaction("left click", lambda: press(Quartz.kCGEventLeftMouseDown, Quartz.kCGEventLeftMouseUp))
    reaction("right click", lambda: press(Quartz.kCGEventRightMouseDown, Quartz.kCGEventRightMouseUp, 1))
    def scroll():
        for _ in range(5):
            Quartz.CGEventPost(Quartz.kCGHIDEventTap, Quartz.CGEventCreateScrollWheelEvent(None, Quartz.kCGScrollEventUnitLine, 1, -1))
            time.sleep(0.02)
    reaction("scroll", scroll)
    def drag():
        post(Quartz.kCGEventLeftMouseDown, at)
        by_hand(*[(4, 1)] * 10, kind=Quartz.kCGEventLeftMouseDragged)
    reaction("drag", drag)
    post(Quartz.kCGEventLeftMouseUp, pointer())
    reaction("shake", lambda: by_hand(*([(25, 0)] * 6 + [(-25, 0)] * 6) * 5), 0.2)
    Quartz.CGWarpMouseCursorPosition(at)
    time.sleep(6)
    reaction("sleep", lambda: None, 0.5)
    volume = script("output volume of (get volume settings)")
    if volume.isdigit():
        reaction("volume", lambda: script(f"set volume output volume {(int(volume) + 40) % 100}"))
    else:
        cannot("volume", f"no speakers that have one: {volume}")

    # Pointers of other programs
    box = (450, 330, 300, 220)
    for kind in ("text", "link"):
        with Window(kind, *box):
            wander(550, 420)
            check(f"above {kind}: the cat alone, beside the real pointer", sees("cat") and back(), state())
            picture(f"above {kind}")
            if kind == "text":
                configure("SleepAfter=3\nShowShapes=false\n")
                check("unless the user wants the dot there as well", sees("cat", "dot") and hidden(), state())
                configure("SleepAfter=3\n")
                check("and back", sees("cat") and back(), state())
        wander(400, 300)
        check(f"after {kind}: cat and dot, no pointer", sees("cat", "dot") and hidden(), state())
    words = OUT / "words.txt"
    words.write_text("words and words and words\n" * 60)
    run("open", "-a", "TextEdit", words)
    numbers = lambda text: [] if text.startswith("error") else [int(n) for n in re.findall(r"-?\d+", text)]
    editor = lambda: numbers(script('tell application "System Events" to tell process "TextEdit" to get {position, size} of window 1'))
    slow = not until(lambda: len(editor()) == 4, 75)
    if slow:
        cannot("a real program with text", script('tell application "System Events" to get name of windows of process "TextEdit"'))
    else:
        time.sleep(8)   # in macOS 26 it first changes its pointer to and fro, without any cat as well
        x, y, w, h = editor()
        click((x + w // 2, y + h // 2))
        wander(x + w // 2, y + 12)
        check("above the title of TextEdit: cat and dot", sees("cat", "dot") and hidden(), state())
        for _ in range(3):
            by_hand(*[(0, 8)] * 20)
            right = sees("cat") and back()
            time.sleep(1)
            if right and "dot" not in pictures(cat) and system_pointer() == "text":
                break
            wander(x + w // 2, y + 12)
        check("above its text: the cat alone, beside the beam, and it stays like that", right and system_pointer() == "text", state())
        picture("TextEdit")
    run("pkill", "TextEdit")
    time.sleep(1)
    wander(400, 300)
    for _ in range(30):   # a game holds the pointer and only wants to know how far the hand has moved
        post(Quartz.kCGEventMouseMoved, pointer(), delta=(12, 3))
    check("a game holds the pointer: no cat", sees() and back(), state())
    wander(400, 300)
    check("and comes back after the game", sees("cat", "dot") and hidden(), state())
    with Window("fullscreen", *box):
        time.sleep(2)
        wander(400, 300)
        check("steps aside for a fullscreen program", sees() and back(), state())
        picture("fullscreen")
        configure("SleepAfter=3\nPauseInFullscreen=false\n")
        wander(400, 300)
        time.sleep(2.5)
        by_hand((3, 0))
        check("unless the user wants it there", sees("cat", "dot"), state())
        picture("fullscreen with cat")
        configure("SleepAfter=3\n")
    time.sleep(2)
    wander(400, 300)
    check("and comes back after the film", sees("cat", "dot") and hidden(), state())

    # Windows above everything: the cat would be below, and the pointer hidden
    def foreign(owner):
        everything = Quartz.CGWindowListCopyWindowInfo(Quartz.kCGWindowListOptionOnScreenOnly, Quartz.kCGNullWindowID) or []
        order = [(w["kCGWindowOwnerName"], w["kCGWindowLayer"], *(int(w["kCGWindowBounds"][name]) for name in ("X", "Y", "Width", "Height"))) for w in everything]
        return [w for w in order if w[0] == owner and w[4] > 100], order
    def try_question(name, owner, ask, answer):
        wander(200, 600)
        asking = ask()
        if not until(lambda: foreign(owner)[0], 60):
            cannot(name, f"no window of {owner}: {foreign(owner)[1][:8]}")
        else:
            time.sleep(1)
            (_, level, x, y, w, h), order = foreign(owner)[0][0], [(name, level) for name, level, *_ in foreign(owner)[1]]
            covers = order.index((owner, level)) < order.index(("Cat and Mouse", 1500))   # a notice does not in macOS 15
            print(f"     {name}: level {level}, {'above' if covers else 'below'} the cat")
            check(f"{name}: the cat is there beside it", sees("cat", "dot"), state())
            wander(x + w // 2 - 48, y + h // 2 - 12)
            picture(name)
            check(f"{name}: a pointer or a cat above it", sees() and back() if covers else sees("cat", "dot"), state())
            answer()
            check(f"{name}: and the cat afterwards", sees("cat", "dot") and hidden(), (state(), foreign(owner)[0]))
            picture(f"{name}, answered")
        asking.kill()
        script('tell application "System Events" to key code 53')
        time.sleep(1)
    # Where not even TextEdit opens in time, these take minutes and would come in the middle of something else.
    if slow:
        cannot("a notice and a question for a password", "this computer is too slow")
    key = lambda code: script(f'tell application "System Events" to key code {code}')
    window_with_notice = lambda: subprocess.Popen([sys.executable, __file__, "--window", "notice", "100", "500", "200", "100"], stdout=subprocess.DEVNULL)
    if not slow: try_question("notice", "UserNotificationCenter", window_with_notice, lambda: key(36))
    password = 'do shell script "true" with administrator privileges'
    if not slow: try_question("password", "SecurityAgent", lambda: subprocess.Popen(["osascript", "-e", password], stderr=subprocess.DEVNULL), lambda: key(53))

    script('tell application "System Events" to key code 23 using {command down, shift down}')   # the tools for screenshots
    tools = lambda: [w for w in foreign("screencaptureui")[1] if w[1] == 1499]
    if not until(tools, 20):
        cannot("the tools for screenshots", foreign("screencaptureui")[1][:6])
    else:
        _, _, x, y, w, h = tools()[0]
        wander(x + w // 2 - 48, y + h // 2 - 12)
        time.sleep(1)
        order = [level for name, level, *_ in foreign("screencaptureui")[1] if name == "Cat and Mouse" and level >= 1500 or level == 1499]
        check("the tools for screenshots: cat and dot above them, or the pointer", order[:2] == [1501, 1500] or pointer_visible(), (order, state()))
        picture("tools for screenshots")
    key(53)
    time.sleep(1)

    click((100, 300))   # the window behind everything
    script('tell application "System Events" to keystroke "h" using {option down, command down}')
    time.sleep(1)
    wander(400, 300)
    check("the user hides the other programs: cat and dot stay", sees("cat", "dot") and hidden(), state())
    picture("others hidden")

    # Back from the lock screen, above an ordinary window. The windows of the cat are new on the screen then, and nothing else
    # may be taken for a question of the system.
    def tell(name): AppKit.NSDistributedNotificationCenter.defaultCenter().postNotificationName_object_userInfo_deliverImmediately_(name, None, None, True)
    away, there = 0, 0
    for _ in range(8):
        tell("com.apple.screenIsLocked")
        away += until(lambda: not pictures(cat), 3)
        tell("com.apple.screenIsUnlocked")
        by_hand(*[(3, 0), (-3, 0)] * 8)
        time.sleep(1)
        there += len(pictures(cat)) == 2
    check("the screen is locked: no cat, and it is back afterwards, every time", (away, there) == (8, 8), (away, there))

    # The Dock shows the pointer whatever others want. Afterwards it has to disappear again, and to come back at the end.
    wander(int(width / 2), int(height) - 35)
    time.sleep(1)
    print(f"     above the Dock: {state()}")
    picture("above the Dock")
    wander(400, 300)
    check("after the Dock: no pointer", sees("cat", "dot") and hidden(), state())

    # The menu
    ours = f'tell application "System Events" to tell (first process whose unix id is {cat.pid})'
    print("     menu bars:", script(f"{ours} to get entire contents of menu bars")[:300])
    bar = next((n for n in (1, 2) if not script(f"{ours} to get position of menu bar item 1 of menu bar {n}").startswith("error")), 1)
    place = [int(n) for n in re.findall(r"-?\d+", script(f"{ours} to get {{position, size}} of menu bar item 1 of menu bar {bar}"))]
    if len(place) != 4:
        cannot("the menu", script(f"{ours} to get position of menu bar item 1 of menu bar {bar}"))
    else:
        icon = (place[0] + place[2] / 2, place[1] + place[3] / 2)
        def choose(entry):
            click(icon)
            time.sleep(1)
            picture(f"menu {entry}")
            menu = [int(n) for n in re.findall(r"-?\d+", script(f"{ours} to get {{position, size}} of menu item {entry} of menu 1 of menu bar item 1 of menu bar {bar}"))]
            if len(menu) == 4:
                by_hand((0, 6), (0, 6))
                time.sleep(0.3)
                seen = pictures(cat)
                click((menu[0] + menu[2] / 2, menu[1] + menu[3] / 2))
                time.sleep(1)
                return seen
        check("the cat goes on above the menu", choose(2), windows(cat))
        check("menu: pause", sees() and back(), state())
        choose(2)
        wander(400, 300)
        check("menu: go on", sees("cat", "dot") and hidden(), state())
        choose(2)
        sees()
        check("a second start ends at once", start().wait(10) == 0)
        wander(400, 300)
        check("and brings the cat back", sees("cat", "dot") and hidden(), state())
        registered = lambda: "Cat and Mouse" in run("sudo", "-n", "sfltool", "dumpbtm").stdout
        before = registered()
        choose(3)
        time.sleep(2)
        picture("start when signing in")
        click(icon)
        time.sleep(1)
        mark = script(f'{ours} to get value of attribute "AXMenuItemMarkChar" of menu item 3 of menu 1 of menu bar item 1 of menu bar {bar}')
        picture("menu with a mark")
        script('tell application "System Events" to key code 53')
        print(f"     start when signing in: known to the system before {before}, now {registered()}; mark in the menu: {mark}")
        check("menu: start when signing in", mark not in ("", "missing value") and not mark.startswith("error"), mark)
        choose(3)
        note = SETTINGS.with_name("settings-page.txt")
        page = start("--settings")
        check("the settings open", until(note.exists, 20) and until(lambda: [w for w in windows(page) if w[4] == 0], 20), windows(page))
        time.sleep(4)
        window = lambda process: f'tell application "System Events" to tell window 1 of (first process whose unix id is {process})'
        script(f'{window(page.pid)} to click (first button whose subrole is "AXCloseButton")')
        try:
            check("closing the window ends the page", page.wait(20) == 0, page.returncode)
        except subprocess.TimeoutExpired:
            check("closing the window ends the page", False, "still running")
            page.kill()
        check("and nothing is left of it", not note.exists())
        note.unlink(missing_ok=True)
        choose(1)
        if check("menu: settings", until(note.exists, 20)):
            time.sleep(6)
            picture("settings")
            url = note.read_text().strip()
            urllib.request.urlopen(urllib.request.Request(url + "settings", b"SleepAfter=3\nSize=100\n", {"Origin": url.rsplit("/", 2)[0]}), timeout=5).read()
            wander(400, 300)
            check("a change there reaches the cat", until(lambda: pictures(cat).get("cat", (0, 0, 0))[2] == 101), state())
            pages = lambda: [int(n) for n in run("pgrep", "-f", "MacOS/catandmouse --settings").stdout.split()]
            before = pages()
            script(f'{window(before[0])} to set value of attribute "AXMinimized" to true')
            time.sleep(2)
            choose(1)
            fits = lambda: len(pages()) == 1 and pages() != before and script(f'{window(pages()[0])} to get value of attribute "AXMinimized"') == "false"
            check("menu: settings brings them back when their window is in the Dock", until(fits, 20), (before, pages()))

    # The screen goes dark
    configure("SleepAfter=3\n")
    run("pmset", "displaysleepnow")
    time.sleep(3)
    print(f"     the screen is off: {state()}")
    run("caffeinate", "-u", "-t", "3")
    time.sleep(2)
    wander(400, 300)
    check("the screen is on again: cat and dot, no pointer", sees("cat", "dot") and hidden(), state())
    picture("after the dark")

    # A long day in short
    def megabytes():   # "leaks" is of no use here: it does not understand how Rust keeps the pictures
        size = re.search(r"Footprint: *(\d+)", run("footprint", cat.pid).stdout, re.I)
        return int(size[1]) if size else 0
    def seconds():
        minutes, rest = run("ps", "-o", "time=", "-p", cat.pid).stdout.strip().rsplit(":", 1)
        return int(minutes.rsplit(":", 1)[-1]) * 60 + float(rest)
    before = megabytes()
    for number in range(80):
        configure(f"SleepAfter=3\nShowShapes={'false' if number % 2 else 'true'}\nPalette={number % 6}\nSize={60 + number}\nDotSize={5 + number % 30}\n")
    configure("SleepAfter=3\n")
    print(f"     memory {before} MB, after many changes {megabytes()} MB")
    check("keeps no more pictures than it should", megabytes() < 40, megabytes())   # they may take 8 MB
    begin, before = time.time(), seconds()
    by_hand(*([(2, 0)] * 100 + [(-2, 0)] * 100) * 2)
    moving = (seconds() - before) / (time.time() - begin)
    time.sleep(6)
    begin, before = time.time(), seconds()
    time.sleep(10)
    asleep = (seconds() - before) / (time.time() - begin)
    print(f"     processor: moving {moving:.1%} of one core, asleep {asleep:.1%}")
    check("asleep, it does next to nothing", asleep < 0.03, asleep)

    if len(place) == 4:
        choose(4)
    else:
        cat.terminate()
    try:
        check("menu: quit", cat.wait(10) in (0, -15), cat.returncode)
    except subprocess.TimeoutExpired:
        check("menu: quit", False, "still running")
        cat.kill()
    check("and the pointer is back", back())
    check("the settings have ended as well", until(lambda: not run("pgrep", "catandmouse").stdout), run("pgrep", "-fl", "catandmouse").stdout)
    paper.process.kill()
    SETTINGS.unlink()
    check("nothing was written to the log", not (OUT / "program.txt").read_text(), (OUT / "program.txt").read_text())


OUT.mkdir(parents=True, exist_ok=True)
SETTINGS.parent.mkdir(parents=True, exist_ok=True)
print(run("sw_vers").stdout, run("lipo", "-archs", PROGRAM).stdout, AppKit.NSScreen.screens()[0].frame().size, AppKit.NSScreen.screens()[0].backingScaleFactor())
picture("empty")
try:
    try_pictures()
    try_ends()
    try_behaviour()
finally:
    run("pkill", "catandmouse")
    crashes = list((Path.home() / "Library/Logs/DiagnosticReports").glob("catandmouse*"))
    for crash in crashes:
        shutil.copy(crash, OUT)
    check("nothing has crashed", not crashes, crashes)
print(f"{len(failures)} failed" if failures else "all good")
sys.exit(bool(failures))

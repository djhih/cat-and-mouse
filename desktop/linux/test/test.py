# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
"""Every test gets an X server without a screen, a window manager and the program, and compares what is visible.
Xvfb draws the pointer into its frame buffer, so the pictures show whether it is there. See run.sh."""
import ctypes, json, os, re, shutil, signal, socket, struct, subprocess, sys, time, traceback
from concurrent.futures import ThreadPoolExecutor
from PIL import Image, ImageChops
from Xlib import X, XK, Xatom, Xutil, display as xdisplay
from Xlib.ext import shape, xtest
from Xlib.protocol import event as xevent

CAT = "/opt/catandmouse"
BACK = (0x40, 0x80, 0xa0)
WMS = {   # window manager, compositor
    "openbox": (["openbox"], None),
    "openbox-picom": (["openbox"], ["picom", "--config", "/tmp/picom.conf", "--backend", "xrender"]),
    "i3": (["i3", "-c", "/tmp/i3.conf"], None),
    "i3-picom": (["i3", "-c", "/tmp/i3.conf"], ["picom", "--backend", "xrender"]),
    "xfwm4": (["xfwm4", "--compositor=on", "--vblank=off"], None),
    "xfwm4-plain": (["xfwm4", "--compositor=off"], None),
    "marco": (["marco", "--composite"], None),
    "marco-plain": (["marco", "--no-composite"], None),
    "cinnamon": (["cinnamon"], None),
}


xlib, xcursor = ctypes.CDLL("libX11.so.6"), ctypes.CDLL("libXcursor.so.1")
xlib.XOpenDisplay.restype = xcursor.XcursorLibraryLoadImages.restype = ctypes.c_void_p
xcursor.XcursorLibraryLoadCursor.restype = xcursor.XcursorImagesLoadCursor.restype = ctypes.c_ulong
xcursor.XcursorLibraryLoadCursor.argtypes = [ctypes.c_void_p, ctypes.c_char_p]
xcursor.XcursorImagesLoadCursor.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
xlib.XDefineCursor.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_ulong]
xlib.XSync.argtypes = [ctypes.c_void_p, ctypes.c_int]


XORG = """
Section "ServerFlags"
  Option "AutoAddDevices" "false"
EndSection
Section "ServerLayout"
  Identifier "layout"
  Screen "screen"
  InputDevice "mouse" "CorePointer"
  InputDevice "touch" "SendCoreEvents"
EndSection
Section "InputDevice"
  Identifier "mouse"
  Driver "inputtest"
  Option "SocketPath" "SOCKETS/mouse"
  Option "DeviceType" "Pointer"
EndSection
Section "InputDevice"
  Identifier "touch"
  Driver "inputtest"
  Option "SocketPath" "SOCKETS/touch"
  Option "DeviceType" "Touch"
EndSection
Section "Device"
  Identifier "card"
  Driver "dummy"
  VideoRam 64000
EndSection
Section "Monitor"
  Identifier "monitor"
  HorizSync 5-1000
  VertRefresh 5-200
EndSection
Section "Screen"
  Identifier "screen"
  Device "card"
  Monitor "monitor"
  DefaultDepth 24
  SubSection "Display"
    Modes "1024x768"
  EndSubSection
EndSection
"""


class Values(ctypes.Structure):   # xf86-input-inputtest-protocol.h of the X server
    _fields_ = [("raw", ctypes.c_uint32), ("mask", ctypes.c_uint8 * 8), ("at", ctypes.c_double * 64), ("raw_at", ctypes.c_double * 64)]


class Motion(ctypes.Structure):
    _fields_ = [("length", ctypes.c_uint32), ("type", ctypes.c_uint32), ("absolute", ctypes.c_uint32), ("values", Values)]


class Touch(ctypes.Structure):
    _fields_ = [("length", ctypes.c_uint32), ("type", ctypes.c_uint32), ("finger", ctypes.c_uint32), ("kind", ctypes.c_uint32), ("values", Values)]


class Device:
    BEGIN, MOVE, END = 18, 19, 20

    def __init__(self, path):
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket.connect(path)
        self.socket.sendall(struct.pack("<IIHH", 12, 0, 1, 1))
        self.socket.recv(100)

    def send(self, event, x, y):
        event.length = ctypes.sizeof(event)
        event.values.mask[0] = 3
        event.values.at[0], event.values.at[1] = x, y
        self.socket.sendall(bytes(event))

    def move(self, x, y):
        self.send(Motion(type=2, absolute=0), x, y)

    def touch(self, kind, x, y):
        self.send(Touch(type=6, finger=1, kind=kind), x, y)


class Failed(Exception):
    pass


def check(condition, message):
    if not condition:
        raise Failed(message)


def wait_for(condition, message, seconds=3.0):
    end = time.time() + seconds
    while time.time() < end:
        value = condition()
        if value:
            return value
        time.sleep(0.02)
    raise Failed("waited in vain: " + message)


class Desk:
    """An X server with everything on it."""

    def __init__(self, name, number, size="1024x768", wm="openbox", resources="", settings="", bus=False, start=True, devices=False):
        self.name, self.home = name, f"/tmp/desk{number}"
        self.children = []
        os.makedirs(self.home + "/config/catandmouse", exist_ok=True)
        os.makedirs(self.home + "/run", mode=0o700, exist_ok=True)
        self.env = dict(os.environ, DISPLAY=f":{number}", HOME=self.home, XDG_CONFIG_HOME=self.home + "/config", XDG_RUNTIME_DIR=self.home + "/run",
                        PATH=self.home + "/bin:" + os.environ["PATH"], LIBGL_ALWAYS_SOFTWARE="1", NO_AT_BRIDGE="1", GTK_THEME="Adwaita")
        for variable in ("DBUS_SESSION_BUS_ADDRESS", "WAYLAND_DISPLAY"):
            self.env.pop(variable, None)
        os.makedirs(self.home + "/bin", exist_ok=True)
        with open(self.home + "/bin/xdg-open", "w") as file:   # the settings page would open a browser
            file.write(f"#!/bin/sh\necho \"$@\" >> {self.home}/opened\n")
        os.chmod(self.home + "/bin/xdg-open", 0o755)
        if bus or wm and wm.startswith(("xfwm4", "marco", "cinnamon")):
            for which in ("SESSION", "SYSTEM") if wm == "cinnamon" else ("SESSION",):
                address = self.home + "/run/" + which
                self.spawn(["dbus-daemon", "--session", "--nofork", "--address=unix:path=" + address])
                wait_for(lambda: os.path.exists(address), "D-Bus")
                self.env[f"DBUS_{which}_BUS_ADDRESS"] = "unix:path=" + address
        if wm == "cinnamon":
            self.env.update(XDG_SESSION_TYPE="x11", XDG_CURRENT_DESKTOP="X-Cinnamon", GSETTINGS_BACKEND="memory")
            self.spawn(["python3", "-m", "dbusmock", "--system", "--template", "logind"])
            time.sleep(1)
        os.makedirs(self.home + "/fb")
        if devices:   # a real server with a virtual screen, mouse and touch screen
            with open(self.home + "/xorg.conf", "w") as file:
                file.write(XORG.replace("SOCKETS", self.home))
            self.spawn(["/usr/lib/xorg/Xorg", f":{number}", "-config", self.home + "/xorg.conf", "-logfile", self.home + "/xorg.log", "-seat", f"seat{number}", "-nolisten", "tcp", "-noreset"])
        else:
            self.spawn(["Xvfb", f":{number}", "-screen", "0", size + "x24", "-fbdir", self.home + "/fb", "-nolisten", "tcp", "-noreset"])
        wait_for(lambda: os.path.exists(f"/tmp/.X11-unix/X{number}"), "X server")
        self.x = wait_for(self.open, "X connection")
        self.root = self.x.screen().root
        self.setting(settings)
        if resources:
            subprocess.run(["xrdb", "-merge", "-"], input=resources.encode(), env=self.env, check=True)
        manager, compositor = WMS.get(wm, (None, None))
        if manager:
            self.spawn(manager)
            supporting = self.x.intern_atom("_NET_SUPPORTING_WM_CHECK")
            wait_for(lambda: self.root.get_full_property(supporting, X.AnyPropertyType), "window manager", 20)
        if compositor:
            self.spawn(compositor)
        if compositor or wm in ("xfwm4", "marco", "cinnamon"):
            wait_for(self.composited, "compositor", 10)
        if wm == "cinnamon":   # begins with an animation of its panel, which takes no clicks
            area = self.x.intern_atom("_NET_WORKAREA")
            wait_for(lambda: self.root.get_full_property(area, X.AnyPropertyType).value[3] < 768, "panel", 20)
            time.sleep(2)
        # A plain floor for everything. The root window itself would not do: openbox does not let others change its pointer.
        # A floor that covers the whole screen would switch off the compositor of xfwm4.
        self.floor = self.root.create_window(0, 0, 1024, 760, 0, X.CopyFromParent, X.InputOutput, X.CopyFromParent, background_pixel=BACK[0] << 16 | BACK[1] << 8 | BACK[2], override_redirect=1)
        self.floor.configure(stack_mode=X.Below)
        self.floor.map()
        self.x.sync()
        self.xlib = xlib.XOpenDisplay(self.env["DISPLAY"].encode())
        self.cursor("left_ptr")
        self.move(500, 400)
        time.sleep(0.3)
        if self.shot():   # some compositors fade the floor in
            wait_for(lambda: self.shot().getpixel((10, 400)) == BACK, "floor")
        self.before = self.shot()
        self.pid = None
        if start:
            self.start()

    def open(self):
        try:
            return xdisplay.Display(self.env["DISPLAY"])
        except Exception:
            return None

    def spawn(self, command, **more):
        log = open(f"{self.home}/{os.path.basename(command[0])}.log", "ab")
        process = subprocess.Popen(command, env=self.env, stdin=subprocess.DEVNULL, stdout=log, stderr=log, start_new_session=True, **more)
        self.children.append(process)
        return process

    def run(self, *arguments):
        return subprocess.run(arguments, env=self.env, capture_output=True, text=True, timeout=10)

    def start(self):
        self.program = self.spawn([CAT])
        self.pid = self.program.pid
        wait_for(self.windows, "windows of the program")
        time.sleep(0.4)

    def end(self, how):
        if how == "--quit":
            check(self.run(CAT, "--quit").returncode == 0, "--quit failed")
        else:
            os.kill(self.pid, signal.SIGKILL if how == "kill -9" else signal.SIGTERM)
        self.program.wait(timeout=3)

    def setting(self, text):
        file = self.home + "/config/catandmouse/settings.txt"
        with open(file + ".new", "w") as out:
            out.write(text)
        os.rename(file + ".new", file)

    def key(self, name):
        code = self.x.keysym_to_keycode(XK.string_to_keysym(name))
        for kind in (X.KeyPress, X.KeyRelease):
            xtest.fake_input(self.x, kind, code)
        self.x.sync()

    def shell_open(self):
        """Cinnamon shows a menu and has the keyboard. An invisible window does not get it, but learns why."""
        if not hasattr(self, "invisible"):
            self.invisible = self.root.create_window(0, 0, 1, 1, 0, X.CopyFromParent)
        return self.invisible.grab_keyboard(False, X.GrabModeAsync, X.GrabModeAsync, X.CurrentTime) == X.AlreadyGrabbed

    def composited(self):
        return self.x.get_selection_owner(self.x.intern_atom("_NET_WM_CM_S0")) != X.NONE

    def cursor(self, name, named=True):
        """The pointer above the floor, from the theme; without its name it is what Chromium would do."""
        if named:
            cursor = xcursor.XcursorLibraryLoadCursor(self.xlib, name.encode())
        else:
            images = xcursor.XcursorLibraryLoadImages(name.encode(), None, 24)
            ctypes.cast(images, ctypes.POINTER(ctypes.c_void_p))[2] = None   # XcursorImages.name
            cursor = xcursor.XcursorImagesLoadCursor(self.xlib, images)
        check(cursor, "the theme lacks " + name)
        xlib.XDefineCursor(self.xlib, self.floor.id, cursor)
        xlib.XSync(self.xlib, 0)

    def move(self, x, y, wait=0.0):
        xtest.fake_input(self.x, X.MotionNotify, x=x, y=y)
        self.x.sync()
        time.sleep(wait)

    def press(self, button, down):
        xtest.fake_input(self.x, X.ButtonPress if down else X.ButtonRelease, button)
        self.x.sync()

    def click(self, button=1):
        self.press(button, True)
        self.press(button, False)

    def windows(self):
        """Cat and dot as (x, y, size, visible, window)."""
        found = []
        for window in self.root.query_tree().children:
            try:
                kind = window.get_wm_class()
                if kind and kind[0] == "catandmouse":
                    place, state = window.get_geometry(), window.get_attributes().map_state
                    found.append((place.x, place.y, place.width, state == X.IsViewable, window))
            except Exception:
                pass
        return sorted(found, key=lambda w: -w[2]) if len(found) == 2 else None   # the cat is larger

    def shot(self, keep=None):
        """What is on the screen, with the pointer. Only Xvfb tells."""
        if not os.path.exists(self.home + "/fb/Xvfb_screen0"):
            return None
        data = open(self.home + "/fb/Xvfb_screen0", "rb").read()
        header = struct.unpack(">25I", data[:100])
        size, width, height, stride, colours = header[0], header[4], header[5], header[12], header[19]
        picture = Image.frombuffer("RGB", (width, height), data[size + colours * 12:], "raw", "BGRX", stride, 1).copy()
        if keep:
            picture.save(f"/out/{self.name}-{keep}.png")
        return picture

    def pointer(self):
        at = self.root.query_pointer()
        return at.root_x, at.root_y

    def arrow(self, picture=None):
        """Whether the real pointer is there: the middle of the arrow reaches a place that dot and cat leave free."""
        x, y = self.pointer()
        box = (x + 1, y + 8, x + 6, y + 14)
        patch = (picture or self.shot()).crop(box)
        return sum(pixel != BACK for pixel in patch.get_flattened_data()) > 10

    def cat_visible(self):
        windows = self.windows()
        return bool(windows) and windows[0][3]

    def dot_visible(self):
        windows = self.windows()
        return bool(windows) and windows[1][3] and windows[1][0] >= 0

    def assert_cat(self, message):
        wait_for(lambda: self.cat_visible() and self.dot_visible() and not self.arrow(), message)
        x, y = self.pointer()
        dot = self.windows()[1]
        check((dot[0] + dot[2] // 2, dot[1] + dot[2] // 2) == (x, y), f"{message}: the dot is at {dot[:3]}, the pointer at {x, y}")
        wait_for(lambda: self.shot().getpixel((x, y))[2] > 200, f"{message}: dot on the screen", 1)   # compositors take a moment

    def assert_plain(self, message):
        wait_for(lambda: not self.cat_visible() and not self.dot_visible() and self.arrow(), message)

    def seconds(self):
        """Processor time of the program so far."""
        fields = open(f"/proc/{self.pid}/stat").read().rsplit(")", 1)[1].split()
        return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")

    def wakeups(self):
        return sum(int(n) for task in os.listdir(f"/proc/{self.pid}/task") for n in re.findall(r"voluntary_ctxt_switches:\s+(\d+)", open(f"/proc/{self.pid}/task/{task}/status").read()))

    def memory(self):
        text = open(f"/proc/{self.pid}/smaps_rollup").read()
        return {name: int(re.search(name + r":\s+(\d+)", text)[1]) for name in ("Rss", "Pss", "Private_Dirty")}

    def window(self, x, y, width, height, map=True, **attributes):
        window = self.root.create_window(x, y, width, height, 0, X.CopyFromParent, X.InputOutput, X.CopyFromParent, background_pixel=0xffffff, **attributes)
        window.set_wm_name("test")
        if map:
            window.map()
        self.x.sync()
        return window

    def close(self):
        for process in reversed(self.children):
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                process.kill()
            process.wait()
        shutil.rmtree(self.home, ignore_errors=True)


TESTS = {}


def test(*variants):
    def register(function):
        for variant in variants or [None]:
            name = function.__name__ + (f"[{variant}]" if variant else "")
            TESTS[name] = (function, variant)
        return function
    return register


@test(*WMS)
def pointer(desk_for, wm):
    """The cat replaces the pointer, follows it, and gives it back however the program ends."""
    d = desk_for(wm=wm)
    d.assert_cat("start")
    for x, y in ((300, 300), (0, 0), (1023, 767), (640, 500)):
        d.move(x, y, 0.1)
        wait_for(lambda: d.pointer() == (x, y) and (d.windows()[1][0] + 4, d.windows()[1][1] + 4) == (x, y), f"dot at {x, y}")
    time.sleep(1.2)
    d.assert_cat("after moving")
    d.shot("cat")
    for how in ("kill -9", "SIGTERM", "--quit"):
        d.end(how)
        wait_for(lambda: d.arrow() and not d.windows(), "pointer back after " + how)
        d.move(500, 400, 0.4)
        room = (0, 0, 1024, 740)   # i3 has a clock at the bottom
        difference = ImageChops.difference(d.shot("after" if how == "kill -9" else None).crop(room), d.before.crop(room)).getbbox()
        check(difference is None, f"something is left on the screen after {how}: {difference}")
        d.start()
        d.assert_cat("started again after " + how)
    return f"{d.memory()['Rss']} kB"


@test("openbox", "openbox-picom")
def shapes(desk_for, wm):
    """Special shapes are left to the server, blank ones remove the cat, arrows without a name are recognised."""
    d = desk_for(wm=wm)
    d.assert_cat("start")
    d.cursor("xterm")
    wait_for(lambda: d.cat_visible() and not d.dot_visible() and not d.shot().getpixel(d.pointer()) == BACK, "text cursor beside the cat")
    d.shot("text")
    def still(shape):
        """The hourglass is an animation. The cat must not take its pictures for something else."""
        end = time.time() + 2.5
        while time.time() < end:
            check(d.dot_visible() and not d.arrow(), f"{shape}: the real pointer is there for a moment")

    d.cursor("watch")
    d.assert_cat("hourglass is hidden")
    still("hourglass")
    d.cursor("left_ptr")
    d.assert_cat("arrow is hidden again")

    for name, special in (("left_ptr", False), ("hand2", True), ("progress", False), ("fleur", True), ("watch", False), ("xterm", True), ("left_ptr", False)):
        d.cursor(name, named=False)
        time.sleep(0.2)
        check(d.cat_visible() and d.dot_visible() != special, f"nameless {name} is taken for something else")
        if name in ("progress", "watch"):
            still("nameless " + name)

    blank = d.root.create_pixmap(1, 1, 1)
    blank.fill_rectangle(blank.create_gc(foreground=0), 0, 0, 1, 1)
    d.floor.change_attributes(cursor=blank.create_cursor(blank, (0, 0, 0), (0, 0, 0), 0, 0))
    d.x.sync()
    wait_for(lambda: not d.cat_visible(), "no cat while a program hides the pointer")
    d.cursor("left_ptr")
    d.assert_cat("arrow after a blank cursor")


@test("openbox", "openbox-picom", "xfwm4", "marco", "i3", "cinnamon")
def fullscreen(desk_for, wm):
    """A fullscreen program, and a window over everything without the window manager, as lock screens have."""
    d = desk_for(wm=wm)
    state, full = d.x.intern_atom("_NET_WM_STATE"), d.x.intern_atom("_NET_WM_STATE_FULLSCREEN")
    window = d.window(100, 100, 400, 300, map=False)
    window.set_wm_normal_hints(flags=Xutil.PPosition | Xutil.PSize, min_width=10, min_height=10)
    window.map()
    d.move(600, 500, 0.4)
    wait_for(lambda: d.cat_visible() and d.dot_visible(), "cat beside a window")
    for on in (1, 0, 1):
        d.root.send_event(xevent.ClientMessage(window=window, client_type=state, data=(32, [on, full, 0, 1, 0])), event_mask=X.SubstructureRedirectMask | X.SubstructureNotifyMask)
        d.x.sync()
        if on:
            wait_for(lambda: not d.cat_visible() and not d.dot_visible(), "no cat over a fullscreen program")
        else:
            wait_for(lambda: d.cat_visible() and d.dot_visible(), "cat after leaving fullscreen")
    window.destroy()
    d.x.sync()
    d.assert_cat("fullscreen program ended")

    lock = d.window(0, 0, 1024, 768, override_redirect=1)
    wait_for(lambda: not d.cat_visible(), "no cat over a lock screen")
    time.sleep(0.2)
    lock.destroy()
    d.x.sync()
    d.assert_cat("unlocked")
    # Decoration that lets the input through is no lock screen.
    overlay = d.window(0, 0, 1024, 768, override_redirect=1, map=False)
    overlay.shape_rectangles(shape.SO.Set, shape.SK.Input, X.Unsorted, 0, 0, [])
    overlay.map()
    d.x.sync()
    time.sleep(0.3)
    check(d.cat_visible() and d.dot_visible(), "an overlay without input must not remove the cat")


@test("openbox", "openbox-picom", "xfwm4", "marco", "i3-picom", "cinnamon")
def menus(desk_for, wm):
    """Windows that open later do not cover the cat; a menu that holds the pointer still works and the cat follows."""
    d = desk_for(wm=wm)
    for _ in range(3):
        menu = d.window(400, 300, 300, 300, override_redirect=1, event_mask=X.ButtonPressMask)
        time.sleep(0.15)
        order = [w.id for w in d.root.query_tree().children]
        cat, dot = (w[4].id for w in d.windows())
        check(order.index(menu.id) < order.index(cat) < order.index(dot), "the menu covers the cat")
        d.move(520, 420)
        wait_for(lambda: d.shot().getpixel((520, 420)) not in (BACK, (255, 255, 255)), "dot above the menu", 1)
        check(menu.grab_pointer(True, X.ButtonPressMask, X.GrabModeAsync, X.GrabModeAsync, 0, 0, X.CurrentTime) == X.GrabSuccess, "the menu cannot hold the pointer")
        d.move(560, 460, 0.15)
        check(d.windows()[1][:2] == (556, 456), "the dot does not follow while a menu holds the pointer")
        d.click()
        time.sleep(0.1)
        events = [d.x.next_event() for _ in range(d.x.pending_events())]
        check(any(e.type == X.ButtonPress and (e.event_x, e.event_y) == (160, 160) for e in events), "the click did not reach the menu")
        d.x.ungrab_pointer(X.CurrentTime)
        menu.destroy()
        d.x.sync()
    d.shot("menu")


@test()
def shell(desk_for, _):
    """Cinnamon draws its menus above all windows, also above the cat. There the real pointer has to be back."""
    d = desk_for(wm="cinnamon", start=False)
    d.floor.unmap()   # it would cover the panel

    def click(x):
        d.move(x, 748, 0.1)
        d.click()
        wait_for(d.shell_open, "menu")

    click(20)
    d.start()
    check(d.shell_open() and not d.cat_visible(), "a menu is open at the start, where the pointer is needed")
    d.key("Escape")
    wait_for(lambda: d.cat_visible() and d.dot_visible(), "cat after the first menu")
    d.move(600, 748, 0.3)
    check(d.cat_visible() and d.dot_visible(), "no cat above the panel")
    for name, opens in (("programs", lambda: click(20)), ("calendar", lambda: click(990)), ("key", lambda: d.key("Super_L"))):
        opens()
        wait_for(d.shell_open, name)
        wait_for(lambda: not d.cat_visible(), "no cat in the menu: " + name)
        d.move(300, 200, 0.8)
        without = d.shot(name)
        d.move(400, 200, 0.3)
        check(ImageChops.difference(d.shot().crop((300, 200, 312, 216)), without.crop((300, 200, 312, 216))).getbbox(), "no pointer in the menu: " + name)
        d.key("Escape")
        wait_for(lambda: d.cat_visible() and d.dot_visible(), "cat after the menu: " + name)
    window = d.window(200, 300, 300, 200)
    time.sleep(1)
    place = d.root.translate_coords(window, 0, 0)
    d.move(place.x + 100, place.y - 15, 0.2)
    d.press(1, True)
    for step in range(20):
        d.move(place.x + 100 + step * 5, place.y - 15 + step * 3, 0.02)
        check(d.cat_visible(), "the cat is gone while a window is dragged")
    d.press(1, False)
    time.sleep(0.3)
    check(d.root.translate_coords(window, 0, 0).x > place.x + 50, "the window was not dragged")
    d.shot("end")


@test("openbox")
def quarrel(desk_for, wm):
    """Another program that always wants to be on top must not cost much."""
    d = desk_for(wm=wm)
    rival = d.window(700, 100, 50, 50, override_redirect=1)
    start, end = d.seconds(), time.time() + 3
    while time.time() < end:
        rival.configure(stack_mode=X.Above)
        d.x.sync()
        time.sleep(0.002)
    used = (d.seconds() - start) / 3
    check(used < 0.05, f"uses {used:.0%} of a processor")
    return f"{used:.1%} of a processor"


@test("openbox", "openbox-picom", "xfwm4")
def effort(desk_for, wm):
    """No work while nothing happens, little while the pointer moves."""
    d = desk_for(wm=wm, settings="SleepAfter=1\n")
    start = d.seconds()
    began, steps = time.time(), 0
    while time.time() - began < 4:   # a mouse with 1000 reports per second
        steps += 1
        d.move(500 + int(300 * __import__("math").sin(steps / 150)), 384 + int(200 * __import__("math").sin(steps / 97)))
        time.sleep(max(0, began + steps / 1000 - time.time()))
    moving = (d.seconds() - start) / 4
    time.sleep(3)
    start, woken = d.seconds(), d.wakeups()
    time.sleep(4)
    asleep, rate = (d.seconds() - start) / 4, (d.wakeups() - woken) / 4
    memory = d.memory()
    check(moving < 0.15 and asleep < 0.01, f"too much work: {moving:.1%} moving, {asleep:.1%} asleep")
    return f"{steps / 4:.0f} reports/s: {moving:.1%} of a processor; asleep {asleep:.1%}, {rate:.1f} wakeups/s; {memory}"


@test()
def deep_sleep(desk_for, _):
    """After a minute of sleep not even the breathing goes on."""
    d = desk_for(settings="SleepAfter=1\n")
    time.sleep(64)
    woken = d.wakeups()
    time.sleep(5)
    check(d.wakeups() - woken <= 1, f"{d.wakeups() - woken} wakeups in 5 s")
    return f"{d.wakeups() - woken} wakeups in 5 s"


@test()
def compositor_comes_and_goes(desk_for, _):
    d = desk_for(wm="openbox")
    d.assert_cat("without compositor")
    for _ in range(2):
        picom = d.spawn(["picom", "--backend", "xrender"])
        wait_for(d.composited, "compositor")
        wait_for(lambda: d.windows() and d.windows()[0][4].get_geometry().depth == 32, "translucent windows")
        d.move(505, 405, 1.0)
        d.assert_cat("with compositor")
        picom.terminate()
        picom.wait()
        wait_for(lambda: d.windows() and d.windows()[0][4].get_geometry().depth == 24, "cut out windows")
        d.move(500, 400, 1.0)
        d.assert_cat("without compositor again")


@test()
def touch_and_monitors(desk_for, _):
    """The cat stays away from fingers and comes back to the mouse; a fullscreen program only counts on its own monitor."""
    d = desk_for(devices=True)
    mouse, screen = Device(d.home + "/mouse"), Device(d.home + "/touch")
    cat = lambda: d.cat_visible() and d.dot_visible()
    mouse.move(20, 10)
    wait_for(lambda: d.pointer() == (520, 410) and d.windows()[1][:2] == (516, 406), "dot follows the mouse")
    for kind, at in ((Device.BEGIN, 20000), (Device.MOVE, 30000), (Device.END, 30000)):
        screen.touch(kind, at, at)
        time.sleep(0.2)
        check(not d.cat_visible(), "a cat under the finger")
    mouse.move(5, 5)
    wait_for(lambda: cat() and d.windows()[1][:2] == tuple(v - 4 for v in d.pointer()), "cat back at the mouse")

    d.run("xrandr", "--addmode", "DUMMY1", "1024x768")
    d.run("xrandr", "--output", "DUMMY1", "--mode", "1024x768", "--right-of", "DUMMY0")
    wait_for(lambda: d.root.get_geometry().width == 2048, "second monitor")
    window = d.window(1200, 100, 300, 300, map=False)
    window.set_wm_normal_hints(flags=Xutil.PPosition | Xutil.USPosition, min_width=10, min_height=10)
    window.change_property(d.x.intern_atom("_NET_WM_STATE"), Xatom.ATOM, 32, [d.x.intern_atom("_NET_WM_STATE_FULLSCREEN")])
    d.move(1500, 300, 0.2)
    window.map()
    d.x.sync()
    wait_for(lambda: not d.cat_visible(), "no cat over the fullscreen program")
    check(d.root.translate_coords(window, 0, 0).x == 1024 and window.get_geometry().width == 1024, "the program is not on the second monitor")
    d.move(500, 300)
    wait_for(cat, "cat on the other monitor")
    d.move(1500, 300)
    wait_for(lambda: not d.cat_visible(), "no cat again")
    lock = d.window(1024, 0, 1024, 768, override_redirect=1)
    d.move(500, 300, 0.3)
    check(not d.cat_visible(), "a lock screen has one window for each monitor")
    lock.destroy()
    d.x.sync()
    wait_for(cat, "unlocked")


@test()
def settings(desk_for, _):
    """New settings and a new scale count at once; the settings are found again by a second start."""
    d = desk_for(wm="openbox", resources="Xft.dpi: 144\n")
    check(d.windows()[0][2] == 108 and d.windows()[1][2] == 15, f"scale 1.5: {d.windows()}")
    d.setting("Size=100\nDotSize=20\n")
    wait_for(lambda: d.windows()[0][2] == 150 and d.windows()[1][2] == 31, "new size")
    subprocess.run(["xrdb", "-merge", "-"], input=b"Xft.dpi: 96\n", env=d.env, check=True)
    wait_for(lambda: d.windows()[0][2] == 100 and d.windows()[1][2] == 21, "new scale")
    d.setting("Size=100\nShowDot=false\n")
    wait_for(lambda: not d.dot_visible() and d.cat_visible(), "no dot")
    d.setting("HidePointer=false\n")
    wait_for(d.arrow, "pointer beside the cat")
    d.setting("")
    d.assert_cat("defaults")
    check(d.run(CAT, "--toggle").returncode == 0, "--toggle")
    d.assert_plain("paused")
    second = d.run(CAT)
    check(second.returncode == 0, "second start: " + second.stderr)
    d.assert_cat("a second start wakes the first one up")
    check(d.program.poll() is None, "the first one is gone")
    wait_for(lambda: os.path.exists(d.home + "/opened"), "settings page after the second start")
    return "settings: " + re.sub(r"\w{16,}", "...", open(d.home + "/opened").read().strip())


@test()
def xfce_scale(desk_for, _):
    """Xfce tells its scale only to GTK programs."""
    d = desk_for(wm="xfwm4")
    check(d.windows()[0][2] == 72, "ordinary size")
    d.spawn(["xfsettingsd", "--replace"])
    time.sleep(2)
    for scale in (2, 1):
        d.run("xfconf-query", "-c", "xsettings", "-n", "-t", "int", "-p", "/Gdk/WindowScalingFactor", "-s", str(scale))
        wait_for(lambda: d.windows()[0][2] == 72 * scale and d.windows()[1][2] == 9 * scale + scale - 1, f"scale {scale}")


@test()
def wayland(desk_for, _):
    d = desk_for(wm=None, start=False)
    env = dict(d.env, DISPLAY=":4242", WAYLAND_DISPLAY="wayland-0", XDG_CURRENT_DESKTOP="KDE", LANG="zh_TW.UTF-8")
    results = [subprocess.run([CAT, *arguments], env=dict(env, **more), capture_output=True, text=True, timeout=20) for arguments, more in
               (([], {}), ([], {"XDG_CURRENT_DESKTOP": "ubuntu:GNOME", "LANG": "en_US.UTF-8"}), (["--autostart"], {}), ([], {"WAYLAND_DISPLAY": ""}), (["--nonsense"], {}))]
    kde, gnome, login, nothing, nonsense = results
    check(kde.returncode == 1 and "KDE" in kde.stderr and "桌面效果" in kde.stderr, kde.stderr)
    check(gnome.returncode == 1 and "GNOME Shell extension" in gnome.stderr, gnome.stderr)
    check(login.returncode == 0 and not login.stderr, "autostart has to stay quiet: " + login.stderr)
    check(nothing.returncode == 1 and "X11" in nothing.stderr and nonsense.returncode == 1, nothing.stderr + nonsense.stderr)
    return kde.stderr.strip().replace("\n", " ")


@test()
def reactions(desk_for, _):
    """Buttons, wheel and shaking change the picture."""
    d = desk_for(wm="openbox", settings="SleepAfter=0\n")
    pictures = {}

    def look(name, wait):
        time.sleep(wait)
        cat = d.windows()[0]
        pictures[name] = d.shot(name).crop((cat[0], cat[1], cat[0] + cat[2], cat[1] + cat[2])).tobytes()

    look("still", 0.5)
    for button, name in ((1, "left"), (3, "right"), (2, "middle"), (4, "wheel up"), (5, "wheel down")):
        d.click(button)
        look(name, 0.12)
        time.sleep(1.0)
    launcher = d.window(0, 0, 1, 1, map=False)
    for text, name in (("new: ID=test-1 NAME=test", "waiting"), ("remove: ID=test-1", None)):
        data = text.encode() + b"\0" * (20 - len(text) % 20)
        for start in range(0, len(data), 20):
            kind = d.x.intern_atom("_NET_STARTUP_INFO" + ("" if start else "_BEGIN"))
            d.root.send_event(xevent.ClientMessage(window=launcher, client_type=kind, data=(8, data[start:start + 20])), event_mask=X.PropertyChangeMask)
        d.x.sync()
        if name:
            look(name, 0.3)
    d.press(1, True)
    d.move(540, 400, 0.3)
    look("drag", 0.0)
    d.press(1, False)
    time.sleep(0.5)
    for turn in range(12):
        for step in range(8):
            d.move(500 + (step if turn % 2 else 8 - step) * 30, 400, 0.008)
    look("dizzy", 0.4)
    check(len(set(pictures.values())) == len(pictures), "some reactions look alike")


@test()
def panel(desk_for, _):
    """The icon in the panel with its menu, lock screens that only use D-Bus, and a bus that goes away."""
    d = desk_for(bus=True)
    for number in range(2):   # the panel starts later, and once more
        host = subprocess.Popen(["python3", "-B", os.path.dirname(__file__) + "/panel.py"], env=d.env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        d.children.append(host)
        about = json.loads(host.stdout.readline())
        check(about["same"] and about["refused"] and about["title"] == "Cat and Mouse", str(about))
        item, (_, _, entries) = about["item"], about["layout"]
        check(item["ItemIsMenu"] and all(w == h and size == w * h * 4 for w, h, size in item["IconPixmap"]), str(item))
        sides = [w for w, _, _ in item["IconPixmap"]]
        check(sides == [16, 22, 24, 32, 48], f"icons of {sides} pixels")
        check([e[1].get("label", e[1].get("type")) for e in entries] == ["Pause the cat", "Settings…", "Start at login", "separator", "Quit"], str(entries))
        check([g[0] for g in about["group"]] == [1, 5], str(about["group"]))
        if number == 0:
            host.stdin.close()
            host.wait(3)

    def click(entry, way="alone"):
        host.stdin.write(f"{entry} {way}\n")
        host.stdin.flush()

    d.assert_cat("start")
    click(1)
    d.assert_plain("paused in the menu")
    check(json.loads(host.stdout.readline())["layout"][2][0][1]["label"] == "Bring the cat back", "the menu does not offer to bring the cat back")
    click(1, "group")
    d.assert_cat("resumed in the menu")
    host.stdout.readline()
    file = d.home + "/config/autostart/catandmouse.desktop"
    click(3)
    check(json.loads(host.stdout.readline())["layout"][2][2][1]["toggle-state"] == 1 and f'Exec="{CAT}" --autostart' in open(file).read(), "autostart")
    click(3)
    host.stdout.readline()
    check(not os.path.exists(file), "autostart stays on")
    for path, active in (("org/gnome/ScreenSaver", True), ("org/gnome/ScreenSaver", False), ("org/mate/ScreenSaver", True), ("org/mate/ScreenSaver", False)):
        d.run("dbus-send", "--session", "--type=signal", "/" + path, path.replace("/", ".") + ".ActiveChanged", f"boolean:{str(active).lower()}")
        (d.assert_plain if active else d.assert_cat)(f"{path} {active}")
    # A start from a menu, where nobody sees the terminal.
    listener = d.spawn(["dbus-monitor", "--session", "member='Notify'"])
    time.sleep(0.5)
    check(subprocess.run([CAT], env=dict(d.env, DISPLAY=":4242", WAYLAND_DISPLAY="w", XDG_CURRENT_DESKTOP="GNOME"), stderr=subprocess.DEVNULL, timeout=20).returncode == 1, "Wayland")
    check("GNOME Shell extension" in open(d.home + "/dbus-monitor.log").read(), "no notice about Wayland")
    listener.kill()

    click(5)
    d.program.wait(timeout=3)
    wait_for(d.arrow, "pointer back after Quit")
    d.start()
    d.children[0].kill()   # the bus
    time.sleep(0.5)
    d.assert_cat("the bus is gone")
    before = d.seconds()
    time.sleep(1)
    check(d.seconds() - before < 0.05, "busy without the bus")


@test("pulseaudio", "pipewire")
def volume(desk_for, server):
    """A new volume makes the cat meow, whenever the sound server starts. The program leaves no other processes behind."""
    commands = {   # and what works as soon as they are ready
        "pulseaudio": [(["pulseaudio", "--daemonize=no", "-n", "--exit-idle-time=-1", "--load=module-native-protocol-unix"], ["pactl", "info"])],
        "pipewire": [(["pipewire"], ["pw-cli", "info", "0"]), (["pipewire-pulse"], ["pactl", "info"]), (["wireplumber"], ["true"])],
    }[server]
    d = desk_for(bus=True, settings="SleepAfter=0\n")

    def helpers():
        """Name and state of all processes that the program has started, even if it is gone."""
        found = []
        for process in filter(str.isdigit, os.listdir("/proc")):
            try:
                name, state, _, _, session = re.search(r"\((.*)\) (\S+) (\S+) (\S+) (\S+)", open(f"/proc/{process}/stat").read()).groups()
            except OSError:
                continue
            if int(session) == d.pid != int(process):
                found.append((name, state))
        return found

    def serve():
        processes = []
        for command, ready in commands:
            processes.append(d.spawn(command))
            wait_for(lambda: d.run(*ready).returncode == 0, command[0], 10)
        wait_for(lambda: "null" in d.run("pactl", "get-default-sink").stdout, "output", 10)
        for name in ("one", "other"):
            d.run("pactl", "load-module", "module-null-sink", "sink_name=" + name)
        d.run("pactl", "set-default-sink", "one")
        wait_for(lambda: d.run("pactl", "get-default-sink").stdout == "one\n", "first output", 10)
        listens()
        return processes

    def listens():
        wait_for(lambda: helpers() == [("pactl", "S")], "one process that listens")
        time.sleep(0.5)

    def bubble():
        x, y = d.windows()[0][:2]
        return d.shot().getpixel((x + 62, y + 4)) != BACK

    def meows(*command):
        d.run("pactl", *command)
        seen = any(bubble() for _ in range(40) if not time.sleep(0.02))
        wait_for(lambda: not bubble(), "end of the meow")
        return seen

    wait_for(lambda: not helpers(), "nobody listens without a sound server")
    processes = serve()
    check(meows("set-sink-volume", "@DEFAULT_SINK@", "40%"), "no meow for a new volume")
    check(meows("set-sink-mute", "@DEFAULT_SINK@", "1") and meows("set-sink-mute", "@DEFAULT_SINK@", "0"), "no meow for mute")
    check(not meows("suspend-sink", "@DEFAULT_SINK@", "1"), "meow although only the output fell asleep")
    check(not meows("load-module", "module-null-sink", "sink_name=new"), "meow for a new output")
    check(not meows("set-sink-volume", "other", "60%"), "meow for an output that is not in use")
    check(not meows("set-default-sink", "other"), "meow for another output")
    check(meows("set-sink-volume", "@DEFAULT_SINK@", "70%"), "no meow at the other output")
    for process in processes:
        process.kill()
        process.wait()
    wait_for(lambda: not helpers(), "nobody listens to a dead sound server")
    processes = serve()
    check(meows("set-sink-volume", "@DEFAULT_SINK@", "50%"), "no meow after a restart of the sound server")

    with open(d.home + "/bin/pactl", "w") as file:   # writes down when the program asks
        file.write(f'#!/bin/bash\n[ "$1" != get-default-sink ] || echo $EPOCHREALTIME >> {d.home}/asked\nexec {shutil.which("pactl")} "$@"\n')
    os.chmod(d.home + "/bin/pactl", 0o755)
    for step in range(100):   # somebody drags the slider
        d.run("pactl", "set-sink-volume", "@DEFAULT_SINK@", f"{step}%")
        check(len(helpers()) <= 4, "asks again before there is an answer")
    listens()
    asked = [float(line) for line in open(d.home + "/asked")]
    rate = (len(asked) - 1) / (asked[-1] - asked[0])
    check(3 < rate < 11, f"asks {rate:.1f} times in a second")
    os.remove(d.home + "/bin/pactl")
    wait_for(lambda: not bubble(), "end of the meow")
    check(not meows("suspend-sink", "@DEFAULT_SINK@", "1"), "the last volume was only noticed later")
    d.setting("SleepAfter=0\nReactVolume=false\n")
    wait_for(lambda: not helpers(), "nobody listens without the setting")
    check(not meows("set-sink-volume", "@DEFAULT_SINK@", "60%"), "meow without the setting")
    d.setting("SleepAfter=0\n")
    listens()

    for hangs in (False, True):
        for process in processes if hangs else ():
            os.kill(process.pid, signal.SIGSTOP)
        for how in ("kill -9", "SIGTERM", "--quit"):
            d.end(how)
            wait_for(lambda: not helpers(), f"nobody listens after {how}", 1)
            d.start()
            d.move(300, 300)
            d.assert_cat("a sound server that hangs" if hangs else "start")
        if not hangs:
            check(meows("set-sink-volume", "@DEFAULT_SINK@", "80%"), "no meow if the sound server was there first")
    return f"asks {rate:.1f} times in a second"


def run(name):
    function, variant = TESTS[name]
    desks = []

    def desk_for(**options):
        number = 100 + list(TESTS).index(name) * 2 + len(desks)
        options.setdefault("wm", "openbox")
        desks.append(None)
        desks[-1] = desk = Desk.__new__(Desk)
        desk.children, desk.home = [], "/nonexistent"
        desk.__init__(re.sub(r"\W+", "-", name).strip("-"), number, **options)
        return desk

    began = time.time()
    try:
        result = "ok    " + name.ljust(28) + f"{function(desk_for, variant) or ''}"
        good = True
    except Exception as error:
        good = False
        where = "" if isinstance(error, Failed) else "\n" + traceback.format_exc()
        result = f"FAILED {name}: {type(error).__name__} {error}{where}"
        for desk in filter(None, desks):
            try:
                desk.shot("failed")
                result += "\n   windows: " + str([w[:4] for w in desk.windows() or []]) + f" pointer: {desk.pointer()}"
                result += "\n   " + open(desk.home + "/catandmouse.log").read()[-2000:]
            except Exception:
                pass
    for desk in filter(None, desks):
        desk.close()
    print(f"{result} ({time.time() - began:.0f} s)", flush=True)
    return good


if __name__ == "__main__":
    os.makedirs("/tmp/.X11-unix", mode=0o1777, exist_ok=True)
    with open("/tmp/i3.conf", "w") as file:
        file.write("font pango:monospace 8\n")
    with open("/tmp/picom.conf", "w") as file:   # as in the example that comes with it
        file.write("shadow = true;\nfading = true;\nwintypes: { dnd = { shadow = false; } };\n")
    wanted = [name for name in TESTS if not sys.argv[1:] or any(name.startswith(prefix) for prefix in sys.argv[1:])]
    with ThreadPoolExecutor(4) as pool:
        results = list(pool.map(run, wanted))
    print(f"{sum(results)} of {len(results)} tests passed")
    sys.exit(0 if all(results) and results else 1)

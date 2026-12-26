# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
"""A headless gnome-shell of its own, and hands on its mouse. Runs inside the container that run.sh starts."""
import json
import os
import re
import select
import subprocess
import time

import dbus

UUID = 'catandmouse@djhih.github.io'
HERE = os.path.dirname(os.path.abspath(__file__))
LEFT, RIGHT, MIDDLE = 272, 273, 274


def wait(condition, seconds=3.0):
    end = time.monotonic() + seconds
    while True:
        value = condition()
        if value or time.monotonic() > end:
            return value
        time.sleep(0.01)


def gsettings(*arguments):
    return subprocess.run(['gsettings', *arguments], check=True, capture_output=True, text=True).stdout.strip()


class Shell:
    def __init__(self, out, monitors=('1280x720',), install=True):
        if install:
            subprocess.run(['gnome-extensions', 'install', '--force', f'/build/{UUID}.shell-extension.zip'], check=True)
            gsettings('set', 'org.gnome.shell', 'enabled-extensions', f"['{UUID}']")
        gsettings('set', 'org.gnome.desktop.interface', 'cursor-theme', 'Yaru')   # as in Ubuntu
        gsettings('set', 'org.gnome.desktop.interface', 'enable-hot-corners', 'false')   # large steps of the pointer set them off
        gsettings('set', 'org.gnome.shell', 'welcome-dialog-last-shown-version', '99')
        self.log_path = f'{out}/shell.log'
        self.log = open(self.log_path, 'w')
        os.environ['WAYLAND_DISPLAY'] = 'wayland-cat'
        command = ['gnome-shell', '--headless', '--unsafe-mode', '--wayland-display=wayland-cat']
        self.process = subprocess.Popen(command + [f'--virtual-monitor={m}' for m in monitors], stdout=self.log, stderr=subprocess.STDOUT)
        self.bus = dbus.SessionBus()
        if not wait(lambda: self.bus.name_has_owner('org.gnome.Shell') and self.bus.name_has_owner('org.gnome.Mutter.RemoteDesktop'), 30):
            raise RuntimeError('gnome-shell did not start: ' + open(self.log_path).read()[-3000:])
        if not wait(self.ready, 30):
            raise RuntimeError('gnome-shell does not get ready')
        desk = dbus.Interface(self.bus.get_object('org.gnome.Mutter.RemoteDesktop', '/org/gnome/Mutter/RemoteDesktop'), 'org.gnome.Mutter.RemoteDesktop')
        self.hand = dbus.Interface(self.bus.get_object('org.gnome.Mutter.RemoteDesktop', desk.CreateSession()), 'org.gnome.Mutter.RemoteDesktop.Session')
        self.hand.Start()

    def ready(self):
        try:
            self.shell = dbus.Interface(self.bus.get_object('org.gnome.Shell', '/org/gnome/Shell', introspect=False), 'org.gnome.Shell')
            return self.run('Main.layoutManager._startingUp') is False
        except dbus.DBusException:
            return False

    def run(self, code):
        """The value of a JavaScript expression inside the shell; `Main` and the usual libraries are there."""
        wrapped = '''(async () => {
            const Main = await import("resource:///org/gnome/shell/ui/main.js");
            const {default: Clutter} = await import("gi://Clutter"); const {default: Meta} = await import("gi://Meta");
            const {default: Shell} = await import("gi://Shell"); const {default: St} = await import("gi://St"); const {default: GLib} = await import("gi://GLib");
            const extension = Main.extensionManager?.lookup("%s"); const cat = extension?.stateObj?._cat;
            const tracker = global.backend.get_cursor_tracker();
            return %s; })()''' % (UUID, code)
        good, value = self.shell.Eval(wrapped)
        if not good:
            raise RuntimeError(f'{value} in {code}')
        return json.loads(value) if value else None

    @property
    def cat(self):
        """What the extension says about itself; None if it is switched off."""
        return self.run('cat?.state')

    @property
    def pointer_visible(self):
        return self.run('tracker.get_pointer_visible()')

    def move(self, dx, dy, steps=1, pause=0.0):
        for _ in range(steps):
            self.hand.NotifyPointerMotionRelative(dx, dy)
            time.sleep(pause)

    def go(self, x, y):
        for _ in range(3):   # the edges of the screen can hold the pointer back
            px, py = self.run('global.get_pointer().slice(0, 2)')
            if (px, py) != (x, y):
                self.move(x - px, y - py)
                time.sleep(0.03)
        self.move(1, 0)   # a window can miss clicks and scrolling before the second movement on it
        self.move(-1, 0)
        time.sleep(0.03)

    def button(self, button, down):
        self.hand.NotifyPointerButton(button, down)

    def click(self, button=LEFT, hold=0.05):
        self.button(button, True)
        time.sleep(hold)
        self.button(button, False)

    def scroll(self, steps):
        self.hand.NotifyPointerAxisDiscrete(dbus.UInt32(0), steps)

    def screenshot(self, path):
        shot = dbus.Interface(self.bus.get_object('org.gnome.Shell.Screenshot', '/org/gnome/Shell/Screenshot'), 'org.gnome.Shell.Screenshot')
        good, name = shot.Screenshot(False, False, path)
        if not good:
            raise RuntimeError('no screenshot')
        return str(name)

    def complaints(self):
        """What the shell has logged about the extension, and every JavaScript error."""
        self.log.flush()
        return [line for line in open(self.log_path) if re.search(r'catandmouse|JS ERROR', line, re.I) and 'firstIcon.icon' not in line]   # this one is GNOME's own

    def cpu(self):
        """Seconds of processor time used so far."""
        with open(f'/proc/{self.process.pid}/stat') as f:
            return sum(map(int, f.read().rsplit(') ', 1)[1].split()[11:13])) / os.sysconf('SC_CLK_TCK')

    def memory(self):
        """MB that belong to the shell alone."""
        with open(f'/proc/{self.process.pid}/smaps_rollup') as f:
            return sum(int(line.split()[1]) for line in f if line.startswith('Private_')) / 1024

    def stop(self):
        self.process.terminate()
        self.process.wait(10)


class Client:
    """The program under the pointer: ../../tests/nested/pilot.c, which does not depend on the desktop except for input."""

    def __init__(self, command=('/build/pilot',)):
        self.process = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        self.pending, self.lines = b'', []
        self.got('ok', 10)

    def read(self, seconds=0.0):
        while select.select([self.process.stdout], [], [], seconds)[0]:
            chunk = os.read(self.process.stdout.fileno(), 65536)
            if not chunk:
                break
            *lines, self.pending = (self.pending + chunk).split(b'\n')
            self.lines += [line.decode() for line in lines]
            seconds = 0
        return self.lines

    def got(self, pattern, seconds=3.0):
        """Waits for an event and forgets everything up to it."""
        def find():
            for i, line in enumerate(self.read(0.02)):
                if match := re.match(pattern, line):
                    del self.lines[:i + 1]
                    return match
            return None
        return wait(find, seconds)

    def tell(self, command, pause=0.1):
        self.lines.clear()
        self.process.stdin.write(command.encode() + b'\n')
        self.process.stdin.flush()
        self.got('ok')
        time.sleep(pause)

    def close(self):
        self.process.kill()
        self.process.wait()

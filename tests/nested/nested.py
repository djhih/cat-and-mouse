# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
"""Drives one nested KWin and checks one group of features. Started by run.sh, which provides the sandbox."""
import json
import math
import os
import re
import select
import signal
import subprocess
import sys
import time

import dbus
from PIL import Image, ImageChops, ImageDraw

GROUP, DIR = sys.argv[1:3]
# Same order as in src/core/core.h
POSES = 'Idle Walk Run Sit Load LieDown Sleep WakeUp SwatLeft SwatRight BothPaws Drag SpinFall Purr Stretch Meow Roll'.split()
LEFT, RIGHT, MIDDLE = 272, 273, 274
DOT = (0x2f, 0x7f, 0xd6)
SHOW_ON_SHEET = []
failures = []


def check(what, passed, detail=''):
    print(('ok    ' if passed else 'FAIL  ') + what + (f'  [{detail}]' if detail != '' and not passed else ''), flush=True)
    if not passed:
        failures.append(what)
    return passed


def wait(condition, seconds=2.0):
    """Polls, because KWin applies most changes a moment after the request."""
    end = time.monotonic() + seconds
    while True:
        value = condition()
        if value or time.monotonic() > end:
            return value
        time.sleep(0.01)


class Pilot:
    """The program under the pointer, and the hand on the mouse."""

    def __init__(self, color='ffcfe8d5'):
        self.process = subprocess.Popen([os.environ['PILOT'], color], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        self.pending = b''
        self.events = []
        self.answer()

    def read(self, seconds):
        if select.select([self.process.stdout], [], [], seconds)[0]:
            chunk = os.read(self.process.stdout.fileno(), 65536)
            if not chunk:
                raise RuntimeError('pilot has exited')
            self.pending += chunk
        *lines, self.pending = self.pending.split(b'\n')
        return [line.decode() for line in lines]

    def answer(self):
        while True:
            lines = self.read(5)
            if not lines:
                raise RuntimeError('pilot does not answer')
            self.events += [line for line in lines if line != 'ok']
            if 'ok' in lines:
                return

    def do(self, *commands, pause=0.0):
        for command in commands:
            self.process.stdin.write(command.encode() + b'\n')
            self.process.stdin.flush()
            self.answer()
            time.sleep(pause)

    def got(self, pattern, seconds=2.0):
        """Waits for an event that matches, and forgets everything up to it."""
        end = time.monotonic() + seconds
        while True:
            for i, event in enumerate(self.events):
                if match := re.fullmatch(pattern, event):
                    del self.events[:i + 1]
                    return match
            if time.monotonic() > end:
                return None
            self.events += self.read(0.05)

    def click(self, button=LEFT):
        self.do(f'button {button} 1', f'button {button} 0')


class Session:
    def __init__(self, *arguments, lockscreen=False):
        self.log = open(f'{DIR}/kwin.log', 'ab')
        preload = {'LD_PRELOAD': os.environ['PRELOAD']} if os.environ.get('PRELOAD') else {}
        self.kwin = subprocess.Popen(
            ['kwin_wayland', '--virtual', '--socket', 'wayland-cat', *arguments, *([] if lockscreen else ['--no-lockscreen'])],
            stdout=self.log, stderr=self.log,
            env={**os.environ, **preload, 'ASAN_OPTIONS': f'detect_leaks=0:log_path={DIR}/asan'})
        os.environ['WAYLAND_DISPLAY'] = 'wayland-cat'
        self.bus = dbus.SessionBus(private=True)
        if not wait(lambda: self.bus.name_has_owner('org.kde.KWin') and os.path.exists(f'{os.environ["XDG_RUNTIME_DIR"]}/wayland-cat'), 40):
            sys.exit('FAIL  nested KWin did not start')
        self.effects = self.interface('org.kde.KWin', '/Effects', 'org.kde.kwin.Effects')
        self.camera = self.interface('org.kde.KWin', '/org/kde/KWin/ScreenShot2', 'org.kde.KWin.ScreenShot2')

    def interface(self, service, path, interface, introspect=True):
        return dbus.Interface(self.bus.get_object(service, path, introspect=introspect), interface)

    def stop(self, number=signal.SIGTERM):
        self.kwin.send_signal(number)
        try:
            # After a normal shutdown KWin returns the number of the signal that asked for it. A crash is negative here.
            code = self.kwin.wait(20)
        except subprocess.TimeoutExpired:
            self.kwin.kill()
            code = 'hangs'
        self.bus.close()
        return code

    # -- the effect
    def load(self):
        return bool(self.effects.loadEffect('catandmouse'))

    def unload(self):
        self.effects.unloadEffect('catandmouse')

    def loaded(self, name='catandmouse'):
        return bool(self.effects.isEffectLoaded(name))

    def state(self):
        return json.loads(self.effects.debug('catandmouse', ''))

    def pose(self):
        return POSES[self.state()['pose']]

    def shows(self, *poses, seconds=2.0):
        return wait(lambda: self.pose() in poses, seconds)

    def never_shows(self, *poses, seconds=0.4):
        return not wait(lambda: self.pose() in poses, seconds)

    def paused(self, reason, seconds=2.0):
        """Reason '' means that the cat is back."""
        return wait(lambda: (s := self.state())['paused'] == reason and s['active'] == (not reason), seconds)

    def configure(self, **settings):
        for key, value in settings.items():
            value = str(value).lower() if isinstance(value, bool) else str(value)
            subprocess.run(['kwriteconfig6', '--file', 'kwinrc', '--group', 'Effect-catandmouse', '--key', key, value], check=True)
        self.effects.reconfigureEffect('catandmouse')
        time.sleep(0.05)

    def announce(self, signal_name, signature, *arguments):
        message = dbus.lowlevel.SignalMessage('/org/kde/osdService', 'org.kde.osdService', signal_name)
        message.append(signature=signature, *arguments)
        self.bus.send_message(message)

    def volume(self, percent, icon='audio-volume-medium'):
        self.announce('osdProgress', 'siis', icon, percent, 100, '')

    # -- pictures
    def snap(self, name=None, screen=None):
        reader, writer = os.pipe()
        options = {'include-cursor': dbus.Boolean(True), 'native-resolution': dbus.Boolean(True)}
        capture = (lambda fd: self.camera.CaptureScreen(screen, options, fd)) if screen else (lambda fd: self.camera.CaptureWorkspace(options, fd))
        meta = capture(dbus.types.UnixFd(writer))
        os.close(writer)
        data = b''
        while chunk := os.read(reader, 1 << 20):
            data += chunk
        os.close(reader)
        size = int(meta['width']), int(meta['height'])
        order = 'RGBA' if int(meta['format']) in (16, 17, 18) else 'BGRA'   # QImage::Format_RGBX8888 and its relatives, since KWin 6.8
        image = Image.frombuffer('RGBA', size, data, 'raw', order, int(meta['stride']), 1).convert('RGB')
        if name:
            image.save(f'{DIR}/shots/{len(SHOW_ON_SHEET):02}-{re.sub("[^a-z0-9]+", "-", name.lower())}.png')
            labelled = image.copy()
            ImageDraw.Draw(labelled).text((6, 6), name, fill=(255, 255, 0))
            SHOW_ON_SHEET.append(labelled)
        return image

    def around(self, x, y):
        """What is on the screen where the real arrow would be."""
        return self.snap().crop((x - 2, y - 2, x + 14, y + 20))

    def settled(self, x, y):
        """The same, once windows have finished fading in or out."""
        previous = self.around(x, y)
        while True:
            time.sleep(0.15)
            current = self.around(x, y)
            if same(previous, current):
                return current
            previous = current


def same(a, b):
    return a.size == b.size and ImageChops.difference(a, b).getbbox() is None


def finish(code):
    check('KWin ends in an orderly way', code == signal.SIGTERM, code)
    lines = open(f'{DIR}/kwin.log', errors='replace').read().splitlines()
    bad = [line for line in lines if re.search(
        r'catandmouse|QObject|QTimer|QPainter|QImage|QCache|QMetaObject|QDBusConnection|ASSERT|delete texture|wrong context|Sanitizer|runtime error', line)]
    if GROUP == 'lifecycle':
        bad = [line for line in bad if 'Not loading: KWin crashed twice' not in line and 'The core has failed' not in line]
    check('nothing from this effect in the KWin log', not bad, '\n'.join(bad[:10]))
    reports = [name for name in os.listdir(DIR) if name.startswith('asan')]
    check('no sanitizer report', not reports, reports)
    if SHOW_ON_SHEET:
        width, height = SHOW_ON_SHEET[0].size
        sheet = Image.new('RGB', (width * 4, height * math.ceil(len(SHOW_ON_SHEET) / 4)))
        for i, image in enumerate(SHOW_ON_SHEET):
            sheet.paste(image, (i % 4 * width, i // 4 * height))
        sheet.save(f'{DIR}/sheet.png')
    print(f'{len(failures)} failures' if failures else 'all checks passed')
    sys.exit(bool(failures))


def outputs():
    os.environ['KSCREEN_BACKEND_INPROCESS'] = '1'
    text = subprocess.run(['kscreen-doctor', '-o'], capture_output=True, text=True, timeout=20).stdout
    return sorted(set(re.findall(r'Output: \d+ (\S+)', re.sub(r'\x1b\[[0-9;]*m', '', text))))


def loaded_session():
    """A session with a window under the pointer and the cat on top. Also returns the picture of the real pointer."""
    kwin = Session('--width', '640', '--height', '480')
    pilot = Pilot()
    pilot.do('move 320 240')
    entered = pilot.got('enter (.*) (.*)')
    if not check('the window is under the pointer', entered):
        finish(kwin.stop())
    origin = 320 - float(entered[1]), 240 - float(entered[2])
    arrow = kwin.settled(320, 240)
    check('effect loads', kwin.effects.isEffectSupported('catandmouse') and kwin.load() and kwin.loaded())
    check('cat replaces the pointer', kwin.paused(''), kwin.state())
    return kwin, pilot, origin, arrow


def reactions():
    kwin, pilot, (left, top), arrow = loaded_session()
    kwin.snap('idle')
    check('starts idle', kwin.shows('Idle'))
    check('the real pointer is gone', not same(kwin.around(320, 240), arrow))
    check('the marker is on the hotspot', kwin.snap().getpixel((320, 240)) == DOT, kwin.state())
    first = kwin.state()
    check('no fast timer while idle', wait(lambda: kwin.state()['nextTickMs'] >= 500), first)

    # Not eased and not late: at the time KWin has processed the motion, the marker is there.
    off, poses, lag = [], set(), 0
    for i in range(1, 60):
        x, y = 320 - 2 * i, 240 - i
        pilot.do(f'move {x} {y}', pause=0.008)
        state = kwin.state()
        if state['dot'][:2] != [x - 4, y - 4]:
            off.append((x, y, state['dot']))
        poses.add(POSES[state['pose']])
        lag = max(lag, math.dist(state['cat'][:2], first['cat'][:2]) and math.dist(state['cat'][:2], state['dot'][:2]))
    kwin.snap('walking')
    check('marker follows every motion event exactly', not off, off[:3])
    check('cat walks behind', 'Walk' in poses, poses)
    check('cat stops when it arrives', kwin.shows('Idle'))
    for i in range(12):
        pilot.do(f'move {202 + i * 30} {181 + i * 8}', pause=0.012)
    check('cat runs when it is far behind', kwin.shows('Run', seconds=0.2), kwin.pose())
    kwin.snap('running')
    check('cat arrives', kwin.shows('Idle'))

    x, y = 350, 250
    pilot.do(f'move {x} {y}')
    time.sleep(0.6)
    for button, pose in (LEFT, 'SwatLeft'), (RIGHT, 'SwatRight'), (MIDDLE, 'BothPaws'):
        pilot.events.clear()
        pilot.do(f'button {button} 1')
        reacted = kwin.shows(pose, seconds=0.3)
        time.sleep(0.06)
        kwin.snap(pose)
        pilot.do(f'button {button} 0')
        press, release = pilot.got(f'button {button} 1 (.*) (.*)'), pilot.got(f'button {button} 0 (.*) (.*)')
        check(f'{pose} on its button', reacted, kwin.pose())
        check(f'the program gets the {pose} click in the right place',
              press and release and [float(v) for v in press.groups()] == [x - left, y - top], press)
        check(f'{pose} ends', kwin.shows('Idle'))

    # A touchpad scrolls down, but never quite straight. Rolling backwards would count down from the last frame.
    pilot.do('axis 0 15', 'axis 1 -1')
    check('the program gets the wheel', pilot.got('axis 0 15'))
    check('scrolling makes the cat roll', kwin.shows('Roll', seconds=0.3))
    time.sleep(0.07)
    check('in the main direction', kwin.state()['frame'] in (1, 2, 3), kwin.state())
    kwin.snap('scrolling')
    check('rolling ends', kwin.shows('Idle'))
    pilot.do('axis 1 -15')
    check('horizontal wheel works too', pilot.got('axis 1 -15') and kwin.shows('Roll', seconds=0.3))
    kwin.shows('Idle')

    pilot.do(f'button {LEFT} 1')
    for i in range(1, 12):
        pilot.do(f'move {x - 3 * i} {y - i}', pause=0.03)
    check('dragging', kwin.shows('Drag', seconds=0.5), kwin.pose())
    kwin.snap('dragging')
    check('the program sees the drag', pilot.got(f'motion {x - 33 - left:g} {y - 11 - top:g}'), pilot.events[-3:])
    pilot.do(f'button {LEFT} 0')
    check('dragging ends', kwin.shows('Idle'))

    for direction in (1, -1) * 4:
        pilot.do(*[f'rel {direction * 40} 0'] * 4, pause=0.012)
    check('shaking makes the cat dizzy', kwin.shows('SpinFall', seconds=0.5), kwin.pose())
    time.sleep(0.5)
    kwin.snap('dizzy')
    check('dizziness ends', kwin.shows('Idle', seconds=4))
    for direction in (1, -1) * 5:
        pilot.do(*[f'rel {direction * 5} 0'] * 8, pause=0.018)
    check('stroking makes the cat purr', kwin.shows('Purr', seconds=0.5), kwin.pose())
    kwin.snap('purring')
    check('purring ends', kwin.shows('Idle', seconds=4))

    for percent in 20, 100:
        kwin.volume(percent)
        check(f'volume {percent}% makes the cat meow', kwin.shows('Meow', seconds=0.5) and kwin.state()['loudness'] == percent / 100)
        time.sleep(0.2)
        kwin.snap(f'volume {percent}')
        kwin.shows('Idle')
    kwin.announce('osdText', 'ss', 'audio-volume-muted', 'Audio Muted')
    check('mute is a silent meow', kwin.shows('Meow', seconds=0.5) and kwin.state()['loudness'] == 0)
    kwin.snap('muted')
    kwin.shows('Idle')
    kwin.volume(50, 'microphone-sensitivity-medium')
    kwin.volume(50, 'video-display-brightness')
    kwin.announce('osdText', 'ss', 'microphone-sensitivity-muted', 'Microphone Muted')
    check('microphone and brightness are ignored', kwin.never_shows('Meow'))

    for shape in 'wait', 'progress':
        pilot.do(f'cursor shape {shape}')
        check(f'cat waits along with the "{shape}" cursor', kwin.shows('Load') and kwin.state()['marker'] == 'dot')
    kwin.snap('busy')
    pilot.do('cursor shape default')

    # KWin has no bouncing icon while the real pointer is hidden, so the cat shows that a program is starting.
    os.makedirs(f'{os.environ["XDG_DATA_HOME"]}/applications', exist_ok=True)
    with open(f'{os.environ["XDG_DATA_HOME"]}/applications/cat-test.desktop', 'w') as file:
        file.write('[Desktop Entry]\nType=Application\nName=Test\nExec=true\n')
    kwin.shows('Idle')
    pilot.do('launch cat-test')
    check('cat waits while a program starts', kwin.shows('Load'), kwin.state())
    pilot.do('launched')
    check('until its window is there', kwin.shows('Idle', seconds=1), kwin.state())
    pilot.do('launch cat-test')
    check('or for five seconds', kwin.shows('Load') and not kwin.shows('Idle', 'Sit', seconds=4) and kwin.shows('Idle', 'Sit', seconds=2), kwin.state())
    pilot.do('cursor shape default')
    check('waiting ends', kwin.shows('WakeUp', 'Idle'))

    kwin.configure(SleepAfter=1)
    check('cat falls asleep', kwin.shows('Sleep', seconds=5))
    time.sleep(0.5)
    kwin.snap('asleep')
    ticks = kwin.state()['nextTickMs']
    check('sleeping needs few updates', ticks >= 150, ticks)
    bed = kwin.state()['cat']
    pilot.do('rel 0 20')
    check('motion wakes it up', kwin.shows('WakeUp', seconds=0.5), kwin.pose())
    time.sleep(0.2)
    check('it gets up before it walks', kwin.state()['cat'] == bed, (bed, kwin.state()))
    check('then it follows', kwin.shows('Idle') and kwin.state()['cat'] != bed, kwin.state())

    # The cat has to walk to change sides.
    pilot.do('rel 50 0')
    time.sleep(0.5)
    seen = [kwin.state()['cat'][0]]
    for i in range(40):
        pilot.do('rel -1 0')
        seen.append(kwin.state()['cat'][0])
    end = time.monotonic() + 0.5
    while time.monotonic() < end:
        seen.append(kwin.state()['cat'][0])
    jump = max(abs(a - b) for a, b in zip(seen, seen[1:]))
    check('it does not jump to the other side', jump < 30 and kwin.state()['facing'] == 0, (jump, kwin.state()))
    finish(kwin.stop())


def cursor():
    kwin, pilot, _, arrow = loaded_session()
    x, y = 320, 240
    for shape in 'text', 'ew-resize', 'pointer':
        pilot.do(f'cursor shape {shape}')
        check(f'"{shape}" shows its own image', wait(lambda: kwin.state()['marker'] == 'shape'), kwin.state())
        kwin.snap(f'shape {shape}')
    pilot.do(f'move {x + 7} {y + 5}')
    check('the image follows the pointer', kwin.state()['shape'][:2] == [x + 7, y + 5])
    pilot.do('cursor shape default', f'move {x} {y}')
    check('the arrow becomes the dot again', wait(lambda: kwin.state()['marker'] == 'dot'))

    for size in 'theme', 'large':
        for name, marker, busy in ('text', 'shape', False), ('default', 'dot', False), ('wait', 'dot', True), \
                ('ew-resize', 'shape', False), ('progress', 'dot', True), ('pointer', 'shape', False), \
                ('default', 'dot', False), ('copy', 'shape', False):
            pilot.do(f'cursor {size} {name}')
            check(f'picture of "{name}" is recognised ({size})',
                  wait(lambda: (s := kwin.state())['marker'] == marker and (POSES[s['pose']] == 'Load') == busy), kwin.state())
            if marker == 'shape':
                kwin.snap(f'picture {name} {size}')
    for hidden in 'none', 'clear':
        pilot.do(f'cursor {hidden}')
        check(f'cat hides with the pointer ({hidden})', kwin.paused('cursor hidden by application'), kwin.state())
        kwin.snap(f'hidden {hidden}')
        pilot.do('cursor shape default')
        check(f'and comes back ({hidden})', kwin.paused(''), kwin.state())

    for size in 512, 4096:
        start = time.monotonic()
        pilot.do(f'flood 60 {size}')
        kwin.state()
        took = time.monotonic() - start
        check(f'a flood of cursors of {size} pixels does not hold up KWin', took < 1, took)
        pilot.do('cursor shape default')
        check('and the cat is still fine', kwin.paused('') and kwin.state()['marker'] == 'dot', kwin.state())

    pilot.do('fullscreen')
    check('real pointer over a fullscreen window', kwin.paused('fullscreen window'), kwin.state())
    pilot.do('cursor shape default')
    kwin.snap('fullscreen')
    kwin.configure(PauseInFullscreen=False)
    check('unless the setting is off', kwin.paused(''), kwin.state())
    kwin.configure(PauseInFullscreen=True)
    check('setting on again', kwin.paused('fullscreen window'), kwin.state())
    other = Pilot('ffe8cfd5')
    check('cat returns when another window comes to the front', kwin.paused(''), kwin.state())
    kwin.snap('window over fullscreen')
    other.process.kill()
    check('and leaves with that window', kwin.paused('fullscreen window'), kwin.state())
    main = kwin.interface('org.kde.KWin', '/KWin', 'org.kde.KWin')
    main.showDesktop(True)
    check('cat returns while the desktop is shown', kwin.paused(''), kwin.state())
    main.showDesktop(False)
    check('and leaves with the desktop', kwin.paused('fullscreen window'), kwin.state())
    desktops = kwin.interface('org.kde.KWin', '/VirtualDesktopManager', 'org.kde.KWin.VirtualDesktopManager')
    desktop = kwin.interface('org.kde.KWin', '/VirtualDesktopManager', 'org.freedesktop.DBus.Properties')
    first = desktop.Get('org.kde.KWin.VirtualDesktopManager', 'current')
    desktops.createDesktop(1, 'second')
    second = desktop.Get('org.kde.KWin.VirtualDesktopManager', 'desktops')[1][1]
    desktop.Set('org.kde.KWin.VirtualDesktopManager', 'current', second)
    check('cat returns on another virtual desktop', kwin.paused(''), kwin.state())
    desktop.Set('org.kde.KWin.VirtualDesktopManager', 'current', first)
    check('and leaves on the way back', kwin.paused('fullscreen window'), kwin.state())
    pilot.do('windowed')
    check('cat returns after fullscreen', kwin.paused(''), kwin.state())

    pilot.do(f'move {x} {y}')
    for capture in 'lock', 'confine':
        pilot.events.clear()
        pilot.do(capture)
        check(f'KWin grants the {capture}', pilot.got('locked|confined'))
        check(f'real pointer during {capture}', kwin.paused('pointer captured'), kwin.state())
        kwin.snap(f'pointer {capture}')
        pilot.do('release')
        check(f'cat returns after {capture}', kwin.paused(''), kwin.state())

    # KWin's colour picker looks at the very pixel that the marker covers. Its own message is in the middle of the screen.
    pilot.do(f'move {x - 130} {y - 80}')
    for shapes in True, False:
        kwin.configure(ShowShapes=shapes)
        picker = subprocess.Popen(['busctl', '--user', 'call', 'org.kde.KWin', '/ColorPicker', 'org.kde.kwin.ColorPicker', 'pick'],
                                  stdout=subprocess.PIPE, text=True)
        check('the cat steps aside while a colour is picked', kwin.paused('KWin is selecting'), kwin.state())
        pilot.click()
        picked = picker.communicate(timeout=5)[0].split()
        color = int(picked[-1]) if picked else 0
        check('and the colour is that of the window', all(abs((color >> k & 255) - (0xcfe8d5 >> k & 255)) <= 1 for k in (0, 8, 16)), picked)
        check('then it is back', kwin.paused(''), kwin.state())
    kwin.configure(ShowShapes=True)
    pilot.do(f'move {x} {y}')

    pilot.do(f'touch 0 {x} {y}')
    check('no cat while a touch screen is used', kwin.paused('touch screen'), kwin.state())
    pilot.do(f'move {x} {y}', 'rel 1 0', 'rel -1 0')
    check('mouse brings it back', kwin.paused(''), kwin.state())

    keys = kwin.interface('org.kde.kglobalaccel', '/component/kwin', 'org.kde.kglobalaccel.Component')
    info = [entry for entry in keys.allShortcutInfos() if entry[0] == 'Toggle the Cat']
    check('shortcut is registered without a key', info and info[0][1] == '切換貓咪' and not any(info[0][6]) and not any(info[0][7]), info)
    keys.invokeShortcut('Toggle the Cat')
    check('shortcut turns the cat off', kwin.paused('toggled off'), kwin.state())
    check('and the real pointer is back', wait(lambda: same(kwin.around(x, y), arrow)))
    kwin.snap('toggled off')
    check('shaking enlarges it again', wait(lambda: kwin.loaded('shakecursor')))
    keys.invokeShortcut('Toggle the Cat')
    check('shortcut turns the cat on', kwin.paused(''), kwin.state())
    check('and shakecursor off', wait(lambda: not kwin.loaded('shakecursor')))
    finish(kwin.stop())


def settings():
    kwin, pilot, _, _ = loaded_session()

    def portrait():   # always the same one: awake, and not in the middle of a blink
        pilot.do('move 330 240', 'move 320 240')
        kwin.shows('Walk')
        wait(lambda: (s := kwin.state())['pose'] == 0 and s['frame'] == 0 and s['nextTickMs'] > 300)
        left, top, width, height = kwin.state()['cat']
        return kwin.snap().crop((int(left), int(top), int(left + width), int(top + height)))

    def count(image, color):
        return sum(n for n, found in image.getcolors(1 << 24) if math.dist(found, color) < 12)

    looks = {}
    for name in 'Calico', 'Black', 'Orange', 'Gray', 'Siamese', 'White':
        kwin.configure(Palette=name)
        looks[name] = portrait()
        kwin.snap(f'palette {name}')
    check('palettes all look different', all(not same(looks[a], looks[b]) for a in looks for b in looks if a != b))
    kwin.configure(Palette='Black')
    drawn = [looks['Black']]
    for style in 'Inked', 'Matte', 'Shadow':
        kwin.configure(Style=style)
        drawn.append(portrait())
        kwin.snap(f'style {style}')
    check('styles look different', all(not same(a, b) for i, a in enumerate(drawn) for b in drawn[:i]))
    kwin.configure(Style='Sticker')
    check('and can be changed back', same(portrait(), looks['Black']))
    kwin.configure(Palette='Custom', FurColor='255,0,255', PatchColor='0,255,0', EyeColor='0,0,255')
    custom = portrait()
    kwin.snap('palette custom')
    check('custom colours', count(custom, (255, 0, 255)) > 200 and count(custom, (0, 255, 0)) > 50 and count(custom, (0, 0, 255)) > 1,
          [count(custom, c) for c in ((255, 0, 255), (0, 255, 0), (0, 0, 255))])
    kwin.configure(Palette='Calico')
    for size in 40, 160, 72:
        kwin.configure(Size=size)
        check(f'size {size}', kwin.state()['cat'][2:] == [size, size] and kwin.state()['catPixels'] == size, kwin.state())
        kwin.snap(f'size {size}')

    for dot, color in (5, (200, 40, 40)), (31, (40, 160, 60)), (9, DOT):
        kwin.configure(DotSize=dot, DotColor=','.join(map(str, color)))
        check(f'dot of {dot} pixels', kwin.state()['dot'][2:] == [dot, dot], kwin.state())
        check('in its colour, on the hotspot', wait(lambda: (kwin.shows('Idle'), kwin.snap().getpixel((320, 240)) == color)[1]), kwin.snap().getpixel((320, 240)))
        kwin.snap(f'dot {dot}')
    kwin.configure(ShowDot=False)
    check('dot off', kwin.state()['marker'] == '')
    pilot.do('cursor shape text')
    check('shapes do not need the dot', wait(lambda: kwin.state()['marker'] == 'shape'))
    kwin.configure(ShowDot=True, ShowShapes=False)
    check('shapes off', kwin.state()['marker'] == 'dot')
    kwin.configure(ShowShapes=True)
    check('shapes on', kwin.state()['marker'] == 'shape')
    pilot.do('cursor shape default')

    def shake():
        for direction in (1, -1) * 4:
            pilot.do(*[f'rel {direction * 40} 0'] * 4, pause=0.012)

    def stroke():
        for direction in (1, -1) * 5:
            pilot.do(*[f'rel {direction * 5} 0'] * 8, pause=0.018)

    for key, act, pose in (('ReactClicks', pilot.click, 'SwatLeft'), ('ReactScroll', lambda: pilot.do('axis 0 15'), 'Roll'),
                           ('ReactShake', shake, 'SpinFall'), ('ReactPurr', stroke, 'Purr'),
                           ('ReactVolume', lambda: kwin.volume(50), 'Meow'),
                           ('ReactBusy', lambda: pilot.do('cursor shape default', 'cursor shape wait'), 'Load')):
        pilot.do('move 320 240')
        kwin.shows('Idle')
        kwin.configure(**{key: False})
        act()
        check(f'{key} off', kwin.never_shows(pose), kwin.state())
        pilot.do('cursor shape default', 'move 320 240')
        kwin.configure(**{key: True})
        kwin.shows('Idle')
        act()
        check(f'{key} on', kwin.shows(pose, seconds=0.5), kwin.state())
        pilot.do('cursor shape default')
        kwin.shows('Idle', seconds=4)

    kwin.configure(PauseShakeCursor=False)
    check('PauseShakeCursor off', wait(lambda: kwin.loaded('shakecursor')))
    kwin.configure(PauseShakeCursor=True)
    check('PauseShakeCursor on', wait(lambda: not kwin.loaded('shakecursor')))

    kwin.configure(SleepAfter=0)
    check('SleepAfter 0 never sleeps', kwin.never_shows('LieDown', 'Sleep', seconds=1.5))
    kwin.configure(SleepAfter=1)
    check('SleepAfter 1 sleeps', kwin.shows('LieDown', 'Sleep', seconds=3), kwin.state())
    finish(kwin.stop())


def screens():
    kwin = Session('--width', '640', '--height', '480', '--output-count', '2')
    pilot = Pilot()
    pilot.do('move 320 240')
    kwin.load()
    names = outputs()
    if not check('two screens', len(names) == 2, names):
        finish(kwin.stop())

    # The cat stands on the next screen here. That must not keep the program from sending its next cursor.
    pilot.do('maximize', 'move 700 200', 'move 636 200')
    check('the cat stands on the other side of the edge', wait(lambda: (s := kwin.state())['pose'] == 0 and s['cat'][0] + 36 > 640), kwin.state())
    for name, marker in ('text', 'shape'), ('default', 'dot'), ('ew-resize', 'shape'), ('default', 'dot'), ('pointer', 'shape'):
        pilot.do(f'cursor theme {name}')
        check(f'cursor "{name}" arrives at the edge of the screen', wait(lambda: kwin.state()['marker'] == marker), kwin.state())
    pilot.do('cursor shape default')

    def rounded(value):
        return abs(value - round(value)) < 1e-6

    for scale in 1.25, 1.5, 1.75, 2:
        subprocess.run(['kscreen-doctor', f'output.{names[0]}.position.0,0', f'output.{names[1]}.scale.{scale}',
                        f'output.{names[1]}.position.640,0'], capture_output=True, timeout=20)
        x, y = 640 + 200, 150
        pilot.do(f'move {x} {y}')
        pixels = round(72 * scale)
        sharp = wait(lambda: (s := kwin.state())['catPixels'] == pixels and abs(s['cat'][2] * scale - pixels) < 1e-6, 3)
        check(f'scale {scale}: image matches the physical pixels', sharp, kwin.state())
        time.sleep(0.5)
        picture = kwin.snap(f'scale {scale}', screen=names[1])
        spot = round((x - 640) * scale), round(y * scale)
        check(f'scale {scale}: marker is on the hotspot', picture.getpixel(spot) == DOT, (picture.size, spot, picture.getpixel(spot)))
        # Dragging glues the cat to the pointer. Then any jitter between the two would come from rounding.
        pilot.do(f'button {LEFT} 1', f'move {x + 8} {y}', f'move {x + 9} {y}')
        time.sleep(0.05)
        gaps, off_grid = set(), []
        for i in range(60):
            pilot.do(f'move {x + 9 + i * 0.3:.2f} {y + i * 0.1:.2f}')
            state = kwin.state()
            positions = [v * scale for v in state['cat'][:2] + state['dot'][:2]]
            off_grid += [v for v in positions if not rounded(v)]
            if POSES[state['pose']] == 'Drag':
                gaps.add((state['facing'], round(positions[0] - positions[2]), round(positions[1] - positions[3])))
        pilot.do(f'button {LEFT} 0')
        check(f'scale {scale}: everything sits on whole pixels', not off_grid, off_grid[:3])
        check(f'scale {scale}: cat does not swim against the marker', gaps and len(gaps) == len({gap[0] for gap in gaps}), gaps)

    pilot.do('move 320 240')
    check('back on the first screen', wait(lambda: kwin.state()['catPixels'] == 72), kwin.state())
    pilot.do('fullscreen')
    check('fullscreen window counts on its own screen', kwin.paused('fullscreen window'), kwin.state())
    pilot.do('move 900 150')
    check('but not on the other one', kwin.paused(''), kwin.state())
    kwin.snap('fullscreen on the other screen')
    pilot.do('move 320 240')
    check('moving back pauses again', kwin.paused('fullscreen window'), kwin.state())
    # Sent to the next screen by a shortcut, without any motion of the mouse.
    shortcuts = kwin.interface('org.kde.kglobalaccel', '/component/kwin', 'org.kde.kglobalaccel.Component')
    shortcuts.invokeShortcut('Window to Next Screen')
    check('the cat returns when the fullscreen window leaves', kwin.paused(''), kwin.state())
    shortcuts.invokeShortcut('Window to Next Screen')
    check('and goes when it comes', kwin.paused('fullscreen window'), kwin.state())
    pilot.do('windowed')
    pilot.do('move 900 150')
    wait(lambda: kwin.state()['catPixels'] == 144)
    subprocess.run(['kscreen-doctor', f'output.{names[1]}.disable'], capture_output=True, timeout=20)
    check('survives losing the screen it is on', kwin.paused('') and wait(lambda: kwin.state()['catPixels'] == 72), kwin.state())
    finish(kwin.stop())


def plugins_configuration():
    path = f'{DIR}/config/kwinrc'
    return open(path).read().partition('[Plugins]')[2] if os.path.exists(path) else ''


def lifecycle():
    marker = f'{DIR}/state/catandmouse-crashes'
    kwin = Session('--width', '640', '--height', '480')
    pilot = Pilot()
    pilot.do('move 320 240')
    arrow = kwin.settled(320, 240)
    check('shakecursor is loaded at first', kwin.loaded('shakecursor'))
    kwin.load()
    check('shakecursor is paused', wait(lambda: not kwin.loaded('shakecursor')))
    check('without touching the configuration', 'shakecursor' not in plugins_configuration(), plugins_configuration())
    kwin.effects.loadEffect('shakecursor')
    pilot.do('cursor none', 'cursor shape default', 'fullscreen', 'windowed')
    check('shakecursor is paused again when loaded later', wait(lambda: not kwin.loaded('shakecursor')))
    kwin.unload()
    check('shakecursor is back', wait(lambda: kwin.loaded('shakecursor')))
    kwin.effects.unloadEffect('shakecursor')
    kwin.load()
    kwin.unload()
    time.sleep(0.3)
    check('shakecursor stays away if it was not loaded', not kwin.loaded('shakecursor'))
    kwin.effects.loadEffect('shakecursor')
    kwin.load()
    wait(lambda: not kwin.loaded('shakecursor'))
    subprocess.run(['kwriteconfig6', '--file', 'kwinrc', '--group', 'Plugins', '--key', 'shakecursorEnabled', 'false'], check=True)
    kwin.effects.reconfigureEffect('catandmouse')
    kwin.unload()
    time.sleep(0.3)
    check('nor if the user has switched it off meanwhile', not kwin.loaded('shakecursor'))
    subprocess.run(['kwriteconfig6', '--file', 'kwinrc', '--group', 'Plugins', '--key', 'shakecursorEnabled', 'true'], check=True)
    kwin.load()   # KWin reads its file again only for a loaded effect
    kwin.effects.reconfigureEffect('catandmouse')
    kwin.unload()
    kwin.effects.loadEffect('shakecursor')

    good = True
    for i in range(50):
        good &= kwin.load()
        if i % 5 == 0:
            pilot.do('move 330 245', f'button {LEFT} 1', f'button {LEFT} 0', 'move 320 240')
        kwin.unload()
        good &= not kwin.loaded()
    check('50 times loading and unloading', good)
    check('the real pointer is visible afterwards', wait(lambda: same(kwin.around(320, 240), arrow)))
    check('shakecursor survives that too', wait(lambda: kwin.loaded('shakecursor')))
    kwin.snap('after 50 cycles')

    kwin.load()
    check('loading leaves a mark until KWin has proved stable', os.path.getsize(marker) == 1)
    check('KWin ends in an orderly way while the cat is loaded', (code := kwin.stop()) == signal.SIGTERM, code)
    check('an orderly exit removes the mark', not os.path.exists(marker))

    subprocess.run(['kwriteconfig6', '--file', 'kwinrc', '--group', 'Plugins', '--key', 'catandmouseEnabled', 'true'], check=True)
    for crash in 1, 2:
        kwin = Session('--width', '640', '--height', '480')
        check(f'loads at startup ({crash})', wait(kwin.loaded, 5))
        check(f'and pauses shakecursor there ({crash})', wait(lambda: not kwin.loaded('shakecursor')))
        kwin.stop(signal.SIGKILL)
    kwin = Session('--width', '640', '--height', '480')
    time.sleep(0.5)
    check('refuses to load after two crashes', not kwin.loaded() and not kwin.load() and not kwin.effects.isEffectSupported('catandmouse'))
    check('and says why', f'Delete {marker}' in open(f'{DIR}/kwin.log', errors='replace').read())
    check('shakecursor is left alone', kwin.loaded('shakecursor'))
    os.remove(marker)
    check('loads again after the reset', kwin.load())

    # What KWin does after a graphics driver reset: all effects are destroyed and loaded again.
    pilot = Pilot()
    pilot.do('move 320 240')
    kwin.interface('org.kde.KWin', '/Compositor', 'org.kde.kwin.Compositing').reinitialize()
    check('cat survives a restart of the compositor', wait(kwin.loaded, 5) and kwin.paused(''))
    check('shakecursor is paused after that too', wait(lambda: not kwin.loaded('shakecursor')))
    kwin.unload()
    kwin.settled(320, 240)
    check('and the real pointer comes back', wait(lambda: same(kwin.around(320, 240), arrow)))

    # The core refuses pictures of more than 1300 pixels. To the effect that is a failure like any other.
    kwin.load()
    kwin.configure(Size=160)
    for scale, reason in (1, ''), (9, 'internal error'), (1, 'internal error'):
        subprocess.run(['kscreen-doctor', f'output.{outputs()[0]}.scale.{scale}'], capture_output=True, timeout=20)
        pilot.do('move 30 20', 'move 320 240')
        check(f'{reason or "no failure"} at scale {scale}', kwin.paused(reason), kwin.state())
    kwin.settled(320, 240)
    check('the real pointer is back after a failure', wait(lambda: same(kwin.around(320, 240), arrow)))
    kwin.unload()
    check('and a new cat works', kwin.load() and kwin.paused(''), kwin.state())
    finish(kwin.stop())


def lock():
    kwin = Session('--width', '640', '--height', '480', lockscreen=True)
    pilot = Pilot()
    pilot.do('move 320 240')
    kwin.load()
    check('cat replaces the pointer', kwin.paused(''), kwin.state())
    # Without introspection, because that would hold back a call that expects no reply.
    saver = kwin.interface('org.freedesktop.ScreenSaver', '/ScreenSaver', 'org.freedesktop.ScreenSaver', introspect=False)
    saver.Lock(ignore_reply=True)
    check('real pointer on the lock screen', kwin.paused('screen locked', 5), kwin.state())
    check('screen is locked', wait(saver.GetActive, 5))
    pilot.do('move 300 230', 'axis 0 15')
    check('input does not bring the cat back', not kwin.paused('', 0.3))
    kwin.snap('locked')
    open(f'{DIR}/unlock', 'w').close()
    check('cat returns after unlocking', kwin.paused('', 5), kwin.state())
    kwin.snap('unlocked')
    finish(kwin.stop())


globals()[GROUP]()

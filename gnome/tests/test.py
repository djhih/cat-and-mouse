# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
"""Uses the extension like a person would, and checks one group of features. Started by run.sh."""
import glob
import math
import os
import subprocess
import sys
import time

from PIL import Image
from shell import HERE, LEFT, MIDDLE, RIGHT, UUID, Client, Shell, gsettings, wait

GROUP, OUT = sys.argv[1:3]
POSES = 'Idle Walk Run Sit Load LieDown Sleep WakeUp SwatLeft SwatRight BothPaws Drag SpinFall Purr Stretch Meow Roll'.split()
DOT = (0x2f, 0x7f, 0xd6)
SCHEMA = f'/tmp/home/.local/share/gnome-shell/extensions/{UUID}/schemas'
failures = []


def check(what, passed, detail=''):
    print(('ok    ' if passed else 'FAIL  ') + what + (f'  [{detail}]' if detail != '' else ''), flush=True)
    if not passed:
        failures.append(what)
    return passed


def configure(key, value):
    gsettings('--schemadir', SCHEMA, 'set', 'org.gnome.shell.extensions.catandmouse', key, str(value))
    time.sleep(0.15)


def dot_in(shell, name):
    """Box of the dot in a screenshot, and the screenshot."""
    image = Image.open(shell.screenshot(f'{OUT}/{name}.png')).convert('RGB')
    mask = Image.new('1', image.size)
    mask.putdata([p == DOT for p in getattr(image, 'get_flattened_data', image.getdata)()])
    return mask.getbbox(), image


def poses(shell, seconds, act=lambda: None):
    """Names of all poses during some time."""
    act()
    seen, end = [], time.monotonic() + seconds
    while time.monotonic() < end:
        pose = POSES[shell.cat['pose']]
        if pose not in seen:
            seen.append(pose)
    return seen


def hidden(shell):
    return wait(lambda: shell.cat and shell.cat['active'] and not shell.pointer_visible)


def visible(shell):
    return wait(lambda: not (shell.cat or {}).get('active') and shell.pointer_visible)


def begin(*arguments, off=False, **options):
    shell = Shell(OUT, *arguments, **options)
    if off:
        subprocess.run(['gnome-extensions', 'disable', UUID], check=True)
    client = Client()
    client.tell('maximize', 0.5)
    shell.go(600, 400)
    shell.go(610, 410)
    for _ in range(3):   # a session starts in the overview, sooner or later
        wait(lambda: not shell.run('(Main.overview.hide(), Main.overview.visible)'))
        time.sleep(0.2)
    client.lines.clear()
    return shell, client


def pointer():
    """The pointer is replaced, programs do not notice anything, and special shapes stay."""
    shell, client = begin()
    check('version', True, shell.run('(await import("resource:///org/gnome/shell/misc/config.js")).PACKAGE_VERSION'))
    check('the pointer is hidden and the cat is there', hidden(shell), shell.cat)
    box, _ = dot_in(shell, 'dot')
    check('the dot is centred on the pointer', box and (box[0] + box[2] - 1, box[1] + box[3] - 1) == (1220, 820), box)
    client.lines.clear()
    shell.move(4, 3, 5, 0.02)
    check('the program sees the movement', client.got(r'motion 630 '))
    shell.click()
    check('the program sees the click', client.got(f'button {LEFT} 1') and client.got(f'button {LEFT} 0'))
    shell.scroll(1)
    check('the program sees the scrolling', client.got('axis 0'))
    shapes = [('theme text', 'SPECIAL'), ('theme default', 'ARROW'), ('theme wait', 'BUSY'), ('theme default', 'ARROW'), ('theme pointer', 'SPECIAL'),
              ('theme progress', 'BUSY'), ('large default', 'ARROW'), ('large text', 'SPECIAL'), ('none', 'HIDDEN'), ('theme default', 'ARROW'), ('clear', 'HIDDEN'),
              ('shape default', 'ARROW'), ('shape text', 'SPECIAL'), ('shape progress', 'BUSY'), ('shape ew-resize', 'SPECIAL'), ('shape wait', 'BUSY'), ('theme default', 'ARROW')]
    for shape, kind in shapes:
        client.tell(f'cursor {shape}', 0.05)
        good = wait(lambda: shell.cat['kind'] == kind)
        time.sleep(0.1)
        state = (shell.cat['kind'], shell.cat['active'], shell.pointer_visible)
        check(f'{shape} is {kind}', good and state == (kind, kind != 'HIDDEN', kind == 'SPECIAL'), state)
    client.tell('cursor theme text', 0.4)
    check('a special shape takes the place of the dot', dot_in(shell, 'text')[0] is None)
    configure('show-shapes', 'false')
    check('unless this is switched off', dot_in(shell, 'no-shapes')[0] and not shell.pointer_visible)
    configure('show-shapes', 'true')
    client.tell('flood 300 64', 0.6)
    client.tell('cursor theme default', 0.5)
    check('a program that sends cursors without end does no harm', shell.cat['kind'] == 'ARROW' and shell.cat['active'], shell.cat)
    client.close()
    time.sleep(0.4)
    check('back over the desktop', hidden(shell) and shell.cat['kind'] == 'ARROW', shell.cat)
    # Xwayland waits until each picture has been painted.
    display = shell.run('GLib.getenv("DISPLAY")')
    old = Client(['env', f'DISPLAY={display}', f'XAUTHORITY={glob.glob("/tmp/run/.mutter-Xwaylandauth.*")[0]}', 'GDK_BACKEND=x11', 'XCURSOR_THEME=Yaru', 'gjs', f'{HERE}/x11client.js'])
    place = '''global.get_window_actors().map(a => a.meta_window).filter(w => w.get_client_type() === Meta.WindowClientType.X11)
        .map(w => w.get_frame_rect()).map(r => [r.x + 80, r.y + 80])[0]'''
    wait(lambda: shell.run(place), 5)
    time.sleep(0.8)
    shell.go(*shell.run(place))
    for shape, kind in [('default', 'ARROW'), ('text', 'SPECIAL'), ('default', 'ARROW'), ('pointer', 'SPECIAL'), ('default', 'ARROW'), ('progress', 'BUSY'), ('default', 'ARROW'),
                        ('ew-resize', 'SPECIAL'), ('default', 'ARROW')]:
        old.tell(shape, 0.05)
        good = wait(lambda: shell.cat['kind'] == kind)
        time.sleep(0.1)
        state = (shell.cat['kind'], shell.pointer_visible)
        check(f'X11: {shape} is {kind}', good and state == (kind, kind == 'SPECIAL'), state)
    old.close()
    return shell


def reactions():
    shell, client = begin()
    time.sleep(0.5)
    for button, pose in ((LEFT, 'SwatLeft'), (RIGHT, 'SwatRight'), (MIDDLE, 'BothPaws')):
        seen = poses(shell, 0.3, lambda: shell.click(button, 0.02))
        check(f'click: {pose}', pose in seen, seen)
        time.sleep(0.5)
    shell.button(LEFT, True)
    seen = poses(shell, 0.4, lambda: shell.move(3, 1, 30, 0.01))
    shell.button(LEFT, False)
    check('dragging', 'Drag' in seen, seen)
    time.sleep(0.6)
    seen = poses(shell, 0.4, lambda: shell.scroll(1))
    check('scrolling: Roll', 'Roll' in seen, seen)
    time.sleep(0.5)
    seen = poses(shell, 0.3, lambda: [shell.move(35 * d, 0, 6, 0.012) for d in [1, -1] * 4])
    check('shaking: SpinFall', 'SpinFall' in seen, seen)
    time.sleep(2.5)
    seen = poses(shell, 0.4, lambda: [shell.move(4 * d, 0, 10, 0.03) for d in [1, -1] * 5])
    check('petting: Purr', 'Purr' in seen, seen)
    client.tell('cursor theme wait')
    seen = poses(shell, 4)
    check('waiting: Load', 'Load' in seen, seen)
    client.tell('cursor theme default', 0.6)
    client.tell('launch pilot')
    check('a starting program: the cat waits', wait(lambda: shell.cat['spinner'] >= 0 or POSES[shell.cat['pose']] == 'Load'), shell.cat)
    client.tell('launched')
    check('until its window opens', wait(lambda: shell.cat['spinner'] < 0 and POSES[shell.cat['pose']] != 'Load'), shell.cat)

    subprocess.run(['pulseaudio', '--daemonize=yes', '--exit-idle-time=-1', '-n', '--load=module-native-protocol-unix', '--load=module-null-sink'], check=True, capture_output=True)
    wait(lambda: shell.run('(await import("resource:///org/gnome/shell/ui/status/volume.js")).getMixerControl().get_default_sink()?.get_id()'), 8)
    time.sleep(1.5)
    for percent in (80, 20):
        seen = poses(shell, 0.4, lambda: subprocess.run(['pactl', 'set-sink-volume', '@DEFAULT_SINK@', f'{percent}%'], check=True))
        state = shell.cat
        shell.screenshot(f'{OUT}/volume-{percent}.png')
        check(f'volume {percent}%: Meow, and as loud', 'Meow' in seen and abs(state['loudness'] - percent / 100) < 0.01, (seen, state['loudness']))
        time.sleep(1.5)
    seen = poses(shell, 0.5, lambda: subprocess.run(['pactl', 'set-sink-mute', '@DEFAULT_SINK@', '1'], check=True))
    check('mute: Meow', 'Meow' in seen, seen)
    configure('react-volume', 'false')
    seen = poses(shell, 0.5, lambda: subprocess.run(['pactl', 'set-sink-mute', '@DEFAULT_SINK@', '0'], check=True))
    check('volume, but not wanted', 'Meow' not in seen, seen)
    configure('sleep-after', 1)
    shell.move(1, 0)
    check('sleeping', wait(lambda: POSES[shell.cat['pose']] == 'Sleep', 12), POSES[shell.cat['pose']])
    shell.screenshot(f'{OUT}/asleep.png')
    return shell


def pauses():
    """The ordinary pointer comes back for every reason, and the cat afterwards."""
    shell, client = begin()
    check('before', hidden(shell))

    def reason(name, on, off):
        on()
        check(f'{name}: the pointer is back', visible(shell), (shell.cat, shell.pointer_visible))
        said = shell.cat
        off()
        check(f'{name}: and the cat afterwards', hidden(shell), (said, shell.cat))
    reason('fullscreen', lambda: client.tell('fullscreen', 0.4), lambda: client.tell('windowed', 0.4))
    configure('pause-in-fullscreen', 'false')
    client.tell('fullscreen', 0.4)
    check('fullscreen, but not wanted', shell.cat['active'])
    client.tell('windowed', 0.4)
    configure('pause-in-fullscreen', 'true')

    configure('toggle-shortcut', "['<Super>F8']")

    def press():
        for key, down in ((0xffeb, True), (0xffc5, True), (0xffc5, False), (0xffeb, False)):
            shell.hand.NotifyKeyboardKeysym(key, down)
        time.sleep(0.2)
    reason('shortcut', press, press)
    shell.run('(globalThis.screen = global.stage.get_context().get_backend().get_default_seat().create_virtual_device(Clutter.InputDeviceType.TOUCHSCREEN_DEVICE), 0)')

    def touch():
        shell.run('(globalThis.screen.notify_touch_down(GLib.get_monotonic_time(), 0, 300, 300), globalThis.screen.notify_touch_up(GLib.get_monotonic_time() + 1000, 0))')
    touch()
    check('touch screen: no pointer, no cat', wait(lambda: not shell.cat['active'] and not shell.pointer_visible), (shell.cat, shell.pointer_visible))
    shell.move(2, 2, 3, 0.02)
    check('touch screen: the mouse brings back the cat', hidden(shell), shell.cat)

    client.tell('lock', 0.2)
    shell.move(3, 2, 6, 0.02)
    check('captured pointer: it is back', visible(shell), (shell.cat, shell.pointer_visible))
    client.tell('release', 0.2)
    shell.move(3, 2, 6, 0.02)
    check('captured pointer: and the cat afterwards', hidden(shell), shell.cat)
    x, y = shell.run('global.get_pointer().slice(0, 2)')
    shell.move(-300, 0, 8, 0.02)
    check('the edge of the screen is no capture', hidden(shell), shell.cat)
    shell.go(x, y)

    reason('screenshot tool', lambda: (shell.run('Main.screenshotUI.open()'), time.sleep(0.5)), lambda: (shell.run('Main.screenshotUI.close(true)'), time.sleep(0.3)))
    gsettings('set', 'org.gnome.desktop.a11y.magnifier', 'mag-factor', '2.0')
    zoom = lambda on: (gsettings('set', 'org.gnome.desktop.a11y.applications', 'screen-magnifier-enabled', on), time.sleep(0.4))
    zoom('true')
    check('magnifier: no cat, and the shell has its own pointer', not shell.cat['active'], shell.cat)
    zoom('false')
    check('magnifier: the cat afterwards', hidden(shell), shell.cat)
    reason('lock screen', lambda: shell.run('Main.sessionMode.pushMode("unlock-dialog")'), lambda: shell.run('Main.sessionMode.popMode("unlock-dialog")'))
    shell.run('Main.overview.show()')
    time.sleep(0.7)
    check('the cat stays in the overview', shell.cat['active'] and dot_in(shell, 'overview')[0])
    shell.run('Main.overview.hide()')
    time.sleep(0.5)
    shell.run('Main.panel.statusArea.quickSettings.menu.open()')
    shell.go(1150, 130)
    time.sleep(0.4)
    check('and above menus', dot_in(shell, 'menu')[0])
    return shell


def screens():
    """Whole physical pixels at every scale, and several screens."""
    shell, client = begin(('1920x1080', '1280x1024'))

    def scale(*scales):
        state = shell.bus.get_object('org.gnome.Mutter.DisplayConfig', '/org/gnome/Mutter/DisplayConfig')
        serial, monitors, _, _ = state.GetCurrentState(dbus_interface='org.gnome.Mutter.DisplayConfig')
        import dbus
        places, x = [], 0
        for (info, modes, _), factor in zip(monitors, scales):
            mode = next(m for m in modes if m[6].get('is-current'))
            exact = min(mode[5], key=lambda s: abs(s - factor))
            places.append((dbus.Int32(x), dbus.Int32(0), dbus.Double(exact), dbus.UInt32(0), dbus.Boolean(x == 0),
                           dbus.Array([(info[0], mode[0], dbus.Dictionary({}, signature='sv'))], signature='(ssa{sv})')))
            x += round(mode[1] / exact)
        state.ApplyMonitorsConfig(serial, dbus.UInt32(1), dbus.Array(places, signature='(iiduba(ssa{sv}))'),
                                  dbus.Dictionary({'layout-mode': dbus.UInt32(1)}, signature='sv'), dbus_interface='org.gnome.Mutter.DisplayConfig')
        time.sleep(1.2)
        return [m['scale'] for m in shell.run('Main.layoutManager.monitors.map(m => ({scale: m.geometry_scale}))')]

    for factor in (1, 1.25, 1.5, 2):
        exact = scale(factor, 1)[0]
        shell.go(333, 222)
        shell.go(334.3, 223.7)
        client.tell('cursor theme default', 0.6)
        box, image = dot_in(shell, f'scale-{factor}')
        size = round(9 * exact) | 1
        across = (box[2] - box[0], box[3] - box[1]) if box else None
        # The screenshot has the highest scale of all screens, so the first one is in it pixel by pixel. The row and the
        # column through the middle of the dot are only equal and symmetrical if nothing was stretched.
        middle = ((box[0] + box[2] - 1) / 2, (box[1] + box[3] - 1) / 2) if box else (0, 0)
        around = range(-(size // 2), size // 2 + 1)
        row, column = ([image.getpixel((int(middle[0]) + dx * i, int(middle[1]) + dy * i)) for i in around] for dx, dy in ((1, 0), (0, 1)))
        even = all(m % 1 == 0 for m in middle) and all(abs(a - b) <= 2 for other in (column, row[::-1]) for p, q in zip(row, other) for a, b in zip(p, q))
        x, y = shell.cat['pointer']
        check(f'scale {exact:.3f}: the dot is sharp and in place', box and even and all(abs(m - p * exact) <= 0.51 for m, p in zip(middle, (x, y))), (box, across, x * exact, y * exact, even))
    scale(1.5, 1)
    width = shell.run('Main.layoutManager.monitors[0].width')
    shell.go(width - 30, 300)
    shell.move(5, 0, 14, 0.02)
    time.sleep(0.6)
    check('on the second screen', hidden(shell) and shell.cat['pointer'][0] > width and dot_in(shell, 'second')[0], shell.cat)
    client.tell('fullscreen', 0.5)
    where = shell.run('Main.layoutManager.monitors.map(m => m.inFullscreen)')
    shell.go(300 if where[1] else width + 200, 300)
    check('a fullscreen window on one screen does not matter on the other', where.count(True) == 1 and hidden(shell), (where, shell.cat))
    return shell


def lifecycle():
    """Whatever happens to the extension or the shell, the pointer comes back."""
    shell, client = begin()
    check('before', hidden(shell))
    for _ in range(3):
        subprocess.run(['gnome-extensions', 'disable', UUID], check=True)
        check('switched off', wait(lambda: shell.cat is None) is not None and shell.pointer_visible)
        subprocess.run(['gnome-extensions', 'enable', UUID], check=True)
        check('switched on', hidden(shell), shell.cat)
    time.sleep(0.3)
    box, image = dot_in(shell, 'start')
    around = image.crop((box[0] - 72, box[1] - 72, box[2] + 72, box[3] + 72))
    check('the cat starts next to the pointer, not only when that moves', sum(n for n, color in around.getcolors(1 << 16) if max(color) < 40) > 300)
    children = shell.run('global.stage.get_n_children()')
    subprocess.run(['gnome-extensions', 'disable', UUID], check=True)
    wait(lambda: shell.cat is None)
    check('nothing is left behind', shell.run('global.stage.get_n_children()') == children - 1)
    focus = shell.run('''(() => { const seat = global.stage.get_context().get_backend().get_default_seat();
        let n = 0; while (seat.is_unfocus_inhibited()) { seat.uninhibit_unfocus(); n++; } for (let i = 0; i < n; i++) seat.inhibit_unfocus(); return n; })()''')
    check('and all calls are balanced', focus == 1, focus)
    subprocess.run(['gnome-extensions', 'enable', UUID], check=True)
    hidden(shell)
    check('no complaints so far', not shell.complaints(), shell.complaints()[:5])

    # What a panic in the core amounts to: a function that ends in the instruction "unreachable".
    trap = '[0,97,115,109,1,0,0,0,1,4,1,96,0,0,3,2,1,0,7,5,1,1,102,0,0,10,5,1,3,0,0,11]'
    folder = f'/tmp/home/.local/share/gnome-shell/extensions/{UUID}'
    shell.run('''(async () => { const {Core} = await import("file://%s/core.js"); globalThis.advance = Core.prototype.advance;
        Core.prototype.advance = () => new WebAssembly.Instance(new WebAssembly.Module(new Uint8Array(%s))).exports.f(); })()''' % (folder, trap))
    shell.move(5, 5, 4, 0.02)
    check('a crash of the core: the pointer is back', wait(lambda: shell.cat is None or None) is not False and visible(shell), shell.cat)
    check('and the shell shows the error', shell.run('extension.error || extension.errors?.join()'), shell.run('extension.error'))
    client.lines.clear()
    shell.click()
    check('and everything else goes on', client.got(f'button {LEFT} 1'))
    crash = shell.complaints()
    check('one message in the log', 0 < sum('unreachable' in line for line in crash) <= 2, crash)

    shell.process.kill()
    shell.process.wait()
    time.sleep(0.5)
    shell = Shell(OUT, install=False)
    shell.go(600, 400)
    shell.go(500, 300)
    check('after the shell was killed, a new one starts with the cat', hidden(shell), shell.cat)
    gsettings('set', 'org.gnome.shell', 'disable-user-extensions', 'true')
    check('and gives back the pointer', visible(shell))
    return shell


def settings():
    """The settings window, in Chinese: shows the settings, changes them, and the cat follows."""
    os.environ['LANGUAGE'] = 'zh_TW'
    shell = Shell(OUT, ('900x980',))
    subprocess.run(['dbus-update-activation-environment', '--all'], check=True, capture_output=True)
    shell.go(880, 500)
    for _ in range(3):
        wait(lambda: not shell.run('(Main.overview.hide(), Main.overview.visible)'))
        time.sleep(0.3)
    read = lambda key: gsettings('--schemadir', SCHEMA, 'get', 'org.gnome.shell.extensions.catandmouse', key)
    shell.run(f'(Main.extensionManager.openExtensionPrefs("{UUID}", "", {{}}), 0)')
    frame = '''global.get_window_actors().map(a => a.meta_window.get_frame_rect()).filter(r => r.width > 300).map(r => [r.x, r.y, r.width, r.height])[0]'''
    if not check('the window opens', wait(lambda: shell.run(frame), 20)):
        return shell
    time.sleep(2)
    left, top, width, height = shell.run(frame)
    at = lambda x, y: shell.go(round(left + width * x), round(top + y))
    shell.hand.NotifyKeyboardKeysym(0xffe1, True)   # the first key makes the keyboard known
    shell.hand.NotifyKeyboardKeysym(0xffe1, False)
    shell.screenshot(f'{OUT}/looks.png')
    at(0.28, 470)
    for _ in range(16):
        shell.scroll(1)
        time.sleep(0.03)
    check('scrolling does not change the sliders', (read('dot-size'), read('size')) == ('9', '72'))
    time.sleep(0.6)
    at(0.61, height - 150)
    shell.click()
    check('a click on "custom" chooses this coat', wait(lambda: read('palette') == '6'), read('palette'))
    configure('fur-color', '#8844cc')
    configure('dot-size', 30)
    time.sleep(0.5)
    image = Image.open(shell.screenshot(f'{OUT}/coats.png')).convert('RGB')
    check('the window and the cat follow changes from outside', image.getcolors(1 << 24) and sum(n for n, c in image.getcolors(1 << 24) if c == (0x88, 0x44, 0xcc)) > 300)
    at(0.5, 24)
    shell.click()
    time.sleep(0.6)
    shell.screenshot(f'{OUT}/reactions.png')
    at(0.62, 24)
    shell.click()
    time.sleep(0.6)
    shell.screenshot(f'{OUT}/system.png')
    at(0.5, 158)
    shell.click()
    time.sleep(0.8)
    shell.screenshot(f'{OUT}/keys.png')
    for key, down in ((0xffeb, True), (0xffc5, True), (0xffc5, False), (0xffeb, False)):
        shell.hand.NotifyKeyboardKeysym(key, down)
    check('new keys for the shortcut', wait(lambda: read('toggle-shortcut') == "['<Super>F8']"), read('toggle-shortcut'))
    time.sleep(0.6)
    at(0.82, 216)
    shell.click()
    check('back to the defaults', wait(lambda: (read('palette'), read('dot-size'), read('toggle-shortcut')) == ('1', '9', '@as []')), read('palette'))
    return shell


def load():
    """No work while nothing changes, and little otherwise."""
    shell, client = begin(off=True)
    collect = 'new Promise(done => { imports.system.gc(); GLib.timeout_add(0, 1500, () => { imports.system.gc(); done(0); return false; }); })'

    def play(rounds):
        for i in range(8 * rounds):
            shell.move(12 * math.cos(i), 12 * math.sin(i), 25, 0.003)
            shell.click((LEFT, RIGHT, MIDDLE)[i % 3], 0.02)
    play(6)   # the shell itself needs more and more at first
    shell.run(collect)
    before = shell.memory()
    subprocess.run(['gnome-extensions', 'enable', UUID], check=True)
    hidden(shell)
    play(6)
    busy = shell.memory()
    shell.run(collect)
    check('memory in MB: without, in use, afterwards', busy < before + 40, [round(m, 1) for m in (before, busy, shell.memory())])
    configure('sleep-after', 1)
    shell.run('(global.stage.connect("after-paint", () => { globalThis.frames = (globalThis.frames ?? 0) + 1; }), 0)')

    def measure(seconds, act=None):
        frames, cpu, start = shell.run('globalThis.frames ?? 0'), shell.cpu(), time.monotonic()
        if act:
            act()
        time.sleep(max(0, start + seconds - time.monotonic()))
        spent = time.monotonic() - start
        return (shell.run('globalThis.frames ?? 0') - frames) / spent, 100 * (shell.cpu() - cpu) / spent
    circle = lambda: [shell.move(9 * math.cos(i / 40), 9 * math.sin(i / 40), pause=0.004) for i in range(1100)]

    def switch(on):
        subprocess.run(['gnome-extensions', 'enable' if on else 'disable', UUID], check=True)
        check(f'switched {"on" if on else "off"}', hidden(shell) if on else visible(shell))
    figures = []
    for on in (True, False):
        shell.go(420, 300)
        time.sleep(0.3)
        figures += measure(5, circle)
        if on:
            switch(False)
    check('moving: frames per second and % of a processor, with and without the cat', figures[1] < 90, [f'{v:.1f}' for v in figures])
    switch(True)
    shell.move(1, 1)
    asleep = wait(lambda: POSES[shell.cat['pose']] == 'Sleep', 12)
    frames, cpu = measure(4)
    check('asleep: frames per second and % of a processor', asleep and frames < 6, (f'{frames:.1f}', f'{cpu:.1f}'))
    subprocess.run(['gnome-extensions', 'disable', UUID], check=True)
    time.sleep(0.5)
    print('      the same without the cat', [f'{v:.1f}' for v in measure(4)])
    subprocess.run(['gnome-extensions', 'enable', UUID], check=True)
    hidden(shell)
    configure('sleep-after', 0)
    client.tell('fullscreen', 0.5)
    check('paused: nothing is waiting', shell.cat['waiting'] == -1 and not shell.cat['active'], shell.cat)
    return shell


shell = {f.__name__: f for f in (pointer, reactions, pauses, screens, lifecycle, settings, load)}[GROUP]()
if GROUP != 'lifecycle':
    check('no complaints in the log', not shell.complaints(), shell.complaints()[:6])
shell.stop()
print(f'{len(failures)} failed')
sys.exit(bool(failures))

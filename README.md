# Cat and Mouse

[繁體中文](README.zh-TW.md)

Turns the mouse pointer into a cat that follows it and reacts to what you do. For KDE Plasma, Ubuntu, Windows and macOS.
A small dot marks the exact spot you are pointing at, so you can still click precisely.

![The cat walks, swats, rolls, gets dizzy, purrs, meows, waits and falls asleep](docs/images/demo.gif)

| What you do | What the cat does |
|---|---|
| move the pointer | walks along, or runs if it is far behind; the faster, the straighter the tail |
| click left, right, middle | swats with the left paw, the right paw, both paws |
| drag | holds on to the pointer |
| scroll | rolls over in the same direction |
| shake the pointer hard | gets dizzy and falls over |
| move slowly to and fro, as if stroking it | purrs with hearts |
| change the volume | opens its mouth with a MEOW bubble, larger when it is louder |
| wait for a program | sits down and waits with you |
| nothing | sits, sometimes stretches, and falls asleep after 15 seconds |

It makes no sounds. Everything can be switched off or adjusted: six coats or your own colours, four drawing styles, size, dot, and each reaction.

![Settings: looks](docs/images/settings-looks.png)

The ordinary pointer comes back by itself whenever a cat would be in the way: on the lock screen, in games that capture the pointer, and in full screen;
except on macOS also when a program hides its pointer and when you use a touch screen or a tablet; and on KDE while picking a colour.

## Status

| Desktop | State |
|---|---|
| KDE Plasma 6.7 and 6.8 on Wayland | works; developed and tested on Arch Linux |
| Ubuntu 26.10: GNOME on Wayland | works in containers; not yet used on a real computer |
| Ubuntu 26.10: X11 desktops such as Xfce, MATE, Cinnamon, i3 | works in containers; not yet used on a real computer |
| Windows 10 and 11 | works on the Windows test machines of GitHub; nobody has used it on their own computer yet |
| macOS 15, 26 and 27 | works on the test Macs of GitHub; nobody has used it on their own computer yet; 13 and 14 are untested |

This is new software. The version for KDE runs inside KWin, the program that draws your whole desktop. It is tested carefully (see [Tests](#tests)), but hardly anybody
has used it yet. Read [If the desktop misbehaves](#if-the-desktop-misbehaves) before you install it.
The settings page for KDE is in Traditional Chinese only for now.

## Try it without installing

```sh
git clone https://github.com/djhih/cat-and-mouse.git
cd cat-and-mouse
scripts/try.sh
```

This opens a window with a second, separate KWin in it, and does not touch your desktop or your settings. It needs `bubblewrap` and the build tools below.
Everything stays in the folders `build-try` and `.sandbox-try`.

## Install

On Arch Linux:

```sh
cd packaging
makepkg -si
```

On other systems with Plasma 6.7 or 6.8 you need CMake, extra-cmake-modules, a C++ compiler, `rustc`, and the development files of KWin, Qt 6.10 and KDE Frameworks 6.26:

```sh
cmake -B build -DCMAKE_INSTALL_PREFIX=/usr -DBUILD_TESTING=OFF
cmake --build build
sudo cmake --install build
```

Then open System Settings, search for "Desktop Effects", tick **Cat and Mouse** and apply. The button next to it opens the [settings](#settings).
To pause the cat with a key, give one to "切換貓咪" (toggle the cat) under Shortcuts > KWin.

**After every update of KWin, build and install it again** (`makepkg -sif`) and log in again. KWin only loads effects that were built for exactly its own
version. Until then you simply see the ordinary pointer.

**To remove it**, untick the effect first, then `sudo pacman -R catandmouse`.

### Ubuntu 26.10

Download the package for your desktop from the [latest release](https://github.com/djhih/cat-and-mouse/releases/latest) and install it in the folder where it is:

```sh
sudo apt install ./gnome-shell-extension-catandmouse_1.1.0_all.deb   # GNOME, the ordinary session
sudo apt install ./catandmouse_1.1.0_amd64.deb                       # Xfce, MATE, Cinnamon, i3 and others on X11
```

`dist/build.sh` makes both with Docker, in `dist/out`.

For GNOME, log out and in again, then run `gnome-extensions enable catandmouse@djhih.github.io`. On X11, start "Cat and Mouse" from the menu.
If the pointer is gone, press `Ctrl+Alt+F3`, log in, and run `gsettings set org.gnome.shell disable-user-extensions true` (GNOME) or `pkill catandmouse` (X11).
More about these versions is in [docs/platforms.md](docs/platforms.md) (Traditional Chinese).

### Windows and macOS

Download from the [latest release](https://github.com/djhih/cat-and-mouse/releases/latest):

- Windows: `CatAndMouse-1.1.0-windows-x64-setup.exe`, or the `.zip`, which needs no installation
- macOS: `CatAndMouse-1.1.0-macos.zip`; move the program to the Applications folder before you open it

Neither needs administrator rights. They are not signed, so the system blocks them when they are opened for the first time: on Windows choose "More info" and "Run anyway" (with Smart App Control of Windows 11 there is no such choice, and the program cannot be
used); on a Mac open it once, then allow it in System Settings > Privacy & Security, which asks for your password.
If the pointer is gone, press Windows+R and run `"%LOCALAPPDATA%\Programs\CatAndMouse\catandmouse.exe" --quit` (without the installer, with the folder where
you have put it), or sign out and in again. On a Mac, open the Terminal with Command+Space and run `killall catandmouse`.

To build them yourself, run `dist/build.sh windows` on Linux with Docker, or `desktop/macos/bundle.sh` on a Mac.

## Settings

| Desktop | How to open them |
|---|---|
| KDE Plasma | in System Settings, search for "Desktop Effects" and press the settings button in the row **Cat and Mouse**; or run `kcmshell6 kwin/effects/configs/kwin_catandmouse_config` |
| Ubuntu, GNOME | run `gnome-extensions prefs catandmouse@djhih.github.io`, or use the Extensions app |
| Ubuntu, X11 desktops | choose "Settings…" from the icon of the cat in the panel, or run `catandmouse --settings` |
| Windows | right-click the icon of the cat next to the clock, often behind the small arrow, and choose "Settings"; or start the program once more |
| macOS | click the cat in the menu bar and choose "Settings…" |

Under "Looks" you choose the drawing style, the coat, the size and the dot. The styles are Sticker, Inked, No glint (without the white dot in the eyes) and No nose
(without that dot and without a nose). On KDE press "Apply" afterwards; everywhere else changes take effect at once.
The page for KDE is in Chinese: the first tab is 外觀 (Looks), and the styles are 貼紙, 插畫, 無白點 and 無鼻子, in the same order.

## If the desktop misbehaves

This is about KDE; for the others see above.

If you can still use the desktop, or get to a text console with `Ctrl+Alt+F3`, log in there and run:

```sh
busctl --user call org.kde.KWin /Effects org.kde.kwin.Effects unloadEffect s catandmouse
kwriteconfig6 --file kwinrc --group Plugins --key catandmouseEnabled false
```

The first line removes the cat now, the second keeps it from coming back at the next login. If the first does not answer, run the second and restart.

If nothing reacts at all, KWin itself hangs, and `Ctrl+Alt+F3` with it:

1. Hold the power button to switch the computer off, and start it again.
2. Do **not** log in on the login screen. Press `Ctrl+Alt+F3` and log in on the text console.
3. Run the `kwriteconfig6` line, go back with `Ctrl+Alt+F1` or `F2`, and log in as usual.

With automatic login, add `systemd.unit=multi-user.target` to the kernel parameters in the boot menu to get to a text console.

**The cat does not come back?** After KWin has crashed twice within a minute of loading the cat, the cat refuses to load, so that you are not caught in a loop
of crashes. It then also disappears from the list of effects. To try again:

```sh
rm ~/.local/state/catandmouse-crashes
busctl --user call org.kde.KWin /Effects org.kde.kwin.Effects loadEffect s catandmouse
```

When you [report a problem](https://github.com/djhih/cat-and-mouse/issues), please add your KWin version and the output of

```sh
busctl --user call org.kde.KWin /Effects org.kde.kwin.Effects debug ss catandmouse ""
```

## Known limits

This is about KDE; the limits of the others are in [docs/platforms.md](docs/platforms.md#已知限制) (Traditional Chinese).

- Wayland only, with KWin 6.7 or 6.8 (tested with 6.7.5 and 6.8.4). A later KWin may need changes in the code.
- Screenshots and recordings of the whole screen show the cat even if the pointer is left out. Those of a single window do not.
- X11 programs only send a picture of their pointer. The cat compares it with your cursor theme to recognise the arrow; a program with another theme shows its
  arrow next to the cat.
- KWin's "Hide Cursor" effect does not hide the cat. With Deskflow, Input Leap and the like, the cat stays when the mouse has gone to the other computer.
- The volume reaction depends on Plasma's volume display. If you have switched that off, there is no MEOW.
- Tablets have not been tried on real hardware.

## How it works

What the cat does and how it looks is a small core in Rust without any dependencies: a state machine and its own renderer. There are no picture files, every frame
is drawn from a skeleton at the resolution of the screen. A thin C++ effect connects it with KWin. A mistake in the core is caught, and the ordinary pointer returns.
[DESIGN.md](DESIGN.md) explains the structure and the rules.

![All poses](docs/images/poses.png)
![All coats](docs/images/coats.png)

## Tests

```sh
cmake -B build && cmake --build build
ctest --test-dir build         # behaviour, pictures, settings page, and the core's own tests
tests/nested/run.sh build      # drives the effect in real but isolated KWin sessions without a screen, about 25 seconds
```

The second needs `bubblewrap`, `python-dbus`, `python-pillow`, `libkscreen` and `gcc`. It cannot reach your desktop. Results and screenshots are in `.sandbox-nested`.

## Licence

All code is written from scratch and all artwork is original. Please do not trace or copy the artwork of others when you contribute.

Copyright 2026 Cat and Mouse contributors, [GPL-2.0-or-later](LICENSE). Two protocol files that only the tests use come from others: `fake-input.xml`
(LGPL-2.1-or-later) and `pointer-constraints-unstable-v1.xml` (MIT), both in `tests/nested/protocol`.

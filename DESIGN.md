# Cat and Mouse design

Hides the pointer and draws a cat that reacts to input.

One core, written in Rust without any dependency, decides what the cat does and draws it. Every desktop has a thin layer of
its own around it, because each of them hides the pointer and watches the mouse in a different way.

```mermaid
flowchart LR
    subgraph kwin["kwin_wayland, main thread"]
        input["KWin: mouse, cursor, windows, lock screen"] --> effect["src/effect<br/>is the cat allowed now?"]
        effect -- "event + time" --> behavior["core: behavior.rs<br/>pose, frame, position"]
        behavior -- "what to show, when to ask again" --> effect
        effect -- "a picture that is new" --> gallery["core: gallery.rs, art.rs<br/>draw it or unpack it"]
        effect --> scene["KWin scene: cat, dot"]
    end
    osd["Plasma: volume changed"] -- D-Bus --> effect
    page["src/kcm: settings page<br/>(System Settings)"] -- "kwinrc, then D-Bus" --> effect
```

| Part | Directory | Job |
|---|---|---|
| Core | `core` | `behavior.rs`: state machine, input + time -> pose and position. `art.rs`, `rig.rs`, `props.rs`: skeleton, poses, colours. `raster.rs`: shapes -> pixels. `gallery.rs`: keeps pictures. `lib.rs`: C interface |
| KDE | `src` (C++) | KWin effect (`src/effect`) and settings page (`src/kcm`). `src/core` is the face of the core for Qt |
| KDE package, try-out | `packaging`, `scripts` | `PKGBUILD`; a second KWin in a window |
| Tests | `tests` | `unit`: core, pictures, settings page. `nested`: the effect in real, isolated KWin sessions |
| Windows, macOS, X11 | `desktop` (Rust) | One small program; `app.rs` is shared, `platform/` is not |
| GNOME | `gnome` (JavaScript) | Extension for GNOME Shell |
| Web | `core/web` | The core as WebAssembly with its JavaScript face, for `gnome` and the settings page of `desktop` |
| Other packages | `dist` | `dist/build.sh` makes them, `dist/test` installs and removes them. State of every version: `docs/platforms.md` |

## How a movement becomes a picture
1. KWin shows the event to every `InputEventSpy` before it goes to the programs. A spy cannot take it away, so clicks always arrive.
2. The effect decides whether the cat may be there (`pauseReason()`), hands the event and the time to the core and calls `advance()`.
3. The answer says which frame to show, where, and after how many milliseconds something changes even without input. "Never" stops the timer.
4. If the key of the frame is new, the effect asks for the picture. The core keeps those used lately, packed, up to 8 MB.
5. The dot is always placed on the real pointer. Only the cat lags behind.

## Decisions
- **An effect inside KWin** (and an extension inside GNOME Shell): on Wayland no ordinary program may see or hide the pointer.
- **Rust core:** it runs on every system without a runtime, and a wrong index becomes a caught error instead of a crashed desktop.
  The core catches its own panics (`panic = "unwind"`, enforced when compiling), reports failure from then on, and the pointer comes back.
- **Pictures are drawn, not stored:** any size, scale and colour stays sharp, and there are no picture files.
- **Motion is a function of time**, solved exactly. It does not depend on how often it is asked, and tests can let an hour pass in milliseconds.
- **Changes are handled later:** KWin sends signals in the middle of a change, so `queueUpdate()` waits until it is through.
- **Two crashes within a minute of loading** and the effect refuses to load, or a mistake could lock the user out of the desktop.

## Rules
- The effect runs inside the compositor. A crash or a blocked main thread takes the whole desktop with it:
  no blocking calls (exceptions: the settings and the crash mark are tiny files, the cursor theme is read when an X11 program first needs it),
  no exceptions escaping, no unchecked pointers, no work while nothing changes.
- The real pointer must come back whenever the cat is not drawn: unload, toggle off, screen locked,
  pointer locked by a game, fullscreen window (setting), or an app that blanks its own cursor.
- `hideCursor`/`showCursor` are counted by KWin: every hide needs exactly one show.
- The artwork is original. The default look is a sticker: a flat dark cat with a light rim and amber eyes, drawn from our own rig.
  Never trace, copy or import the artwork of others.
- Text on the screen is in Traditional Chinese (Taiwan), the README in both languages. Code and comments are in English.
- No sounds. The effect has no second thread: everything happens in answer to an input, a signal of the system or a timer.
- Comments say why, not what. No dead code, no unused options.

// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! What all platforms have in common: input goes in, pictures come out. A platform reports what happens, then calls
//! update(), shows what it is told to, and calls update() again after the time it gets back or after the next input.
use crate::config::Config;
use catcore::art::{self, Palette};
use catcore::behavior::{Axis, Behavior, Settings};
use catcore::gallery::{Gallery, Key};
use catcore::geom::{P2, p2};
use std::time::Instant;

/// The screen under the pointer. Positions are in the platform's own units: pixels on Windows and X11, points on macOS.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    /// Units per logical pixel: 1.25 for "125%" on Windows, always 1 on macOS.
    pub scale: f64,
    /// Picture pixels per unit: 2 on a Retina display, 1 on Windows and X11.
    pub density: f64,
}

/// A square picture. Pixels are premultiplied 0xAARRGGBB; x and y are the top left corner in the platform's units.
pub struct Picture<'a> {
    pub pixels: &'a [u32],
    pub size: usize,
    pub x: f64,
    pub y: f64,
    /// False if only the position differs from the last picture of this layer.
    pub changed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer { Cat, Dot }

/// What the system would show as pointer at the moment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    #[default] Arrow,
    /// An hourglass, alone or beside an arrow.
    Busy,
    /// Text beam, hand, resize arrows and so on: tells the user something, so it stays visible.
    Special,
    /// The program under the pointer has hidden it.
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pause { SwitchedOff, Locked, Fullscreen, Captured }

/// Implemented by each platform. Nothing here may block for long.
pub trait Desktop {
    /// Shows, moves or (None) hides one of the two pictures. The dot belongs above the cat.
    fn show(&mut self, layer: Layer, picture: Option<Picture>);
    /// Hides the arrow and the hourglass, or brings them back. `specials` tells whether other shapes stay visible.
    /// Called only when something changes.
    fn hide_pointer(&mut self, hide: bool, specials: bool);
}

pub struct App {
    config: Config,
    palette: Palette,
    behavior: Behavior,
    gallery: Gallery,
    started: Instant,

    pointer: P2,                  // in units
    screen: Screen,
    base: (P2, P2),               // the same spot in units and in logical pixels
    shape: Shape,
    busy: bool,
    pauses: Vec<Pause>,

    active: bool,
    hidden: Option<(bool, bool)>, // last hide_pointer()
    shown: Option<(Key, usize)>,  // with the size in pixels
    dot: Option<(usize, u32)>,    // size and colour of the picture in dot_pixels
    dot_pixels: Vec<u32>,
    dot_visible: bool,
}

impl App {
    pub fn new(config: Config) -> App {
        let mut app = App {
            palette: config.colors(), config: Config::default(), behavior: Behavior::default(), gallery: Gallery::default(),
            started: Instant::now(), pointer: p2(0.0, 0.0), screen: Screen { scale: 1.0, density: 1.0 }, base: (p2(0.0, 0.0), p2(0.0, 0.0)),
            shape: Shape::Arrow, busy: false, pauses: Vec::new(), active: false, hidden: None, shown: None, dot: None, dot_pixels: Vec::new(),
            dot_visible: false,
        };
        app.configure(config);
        app
    }
    pub fn config(&self) -> &Config { &self.config }

    pub fn configure(&mut self, config: Config) {
        self.palette = config.colors();
        self.shown = None;
        self.behavior.set_settings(Settings {
            size: config.size as i32, sleep_after_ms: config.sleep_after as i32 * 1000, clicks: config.clicks, scroll: config.scroll,
            shake: config.shake, purr: config.purr, volume: config.volume, busy: config.busy,
        });
        self.config = config;
    }

    /// Logical pixels are continuous over screens with different scales, or the cat would have to cross a gap at the border.
    fn logical(&self, at: P2) -> P2 { self.base.1 + (at - self.base.0) * (1.0 / self.screen.scale) }
    fn units(&self, at: P2) -> P2 { self.base.0 + (at - self.base.1) * self.screen.scale }

    /// `warp`: moved by a program, not by hand.
    pub fn pointer_moved(&mut self, x: f64, y: f64, screen: Screen, warp: bool) {
        let at = p2(x, y);
        if screen.scale != self.screen.scale {
            self.base = (at, self.logical(at));
        }
        self.screen = screen;
        self.pointer = at;
        let now = self.now();
        self.behavior.pointer_moved(self.logical(at), warp, now);
    }
    /// button: 1 left, 2 right, 4 middle, others above
    pub fn button(&mut self, button: u32, pressed: bool) {
        let now = self.now();
        if pressed { self.behavior.button_pressed(button, now) } else { self.behavior.button_released(button, now) }
    }
    /// One notch of a wheel is about 15; the sign only has to be consistent for each axis.
    pub fn scrolled(&mut self, axis: Axis, delta: f64) {
        let now = self.now();
        self.behavior.scrolled(axis, delta, now);
    }
    /// The volume of the system has just been changed: 0..1, 0 also if it is muted.
    pub fn volume_changed(&mut self, fraction: f64) {
        let now = self.now();
        self.behavior.volume_changed(fraction, now);
    }
    pub fn set_shape(&mut self, shape: Shape) { self.shape = shape; }
    /// For platforms that announce starting programs.
    #[cfg_attr(any(windows, target_os = "macos"), allow(dead_code))]
    pub fn set_busy(&mut self, busy: bool) { self.busy = busy; }
    /// Several reasons can hold at the same time.
    pub fn pause(&mut self, reason: Pause, on: bool) {
        self.pauses.retain(|&r| r != reason);
        if on {
            self.pauses.push(reason);
        }
    }
    pub fn paused(&self, reason: Pause) -> bool { self.pauses.contains(&reason) }

    fn now(&self) -> i64 { self.started.elapsed().as_millis() as i64 }

    /// Milliseconds until the next call; None if nothing changes before the next input.
    pub fn update(&mut self, desktop: &mut dyn Desktop) -> Option<u32> {
        let now = self.now();
        let paused = self.pauses.iter().any(|&p| p != Pause::Fullscreen || self.config.pause_in_fullscreen);
        let active = !paused && self.shape != Shape::Hidden;
        if active != self.active {
            self.active = active;
            if active {
                self.behavior.reset(self.logical(self.pointer), now);
            } else {
                desktop.show(Layer::Cat, None);
                desktop.show(Layer::Dot, None);
                self.shown = None;
                self.dot_visible = false;
            }
        }
        // While a program hides its pointer, the hiding goes on: nothing would be visible either way.
        let hidden = (!paused && self.config.hide_pointer, self.config.show_shapes);
        if self.hidden.unwrap_or((false, true)) != hidden {
            desktop.hide_pointer(hidden.0, hidden.1);
        }
        self.hidden = Some(hidden);
        self.behavior.set_busy(self.busy || self.shape == Shape::Busy, now);
        if !active {
            return None;
        }

        let out = self.behavior.advance(now);
        let Screen { scale, density } = self.screen;
        let size = (f64::from(self.config.size) * scale * density).round().max(1.0) as usize;
        let key = Key::of(&out.picture);
        let changed = self.shown.replace((key, size)) != Some((key, size));
        // Position and anchor are rounded separately to whole pixels, or the cat would jitter against the dot.
        let corner = move |centre: P2, offset: P2| {
            let pixel = centre * density;
            ((pixel.x.round() - offset.x.round()) / density, (pixel.y.round() - offset.y.round()) / density)
        };
        let (x, y) = corner(self.units(out.position), out.anchor * (size as f64 / 96.0));
        desktop.show(Layer::Cat, Some(Picture { pixels: self.gallery.picture(key, &self.palette, size), size, x, y, changed }));

        let special = self.shape == Shape::Special && (self.config.show_shapes || !self.config.hide_pointer);
        let visible = self.config.show_dot && !special;
        if visible {
            let size = (f64::from(self.config.dot_size) * scale * density).round().max(1.0) as usize | 1;   // odd: it has a middle pixel
            let look = (size, self.config.dot_color);
            let changed = self.dot != Some(look) || !self.dot_visible;
            if self.dot != Some(look) {
                self.dot_pixels = art::render_dot(size, look.1).pixels;
                self.dot = Some(look);
            }
            let half = (size / 2) as f64;
            let (x, y) = corner(self.pointer, p2(half, half));
            desktop.show(Layer::Dot, Some(Picture { pixels: &self.dot_pixels, size, x, y, changed }));
        } else if self.dot_visible {
            desktop.show(Layer::Dot, None);
        }
        self.dot_visible = visible;
        out.next_tick_ms.map(|ms| ms.max(1) as u32)
    }

    /// Before the program ends, however it ends.
    pub fn shut_down(&mut self, desktop: &mut dyn Desktop) {
        self.pause(Pause::SwitchedOff, true);
        self.update(desktop);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake { cat: Option<(f64, f64, usize)>, dot: Option<(f64, f64, usize)>, hidden: Vec<(bool, bool)>, uploads: usize }
    impl Desktop for Fake {
        fn show(&mut self, layer: Layer, picture: Option<Picture>) {
            if let Some(p) = &picture {
                assert_eq!(p.pixels.len(), p.size * p.size);
                self.uploads += usize::from(p.changed);
            }
            let place = picture.map(|p| (p.x, p.y, p.size));
            match layer { Layer::Cat => self.cat = place, Layer::Dot => self.dot = place }
        }
        fn hide_pointer(&mut self, hide: bool, specials: bool) { self.hidden.push((hide, specials)); }
    }
    const PLAIN: Screen = Screen { scale: 1.0, density: 1.0 };

    fn start(screen: Screen) -> (App, Fake) {
        let (mut app, mut fake) = (App::new(Config::default()), Fake::default());
        app.pointer_moved(500.0, 400.0, screen, true);
        app.update(&mut fake);
        (app, fake)
    }

    #[test]
    fn dot_is_centred_on_the_pointer() {
        let (_, fake) = start(PLAIN);
        assert_eq!(fake.dot, Some((496.0, 396.0, 9)));
        let (x, y, size) = start(Screen { scale: 1.5, density: 1.0 }).1.dot.unwrap();
        assert_eq!((x + (size / 2) as f64, y + (size / 2) as f64), (500.0, 400.0));
        assert_eq!(start(Screen { scale: 1.0, density: 2.0 }).1.dot.unwrap().2, 19);
        assert_eq!(start(Screen { scale: 1.0, density: 2.0 }).1.cat.unwrap().2, 144);
    }

    #[test]
    fn pointer_comes_back_for_every_reason() {
        let (mut app, mut fake) = start(PLAIN);
        assert_eq!(fake.hidden, [(true, true)]);
        for reason in [Pause::SwitchedOff, Pause::Locked, Pause::Fullscreen, Pause::Captured] {
            app.pause(reason, true);
            assert_eq!(app.update(&mut fake), None);
            assert_eq!((fake.cat, fake.dot, *fake.hidden.last().unwrap()), (None, None, (false, true)));
            app.pause(reason, false);
            app.update(&mut fake);
            assert!(fake.cat.is_some() && fake.dot.is_some() && fake.hidden.last().unwrap().0);
        }
        app.pause(Pause::Locked, true);
        app.pause(Pause::Fullscreen, true);
        app.pause(Pause::Locked, false);
        app.update(&mut fake);
        assert!(fake.cat.is_none(), "one of two reasons still holds");
        app.pause(Pause::Fullscreen, false);
        app.shut_down(&mut fake);
        assert_eq!(fake.hidden.last(), Some(&(false, true)));
    }

    #[test]
    fn special_shapes_replace_the_dot() {
        let (mut app, mut fake) = start(PLAIN);
        app.set_shape(Shape::Special);
        app.update(&mut fake);
        assert!(fake.dot.is_none() && fake.cat.is_some());
        app.set_shape(Shape::Hidden);
        app.update(&mut fake);
        assert!(fake.cat.is_none());
        app.set_shape(Shape::Arrow);
        app.update(&mut fake);
        assert!(fake.dot.is_some() && fake.cat.is_some());
    }

    #[test]
    fn crossing_to_a_screen_with_another_scale_is_no_jump() {
        let (mut app, mut fake) = start(PLAIN);
        let before = app.logical(app.pointer);
        app.pointer_moved(501.0, 400.0, Screen { scale: 2.0, density: 1.0 }, false);
        app.update(&mut fake);
        assert!((app.logical(app.pointer) - before).length() <= 1.0);
        assert_eq!(app.units(app.logical(app.pointer)), app.pointer);
    }

    #[test]
    fn unchanged_pictures_are_not_sent_again() {
        let (mut app, mut fake) = start(PLAIN);
        let before = fake.uploads;
        for _ in 0..50 {
            app.update(&mut fake);
        }
        assert!(fake.uploads <= before + 1);
    }
}

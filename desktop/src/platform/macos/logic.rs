// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Decisions without any system call, so that they can be tested on every computer.
//! Positions are points with the origin at the top left corner of the first screen, as in Core Graphics.
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area { pub x: f64, pub y: f64, pub w: f64, pub h: f64 }

impl Area {
    pub fn right(&self) -> f64 { self.x + self.w }
    pub fn bottom(&self) -> f64 { self.y + self.h }
    /// Between Core Graphics and AppKit, which counts from the bottom of the first screen upwards. Works both ways.
    pub fn flipped(self, first_screen_height: f64) -> Area { Area { y: first_screen_height - self.bottom(), ..self } }
    fn distance(&self, (x, y): (f64, f64)) -> f64 { (x - x.clamp(self.x, self.right())).hypot(y - y.clamp(self.y, self.bottom())) }
    fn common(&self, other: &Area) -> f64 {
        let length = |a: f64, b: f64, c: f64, d: f64| (b.min(d) - a.max(c)).max(0.0);
        length(self.x, self.right(), other.x, other.right()) * length(self.y, self.bottom(), other.y, other.bottom())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Display {
    pub area: Area,
    /// Height of the strip beside the camera, which fullscreen windows usually leave free.
    pub notch: f64,
    /// Pixels per point.
    pub density: f64,
}

/// The pointer can be exactly on the outer edge, which belongs to no screen; then the nearest one counts.
pub fn display_at(displays: &[Display], at: (f64, f64)) -> Option<&Display> {
    displays.iter().min_by(|a, b| a.area.distance(at).total_cmp(&b.area.distance(at)))
}

/// A game holds the pointer in place while the hand moves on. The system has no message for that.
#[derive(Default)]
pub struct Held { at: (f64, f64), events: u32, travel: f64 }

impl Held {
    /// After every movement: where the pointer is and how far the hand has moved it. True while the pointer is held.
    pub fn moved(&mut self, at: (f64, f64), delta: (f64, f64), screen: &Area) -> bool {
        // At the edge of a screen the pointer stops as well.
        let edge = at.0 < screen.x + 2.0 || at.1 < screen.y + 2.0 || at.0 > screen.right() - 2.0 || at.1 > screen.bottom() - 2.0;
        if edge || (at.0 - self.at.0).hypot(at.1 - self.at.1) >= 1.0 {
            *self = Held { at, ..Held::default() };
        } else if delta != (0.0, 0.0) {
            self.events += 1;
            self.travel += delta.0.abs() + delta.1.abs();
        }
        self.events >= 8 && self.travel >= 60.0
    }
}

/// Hides and shows the pointer. The window server counts the hides of a program and needs as many shows. But it
/// - shows the pointer again, without changing the count, when another program comes to the front and in Mission Control;
///   then only a show and another hide help;
/// - always shows it over the Dock, where it refuses both requests, and may count the hides nevertheless.
///
/// One show too many does nothing, not even if another program hides the pointer. One too few would leave the user without
/// a pointer, perhaps only after leaving the Dock, and nothing proves that a show was accepted. So this remembers how many
/// hides may be counted, sends as many shows, and repeats them whenever the pointer is missing and should not be. Shows
/// sent while it was missing have probably worked, so the number is halved each time.
#[derive(Default)]
pub struct Hiding { hidden: bool, counted: u32 }

impl Hiding {
    const LAG: Duration = Duration::from_millis(50);      // until the window server reports a change
    const RETRY: Duration = Duration::from_millis(200);   // over the Dock it would be asked again and again

    /// How many shows, and whether a hide after them, to send now. `visible` is what the window server reports, if it
    /// does; `since` is the time after the last requests.
    pub fn next(&mut self, hide: bool, visible: Option<bool>, since: Duration) -> Option<(u32, bool)> {
        let late = since >= Hiding::LAG;
        let shows = match (hide, self.hidden) {
            (true, false) if late => 0,
            (true, true) if visible == Some(true) && since >= Hiding::RETRY => 1,
            (false, true) => self.counted,
            (false, false) if late && visible == Some(false) && self.counted > 0 => self.counted,
            _ => return None,
        };
        self.hidden = hide;
        if hide {
            self.counted += 1;
        } else if visible != Some(true) {
            self.counted = (self.counted / 2).max(1);
        }
        Some((shows, hide))
    }
}

pub struct Window { pub number: i64, pub layer: i64, pub owner: i32, pub area: Area }

/// Of our own windows: kCGAssistiveTechHighWindowLevel. Menus, dragged things, other programs that show something above
/// everything (1000), and the tools of the system for screenshots (1499) are below.
pub const LEVEL: i64 = 1500;

/// The system puts its questions for a password or a permission above all windows of programs, whatever their level says.
/// There the user would see neither the cat nor the pointer. `windows` are those above ours; if ours are away because of
/// such a question already, all windows, and `known` is its number. A window that lies above ours in spite of a lower level
/// can only come from the system. Those with a higher one show something around the pointer, and those as large as the
/// screen are only decoration.
pub fn question(windows: &[Window], known: Option<i64>, display: &Display, at: (f64, f64)) -> Option<i64> {
    let screen = &display.area;
    windows.iter().find(|w| {
        let everywhere = w.area.w >= screen.w && w.area.h >= screen.h;
        w.layer < LEVEL && known.is_none_or(|number| number == w.number) && !everywhere && w.area.distance(at) == 0.0
    }).map(|w| w.number)
}

const MENU_BAR_LAYER: i64 = 24;   // kCGMainMenuWindowLevel

/// Whether a fullscreen window is on top of this screen. `windows` are those of other programs, from front to back.
pub fn is_fullscreen(windows: &[Window], display: &Display, front_program: i32) -> bool {
    let screen = &display.area;
    let near = |a: f64, b: f64| (a - b).abs() <= 1.0;
    let as_wide = |a: &Area| near(a.x, screen.x) && near(a.w, screen.w);
    let covers = |a: &Area| as_wide(a) && near(a.bottom(), screen.bottom()) && a.y <= screen.y + display.notch + 1.0;
    // Beside a notch the menu bar is as high as the notch: a maximized window without Dock is as large as a fullscreen one.
    let menu_bar = || windows.iter().any(|w| w.layer == MENU_BAR_LAYER && as_wide(&w.area) && near(w.area.y, screen.y));
    windows.iter().find_map(|w| match w.layer {
        // Small ones, such as a video in a corner or the toolbar of the fullscreen window itself, decide nothing.
        0 if w.area.common(screen) * 2.0 >= screen.w * screen.h => Some(covers(&w.area) && (near(w.area.y, screen.y) || !menu_bar())),
        // Some games lie above everything. Other programs up there are only decoration, like this one.
        1.. if w.owner == front_program && covers(&w.area) => Some(true),
        _ => None,
    }).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MACBOOK: Display = Display { area: Area { x: 0.0, y: 0.0, w: 1512.0, h: 982.0 }, notch: 38.0, density: 2.0 };
    const SECOND: Display = Display { area: Area { x: 1512.0, y: -98.0, w: 1920.0, h: 1080.0 }, notch: 0.0, density: 1.0 };
    const GAME: i32 = 7;

    fn window(layer: i64, x: f64, y: f64, w: f64, h: f64) -> Window { Window { number: 1, layer, owner: GAME, area: Area { x, y, w, h } } }

    #[test]
    fn flips_between_the_two_origins() {
        // A second screen that is higher: AppKit has its lower left corner at (1512, 0).
        let appkit = Area { x: 1512.0, y: 0.0, w: 1920.0, h: 1080.0 };
        assert_eq!(appkit.flipped(982.0), SECOND.area);
        assert_eq!(SECOND.area.flipped(982.0), appkit);
    }

    #[test]
    fn finds_the_screen() {
        let displays = [MACBOOK, SECOND];
        assert_eq!(display_at(&displays, (10.0, 10.0)), Some(&MACBOOK));
        assert_eq!(display_at(&displays, (1512.5, -90.0)), Some(&SECOND));
        assert_eq!(display_at(&displays, (200.0, 982.0)), Some(&MACBOOK));
        assert_eq!(display_at(&displays, (3432.0, 982.0)), Some(&SECOND));
        assert_eq!(display_at(&[], (0.0, 0.0)), None);
    }

    #[test]
    fn notices_a_held_pointer_and_its_release() {
        let mut held = Held::default();
        let at = (700.0, 500.0);
        assert!(!(0..8).any(|_| held.moved(at, (12.0, 3.0), &MACBOOK.area)), "too early to tell; the first one only tells the place");
        assert!((0..5).all(|_| held.moved(at, (12.0, 3.0), &MACBOOK.area)));
        assert!(!held.moved((703.0, 500.0), (3.0, 0.0), &MACBOOK.area));
    }

    #[test]
    fn slow_hands_and_edges_are_not_held() {
        let mut held = Held::default();
        assert!(!(0..400).any(|i| held.moved((700.0 + f64::from(i) * 0.1, 500.0), (1.0, 0.0), &MACBOOK.area)));
        assert!(!(0..400).any(|_| held.moved((0.0, 500.0), (-20.0, 0.0), &MACBOOK.area)));
        assert!(!(0..400).any(|_| held.moved((700.0, 981.5), (0.0, 20.0), &MACBOOK.area)));
        assert!(!(0..400).any(|_| held.moved((700.0, 500.0), (0.0, 0.0), &MACBOOK.area)));
    }

    /// Behaves as other projects have measured it. `counts`: whether hides that are refused over the Dock are counted.
    struct Server { hides: u32, visible: bool, reported: bool, since: u64, dock: bool, counts: bool }
    impl Server {
        fn input(&mut self, hiding: &mut Hiding, hide: bool, ms: u64) {
            self.since += ms;
            if ms >= 50 {
                self.reported = self.visible;
            }
            let Some((shows, hides)) = hiding.next(hide, Some(self.reported), Duration::from_millis(self.since)) else { return };
            self.since = 0;
            if self.dock {
                self.hides += u32::from(hides && self.counts);
                return;
            }
            for _ in 0..shows {
                self.hides = self.hides.saturating_sub(1);
                self.visible = self.hides == 0;
            }
            if hides {
                self.hides += 1;
                self.visible = false;
            }
        }
    }

    #[test]
    fn the_pointer_always_comes_back() {
        let mut random = 1u32;
        let mut next = |below: u32| {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (random >> 8) % below
        };
        for round in 0..20_000 {
            let mut server = Server { hides: 0, visible: true, reported: true, since: 0, dock: false, counts: round % 2 == 0 };
            let (mut hiding, mut hide) = (Hiding::default(), true);
            for _ in 0..next(200) {
                match next(12) {
                    0 => (server.dock, server.visible) = (true, true),
                    1 => (server.dock, server.visible) = (false, server.hides == 0),
                    2 => server.visible = true,   // another program came to the front
                    3 => hide = !hide,
                    _ => server.input(&mut hiding, hide, [8, 60, 250][next(3) as usize]),
                }
            }
            (server.dock, server.visible) = (false, server.hides == 0);
            for wish in [false, true, false] {
                (0..12).for_each(|_| server.input(&mut hiding, wish, 60));
                assert_eq!(server.visible, !wish, "round {round}");
            }
            assert_eq!(server.hides, 0);
        }
    }

    #[test]
    fn asks_no_more_than_necessary() {
        let (mut hiding, long, short) = (Hiding::default(), Duration::from_secs(9), Duration::from_millis(8));
        assert_eq!(hiding.next(false, Some(false), long), None, "hidden by another program");
        assert_eq!(hiding.next(true, Some(true), long), Some((0, true)));
        assert_eq!(hiding.next(true, Some(true), short), None, "the report is still the old one");
        assert_eq!(hiding.next(true, Some(false), long), None);
        assert_eq!(hiding.next(true, Some(true), long), Some((1, true)), "came back by itself");
        assert_eq!(hiding.next(false, Some(false), short), Some((2, false)), "at once");
        assert_eq!(hiding.next(false, Some(true), long), None);
        assert_eq!(hiding.next(false, Some(false), short), None);
        assert!((0..9).all(|_| hiding.next(false, Some(false), long) == Some((1, false))), "missing: better one too many");
        let mut hiding = Hiding::default();
        assert_eq!(hiding.next(true, None, long), Some((0, true)), "without any report");
        assert_eq!(hiding.next(true, None, long), None);
        assert_eq!(hiding.next(false, None, long), Some((1, false)));
        assert_eq!(hiding.next(false, None, long), None);
    }

    #[test]
    fn recognizes_fullscreen_windows() {
        let menu_bar = || window(24, 0.0, 0.0, 1512.0, 38.0);
        let maximized = || window(0, 0.0, 38.0, 1512.0, 944.0);
        assert!(!is_fullscreen(&[], &MACBOOK, GAME));
        assert!(is_fullscreen(&[window(0, 0.0, 0.0, 1512.0, 982.0)], &MACBOOK, GAME));
        assert!(is_fullscreen(&[window(0, 0.0, 0.0, 1512.0, 982.0), menu_bar()], &MACBOOK, GAME));
        assert!(is_fullscreen(&[maximized()], &MACBOOK, GAME), "fullscreen beside the notch");
        assert!(!is_fullscreen(&[menu_bar(), maximized()], &MACBOOK, GAME));
        assert!(is_fullscreen(&[window(0, 1512.0, -98.0, 1920.0, 1080.0)], &SECOND, 1));
        assert!(!is_fullscreen(&[window(0, 1512.0, -98.0, 1920.0, 1080.0)], &MACBOOK, 1), "on the other screen");
        assert!(!is_fullscreen(&[window(0, 1512.0, -74.0, 1920.0, 1056.0)], &SECOND, 1), "only maximized");
    }

    #[test]
    fn steps_aside_for_questions_of_the_system() {
        let (question_at, inside) = (|number| Window { number, ..window(8, 600.0, 300.0, 300.0, 200.0) }, (700.0, 400.0));
        assert_eq!(question(&[question_at(5)], None, &MACBOOK, inside), Some(5));
        assert_eq!(question(&[question_at(5)], None, &MACBOOK, (100.0, 400.0)), None, "beside it");
        assert_eq!(question(&[question_at(4), question_at(5)], Some(5), &MACBOOK, inside), Some(5));
        assert_eq!(question(&[question_at(4)], Some(5), &MACBOOK, inside), None, "answered");
        assert_eq!(question(&[window(1000, 600.0, 300.0, 300.0, 200.0)], None, &MACBOOK, inside), Some(1));
        assert_eq!(question(&[window(1500, 650.0, 350.0, 100.0, 100.0)], None, &MACBOOK, inside), None, "a ring around the pointer");
        assert_eq!(question(&[window(LEVEL, 650.0, 350.0, 100.0, 100.0)], None, &MACBOOK, inside), None, "another one");
        assert_eq!(question(&[window(26, 0.0, 0.0, 1512.0, 982.0)], None, &MACBOOK, inside), None, "a decoration");
    }

    #[test]
    fn other_windows_matter_only_if_they_hide_it() {
        let film = || window(0, 0.0, 0.0, 1512.0, 982.0);
        assert!(is_fullscreen(&[window(0, 0.0, 0.0, 1512.0, 60.0), film()], &MACBOOK, GAME), "its own toolbar");
        assert!(!is_fullscreen(&[window(0, 10.0, 40.0, 1400.0, 900.0), film()], &MACBOOK, GAME), "covered");
        assert!(is_fullscreen(&[window(2000, 0.0, 0.0, 1512.0, 982.0)], &MACBOOK, GAME), "a game above everything");
        assert!(!is_fullscreen(&[window(2000, 0.0, 0.0, 1512.0, 982.0)], &MACBOOK, 1), "a transparent decoration");
        assert!(!is_fullscreen(&[window(-20, 0.0, 0.0, 1512.0, 982.0)], &MACBOOK, GAME), "the desktop");
    }
}

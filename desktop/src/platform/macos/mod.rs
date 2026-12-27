// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! macOS 13 and newer: a program without Dock icon that sits in the menu bar. Everything happens on the main thread.
//! It needs no permission: moving, clicking and scrolling may be watched by every program, only keys may not.
//!
//! THE POINTER ALWAYS COMES BACK: hiding it ends with this process (see pointer.rs). A panic ends the process, and
//! every piece of work has a time limit after which the system does.
mod logic;
mod page;
mod panel;
mod pointer;
mod text;
mod watch;
#[path = "../../../windows/icon.rs"]
#[allow(dead_code)]   // the part for .ico files
mod icon;

use super::Result;
use crate::app::{App, Desktop, Layer, Pause, Picture, Screen};
use crate::config::Config;
use block2::RcBlock;
use catcore::art::{Style, builtin_palette};
use catcore::behavior::{Axis, LEFT, RIGHT};
use logic::{Area, Display, Held};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_core_foundation::CGSize;
use objc2_core_graphics::CGImageAlphaInfo;
use objc2_foundation::*;
use objc2_service_management::{SMAppService, SMAppServiceStatus};
pub use page::{complain, open_page};
use panel::Panel;
use pointer::Pointer;
use std::cell::RefCell;
use std::fs::{self, File, TryLockError};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::{Child, Command};
use std::ptr::NonNull;
use std::time::{Duration, Instant, SystemTime};
use text::text;

const FRAME: Duration = Duration::from_millis(8);          // nothing is shown more often: 120 times a second
const SETTLE: Duration = Duration::from_millis(300);       // so long after an input the program under the pointer may change its shape
const LAUNCH: Duration = Duration::from_secs(15);          // no program is waited for any longer
const NOTCH: f64 = 15.0;                                   // of a wheel, in the units of the core
const STUCK: u32 = 5;                                      // seconds

/// A second start tells the first one to show the cat.
const WAKE: &str = "catandmouse.wake";

/// Four reasons for which nobody sees the cat, with their ends. The first four names are not documented, but have been
/// the same for many versions.
fn away() -> [[&'static NSString; 2]; 4] {
    // SAFETY: constants of the system.
    unsafe {[
        [ns_string!("com.apple.screenIsLocked"), ns_string!("com.apple.screenIsUnlocked")],
        [ns_string!("com.apple.screensaver.didstart"), ns_string!("com.apple.screensaver.didstop")],
        [NSWorkspaceScreensDidSleepNotification, NSWorkspaceScreensDidWakeNotification],
        [NSWorkspaceSessionDidResignActiveNotification, NSWorkspaceSessionDidBecomeActiveNotification],
    ]}
}

struct State {
    app: App,
    stage: Stage,
    handler: Retained<Handler>,
    status: Retained<NSStatusItem>,
    timer: Retained<NSTimer>,
    monitors: Vec<Retained<AnyObject>>,
    displays: Vec<Display>,
    pointer: (f64, f64),
    held: Held,
    /// A game holds the pointer.
    captured: bool,
    /// The number of the window with a question of the system that lies above the cat, and when to look for one again.
    question: Option<i64>,
    ask_at: Instant,
    buttons: u32,
    drawn: Instant,
    touched: Instant,
    /// How often to look for fullscreen windows in the next time, and when.
    looks: u32,
    look_at: Instant,
    /// One bit per reason of away().
    away: u32,
    launching: Option<Instant>,
    menu_open: bool,
    read_at: Instant,
    written: Option<SystemTime>,
    settings: Option<Child>,
}

thread_local! {
    /// Never dropped: at the end of the process AppKit may already be gone.
    static STATE: RefCell<Option<&'static mut State>> = const { RefCell::new(None) };
}

unsafe extern "C" {
    fn alarm(seconds: u32) -> u32;
}

/// Everything goes through here. If the work gets stuck, the system ends the process, and the pointer is back.
fn with(work: impl FnOnce(&mut State)) {
    // SAFETY: only sets a timer whose signal ends the process, as nobody handles it.
    unsafe { alarm(STUCK) };
    let done = catch_unwind(AssertUnwindSafe(|| autoreleasepool(|_| STATE.with(|state| {
        // Borrowed already if AppKit calls back in the middle of a call. That call shows the present state in any case.
        if let Ok(mut state) = state.try_borrow_mut() && let Some(state) = state.as_deref_mut() {
            work(state);
        }
    }))));
    if done.is_err() {
        std::process::abort();   // AppKit might catch the panic and go on, with a hidden pointer and no cat
    }
    // SAFETY: as above.
    unsafe { alarm(0) };
}

define_class!(
    // SAFETY: NSObject may be subclassed freely, and there is no Drop.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    struct Handler;

    // SAFETY: no requirements.
    unsafe impl NSObjectProtocol for Handler {}

    // SAFETY: the signatures are the documented ones.
    unsafe impl NSApplicationDelegate for Handler {
        #[unsafe(method(applicationWillTerminate:))]
        fn will_terminate(&self, _: &NSNotification) {
            with(|state| {
                state.app.shut_down(&mut state.stage);
                // Every change is saved already. And while it is open, the system would not start the cat again but show it.
                if let Some(page) = &mut state.settings {
                    let _ = page.kill();
                }
            });
        }
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn reopened(&self, _: &NSApplication, _: bool) -> bool {
            with(|state| state.switch(true));
            false
        }
    }

    // SAFETY: the signatures are the documented ones.
    unsafe impl NSMenuDelegate for Handler {
        #[unsafe(method(menuWillOpen:))]
        fn menu_will_open(&self, menu: &NSMenu) {
            // SAFETY: called on the main thread.
            let status = unsafe { SMAppService::mainAppService().status() };
            let state = match status {
                SMAppServiceStatus::Enabled => NSControlStateValueOn,
                SMAppServiceStatus::RequiresApproval => NSControlStateValueMixed,
                _ => NSControlStateValueOff,
            };
            if let Some(item) = menu.itemAtIndex(AUTOSTART) {
                item.setState(state);
            }
            with(|state| {
                state.menu_open = true;
                state.release();   // an open menu keeps its events for itself
                state.soon();
            });
        }
        #[unsafe(method(menuDidClose:))]
        fn menu_did_close(&self, _: &NSMenu) { with(|state| state.menu_open = false) }
    }

    // SAFETY: all of them take one object, as actions, timers and notifications do.
    impl Handler {
        #[unsafe(method(openSettings:))]
        fn open_settings(&self, _: Option<&AnyObject>) {
            let mut opened = true;
            with(|state| opened = state.open_settings());
            if !opened {   // for example because the program has been moved since it was started
                complain(text().no_settings);   // waits for the user, so not inside with()
            }
        }
        #[unsafe(method(pause:))]
        fn pause(&self, _: Option<&AnyObject>) { with(|state| state.switch(state.app.paused(Pause::SwitchedOff))) }
        #[unsafe(method(autostart:))]
        fn autostart(&self, _: Option<&AnyObject>) { autostart() }   // may show a message, so not inside with()
        #[unsafe(method(tick:))]
        fn tick(&self, _: &NSTimer) { with(State::refresh) }
        #[unsafe(method(notified:))]
        fn notified(&self, notification: &NSNotification) { with(|state| state.notified(&notification.name())) }
    }
);

const PAUSE: NSInteger = 1;      // places in the menu
const AUTOSTART: NSInteger = 2;

pub fn special(_: &[String]) -> Result { Err("unknown argument (known: --settings, --version)".into()) }

/// Err if a cat is running. It lets go of the lock however it ends. If the disk knows no locks, two cats are the smaller evil.
fn only_one() -> std::result::Result<Option<File>, ()> {
    let file = Config::directory().and_then(|folder| File::create(folder.join("running.lock")).ok());
    if file.as_ref().is_some_and(|file| matches!(file.try_lock(), Err(TryLockError::WouldBlock))) { Err(()) } else { Ok(file) }
}

pub fn run() -> Result {
    let mtm = MainThreadMarker::new().ok_or("not on the main thread")?;
    let folder = Config::directory().ok_or("HOME is not set")?;
    fs::create_dir_all(&folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let alone = only_one();
    if alone.is_err() {
        // SAFETY: there is no dictionary that could have the wrong types.
        unsafe { NSDistributedNotificationCenter::defaultCenter().postNotificationName_object_userInfo_deliverImmediately(ns_string!(WAKE), None, None, true) };
        return Ok(());
    }

    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    // SAFETY: NSObject's init has this signature.
    let handler: Retained<Handler> = unsafe { msg_send![Handler::alloc(mtm), init] };
    app.setDelegate(Some(ProtocolObject::from_ref(&*handler)));   // weak: the state keeps it
    let never = 1e9;
    // SAFETY: tick: takes the timer. The common modes include open menus and messages.
    let timer = unsafe {
        let timer = NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(never, &handler, sel!(tick:), None, true);
        NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
        timer
    };
    observe(&handler);
    // Otherwise the system may slow down the timers of a program that nobody seems to use. The computer may still sleep.
    let _awake = NSProcessInfo::processInfo().beginActivityWithOptions_reason(NSActivityOptions::UserInitiatedAllowingIdleSystemSleep, ns_string!("draws the pointer"));

    let now = Instant::now();
    let state = State {
        app: App::new(Config::load()),
        stage: Stage { cat: Panel::new(0, mtm), dot: Panel::new(1, mtm), pointer: Pointer::new(), height: 0.0, density: 1.0 },
        status: status_item(&handler, mtm), handler, timer, monitors: Vec::new(), displays: Vec::new(),
        pointer: (f64::NAN, f64::NAN), held: Held::default(), captured: false, question: None, ask_at: now, buttons: 0, drawn: now, touched: now, looks: 0, look_at: now, away: 0, launching: None,
        menu_open: false, read_at: now, written: written(), settings: None,
    };
    STATE.set(Some(Box::leak(Box::new(state))));
    with(|state| {
        state.measure();
        state.listen(true);
        state.look_soon();
        state.refresh();
    });
    watch::watch_volume(|level| with(|state| {
        state.app.volume_changed(level);
        state.soon();
    }));
    app.run();   // ends the process itself
    Ok(())
}

fn status_item(handler: &Handler, mtm: MainThreadMarker) -> Retained<NSStatusItem> {
    let (item, text, menu) = (NSStatusBar::systemStatusBar().statusItemWithLength(NSSquareStatusItemLength), text(), NSMenu::new(mtm));
    let entries = [(text.settings, sel!(openSettings:)), (text.pause, sel!(pause:)), (text.autostart, sel!(autostart:)), (text.quit, sel!(terminate:))];
    for (title, action) in entries {
        let entry = page::menu_item(title, Some(action), "", mtm);
        if action != sel!(terminate:) {   // that one is for the application
            // SAFETY: the handler has these methods.
            unsafe { entry.setTarget(Some(handler)) };
        }
        menu.addItem(&entry);
    }
    menu.setDelegate(Some(ProtocolObject::from_ref(handler)));
    item.setMenu(Some(&menu));
    if let Some(button) = item.button(mtm) {
        let size = 36;   // twice the points, for Retina displays
        let face = icon::face(size, &builtin_palette(1, Style::Sticker), 255);
        if let Some(image) = panel::image(&face, size, CGImageAlphaInfo::First) {
            button.setImage(Some(&NSImage::initWithCGImage_size(NSImage::alloc(), &image, CGSize::new(18.0, 18.0))));
        }
        button.setToolTip(Some(&NSString::from_str(text.name)));
    }
    item
}

/// Lets the handler hear of everything that State::notified() knows.
fn observe(handler: &Handler) {
    let (notified, workspace, distributed) = (sel!(notified:), NSWorkspace::sharedWorkspace().notificationCenter(), NSDistributedNotificationCenter::defaultCenter());
    let [locked, saver, asleep, left] = away();
    // SAFETY: notified: takes the notification; the names are constants of the system.
    unsafe {
        for name in [asleep, left].into_iter().flatten().chain([
            NSWorkspaceDidActivateApplicationNotification, NSWorkspaceActiveSpaceDidChangeNotification, NSWorkspaceWillLaunchApplicationNotification,
            NSWorkspaceDidLaunchApplicationNotification,
        ]) {
            workspace.addObserver_selector_name_object(handler, notified, Some(name), None);
        }
        NSNotificationCenter::defaultCenter().addObserver_selector_name_object(handler, notified, Some(NSApplicationDidChangeScreenParametersNotification), None);
        for name in [locked, saver].into_iter().flatten().chain([ns_string!(WAKE)]) {
            // At once, or AppKit would keep it back until this program becomes the active one, which never happens.
            distributed.addObserver_selector_name_object_suspensionBehavior(handler, notified, Some(name), None, NSNotificationSuspensionBehavior::DeliverImmediately);
        }
    }
}

fn autostart() {
    // SAFETY: called on the main thread.
    let (result, needs_approval) = unsafe {
        let service = SMAppService::mainAppService();
        let on = service.status() == SMAppServiceStatus::Enabled;
        let result = if on { service.unregisterAndReturnError() } else { service.registerAndReturnError() };
        (result, service.status() == SMAppServiceStatus::RequiresApproval)
    };
    if needs_approval {   // the user has switched it off there, and only there it can be switched on again
        // SAFETY: as above.
        unsafe { SMAppService::openSystemSettingsLoginItems() };
    } else if let Err(error) = result {
        complain(&format!("{}\n\n{}", text().no_autostart, error.localizedDescription()));
    }
}

fn written() -> Option<SystemTime> { fs::metadata(Config::file()?).ok()?.modified().ok() }

impl State {
    /// Global monitors see the events of other programs, local ones those of this program.
    fn listen(&mut self, on: bool) {
        for monitor in self.monitors.drain(..) {
            // SAFETY: it comes from the calls below.
            unsafe { NSEvent::removeMonitor(&monitor) };
        }
        if on {
            let mask = NSEventMask::MouseMoved | NSEventMask::LeftMouseDragged | NSEventMask::RightMouseDragged | NSEventMask::OtherMouseDragged
                | NSEventMask::LeftMouseDown | NSEventMask::LeftMouseUp | NSEventMask::RightMouseDown | NSEventMask::RightMouseUp
                | NSEventMask::OtherMouseDown | NSEventMask::OtherMouseUp | NSEventMask::ScrollWheel;
            // SAFETY: AppKit passes a valid event.
            let seen = |event: NonNull<NSEvent>| with(|state| state.input(unsafe { event.as_ref() }));
            let global = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &RcBlock::new(seen));
            // SAFETY: the event is passed on as it came.
            let local = unsafe {
                NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &RcBlock::new(move |event: NonNull<NSEvent>| {
                    seen(event);
                    event.as_ptr()
                }))
            };
            self.monitors.extend(global.into_iter().chain(local));
        }
    }

    fn input(&mut self, event: &NSEvent) {
        self.touched = Instant::now();
        self.follow();
        let other = || 1 << event.buttonNumber().clamp(2, 30);   // 2 is the middle one: the bits of the core
        match event.r#type() {
            NSEventType::LeftMouseDown => self.button(LEFT, true),
            NSEventType::LeftMouseUp => self.button(LEFT, false),
            NSEventType::RightMouseDown => self.button(RIGHT, true),
            NSEventType::RightMouseUp => self.button(RIGHT, false),
            NSEventType::OtherMouseDown => self.button(other(), true),
            NSEventType::OtherMouseUp => self.button(other(), false),
            NSEventType::ScrollWheel => {
                let unit = if event.hasPreciseScrollingDeltas() { 1.0 } else { NOTCH };
                // Positive moves the page down or to the right, which is scrolling back.
                self.app.scrolled(Axis::Vertical, -event.scrollingDeltaY() * unit);
                self.app.scrolled(Axis::Horizontal, -event.scrollingDeltaX() * unit);
            }
            kind => {
                if kind == NSEventType::MouseMoved {   // that is, without a button, whatever went unseen
                    self.release();
                }
                if let Some(display) = logic::display_at(&self.displays, self.pointer) {
                    self.captured = self.held.moved(self.pointer, (event.deltaX(), event.deltaY()), &display.area);
                }
            }
        }
        self.soon();
    }

    fn button(&mut self, button: u32, pressed: bool) {
        self.buttons = if pressed { self.buttons | button } else { self.buttons & !button };
        self.app.button(button, pressed);
    }
    fn release(&mut self) {
        while self.buttons != 0 {
            self.button(1 << self.buttons.trailing_zeros(), false);
        }
    }

    fn notified(&mut self, name: &NSString) {
        // SAFETY: constants of the system.
        let (activated, space, launches, launched) = unsafe {(
            NSWorkspaceDidActivateApplicationNotification, NSWorkspaceActiveSpaceDidChangeNotification, NSWorkspaceWillLaunchApplicationNotification,
            NSWorkspaceDidLaunchApplicationNotification,
        )};
        let away = away();
        if let Some(bit) = away.iter().position(|names| names.contains(&name)) {
            self.away = match (bit, name == away[bit][0]) {
                (0, false) => 0,   // whoever unlocks the screen is there, whatever message was lost
                (_, false) => self.away & !(1 << bit),
                (_, true) => self.away | 1 << bit,
            };
            self.app.pause(Pause::Locked, self.away != 0);
            self.look_soon();
        } else if name == launches {
            self.launching = Some(Instant::now() + LAUNCH);
        } else if name == launched {
            self.launching = None;
        } else if name == ns_string!(WAKE) {
            self.switch(true);
        } else if name == activated || name == space {
            self.look_soon();
        } else {
            self.measure();
        }
        self.soon();
    }

    /// Reads the positions of the screens.
    fn measure(&mut self) {
        let screens = NSScreen::screens(self.handler.mtm());
        self.stage.height = screens.firstObject().map_or(0.0, |first| first.frame().size.height);   // the one at (0, 0)
        self.displays = screens.iter().map(|screen| {
            let frame = screen.frame();
            let area = Area { x: frame.origin.x, y: frame.origin.y, w: frame.size.width, h: frame.size.height };
            Display { area: area.flipped(self.stage.height), notch: screen.safeAreaInsets().top, density: screen.backingScaleFactor() }
        }).collect();
        self.pointer.0 = f64::NAN;   // the same place may now be on another screen
        self.look_soon();
    }

    /// Tells the app where the pointer is now.
    fn follow(&mut self) {
        let at = NSEvent::mouseLocation();
        let at = (at.x, self.stage.height - at.y);
        if at != self.pointer && let Some(display) = logic::display_at(&self.displays, at) {
            self.pointer = at;
            self.stage.density = display.density;
            self.app.pointer_moved(at.0, at.1, Screen { scale: 1.0, density: display.density }, false);
        }
    }

    /// The windows are still moving when the message comes, so this looks more than once: at fullscreen windows, and
    /// whether the pointer is as it should be.
    fn look_soon(&mut self) {
        (self.looks, self.look_at) = (4, Instant::now() + Duration::from_millis(60));
    }

    /// Some programs fill the screen without any message, so moving the mouse is another occasion, but a rare one.
    fn look_for_fullscreen(&mut self) {
        let now = Instant::now();
        if now < self.look_at || (self.looks == 0 && self.touched.elapsed() > SETTLE) {
            return;
        }
        self.looks = self.looks.saturating_sub(1);
        self.look_at = now + Duration::from_millis(if self.looks > 0 { 400 } else { 2000 });
        let front = NSWorkspace::sharedWorkspace().frontmostApplication().map_or(0, |program| program.processIdentifier());
        let fullscreen = self.app.config().pause_in_fullscreen
            && logic::display_at(&self.displays, self.pointer).is_some_and(|display| logic::is_fullscreen(&watch::windows(None), display, front));
        self.app.pause(Pause::Fullscreen, fullscreen);
    }

    /// It may appear under a pointer that rests, but then the hand has to come before anything can be clicked.
    fn look_for_question(&mut self) {
        let now = Instant::now();
        if now >= self.ask_at && (self.question.is_some() || self.looks > 0 || self.touched.elapsed() <= SETTLE) {
            self.ask_at = now + Duration::from_millis(100);
            let own = self.stage.cat.number();
            self.question = logic::display_at(&self.displays, self.pointer).filter(|_| own.is_some() || self.question.is_some())
                .and_then(|display| logic::question(&watch::windows(own), self.question.filter(|_| own.is_none()), display, self.pointer))
                .filter(|&question| own.is_none_or(|own| watch::is_above(question, own)));
        }
        self.app.pause(Pause::Captured, self.captured || self.question.is_some());
    }

    /// The settings page writes the file while the mouse is used, or at least touched.
    fn read_settings(&mut self) {
        if self.read_at.elapsed() < Duration::from_millis(200) {
            return;
        }
        self.read_at = Instant::now();
        let written = written();
        if written != self.written {
            self.written = written;
            self.app.configure(Config::load());
            self.look_soon();
        }
    }

    /// Shows the present state, but not more often than a screen can.
    fn soon(&mut self) {
        let since = self.drawn.elapsed();
        if since >= FRAME { self.refresh() } else { self.wake_in(Some(FRAME - since)) }
    }

    fn wake_in(&self, wait: Option<Duration>) {
        // The timer allows the system to join it with others, if it is not in a hurry.
        self.timer.setTolerance(wait.filter(|wait| *wait >= Duration::from_millis(100)).map_or(0.0, |wait| wait.as_secs_f64() / 10.0));
        self.timer.setFireDate(&wait.map_or_else(NSDate::distantFuture, |wait| NSDate::dateWithTimeIntervalSinceNow(wait.as_secs_f64())));
    }

    fn refresh(&mut self) {
        self.drawn = Instant::now();
        self.follow();
        self.read_settings();
        self.look_for_fullscreen();
        self.look_for_question();
        self.app.set_shape(self.stage.pointer.shape());
        self.app.set_busy(self.launching.is_some());
        let mut wait = self.app.update(&mut self.stage).map(|ms| Duration::from_millis(ms.into()));
        self.stage.pointer.apply();

        let mut at_most = |limit: Duration| wait = Some(wait.map_or(limit, |wait| wait.min(limit)));
        let until = |time: Instant| time.saturating_duration_since(Instant::now()) + Duration::from_millis(1);
        if self.looks == 0 && (self.app.paused(Pause::SwitchedOff) || self.away != 0) {
            return self.wake_in(None);   // but not before it is certain that the pointer is back
        }
        if self.touched.elapsed() < SETTLE {
            at_most(Duration::from_millis(60));
        }
        if self.looks > 0 {
            at_most(until(self.look_at));
        }
        if self.question.is_some() {   // nothing tells when it has been answered
            at_most(Duration::from_millis(200));
        }
        if self.menu_open {   // there are no events to wait for
            at_most(FRAME * 2);
        }
        if let Some(limit) = self.launching {
            if Instant::now() >= limit {
                self.launching = None;
            }
            at_most(until(limit).max(FRAME));
        }
        self.wake_in(wait);
    }

    /// The entry in the menu, or a second start of the program.
    fn switch(&mut self, on: bool) {
        self.app.pause(Pause::SwitchedOff, !on);
        self.away = 0;   // whoever does this is there
        self.app.pause(Pause::Locked, false);
        self.listen(on);
        let mtm = self.handler.mtm();
        if let Some(item) = self.status.menu(mtm).and_then(|menu| menu.itemAtIndex(PAUSE)) {
            item.setState(if on { NSControlStateValueOff } else { NSControlStateValueOn });
        }
        if let Some(button) = self.status.button(mtm) {
            button.setAppearsDisabled(!on);
        }
        self.look_soon();
        self.refresh();
    }

    fn open_settings(&mut self) -> bool {
        // An old window may be in the Dock or on another desktop, and only a new process is sure to come to the front.
        if let Some(mut page) = self.settings.take() {
            let _ = page.kill().and_then(|()| page.wait());   // every change is saved already
        }
        self.settings = std::env::current_exe().and_then(|program| Command::new(program).arg("--settings").spawn()).inspect_err(|error| eprintln!("catandmouse: {error}")).ok();
        self.settings.is_some()
    }
}

struct Stage { cat: Panel, dot: Panel, pointer: Pointer, height: f64, density: f64 }

impl Desktop for Stage {
    fn show(&mut self, layer: Layer, picture: Option<Picture>) {
        let panel = match layer { Layer::Cat => &mut self.cat, Layer::Dot => &mut self.dot };
        panel.show(picture, self.density, self.height);
    }
    fn hide_pointer(&mut self, hide: bool, specials: bool) { self.pointer.wish(hide, specials) }
}

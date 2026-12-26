// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! X11. The cat and the dot are two small windows that let every click through. The real pointer is hidden with XFixes:
//! the server shows it again by itself as soon as the connection of this program ends, for whatever reason. Nothing else
//! keeps the pointer away, so there is nothing to repair after a crash.
mod cursor;
mod dbus;
mod launch;
mod stage;
mod text;
mod tray;
mod volume;

use super::Result;
use crate::app::{App, Pause, Screen, Shape};
use crate::config::Config;
use catcore::art::{self, FrameSpec};
use catcore::behavior::{self, Axis};
use catcore::raster::Scratch;
use catcore::{Facing, Pose};
use cursor::Cursors;
use launch::Launches;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fs::inotify;
use stage::Stage;
use std::ffi::{c_int, c_long};
use std::fs::{self, File};
use std::io::{IsTerminal, Read};
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};
use text::text;
use tray::{Tray, Wish};
use volume::Volume;
use x11rb::connection::Connection;
use x11rb::errors::{ConnectionError, ReplyError};
use x11rb::protocol::Event;
use x11rb::protocol::composite::ConnectionExt as _;
use x11rb::protocol::randr::{self, ConnectionExt as _};
use x11rb::protocol::shape::{ConnectionExt as _, SK};
use x11rb::protocol::xfixes::{self, ConnectionExt as _};
use x11rb::protocol::xinput::{self, ConnectionExt as _, XIEventMask};
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;

x11rb::atom_manager! {
    pub Atoms: AtomsCookie {
        CATANDMOUSE_COMMAND,
        UTF8_STRING,
        _NET_ACTIVE_WINDOW,
        _NET_STARTUP_INFO,
        _NET_STARTUP_INFO_BEGIN,
        _NET_SUPPORTING_WM_CHECK,
        _NET_WM_NAME,
        _NET_WM_STATE,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DND,
        _XSETTINGS_SETTINGS,
    }
}

/// Nothing is drawn more often than this. Fast mice report far more positions than any screen can show.
const MOVE_INTERVAL: Duration = Duration::from_millis(7);
/// Without the cat it only matters whether the pointer is on another monitor. A game needs the processor more.
const PAUSED_INTERVAL: Duration = Duration::from_millis(50);
/// Another program may insist on being on top as well. That quarrel must not keep the processor busy.
const RAISE_INTERVAL: Duration = Duration::from_millis(50);
/// How soon the pointer turns into a cat after GNOME's first overview.
const PROBE_INTERVAL: Duration = Duration::from_millis(500);
const SHELL_START: Duration = Duration::from_secs(3);
/// Work that takes this long never ends.
const HANG_SECONDS: c_long = 10;

/// Pictures from which the icon for the panel is cut out. Without the empty space around the cat they are 16, 22, 24,
/// 32 and 48 pixels wide. Panels choose one, and not all of them are good at making it smaller.
const ICON_SIZES: [usize; 5] = [20, 29, 32, 42, 63];

/// What one start of the program tells the running one.
#[derive(Clone, Copy, PartialEq)]
#[repr(u32)]
enum Request { Show = 0, Toggle = 1, Quit = 2 }

pub fn run() -> Result { start(false) }

pub fn special(arguments: &[String]) -> Result {
    match arguments.first().map(String::as_str) {
        Some("--autostart") => start(true),
        Some("--toggle") => tell(Request::Toggle),
        Some("--quit") => tell(Request::Quit),
        _ => Err(text().usage.into()),
    }
}

pub fn open_page(url: &str) -> Result {
    launch(Command::new("xdg-open").arg(url));
    Ok(())
}

/// Starting from a menu leaves no terminal to read this on.
pub fn complain(message: &str) {
    eprintln!("catandmouse: {message}");
    if !std::io::stderr().is_terminal() && tray::notify(message).is_ok() {
        std::thread::sleep(Duration::from_secs(5));   // some desktops remove a notice together with its sender
    }
}

fn launch(command: &mut Command) {
    if let Ok(mut child) = command.spawn() {
        let _ = std::thread::Builder::new().stack_size(64 << 10).spawn(move || child.wait());   // or it would stay as a zombie
    }
}

fn program() -> PathBuf {
    let path = std::env::current_exe().unwrap_or_else(|_| "catandmouse".into());
    match path.to_str().and_then(|path| path.strip_suffix(" (deleted)")) {   // after an update
        Some(new) => new.into(),
        None => path,
    }
}

fn autostart_file() -> Option<PathBuf> { Some(Config::directory()?.parent()?.join("autostart/catandmouse.desktop")) }

fn autostarts() -> bool { autostart_file().is_some_and(|file| file.exists()) }
fn set_autostart(on: bool) {
    let Some(file) = autostart_file() else { return };
    let _ = if on {
        let entry = include_str!("../../../linux/autostart.desktop").replace("Exec=catandmouse", &format!("Exec=\"{}\"", program().display()));
        file.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::write(file, entry))
    } else {
        fs::remove_file(file)
    };
}

fn connect() -> std::result::Result<(RustConnection, usize), String> {
    let wayland = || {
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        let other = if desktop.contains("KDE") { text().wayland_kde } else if desktop.contains("GNOME") { text().wayland_gnome } else { text().wayland_other };
        format!("{}\n{other}", text().wayland)
    };
    let set = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    let (conn, number) = RustConnection::connect(None).map_err(|_| if set("WAYLAND_DISPLAY") { wayland() } else { text().no_display.into() })?;
    // Programs on Wayland get an X server as well, but it only knows about its own windows. Since version 23.1 it tells what it
    // is with an extension, before that with the name of its screens.
    let extension = conn.query_extension(b"XWAYLAND").ok().and_then(|cookie| cookie.reply().ok()).is_some_and(|reply| reply.present);
    let screen = || {
        let monitors = conn.randr_get_monitors(conn.setup().roots[number].root, true).ok()?.reply().ok()?.monitors;
        conn.get_atom_name(monitors.first()?.name).ok()?.reply().ok()
    };
    let xwayland = extension || screen().is_some_and(|reply| reply.name.starts_with(b"XWAYLAND"));
    if xwayland { Err(wayland()) } else { Ok((conn, number)) }
}

/// The running program holds this selection, so there can only be one per screen, and the others find it.
fn selection(conn: &RustConnection, number: usize) -> std::result::Result<(Atom, Window), ReplyError> {
    let atom = conn.intern_atom(false, format!("CATANDMOUSE_S{number}").as_bytes())?.reply()?.atom;
    Ok((atom, conn.get_selection_owner(atom)?.reply()?.owner))
}

fn send(conn: &RustConnection, to: Window, request: Request) -> std::result::Result<(), ReplyError> {
    let command = conn.intern_atom(false, b"CATANDMOUSE_COMMAND")?.reply()?.atom;
    conn.send_event(false, to, EventMask::NO_EVENT, ClientMessageEvent::new(32, to, command, [request as u32, 0, 0, 0, 0]))?.check()
}

fn tell(request: Request) -> Result {
    let (conn, number) = connect()?;
    match selection(&conn, number) {
        Ok((_, owner)) if owner != x11rb::NONE => send(&conn, owner, request).map_err(|error| error.to_string()),
        _ => Err(text().not_running.into()),
    }
}

fn start(at_login: bool) -> Result {
    let (conn, number) = match connect() {
        Err(_) if at_login => return Ok(()),   // the same user may choose Wayland for one session and X11 for the next
        result => result?,
    };
    match Session::new(&conn, number) {
        Ok(Some(mut session)) => {
            // The end of the session ends the connection. That is no reason to complain.
            let _ = session.run();
            session.app.shut_down(&mut session.stage);
            let _ = conn.flush();
            Ok(())
        }
        Ok(None) => Ok(()),
        Err(error) => Err(format!("{}\n{error}", text().too_old)),
    }
}

/// Without this, an endless loop somewhere in the program would keep the pointer hidden. Every call allows ten more seconds
/// of processor time; then the signal ends the program, and the pointer is back. Waiting does not count.
fn end_if_hanging() {
    #[repr(C)]
    struct Time { seconds: c_long, microseconds: c_long }
    #[repr(C)]
    struct Timer { interval: Time, value: Time }
    unsafe extern "C" {
        fn setitimer(which: c_int, new: *const Timer, old: *mut Timer) -> c_int;
    }
    const PROF: c_int = 2;
    let once = Timer { interval: Time { seconds: 0, microseconds: 0 }, value: Time { seconds: HANG_SECONDS, microseconds: 0 } };
    // SAFETY: `once` is valid during the call, and the old value is not asked for.
    unsafe { setitimer(PROF, &once, std::ptr::null_mut()) };
}

/// 0xAARRGGBB without premultiplication.
fn plain(pixel: u32) -> u32 {
    let alpha = pixel >> 24;
    if alpha == 0 {
        return 0;
    }
    let part = |shift: u32| (((pixel >> shift & 255) * 255 + alpha / 2) / alpha).min(255) << shift;
    alpha << 24 | part(16) | part(8) | part(0)
}

/// Looks up a number in the settings that desktops keep for their programs (XSETTINGS).
fn desktop_setting(data: &[u8], wanted: &str) -> Option<u32> {
    let little = *data.first()? == 0;
    let number = |at: usize, size: usize| data.get(at..at + size).map(|bytes| bytes.iter().enumerate().fold(0, |sum, (i, &byte)| sum | u32::from(byte) << (8 * if little { i } else { size - 1 - i })));
    let mut at = 12;
    for _ in 0..number(8, 4)? {
        let (kind, length) = (data.get(at)?, number(at + 2, 2)? as usize);
        let name = data.get(at + 4..at + 4 + length)?;
        at += 8 + length.next_multiple_of(4);   // with the serial number of the last change
        match kind {
            0 if name == wanted.as_bytes() => return number(at, 4),
            0 => at += 4,
            1 => at += 4 + (number(at, 4)? as usize).next_multiple_of(4),
            _ => at += 8,
        }
    }
    None
}

/// A window that is gone gives None. That happens all the time and is no error, unlike a lost connection.
fn found<T>(reply: std::result::Result<T, ReplyError>) -> std::result::Result<Option<T>, ConnectionError> {
    match reply {
        Ok(reply) => Ok(Some(reply)),
        Err(ReplyError::X11Error(_)) => Ok(None),
        Err(ReplyError::ConnectionError(error)) => Err(error),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Area { x: i32, y: i32, width: i32, height: i32 }
impl Area {
    fn new(x: i16, y: i16, width: u16, height: u16) -> Area { Area { x: x.into(), y: y.into(), width: width.into(), height: height.into() } }
    fn contains(&self, other: &Area) -> bool {
        self.x <= other.x && self.y <= other.y && self.x + self.width >= other.x + other.width && self.y + self.height >= other.y + other.height
    }
}

/// What has to be looked at again before the next picture.
#[derive(Default)]
struct Look { anything: bool, pointer: bool, cursor: bool, active_window: bool, resources: bool, monitors: bool }

struct Session<'a> {
    conn: &'a RustConnection,
    root: Window,
    atoms: Atoms,
    selection: Atom,
    compositor: Atom,
    desktop_settings: Atom,
    app: App,
    stage: Stage<'a>,
    cursors: Cursors,
    tray: Option<Tray>,
    settings: Option<File>,       // reports changes in the folder of the settings
    launches: Launches,
    volume: Option<Volume>,       // nobody listens without the setting or without a sound server

    look: Look,
    buttons: Vec<u8>,             // what the user has assigned to each button
    pointer: Option<(i16, i16)>,
    by_hand: bool,                // since the last look at the pointer
    touch: bool,
    screen: Screen,
    theme: String,
    monitors: Vec<Area>,
    active_window: Window,
    fullscreen: Option<Area>,     // of the active window
    covers: Vec<Window>,          // lock screens and the like
    overlay: Window,              // of a window manager that is also the compositor and the panel
    shell_open: bool,             // its menus or something similar
    shell_probe: Option<Instant>,
    over_shell: bool,             // the pointer is above its panel
    left_held: bool,
    locked: bool,                 // according to D-Bus
    next: Option<Instant>,        // for the cat
    raise: Option<Instant>,
    new_menu: bool,               // or tooltip and so on, in a shell
    raised: Instant,
    quit: bool,
}

impl<'a> Session<'a> {
    /// None if the cat is running already.
    fn new(conn: &'a RustConnection, number: usize) -> std::result::Result<Option<Session<'a>>, Box<dyn std::error::Error>> {
        let (selection, owner) = selection(conn, number)?;
        if owner != x11rb::NONE {
            send(conn, owner, Request::Show)?;
            return Ok(None);
        }
        let screen = &conn.setup().roots[number];
        let root = screen.root;
        // The answers matter: the server only allows what the client says it knows.
        let xfixes = conn.xfixes_query_version(5, 0)?.reply()?;
        let xinput = conn.xinput_xi_query_version(2, 2)?.reply()?;
        if xfixes.major_version < 4 || (xinput.major_version, xinput.minor_version) < (2, 1) {   // 2.1: also hears what others have grabbed
            return Err("XFixes, XInput".into());
        }
        let atoms = Atoms::new(conn)?.reply()?;
        let compositor = conn.intern_atom(false, format!("_NET_WM_CM_S{number}").as_bytes())?.reply()?.atom;
        let desktop_settings = conn.intern_atom(false, format!("_XSETTINGS_S{number}").as_bytes())?.reply()?.atom;
        let stage = Stage::new(conn, screen, atoms, compositor)?;
        conn.set_selection_owner(stage.keeper, selection, x11rb::CURRENT_TIME)?;

        conn.xfixes_select_cursor_input(root, xfixes::CursorNotifyMask::DISPLAY_CURSOR)?;
        let all = xfixes::SelectionEventMask::SET_SELECTION_OWNER | xfixes::SelectionEventMask::SELECTION_WINDOW_DESTROY | xfixes::SelectionEventMask::SELECTION_CLIENT_CLOSE;
        conn.xfixes_select_selection_input(root, compositor, all)?;
        conn.xfixes_select_selection_input(root, desktop_settings, all)?;
        conn.randr_select_input(root, randr::NotifyMask::SCREEN_CHANGE)?;
        let raw = XIEventMask::RAW_MOTION | XIEventMask::RAW_BUTTON_PRESS | XIEventMask::RAW_BUTTON_RELEASE | XIEventMask::RAW_TOUCH_BEGIN;
        conn.xinput_xi_select_events(root, &[xinput::EventMask { deviceid: xinput::Device::ALL_MASTER.into(), mask: vec![raw] }])?.check()?;
        conn.change_window_attributes(root, &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE | EventMask::SUBSTRUCTURE_NOTIFY))?.check()?;

        let config = Config::load();
        let mut session = Session {
            conn, root, atoms, selection, compositor, desktop_settings, stage, app: App::new(config), cursors: Cursors::default(), settings: watch_settings(), launches: Launches::default(), volume: None,
            tray: Tray::start(autostarts()),
            look: Look { anything: true, pointer: true, cursor: true, active_window: true, resources: true, monitors: true },
            buttons: conn.get_pointer_mapping()?.reply()?.map, pointer: None, by_hand: false, touch: false, screen: Screen { scale: 1.0, density: 1.0 },
            theme: String::new(), monitors: Vec::new(), active_window: x11rb::NONE, fullscreen: None, covers: Vec::new(), overlay: x11rb::NONE,
            shell_open: false, shell_probe: None, over_shell: false, left_held: false, locked: false, next: None, raise: None, new_menu: false,
            raised: Instant::now(), quit: false,
        };
        session.configured();
        session.find_shell()?;
        Ok(Some(session))
    }

    /// Ends when the user wants it, or with an error when the connection is lost.
    fn run(&mut self) -> std::result::Result<(), ConnectionError> {
        let (mut drawn, mut checked) = (Instant::now(), Instant::now());
        end_if_hanging();
        while !self.quit {
            while let Some(event) = self.conn.poll_for_event()? {
                self.handle(event)?;
            }
            let now = Instant::now();
            if self.shell_probe.is_some_and(|probe| probe <= now) {
                self.find_shell()?;
            }
            if self.next.into_iter().chain(self.launches.until).any(|time| time <= now) {
                self.look.anything = true;
            }
            if self.look.anything {
                let interval = if self.stage.visible() { MOVE_INTERVAL } else { PAUSED_INTERVAL };
                let early = (drawn + interval).saturating_duration_since(now);
                if early.is_zero() {
                    self.update()?;
                    drawn = Instant::now();
                } else {
                    std::thread::sleep(early);
                }
                continue;   // events may have arrived meanwhile
            }
            if self.raise.is_some_and(|raise| raise <= now) {
                self.raise = None;
                self.raised = now;
                self.stage.raise(std::mem::take(&mut self.new_menu))?;
            }
            if self.stage.settled.is_some_and(|settled| settled <= now) {
                self.stage.paint_again()?;
            }
            self.conn.flush()?;
            self.wait([self.next, self.raise, self.stage.settled, self.shell_probe, self.launches.until, self.volume.as_ref().and_then(Volume::rest)].into_iter().flatten().min())?;
            if checked.elapsed() > Duration::from_secs(1) {
                checked = Instant::now();
                end_if_hanging();
            }
        }
        Ok(())
    }

    /// Sleeps until something happens.
    fn wait(&mut self, until: Option<Instant>) -> std::result::Result<(), ConnectionError> {
        let timeout = until.map(|until| {
            let left = until.saturating_duration_since(Instant::now());
            Timespec { tv_sec: left.as_secs() as i64, tv_nsec: left.subsec_nanos().into() }
        });
        let x = self.conn.stream().as_fd();
        let other = [self.settings.as_ref().map(AsFd::as_fd), self.tray.as_ref().map(|tray| tray.stream().as_fd()), self.volume.as_ref().and_then(Volume::stream).map(AsFd::as_fd)];
        let mut fds = vec![PollFd::from_borrowed_fd(x, PollFlags::IN)];
        fds.extend(other.iter().flatten().map(|&fd| PollFd::from_borrowed_fd(fd, PollFlags::IN)));
        if let Err(error) = poll(&mut fds, timeout.as_ref()) && error != rustix::io::Errno::INTR {
            return Err(std::io::Error::from(error).into());
        }
        let mut ready = fds.iter().skip(1).map(|fd| !fd.revents().is_empty());
        let [settings, tray, volume] = other.map(|fd| fd.is_some() && ready.next().unwrap_or(false));
        if settings {
            self.settings_changed();
        }
        if tray {
            self.tray_called();
        }
        if volume {
            self.volume_called();
        }
        Ok(())
    }

    fn handle(&mut self, event: Event) -> std::result::Result<(), ConnectionError> {
        match event {
            Event::XinputRawMotion(event) if !event.flags.contains(xinput::PointerEventFlags::POINTER_EMULATED) => {
                self.touch = false;
                self.by_hand = true;
                (self.look.anything, self.look.pointer) = (true, true);
            }
            Event::XinputRawButtonPress(event) => self.button(&event, true)?,
            Event::XinputRawButtonRelease(event) => self.button(&event, false)?,
            Event::XinputRawTouchBegin(_) => {
                self.touch = true;
                self.look.anything = true;
            }
            Event::XfixesCursorNotify(event) => {
                if self.cursors.is_new(event.cursor_serial, event.name != x11rb::NONE) {
                    (self.look.anything, self.look.cursor, self.look.pointer) = (true, true, true);
                }
            }
            Event::XfixesSelectionNotify(event) if event.selection == self.compositor => self.restart_stage()?,
            Event::XfixesSelectionNotify(_) => (self.look.anything, self.look.resources) = (true, true),
            Event::RandrScreenChangeNotify(_) => (self.look.anything, self.look.monitors, self.look.active_window) = (true, true, true),
            Event::PropertyNotify(event) => self.property_changed(&event),
            Event::ConfigureNotify(event) if event.event == self.active_window => {
                if self.fullscreen.is_some() {
                    (self.look.anything, self.look.active_window) = (true, true);
                }
            }
            // Some window managers do not say that no window is active any more.
            Event::MapNotify(MapNotifyEvent { event, .. }) | Event::UnmapNotify(UnmapNotifyEvent { event, .. }) | Event::DestroyNotify(DestroyNotifyEvent { event, .. })
                if event == self.active_window => (self.look.anything, self.look.active_window) = (true, true),
            Event::ConfigureNotify(event) if event.event == self.root && !self.stage.owns(event.window) => {
                if self.stage.owns(event.above_sibling) {
                    self.raise_soon();
                }
                if event.override_redirect && !self.covers.contains(&event.window) {
                    self.appeared(event.window, Area::new(event.x, event.y, event.width, event.height))?;
                }
            }
            Event::MapNotify(event) if event.event == self.root && !self.stage.owns(event.window) => {
                if event.override_redirect && let Some(place) = found(self.conn.get_geometry(event.window)?.reply())? {
                    self.appeared(event.window, Area::new(place.x, place.y, place.width, place.height))?;
                    self.new_menu = self.overlay != x11rb::NONE;
                }
                self.raise_soon();
            }
            Event::FocusIn(event) if event.mode == NotifyMode::GRAB => {
                // Shells also do it while a window is dragged. That does not cover the cat.
                self.shell_open = !self.left_held || self.over_shell;
                self.look.anything = true;
            }
            Event::FocusOut(event) if event.mode == NotifyMode::UNGRAB => {
                (self.shell_open, self.shell_probe) = (false, None);
                self.look.anything = true;
            }
            Event::UnmapNotify(event) => self.disappeared(event.window),
            Event::DestroyNotify(event) => self.disappeared(event.window),
            Event::MappingNotify(event) if event.request == Mapping::POINTER => self.buttons = found(self.conn.get_pointer_mapping()?.reply())?.map_or_else(Vec::new, |reply| reply.map),
            Event::SelectionClear(event) if event.selection == self.selection => self.quit = true,
            Event::ClientMessage(event) if event.format == 8 && [self.atoms._NET_STARTUP_INFO_BEGIN, self.atoms._NET_STARTUP_INFO].contains(&event.type_) => {
                self.look.anything |= self.launches.hear(event.window, event.type_ == self.atoms._NET_STARTUP_INFO_BEGIN, event.data.as_data8(), Instant::now());
            }
            Event::ClientMessage(event) if event.type_ == self.atoms.CATANDMOUSE_COMMAND && event.format == 32 => self.asked(event.data.as_data32()[0]),
            _ => {}
        }
        Ok(())
    }

    fn button(&mut self, event: &xinput::RawButtonPressEvent, pressed: bool) -> std::result::Result<(), ConnectionError> {
        if self.touch && event.flags.contains(xinput::PointerEventFlags::POINTER_EMULATED) {
            return Ok(());
        }
        self.touch = false;
        self.find_pointer()?;   // the click belongs to the place where it happened
        self.look.anything = true;
        const NOTCH: f64 = 15.0;
        let index = event.detail.wrapping_sub(1) as usize;
        match self.buttons.get(index).copied().map_or(event.detail, u32::from) {
            0 => {}
            1 => {
                self.left_held = pressed;
                self.app.button(behavior::LEFT, pressed);
            }
            2 => self.app.button(behavior::MIDDLE, pressed),
            3 => self.app.button(behavior::RIGHT, pressed),
            wheel @ 4..=7 => {
                if pressed {
                    self.app.scrolled(if wheel < 6 { Axis::Vertical } else { Axis::Horizontal }, if wheel % 2 == 0 { -NOTCH } else { NOTCH });
                }
            }
            other => self.app.button(1 << (other - 5).min(31), pressed),
        }
        Ok(())
    }

    fn property_changed(&mut self, event: &PropertyNotifyEvent) {
        if event.atom == self.atoms._XSETTINGS_SETTINGS {
            (self.look.anything, self.look.resources) = (true, true);
        } else if event.window == self.root {
            if event.atom == self.atoms._NET_ACTIVE_WINDOW {
                // Some window managers also move the pointer to the new window.
                (self.look.anything, self.look.active_window, self.look.pointer) = (true, true, true);
            } else if event.atom == u32::from(AtomEnum::RESOURCE_MANAGER) {
                (self.look.anything, self.look.resources) = (true, true);
            }
        } else if event.window == self.active_window && event.atom == self.atoms._NET_WM_STATE {
            (self.look.anything, self.look.active_window) = (true, true);
        }
    }

    /// Lock screens, screen savers, and old games put a window over everything that no window manager knows about. Tools that
    /// let the user choose a colour or a part of the screen do it as well; there the cat would be in the way.
    fn appeared(&mut self, window: Window, place: Area) -> std::result::Result<(), ConnectionError> {
        if !self.monitors.iter().any(|monitor| place.contains(monitor)) {
            return Ok(());
        }
        // Frames of window managers can be this large as well.
        if self.program(window) == self.program(self.window_in(self.root, self.atoms._NET_SUPPORTING_WM_CHECK)?) {
            return Ok(());
        }
        let Some(attributes) = found(self.conn.get_window_attributes(window)?.reply())? else { return Ok(()) };
        // Windows that let all input through only decorate the screen.
        let whole = Area { x: 0, y: 0, ..place };
        let input = found(self.conn.shape_get_rectangles(window, SK::INPUT)?.reply())?;
        let takes_input = input.is_none_or(|input| input.rectangles.iter().any(|r| Area::new(r.x, r.y, r.width, r.height).contains(&whole)));
        // Window managers keep a window like that below all others.
        let order = found(self.conn.query_tree(self.root)?.reply())?.map(|tree| tree.children).unwrap_or_default();
        let above = order.iter().position(|&w| w == window) > order.iter().position(|&w| self.stage.owns(w));
        if attributes.map_state == MapState::VIEWABLE && takes_input && above {
            self.covers.push(window);
            self.look.anything = true;
        }
        Ok(())
    }

    /// A number for the program that has made a window; 0 is the server itself.
    fn program(&self, window: Window) -> u32 { window & !self.conn.setup().resource_id_mask & 0x1fff_ffff }

    /// GNOME Shell and Cinnamon draw their overview, menus, dialogs and lock screen above all windows, so above the cat. It
    /// has to give the pointer back meanwhile. They take the keyboard at the same time, for the window on which they
    /// draw everything, and the server tells everybody who asks about that.
    fn find_shell(&mut self) -> std::result::Result<(), ConnectionError> {
        (self.overlay, self.shell_open, self.shell_probe) = (x11rb::NONE, false, None);
        let compositor = found(self.conn.get_selection_owner(self.compositor)?.reply())?.map_or(x11rb::NONE, |reply| reply.owner);
        let manager = self.window_in(self.root, self.atoms._NET_SUPPORTING_WM_CHECK)?;
        // Without a compositor, the request below would open a window over everything. Separate compositors have no menus.
        if compositor == x11rb::NONE || self.program(compositor) != self.program(manager) {
            return Ok(());
        }
        found(self.conn.composite_query_version(0, 4)?.reply())?;
        let Some(overlay) = found(self.conn.composite_get_overlay_window(self.root)?.reply())?.map(|reply| reply.overlay_win) else { return Ok(()) };
        let children = found(self.conn.query_tree(overlay)?.reply())?.map(|tree| tree.children).unwrap_or_default();
        self.conn.composite_release_overlay_window(self.root)?.ignore_error();
        for &window in &children {
            self.conn.change_window_attributes(window, &ChangeWindowAttributesAux::new().event_mask(EventMask::FOCUS_CHANGE))?.ignore_error();
        }
        if children.is_empty() {
            return Ok(());
        }
        self.overlay = overlay;
        // GNOME begins every session with its overview. Whether something like that is open already can be found out by asking
        // for the keyboard: a window that is not visible never gets it, but the server says whether somebody else has it.
        let grab = self.conn.grab_keyboard(false, self.stage.keeper, x11rb::CURRENT_TIME, GrabMode::ASYNC, GrabMode::ASYNC)?;
        self.shell_open = found(grab.reply())?.is_some_and(|reply| reply.status == GrabStatus::ALREADY_GRABBED);
        self.shell_probe = self.shell_open.then(|| Instant::now() + PROBE_INTERVAL);
        self.look.anything = true;
        Ok(())
    }

    fn disappeared(&mut self, window: Window) {
        if self.covers.contains(&window) {
            self.covers.retain(|&w| w != window);
            self.look.anything = true;
        }
    }

    fn raise_soon(&mut self) {
        self.raise = self.raise.or(Some(self.raised + RAISE_INTERVAL));
    }

    fn find_pointer(&mut self) -> std::result::Result<(), ConnectionError> {
        self.look.pointer = false;
        if let Some(pointer) = found(self.conn.query_pointer(self.root)?.reply())? {
            self.over_shell = pointer.child == self.overlay && self.overlay != x11rb::NONE;
            let at = (pointer.root_x, pointer.root_y);
            if self.pointer != Some(at) {
                self.app.pointer_moved(at.0.into(), at.1.into(), self.screen, !self.by_hand);
                self.pointer = Some(at);
            }
        }
        self.by_hand = false;
        Ok(())
    }

    fn property(&self, window: Window, name: impl Into<Atom>, kind: impl Into<Atom>) -> std::result::Result<Option<GetPropertyReply>, ConnectionError> {
        found(self.conn.get_property(false, window, name, kind, 0, 1 << 16)?.reply())
    }

    fn window_in(&self, window: Window, property: Atom) -> std::result::Result<Window, ConnectionError> {
        Ok(self.property(window, property, AtomEnum::WINDOW)?.and_then(|reply| reply.value32()?.next()).unwrap_or(x11rb::NONE))
    }

    fn update(&mut self) -> std::result::Result<(), ConnectionError> {
        let look = std::mem::take(&mut self.look);
        if look.resources {
            self.read_resources()?;
        }
        if look.monitors {
            let reply = found(self.conn.randr_get_monitors(self.root, true)?.reply())?;
            self.monitors = reply.map(|reply| reply.monitors.iter().map(|m| Area::new(m.x, m.y, m.width, m.height)).collect()).unwrap_or_default();
        }
        if look.active_window {
            self.find_active_window()?;
        }
        if look.cursor || look.resources {
            self.stage.shape = match found(self.conn.xfixes_get_cursor_image_and_name()?.reply())? {
                // An animation, whose pictures are still to come.
                Some(c) if c.cursor_serial == 0 => cursor::by_name(&String::from_utf8_lossy(&c.name)).unwrap_or(self.stage.shape),
                Some(c) => self.cursors.classify(&String::from_utf8_lossy(&c.name), c.width, c.height, &c.cursor_image, &self.theme),
                None => Shape::Hidden,
            };
            self.app.set_shape(self.stage.shape);
        }
        if look.pointer || look.resources {
            self.find_pointer()?;
        }
        self.app.set_busy(self.launches.wait(Instant::now()));
        let at = self.pointer.unwrap_or_default();
        self.app.pause(Pause::Locked, self.locked || !self.covers.is_empty());
        self.app.pause(Pause::Fullscreen, self.fullscreen.is_some_and(|area| area.contains(&Area::new(at.0, at.1, 1, 1))));
        self.app.pause(Pause::Captured, self.touch || self.shell_open);
        self.next = self.app.update(&mut self.stage).map(|ms| Instant::now() + Duration::from_millis(ms.into()));
        self.stage.set_pointer()
    }

    fn read_resources(&mut self) -> std::result::Result<(), ConnectionError> {
        let reply = self.property(self.root, AtomEnum::RESOURCE_MANAGER, AtomEnum::STRING)?;
        let resources = reply.map(|reply| String::from_utf8_lossy(&reply.value).into_owned()).unwrap_or_default();
        let resource = |name: &str| resources.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix(':')).map(str::trim).filter(|value| !value.is_empty());
        let variable = |name| std::env::var(name).ok().filter(|value| !value.is_empty());
        // Xfce tells its scale only to GTK programs, i3 and GNOME have it in the resolution of the fonts.
        let desktop = found(self.conn.get_selection_owner(self.desktop_settings)?.reply())?.map(|reply| reply.owner).filter(|&owner| owner != x11rb::NONE);
        let mut factor = 1;
        if let Some(window) = desktop {
            self.conn.change_window_attributes(window, &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE))?.ignore_error();
            let settings = self.property(window, self.atoms._XSETTINGS_SETTINGS, AtomEnum::ANY)?;
            factor = settings.and_then(|reply| desktop_setting(&reply.value, "Gdk/WindowScalingFactor")).unwrap_or(1);
        }
        let dpi: f64 = resource("Xft.dpi").and_then(|dpi| dpi.parse().ok()).unwrap_or(96.0);
        let gdk: f64 = variable("GDK_SCALE").and_then(|scale| scale.parse().ok()).unwrap_or(1.0);
        let scale = (dpi / 96.0).max(gdk).max(factor.into());
        self.screen.scale = if scale.is_finite() { scale.clamp(1.0, 4.0) } else { 1.0 };
        self.theme = variable("XCURSOR_THEME").or_else(|| resource("Xcursor.theme").map(str::to_owned)).unwrap_or_else(|| "default".into());
        self.pointer = None;   // so that the cat hears about the scale
        Ok(())
    }

    fn find_active_window(&mut self) -> std::result::Result<(), ConnectionError> {
        let window = self.window_in(self.root, self.atoms._NET_ACTIVE_WINDOW)?;
        let window = if self.stage.owns(window) || window == self.root { x11rb::NONE } else { window };
        let listen = |window, mask| self.conn.change_window_attributes(window, &ChangeWindowAttributesAux::new().event_mask(mask)).map(|cookie| cookie.ignore_error());
        if window != self.active_window {
            if self.active_window != x11rb::NONE {
                listen(self.active_window, EventMask::NO_EVENT)?;
            }
            if window != x11rb::NONE {
                listen(window, EventMask::PROPERTY_CHANGE | EventMask::STRUCTURE_NOTIFY)?;
            }
            self.active_window = window;
        }
        self.fullscreen = None;
        if window == x11rb::NONE {
            return Ok(());
        }
        let state = self.property(window, self.atoms._NET_WM_STATE, AtomEnum::ATOM)?;
        if state.is_some_and(|state| state.value32().is_some_and(|mut atoms| atoms.any(|atom| atom == self.atoms._NET_WM_STATE_FULLSCREEN))) {
            let (size, place, attributes) = (self.conn.get_geometry(window)?, self.conn.translate_coordinates(window, self.root, 0, 0)?, self.conn.get_window_attributes(window)?);
            if let (Some(size), Some(place), Some(attributes)) = (found(size.reply())?, found(place.reply())?, found(attributes.reply())?) {
                let visible = attributes.map_state == MapState::VIEWABLE;
                self.fullscreen = visible.then(|| Area::new(place.dst_x, place.dst_y, size.width, size.height));
            }
        }
        Ok(())
    }

    /// Withdraws the cat, so that everything is drawn anew afterwards.
    fn restart_stage(&mut self) -> std::result::Result<(), ConnectionError> {
        self.app.pause(Pause::Captured, true);
        self.app.update(&mut self.stage);
        self.look.anything = true;
        self.stage.restart()?;
        self.find_shell()?;
        self.shell_probe = Some(Instant::now() + SHELL_START);   // it may not have got that far
        Ok(())
    }

    /// The settings are new, or the program has just started.
    fn configured(&mut self) {
        let config = self.app.config();
        if let Some(tray) = &mut self.tray {
            let (palette, mut scratch) = (config.colors(), Scratch::default());
            let spec = FrameSpec { pose: Pose::Sit, frame: 0, facing: Facing::DownLeft, loudness: 0.0, tail: 0.0, spinner: None };
            tray.set_icon(&ICON_SIZES.map(|size| art::render(&spec, &palette, size, &mut scratch)));
        }
        if config.volume != self.volume.is_some() {
            self.watch_volume();
        }
        self.look.anything = true;
    }

    fn settings_changed(&mut self) {
        let _ = self.settings.as_ref().map(|mut watch| watch.read(&mut [0; 4096]));   // which file it was does not matter
        let config = Config::load();
        if config != *self.app.config() {
            self.app.configure(config);
            self.configured();
        }
    }

    fn tray_called(&mut self) {
        match self.tray.as_mut().map(Tray::receive) {
            Some(Ok(wishes)) => wishes.into_iter().for_each(|wish| match wish {
                Wish::Pause => self.toggle(),
                Wish::Settings => open_settings(),
                Wish::Quit => self.quit = true,
                Wish::Autostart => {
                    set_autostart(!autostarts());
                    self.update_menu();
                }
                Wish::Listen => self.watch_volume(),
                Wish::Locked(locked) => (self.locked, self.look.anything) = (locked, true),
            }),
            _ => (self.tray, self.locked, self.look.anything) = (None, false, true),
        }
    }

    fn toggle(&mut self) {
        self.app.pause(Pause::SwitchedOff, !self.app.paused(Pause::SwitchedOff));
        self.look.anything = true;
        self.update_menu();
    }
    fn update_menu(&mut self) {
        let paused = self.app.paused(Pause::SwitchedOff);
        if let Some(tray) = &mut self.tray {
            tray.set(paused, autostarts());
        }
    }

    fn asked(&mut self, request: u32) {
        if request == Request::Quit as u32 {
            self.quit = true;
        } else if request == Request::Toggle as u32 {
            self.toggle();
        } else {   // started a second time, probably from the menu: the user looks for the cat or its settings
            if self.app.paused(Pause::SwitchedOff) {
                self.toggle();
            }
            open_settings();
        }
    }

    fn watch_volume(&mut self) { self.volume = self.app.config().volume.then(Volume::watch).and_then(std::result::Result::ok); }
    fn volume_called(&mut self) {
        match self.volume.as_mut().map(Volume::receive) {
            Some(Ok(Some(volume))) => {
                self.app.volume_changed(volume);
                self.look.anything = true;
            }
            Some(Err(_)) => self.volume = None,   // until the tray hears of a new sound server
            _ => {}
        }
    }
}

fn open_settings() { launch(Command::new(program()).arg("--settings")); }

fn watch_settings() -> Option<File> {
    let folder = Config::directory()?;
    fs::create_dir_all(&folder).ok()?;
    let watch = inotify::init(inotify::CreateFlags::CLOEXEC | inotify::CreateFlags::NONBLOCK).ok()?;
    inotify::add_watch(&watch, folder, inotify::WatchFlags::CLOSE_WRITE | inotify::WatchFlags::MOVED_TO).ok()?;
    Some(watch.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_scale_of_the_desktop() {
        let mut data = vec![0, 0, 0, 0, 9, 0, 0, 0, 4, 0, 0, 0];   // little endian, serial 9, four settings
        for (kind, name, value) in [(1, "Gtk/FontName", &b"\x06\0\0\0Sans 9\0\0"[..]), (2, "Color", &[1; 8]), (0, "Xft/DPI", &[0, 128, 1, 0]), (0, "Gdk/WindowScalingFactor", &[2, 0, 0, 0])] {
            data.extend([kind, 0, name.len() as u8, 0]);
            data.extend(name.bytes());
            data.resize(data.len().next_multiple_of(4), 0);
            data.extend([0; 4]);
            data.extend(value);
        }
        assert_eq!(desktop_setting(&data, "Gdk/WindowScalingFactor"), Some(2));
        assert_eq!(desktop_setting(&data, "Xft/DPI"), Some(96 * 1024));
        assert_eq!(desktop_setting(&data, "nothing"), None);
        for length in 0..data.len() {
            assert_eq!(desktop_setting(&data[..length], "Gdk/WindowScalingFactor"), None);
        }
    }
}

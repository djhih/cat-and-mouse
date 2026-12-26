// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! The icon in the panel (StatusNotifierItem) with its menu (com.canonical.dbusmenu), notices, and the signals of lock
//! screens and sound servers. Panels without such icons, as in i3, leave the program menu and "catandmouse --settings,
//! --toggle, --quit".
use super::dbus::{Bus, CALL, Message, Reader, SIGNAL, V, any, dictionary};
use super::text::text;
use catcore::raster::Image;
use std::io;
use std::os::unix::net::UnixStream;

const DBUS: &str = "org.freedesktop.DBus";
const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const SOUND_SERVER: &str = "org.pulseaudio.Server";   // PipeWire calls itself that as well
const ITEM: &str = "org.kde.StatusNotifierItem";
const ITEM_PATH: &str = "/StatusNotifierItem";
const MENU: &str = "com.canonical.dbusmenu";
const MENU_PATH: &str = "/Menu";

pub enum Wish { Pause, Settings, Autostart, Quit, Locked(bool), Listen }

/// The entries of the menu. Their ids start at 1; 0 is the menu itself.
const PAUSE: i32 = 1;
const SETTINGS: i32 = 2;
const AUTOSTART: i32 = 3;
const LINE: i32 = 4;
const QUIT: i32 = 5;

/// What the panel shows.
struct Item {
    icons: Vec<(i32, Vec<u8>)>,   // side and pixels
    revision: u32,
    paused: bool,
    autostart: bool,
}

pub struct Tray { bus: Bus, name: String, item: Item }

impl Tray {
    /// None without a bus. Without a panel the program still learns about lock screens, and a panel may start later.
    pub fn start(autostart: bool) -> Option<Tray> {
        let mut bus = Bus::connect().ok()?;
        for rule in [
            "type='signal',member='ActiveChanged'".into(),
            format!("type='signal',sender='{DBUS}',member='NameOwnerChanged',arg0='{WATCHER}'"),
            format!("type='signal',sender='{DBUS}',member='NameOwnerChanged',arg0='{SOUND_SERVER}'"),
        ] {
            bus.call(DBUS, "/org/freedesktop/DBus", DBUS, "AddMatch", &[V::Text(&rule)]).ok()?;
        }
        Some(Tray { bus, name: String::new(), item: Item { icons: Vec::new(), revision: 1, paused: false, autostart } })
    }
    pub fn stream(&self) -> &UnixStream { self.bus.stream() }

    fn register(&mut self) -> io::Result<()> {
        self.bus.call(WATCHER, "/StatusNotifierWatcher", WATCHER, "RegisterStatusNotifierItem", &[V::Text(&self.name)])
    }

    pub fn set_icon(&mut self, pictures: &[Image]) {
        self.item.icons = pictures.iter().map(cut_out).collect();
        let _ = self.bus.signal(ITEM_PATH, ITEM, "NewIcon", &[]);
    }
    pub fn set(&mut self, paused: bool, autostart: bool) {
        let item = &mut self.item;
        if (paused, autostart) != (item.paused, item.autostart) {
            (item.paused, item.autostart) = (paused, autostart);
            item.revision += 1;
            let _ = self.bus.signal(MENU_PATH, MENU, "LayoutUpdated", &[V::Uint(item.revision), V::Int(0)]);
        }
    }

    /// An error means that the bus is gone.
    pub fn receive(&mut self) -> io::Result<Vec<Wish>> {
        let mut wishes = Vec::new();
        for message in self.bus.receive()? {
            match message.kind {
                CALL => match self.serve(&message, &mut wishes) {
                    Some(sent) => sent?,
                    None => self.bus.refuse(&message)?,
                },
                SIGNAL => self.notice(&message, &mut wishes)?,
                _ => {}
            }
        }
        Ok(wishes)
    }

    fn notice(&mut self, signal: &Message, wishes: &mut Vec<Wish>) -> io::Result<()> {
        let mut body = Reader::new(&signal.body);
        match &*signal.member {
            "NameAcquired" if self.name.is_empty() => {   // the first message of the bus tells who we are
                self.name = body.text().unwrap_or_default().into();
                self.register()?;
            }
            "NameOwnerChanged" => {   // a panel or a sound server has started or ended
                if let (Some(name), Some(_), Some(new)) = (body.text(), body.text(), body.text()) && !new.is_empty() {
                    if name == WATCHER { self.register()? } else { wishes.push(Wish::Listen) }
                }
            }
            // org.gnome.ScreenSaver, org.freedesktop.ScreenSaver, org.cinnamon.ScreenSaver, org.mate.ScreenSaver, ...
            "ActiveChanged" if signal.interface.ends_with(".ScreenSaver") => wishes.extend(body.uint().map(|active| Wish::Locked(active != 0))),
            _ => {}
        }
        Ok(())
    }

    fn chosen(id: i32, event: &str, wishes: &mut Vec<Wish>) {
        if event == "clicked" {
            wishes.extend(match id { PAUSE => Some(Wish::Pause), SETTINGS => Some(Wish::Settings), AUTOSTART => Some(Wish::Autostart), QUIT => Some(Wish::Quit), _ => None });
        }
    }

    /// Answers a call from the panel; None if it makes no sense.
    fn serve(&mut self, call: &Message, wishes: &mut Vec<Wish>) -> Option<io::Result<()>> {
        let mut body = Reader::new(&call.body);
        let known = |id: &i32| (0..=QUIT).contains(id);
        let answer = match (&*call.interface, &*call.member) {
            ("org.freedesktop.DBus.Properties", "Get") => vec![any(self.item.property(body.text()?, body.text()?)?)],
            ("org.freedesktop.DBus.Properties", "GetAll") => {
                let interface = body.text()?;
                let names = [
                    "Category", "Id", "Title", "Status", "WindowId", "IconName", "IconThemePath", "OverlayIconName", "AttentionIconName", "AttentionMovieName",
                    "IconPixmap", "ToolTip", "ItemIsMenu", "Menu", "Version", "TextDirection",
                ];
                vec![dictionary(names.into_iter().filter_map(|name| Some((name, self.item.property(interface, name)?))))]
            }
            ("org.freedesktop.DBus.Peer", "Ping") => Vec::new(),
            // With ItemIsMenu most panels open the menu themselves and never call these.
            (ITEM, "Activate" | "ContextMenu") => {
                wishes.push(Wish::Settings);
                Vec::new()
            }
            (ITEM, "SecondaryActivate") => {
                wishes.push(Wish::Pause);
                Vec::new()
            }
            (ITEM, "Scroll") => Vec::new(),
            (MENU, "GetLayout") => vec![V::Uint(self.item.revision), self.item.layout(body.int().filter(known)?)],
            (MENU, "GetGroupProperties") => {
                let count = body.uint()? / 4;
                let mut ids: Vec<i32> = (0..count).map_while(|_| body.int()).filter(known).collect();
                if ids.is_empty() {   // means all
                    ids = (0..=QUIT).collect();
                }
                vec![V::List("(ia{sv})", ids.into_iter().map(|id| V::Pack(vec![V::Int(id), self.item.entry(id)])).collect())]
            }
            (MENU, "Event") => {
                Tray::chosen(body.int()?, body.text()?, wishes);
                Vec::new()
            }
            (MENU, "EventGroup") => {
                body.uint()?;
                let mut event = || {
                    body.pack();
                    let event = (body.int()?, body.text()?);
                    body.any()?;
                    body.uint()?;
                    Some(event)
                };
                while let Some((id, event)) = event() {
                    Tray::chosen(id, event, wishes);
                }
                vec![V::List("i", Vec::new())]   // the entries that do not exist
            }
            (MENU, "AboutToShow") => vec![V::Bool(false)],
            (MENU, "AboutToShowGroup") => vec![V::List("i", Vec::new()), V::List("i", Vec::new())],
            _ => return None,
        };
        Some(self.bus.answer(call, &answer))
    }
}

impl Item {
    fn property(&self, interface: &str, name: &str) -> Option<V<'_>> {
        Some(match (interface, name) {
            (ITEM, "Category") => V::Text("ApplicationStatus"),
            (ITEM, "Id") => V::Text("catandmouse"),
            (ITEM, "Title") => V::Text(text().name),
            (ITEM, "Status") => V::Text("Active"),
            (ITEM, "WindowId") => V::Int(0),
            (ITEM, "IconName" | "IconThemePath" | "OverlayIconName" | "AttentionIconName" | "AttentionMovieName") => V::Text(""),
            (ITEM, "IconPixmap") => V::List("(iiay)", self.icons.iter().map(|(size, pixels)| V::Pack(vec![V::Int(*size), V::Int(*size), V::Bytes(pixels)])).collect()),
            (ITEM, "ToolTip") => V::Pack(vec![V::Text(""), V::List("(iiay)", Vec::new()), V::Text(text().name), V::Text("")]),
            (ITEM, "ItemIsMenu") => V::Bool(true),
            (ITEM, "Menu") => V::Path(MENU_PATH),
            (MENU, "Version") => V::Uint(3),
            (MENU, "TextDirection") => V::Text("ltr"),
            (MENU, "Status") => V::Text("normal"),
            (MENU, "IconThemePath") => V::List("s", Vec::new()),
            _ => return None,
        })
    }

    fn entry(&self, id: i32) -> V<'static> {
        dictionary(match id {
            0 => vec![("children-display", V::Text("submenu"))],
            PAUSE => vec![("label", V::Text(if self.paused { text().resume } else { text().pause }))],
            SETTINGS => vec![("label", V::Text(text().settings))],
            AUTOSTART => vec![("label", V::Text(text().autostart)), ("toggle-type", V::Text("checkmark")), ("toggle-state", V::Int(self.autostart.into()))],
            LINE => vec![("type", V::Text("separator"))],
            _ => vec![("label", V::Text(text().quit))],
        })
    }
    fn layout(&self, id: i32) -> V<'static> {
        let children = if id == 0 { (PAUSE..=QUIT).map(|id| any(self.layout(id))).collect() } else { Vec::new() };
        V::Pack(vec![V::Int(id), self.entry(id), V::List("v", children)])
    }
}

/// The smallest square around the cat, in the format of the panel.
fn cut_out(picture: &Image) -> (i32, Vec<u8>) {
    let (mut left, mut top, mut right, mut bottom) = (picture.width, picture.height, 0, 0);
    for (at, _) in picture.pixels.iter().enumerate().filter(|(_, pixel)| *pixel >> 24 > 0) {
        let (x, y) = (at % picture.width, at / picture.width);
        (left, top, right, bottom) = (left.min(x), top.min(y), right.max(x), bottom.max(y));
    }
    let side = right.saturating_sub(left).max(bottom.saturating_sub(top)) + 1;
    let (left, top) = (left.min(picture.width - side), top.min(picture.height - side));
    let rows = picture.pixels.chunks_exact(picture.width).skip(top).take(side);
    (side as i32, rows.flat_map(|row| &row[left..left + side]).flat_map(|&pixel| super::plain(pixel).to_be_bytes()).collect())
}

/// A notice in the corner of the screen, for messages that nobody would see on a terminal.
pub fn notify(message: &str) -> io::Result<()> {
    const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
    let hints = dictionary([("urgency", V::Byte(2))]);   // stays until it is read
    Bus::connect()?.call(NOTIFICATIONS, "/org/freedesktop/Notifications", NOTIFICATIONS, "Notify", &[
        V::Text(text().name), V::Uint(0), V::Text("catandmouse"), V::Text(text().name), V::Text(message), V::List("s", Vec::new()), hints, V::Int(0),
    ])
}

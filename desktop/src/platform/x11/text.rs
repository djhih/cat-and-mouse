// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Everything this module shows to the user.

pub struct Text {
    pub name: &'static str,
    pub pause: &'static str,
    pub resume: &'static str,
    pub settings: &'static str,
    pub autostart: &'static str,
    pub quit: &'static str,
    pub wayland: &'static str,
    pub wayland_kde: &'static str,
    pub wayland_gnome: &'static str,
    pub wayland_other: &'static str,
    pub no_display: &'static str,
    pub too_old: &'static str,
    pub not_running: &'static str,
    pub usage: &'static str,
}

const ENGLISH: Text = Text {
    name: "Cat and Mouse",
    pause: "Pause the cat",
    resume: "Bring the cat back",
    settings: "Settings…",
    autostart: "Start at login",
    quit: "Quit",
    wayland: "This version only works in X11 sessions, and this is a Wayland session.",
    wayland_kde: "For KDE Plasma there is another version: the desktop effect “Cat and Mouse” in System Settings.",
    wayland_gnome: "For GNOME there is another version: the GNOME Shell extension “Cat and Mouse”.",
    wayland_other: "There is no version for this desktop. Choose an X11 (Xorg) session when you log in.",
    no_display: "No X11 display was found. Start Cat and Mouse from within your desktop.",
    too_old: "This X server cannot hide the pointer (it lacks XFixes 4 or XInput 2.1).",
    not_running: "Cat and Mouse is not running.",
    usage: "Usage: catandmouse [--settings | --toggle | --quit | --autostart | --version]",
};

const CHINESE: Text = Text {
    name: "貓與滑鼠",
    pause: "暫停貓咪",
    resume: "讓貓咪回來",
    settings: "設定…",
    autostart: "登入時自動啟動",
    quit: "結束",
    wayland: "這個版本只能在 X11 工作階段使用，而你目前使用的是 Wayland。",
    wayland_kde: "KDE Plasma 請改用專屬版本：「系統設定」的桌面效果「貓與滑鼠」。",
    wayland_gnome: "GNOME 請改用專屬版本：GNOME Shell 擴充套件「貓與滑鼠」。",
    wayland_other: "這個桌面沒有對應的版本。請在登入畫面選擇 X11（Xorg）工作階段。",
    no_display: "找不到 X11 畫面。請在桌面環境裡啟動貓與滑鼠。",
    too_old: "這個 X 伺服器無法隱藏游標（缺少 XFixes 4 或 XInput 2.1）。",
    not_running: "貓與滑鼠沒有在執行。",
    usage: "用法：catandmouse [--settings | --toggle | --quit | --autostart | --version]",
};

/// The first variable that is set decides, as in GNU gettext.
pub fn text() -> &'static Text {
    let language = ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()));
    if language.is_some_and(|language| language.starts_with("zh")) { &CHINESE } else { &ENGLISH }
}

// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Everything this module shows to the user.
use objc2_foundation::{NSLocale, ns_string};

pub struct Text {
    pub name: &'static str,
    pub settings: &'static str,
    pub pause: &'static str,
    pub autostart: &'static str,
    pub quit: &'static str,
    pub no_autostart: &'static str,
    pub no_settings: &'static str,
    pub ok: &'static str,
    pub close: &'static str,
    pub edit: &'static str,
    pub cut: &'static str,
    pub copy: &'static str,
    pub paste: &'static str,
    pub select_all: &'static str,
}

const ENGLISH: Text = Text {
    name: "Cat and Mouse",
    settings: "Settings…",
    pause: "Pause the cat",
    autostart: "Start at login",
    quit: "Quit",
    no_autostart: "This setting could not be changed. Move Cat and Mouse to the Applications folder and open it from there, or add it in System Settings › General › Login Items.",
    no_settings: "The settings page could not be opened.",
    ok: "OK",
    close: "Close Window",
    edit: "Edit",
    cut: "Cut",
    copy: "Copy",
    paste: "Paste",
    select_all: "Select All",
};

const CHINESE: Text = Text {
    name: "貓與滑鼠",
    settings: "設定…",
    pause: "暫停貓咪",
    autostart: "登入時自動啟動",
    quit: "結束",
    no_autostart: "無法變更這個設定。請把貓與滑鼠移到「應用程式」檔案夾，再從那裡打開；也可以到「系統設定」>「一般」>「登入項目」自己加入。",
    no_settings: "無法打開設定頁。",
    ok: "好",
    close: "關閉視窗",
    edit: "編輯",
    cut: "剪下",
    copy: "拷貝",
    paste: "貼上",
    select_all: "全選",
};

pub fn text() -> &'static Text {
    let first = NSLocale::preferredLanguages().firstObject();
    if first.is_some_and(|language| language.hasPrefix(ns_string!("zh"))) { &CHINESE } else { &ENGLISH }
}

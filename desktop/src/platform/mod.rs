// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! One module per system, all with the same functions:
//! - `run()` shows the cat until the user ends the program; a second start only wakes up the first.
//! - `special()` handles arguments that only this system has.
//! - `open_page()` shows a local address in a window or browser, for the settings.
//! - `complain()` tells the user about an error that ends the program.
#[cfg_attr(windows, path = "windows/mod.rs")]
#[cfg_attr(target_os = "macos", path = "macos/mod.rs")]
#[cfg_attr(not(any(windows, target_os = "macos")), path = "x11/mod.rs")]
mod system;
pub use system::{complain, open_page, run, special};
#[cfg(windows)]
pub use system::saved;

/// The part of the module for macOS that needs no Mac is tested everywhere.
#[cfg(all(test, not(target_os = "macos")))]
#[allow(dead_code)]
#[path = "macos/logic.rs"]
mod macos_logic;
/// And so is the icon for Windows, which has the face of the chosen style.
#[cfg(all(test, not(any(windows, target_os = "macos"))))]
#[allow(dead_code)]
#[path = "../../windows/icon.rs"]
mod windows_icon;

pub type Result = std::result::Result<(), String>;

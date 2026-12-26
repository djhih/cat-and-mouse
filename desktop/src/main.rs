// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! catandmouse              turns the pointer into a cat until it is told to stop from its icon
//! catandmouse --settings   the settings page
#![cfg_attr(windows, windows_subsystem = "windows")]   // no console window
mod app;
mod config;
mod platform;
mod settings;

fn main() -> std::process::ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let result = match arguments.first().map(String::as_str) {
        None => platform::run(),
        Some("--settings") => settings::run(),
        Some("--version") => {
            println!("{}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some(_) => platform::special(&arguments),
    };
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(message) => {
            platform::complain(&message);
            std::process::ExitCode::FAILURE
        }
    }
}

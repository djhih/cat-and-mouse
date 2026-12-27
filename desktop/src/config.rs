// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! The settings: one "Name=value" per line, with the same names as in the effect for KWin (src/catandmouse.kcfg).
//! The settings page writes the file, the program reads it again.
use catcore::art::{Palette, Style, builtin_palette};
use std::{fs, io, path::PathBuf};

pub const CUSTOM: u32 = 6;

macro_rules! config {
    ($($(#[$doc:meta])* $field:ident $name:literal $kind:ident = $default:literal $(($low:literal ..= $high:literal))?;)*) => {
        #[derive(Clone, Debug, PartialEq)]
        pub struct Config { $($(#[$doc])* pub $field: $kind,)* }

        impl Default for Config {
            fn default() -> Self { Config { $($field: $default,)* } }
        }

        impl Config {
            /// Unknown names are ignored and impossible values replaced, so an old or damaged file never stops the cat.
            pub fn parse(text: &str) -> Config {
                let mut config = Config::default();
                for (name, value) in text.lines().filter_map(|line| line.split_once('=')) {
                    match name.trim() {
                        $($name => if let Some(value) = $kind::read(value.trim()) { config.$field = value $(.clamp($low, $high))?; },)*
                        _ => {}
                    }
                }
                if config.style as usize >= Style::ALL.len() {   // of a newer version
                    config.style = 0;
                }
                config
            }
            pub fn text(&self) -> String {
                let mut text = String::new();
                $(text += &format!("{}={}\n", $name, self.$field.write());)*
                text
            }
        }
    };
}

trait Value: Sized {
    fn read(text: &str) -> Option<Self>;
    fn write(&self) -> String;
}
impl Value for bool {
    fn read(text: &str) -> Option<Self> { text.parse().ok() }
    fn write(&self) -> String { self.to_string() }
}
/// Numbers are decimal, colours #rrggbb.
impl Value for u32 {
    fn read(text: &str) -> Option<Self> {
        match text.strip_prefix('#') {
            Some(hex) if hex.len() == 6 => u32::from_str_radix(hex, 16).ok(),
            Some(_) => None,
            None => text.parse::<i64>().ok().map(|n| n.clamp(0, 0xff_ffff) as u32),
        }
    }
    fn write(&self) -> String { self.to_string() }
}

config! {
    /// The place in Style::ALL
    style "Style" u32 = 0;
    /// 0 calico, 1 black, 2 orange, 3 gray, 4 siamese, 5 white, 6 custom
    palette "Palette" u32 = 1 (0 ..= 6);
    fur "FurColor" u32 = 0xfff4e2;
    patch "PatchColor" u32 = 0xe79a4c;
    eye "EyeColor" u32 = 0x3b2a2a;
    size "Size" u32 = 72 (40 ..= 160);
    show_dot "ShowDot" bool = true;
    dot_size "DotSize" u32 = 9 (4 ..= 40);
    dot_color "DotColor" u32 = 0x2f7fd6;
    show_shapes "ShowShapes" bool = true;
    /// seconds; 0 = never
    sleep_after "SleepAfter" u32 = 15 (0 ..= 600);
    clicks "ReactClicks" bool = true;
    scroll "ReactScroll" bool = true;
    shake "ReactShake" bool = true;
    purr "ReactPurr" bool = true;
    volume "ReactVolume" bool = true;
    busy "ReactBusy" bool = true;
    pause_in_fullscreen "PauseInFullscreen" bool = true;
    /// Off: the cat only accompanies the ordinary pointer.
    hide_pointer "HidePointer" bool = true;
}

impl Config {
    pub fn colors(&self) -> Palette {
        let palette = builtin_palette(self.palette, Style::of(self.style));
        if self.palette == CUSTOM { Palette { fur: self.fur, patch: self.patch, eye: self.eye, ..palette } } else { palette }
    }

    pub fn directory() -> Option<PathBuf> {
        let var = |name| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
        let base = if cfg!(windows) {
            var("APPDATA")
        } else if cfg!(target_os = "macos") {
            var("HOME").map(|home| home.join("Library/Application Support"))
        } else {
            var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|home| home.join(".config")))
        };
        base.map(|base| base.join("catandmouse"))
    }
    pub fn file() -> Option<PathBuf> { Config::directory().map(|directory| directory.join("settings.txt")) }

    pub fn load() -> Config { Config::file().and_then(|file| fs::read_to_string(file).ok()).map_or_else(Config::default, |text| Config::parse(&text)) }

    /// Written beside the old file and moved over it, so the program never reads half of it.
    pub fn save(&self) -> io::Result<()> {
        let file = Config::file().ok_or(io::ErrorKind::NotFound)?;
        fs::create_dir_all(file.parent().ok_or(io::ErrorKind::NotFound)?)?;
        let new = file.with_extension(format!("{}.new", std::process::id()));
        fs::write(&new, self.text())?;
        for _ in 0..20 {
            match fs::rename(&new, &file) {
                // Somebody is just reading the old file, often a virus scanner.
                Err(_) if cfg!(windows) => std::thread::sleep(std::time::Duration::from_millis(25)),
                result => return result,
            }
        }
        fs::rename(new, file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_a_round_trip() {
        let config = Config { size: 100, dot_size: 31, dot_color: 0x12_34_56, show_dot: false, sleep_after: 0, ..Config::default() };
        assert_eq!(Config::parse(&config.text()), config);
    }

    #[test]
    fn repairs_bad_values() {
        let config = Config::parse("Size=100000\nDotSize=-3\nPalette=99\nStyle=x\nDotColor=#zz\nFurColor=#ff8000\nnonsense\n=\nSleepAfter=999999999999\nShowDot=maybe\n Size = 90 \n");
        assert_eq!(Config::parse("Style=3").style, 3);
        assert_eq!(Config::parse("Style=4").style, 0);
        assert_eq!(config, Config { size: 90, dot_size: 4, palette: 6, fur: 0xff8000, sleep_after: 600, ..Config::default() });
    }
}

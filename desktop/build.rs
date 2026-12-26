// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Gives the program for Windows its icon, version and manifest. The resource file is written here byte by byte: that
//! needs neither another crate nor the resource compiler of the Windows SDK, and Microsoft's linker reads it as it is.
use catcore::art::{Style, builtin_palette};
use std::{env, fs, path::Path, process::Command};

#[path = "windows/icon.rs"]
mod icon;

const ENGLISH: u16 = 0x409;
const NEUTRAL: u16 = 0;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=windows");
    let var = |name| env::var(name).unwrap_or_default();
    if var("CARGO_CFG_TARGET_OS") != "windows" {
        return;
    }
    let mut file = resource(0, 0, NEUTRAL, &[]);   // every resource file starts with an empty one
    let mut group = [0u16, 1, 0].map(u16::to_le_bytes).concat();
    let palette = builtin_palette(1, Style::Sticker);
    for (id, size) in (1u16..).zip([16usize, 20, 24, 32, 40, 48, 64, 256]) {
        let picture = icon::dib(size, &palette, 255);
        group.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);   // 256 is written as 0
        group.extend((picture.len() as u32).to_le_bytes());
        group.extend(id.to_le_bytes());
        group[4] += 1;
        file.extend(resource(3, id, NEUTRAL, &picture));
    }
    file.extend(resource(14, 1, NEUTRAL, &group));
    file.extend(resource(16, 1, NEUTRAL, &version(&var("CARGO_PKG_VERSION"))));
    // GCC may bring a manifest of its own with a neutral language. The linker then drops that one instead of complaining.
    file.extend(resource(24, 1, ENGLISH, &fs::read("windows/catandmouse.manifest").expect("manifest")));

    let out = var("OUT_DIR");
    let res = Path::new(&out).join("catandmouse.res");
    fs::write(&res, file).expect("cannot write the resources");
    if var("CARGO_CFG_TARGET_ENV") == "msvc" {
        println!("cargo:rustc-link-arg-bins={}", res.display());
        return;
    }
    let object = Path::new(&out).join("catandmouse-res.o");
    let prefixed = format!("{}-w64-mingw32-windres", var("CARGO_CFG_TARGET_ARCH"));
    println!("cargo:rerun-if-env-changed=WINDRES");
    let tools = [var("WINDRES"), prefixed, "windres".into(), "llvm-windres".into()];
    let convert = |tool: &String| {
        !tool.is_empty() && Command::new(tool).args(["-J", "res", "-O", "coff", "-i"]).arg(&res).arg("-o").arg(&object).status().is_ok_and(|s| s.success())
    };
    assert!(tools.iter().any(convert), "windres is missing; it belongs to MinGW's binutils");
    println!("cargo:rustc-link-arg-bins={}", object.display());

    // Up to some version after 2.42, GNU ld takes offsets into thread-local storage for addresses. Windows changes them
    // when it loads the program at a random place, and it crashes before main(). Then the place has to be a fixed one.
    // MSVC and newer versions, of which 2.45.90 is the first that was checked, get it right.
    let version = |tool: String| {
        let text = String::from_utf8(Command::new(tool).arg("--version").output().ok()?.stdout).ok()?;
        let numbers: Vec<u32> = text.lines().next()?.split_whitespace().last()?.split('.').map_while(|n| n.parse().ok()).collect();
        (!numbers.is_empty()).then_some(numbers)
    };
    let linker = version(format!("{}-w64-mingw32-ld", var("CARGO_CFG_TARGET_ARCH"))).or_else(|| version("ld".into()));
    if linker.is_none_or(|numbers| numbers < vec![2, 45, 90]) {
        println!("cargo:rustc-link-arg-bins=-Wl,--disable-dynamicbase,--disable-reloc-section");
    }
}

fn padded(mut bytes: Vec<u8>) -> Vec<u8> {
    bytes.resize(bytes.len().next_multiple_of(4), 0);
    bytes
}

fn resource(kind: u16, name: u16, language: u16, data: &[u8]) -> Vec<u8> {
    let mut bytes = [data.len() as u32, 32].map(u32::to_le_bytes).concat();
    bytes.extend([0xffff, kind, 0xffff, name, 0, 0, 0, language, 0, 0, 0, 0].map(u16::to_le_bytes).concat());
    bytes.extend(data);
    padded(bytes)
}

/// One node of a VERSIONINFO tree. `text` tells that the value is a string, whose length counts in characters.
fn node(key: &str, value: &[u8], text: bool, children: &[Vec<u8>]) -> Vec<u8> {
    let wide = |s: &str| s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    let length = if text { value.len() / 2 } else { value.len() } as u16;
    let mut bytes = [0, length, u16::from(text)].map(u16::to_le_bytes).concat();
    bytes.extend(wide(key));
    bytes = padded(bytes);
    bytes.extend(value);
    for child in children {
        bytes = padded(bytes);
        bytes.extend(child);
    }
    let length = (bytes.len() as u16).to_le_bytes();
    bytes[..2].copy_from_slice(&length);
    bytes
}

fn version(version: &str) -> Vec<u8> {
    let mut parts = version.split('.').map(|part| part.parse::<u32>().unwrap_or(0));
    let mut next = || parts.next().unwrap_or(0);
    let (high, low) = (next() << 16 | next(), next() << 16);
    let fixed = [0xfeef_04bd, 0x1_0000, high, low, high, low, 0x3f, 0, 0x4_0004, 1, 0, 0, 0].map(u32::to_le_bytes).concat();
    let string = |key: &str, value: &str| node(key, &value.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<_>>(), true, &[]);
    let strings = [   // the task manager shows the description
        string("CompanyName", "Cat and Mouse contributors"), string("FileDescription", "Cat and Mouse"), string("FileVersion", version),
        string("InternalName", "catandmouse"), string("LegalCopyright", "Copyright 2026 Cat and Mouse contributors, GPL-2.0-or-later"),
        string("OriginalFilename", "catandmouse.exe"), string("ProductName", "Cat and Mouse"), string("ProductVersion", version),
    ];
    let translation = [ENGLISH, 1200].map(u16::to_le_bytes).concat();
    node("VS_VERSION_INFO", &fixed, false, &[
        node("StringFileInfo", &[], true, &[node("040904b0", &[], true, &strings)]),
        node("VarFileInfo", &[], true, &[node("Translation", &translation, false, &[])]),
    ])
}

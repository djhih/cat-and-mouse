#!/bin/bash
# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
# Makes the packages in dist/out. Needs only Docker; on a Mac it makes the program for macOS and needs Rust and Xcode's
# command line tools instead.
#   dist/build.sh                      for Ubuntu 26.10: the program for X11 and the extension for GNOME
#   dist/build.sh x11|gnome|windows    only that
#   WINDOWS_EXE=file dist/build.sh windows     packs this program, for example one made with Microsoft's compiler
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD out=$PWD/dist/out
mkdir -p "$out"

if [ "$(uname)" = Darwin ]; then
    desktop/macos/bundle.sh
    mv "${CARGO_TARGET_DIR:-target}"/macos/*.zip "$out"
    (cd "$out" && shasum -a 256 -- *.zip >SHA256SUMS)
    exit
fi

if [ -z "${INSIDE:-}" ]; then
    image=catandmouse-package
    docker image inspect $image >/dev/null 2>&1 || docker build -t $image dist
    if [ -n "${WINDOWS_EXE:-}" ]; then
        mkdir -p build-dist
        cp "$WINDOWS_EXE" build-dist/given.exe
    fi
    exec docker run --rm --name "$image-$$" --user "$(id -u):$(id -g)" -v "$root:$root" -w "$root" -e INSIDE=1 -e WINDOWS_EXE="${WINDOWS_EXE:+build-dist/given.exe}" \
        -e CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}" $image dist/build.sh "$@"
fi

# Everything in between is kept in build-dist, so the next time is quicker.
work=$root/build-dist
export HOME=$work/home CARGO_HOME=$work/cargo CARGO_TARGET_DIR=$work/target
mkdir -p "$HOME"
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' desktop/Cargo.toml | head -n 1)
# Error messages contain the paths of the sources, but nobody needs to know where they were.
flags="--remap-path-prefix=$root=. --remap-path-prefix=$CARGO_HOME/registry/src=crates"   # the last one that fits counts

fresh() {   # an empty folder
    rm -rf "$1"
    mkdir -p "$1"
}

windows() {
    local target=x86_64-pc-windows-gnu files=$work/windows/CatAndMouse-$version exe=${WINDOWS_EXE:-}
    if [ -z "$exe" ]; then
        RUSTFLAGS=$flags cargo build --release --locked -p catandmouse --target $target
        exe=$CARGO_TARGET_DIR/$target/release/catandmouse.exe
    fi
    fresh "$work/windows"
    mkdir "$files"
    cp "$exe" "$files/catandmouse.exe"
    # Notepad has understood plain line ends only since 2018, and needs a mark to recognize UTF-8 with certainty.
    sed '1s/^/\xef\xbb\xbf/; s/VERSION/'"$version"'/; s/$/\r/' dist/windows/README.txt >"$files/README.txt"
    sed 's/$/\r/' LICENSES/GPL-2.0-or-later.txt >"$files/LICENSE.txt"
    dist/licenses.py $target | sed 's/$/\r/' >"$files/THIRD-PARTY.txt"
    rm -f "$out"/CatAndMouse-*-windows-*
    (cd "$work/windows" && python3 -m zipfile -c "$out/CatAndMouse-$version-windows-x64.zip" "${files##*/}")
    python3 - "$files/setup.ico" desktop/linux/icons/{16x16,32x32,48x48,256x256}/catandmouse.png <<'PYTHON'
import struct, sys
from pathlib import Path
pictures = [Path(name).read_bytes() for name in sys.argv[2:]]
icon, place = struct.pack("<3H", 0, 1, len(pictures)), 6 + 16 * len(pictures)
for picture in pictures:
    side = struct.unpack(">I", picture[16:20])[0] % 256   # 256 is written as 0
    icon += struct.pack("<4B2H2I", side, side, 0, 0, 1, 32, len(picture), place)
    place += len(picture)
Path(sys.argv[1]).write_bytes(icon + b"".join(pictures))
PYTHON
    makensis -V2 -INPUTCHARSET UTF8 "-DVERSION=$version" "-DFILES=$files" "-DOUT=$out/CatAndMouse-$version-windows-x64-setup.exe" dist/windows/installer.nsi
}

deb() {   # folder with the files, then lines for the control file
    local name=${1##*/} architecture=$2 control=$3
    mkdir -p "$1/DEBIAN" "$1/usr/share/doc/$name"
    printf 'catandmouse (%s) unstable; urgency=low\n\n  * Release %s.\n\n -- %s  %s\n' "$version" "$version" "$maintainer" "$(date -R)" | gzip -9n >"$1/usr/share/doc/$name/changelog.gz"
    printf 'Package: %s\nVersion: %s\nArchitecture: %s\nMaintainer: %s\nInstalled-Size: %s\nHomepage: https://github.com/djhih/cat-and-mouse\n%s\n' "$name" "$version" "$architecture" "$maintainer" \
        "$(du -sk --exclude=DEBIAN "$1" | cut -f 1)" "$control" >"$1/DEBIAN/control"
    chmod -R u=rwX,go=rX "$1"
    rm -f "$out/${name}_"*.deb
    dpkg-deb --root-owner-group -Zxz --build "$1" "$out/${name}_${version}_$architecture.deb"
}
maintainer='Cat and Mouse contributors <56191796+djhih@users.noreply.github.com>'

x11() {
    local target=x86_64-unknown-linux-gnu files=$work/deb/catandmouse
    RUSTFLAGS=$flags cargo build --release --locked -p catandmouse --target $target
    fresh "$files"
    install -Dm755 "$CARGO_TARGET_DIR/$target/release/catandmouse" "$files/usr/bin/catandmouse"
    install -Dm644 desktop/linux/catandmouse.desktop "$files/usr/share/applications/catandmouse.desktop"
    for icon in desktop/linux/icons/*/catandmouse.png; do
        install -Dm644 "$icon" "$files/usr/share/icons/hicolor/$(basename "$(dirname "$icon")")/apps/catandmouse.png"
    done
    install -Dm755 dist/debian/prerm "$files/DEBIAN/prerm"
    mkdir -p "$files/usr/share/doc/catandmouse"
    cat dist/debian/copyright dist/debian/copyright-program >"$files/usr/share/doc/catandmouse/copyright"
    dist/licenses.py $target >"$files/usr/share/doc/catandmouse/THIRD-PARTY.txt"
    # What the program itself needs is read from the program. It asks pactl about the volume and goes on without.
    local libraries glibc
    libraries=$(objdump -p "$files/usr/bin/catandmouse" | sed -n 's/^ *NEEDED *//p' | tr '\n' ' ')
    glibc=$(objdump -T "$files/usr/bin/catandmouse" | grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -n 1)
    echo "needs $libraries and ${glibc/_/ }"
    if tr ' ' '\n' <<<"$libraries" | grep -Ev '^(lib(c|m|dl|gcc_s|pthread)\.so\..*|ld-linux.*|)$'; then
        echo "is not in the packages named below"
        exit 1
    fi
    deb "$files" amd64 "Depends: libc6 (>= ${glibc#GLIBC_}), libgcc-s1, xdg-utils
Recommends: pulseaudio-utils
Section: x11
Priority: optional
Description: pointer that is a cat and reacts to what you do (X11)
 Replaces the mouse pointer with a cat that follows it, swats at clicks, rolls
 along when you scroll and falls asleep when nothing happens. A dot marks the
 exact position.
 .
 For sessions on X11 (Xorg) only. On Wayland, the ordinary session of Ubuntu,
 use the package gnome-shell-extension-catandmouse instead."
}

gnome() {
    local uuid files=$work/deb/gnome-shell-extension-catandmouse
    gnome/build.sh "$work/gnome"
    uuid=$(sed -n 's/.*"uuid": "\(.*\)".*/\1/p' gnome/metadata.json)
    rm -f "$out"/*.shell-extension.zip
    cp "$work/gnome/$uuid.shell-extension.zip" "$out"
    fresh "$files"
    mkdir -p "$files/usr/share/gnome-shell/extensions" "$files/usr/share/doc/${files##*/}"
    cp -r "$work/gnome/$uuid" "$files/usr/share/gnome-shell/extensions"
    rm "$files/usr/share/gnome-shell/extensions/$uuid/GPL-2.0-or-later.txt"   # every Debian system has it
    chmod -x "$files/usr/share/gnome-shell/extensions/$uuid/catcore.wasm"
    cp dist/debian/copyright "$files/usr/share/doc/${files##*/}/copyright"
    # The versions of gnome/metadata.json. GNOME Shell would not load it in any other.
    local versions
    versions=$(sed -n 's/.*"shell-version": \[\(.*\)\].*/\1/p' gnome/metadata.json | grep -o '[0-9]*')
    deb "$files" all "Depends: gnome-shell (>= $(head -n 1 <<<"$versions")), gnome-shell (<< $(($(tail -n 1 <<<"$versions") + 1))~)
Recommends: gnome-shell-extension-prefs | gnome-shell-extension-manager
Section: gnome
Priority: optional
Description: pointer that is a cat and reacts to what you do (GNOME Shell)
 Replaces the mouse pointer with a cat that follows it, swats at clicks, rolls
 along when you scroll and falls asleep when nothing happens. A dot marks the
 exact position.
 .
 For Wayland, the ordinary session of Ubuntu. After installing it, log out and
 in again and switch it on in the program \"Extensions\" or with
 \"gnome-extensions enable $uuid\"."
}

(($#)) || set -- x11 gnome
for part; do
    case $part in x11 | gnome | windows) $part ;; *) sed -n 's/^#   //p' dist/build.sh; exit 2 ;; esac
done
# Nothing that was made here may tell about this computer.
if grep -rlaF -e "$root" "$work"/deb "$work"/windows 2>/dev/null; then
    echo "contain the path of the sources"
    exit 1
fi
(cd "$out" && sha256sum -- *.* >SHA256SUMS && ls -l)

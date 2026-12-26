#!/bin/sh
# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
# Builds the program for Windows and tries it out with Wine, all inside containers. Needs the images catandmouse-package
# (docker build -t catandmouse-package dist) and catandmouse-windows (docker build -t catandmouse-windows desktop/windows/test).
# Everything is written to the folder given as first argument, by default .sandbox-windows.
set -e
root=$(cd "$(dirname "$0")/../../.." && pwd)
out=${1:-$root/.sandbox-windows}
mkdir -p "$out/wine" "$out/cargo" "$out/home"
inside="docker run --rm --user $(id -u):$(id -g) -v $root:$root -v $out:$out -w $root -e HOME=$out/home"
[ -n "$SKIP_BUILD" ] || timeout 900 $inside --name catandmouse-windows-build -e CARGO_HOME="$out/cargo" -e CARGO_TARGET_DIR="$out/target" -e CARGO_BUILD_JOBS=4 catandmouse-package sh -ec "
    cargo build --release -p catandmouse --target x86_64-pc-windows-gnu
    cargo test --release -p catandmouse --target x86_64-pc-windows-gnu --no-run 2>&1 | tee '$out/tests.log'
    cp \$(sed -n 's/.*(\(.*catandmouse.*\.exe\)).*/\1/p' '$out/tests.log') '$out/wine/tests.exe'
    # The option for the linker is explained in desktop/build.rs.
    rustc --edition 2024 -O -C strip=symbols -C link-arg=-Wl,--disable-dynamicbase,--disable-reloc-section --target x86_64-pc-windows-gnu -o '$out/wine/probe.exe' desktop/windows/test/probe.rs"
cp "$out/target/x86_64-pc-windows-gnu/release/catandmouse.exe" "$out/wine/"
rm -rf "$out/wine/wine.log" "$out/wine"/*.png "$out/prefix"   # every time a fresh Windows
# The program that Wine uses to open web pages only writes down what it should open.
printf '#!/bin/sh\necho "$1" > %s/url\n' "$out/wine" > "$out/wine/xdg-open"
chmod +x "$out/wine/xdg-open"
timeout 400 $inside --name catandmouse-windows-wine --network none --shm-size 256m -e WINEPREFIX="$out/prefix" -e WINEDEBUG=+system,+cursor,+relay,err+all,fixme+all \
    -e WINEDLLOVERRIDES="mscoree,mshtml=" -e PATH="$out/wine:/usr/bin" -e DISPLAY=:7 -e LANG=zh_TW.UTF-8 catandmouse-windows sh -c "
    Xvfb :7 -screen 0 1280x800x24 -nolisten tcp > /dev/null 2>&1 &
    sleep 1
    openbox > /dev/null 2>&1 &
    picom --config /dev/null --backend xrender > /dev/null 2>&1 &
    pulseaudio -n --exit-idle-time=-1 --load='module-null-sink sink_name=test' --load=module-native-protocol-unix > /dev/null 2>&1 &
    wine '$out/wine/tests.exe' 2> /dev/null || exit
    python -I desktop/windows/test/run.py '$out/wine'"

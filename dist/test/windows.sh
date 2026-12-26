#!/bin/sh
# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
# Runs windows.py with what dist/build.sh has made under Wine, inside a container. Needs the images catandmouse-package
# (build.sh makes it) and catandmouse-windows (desktop/windows/test/Dockerfile). Pictures are in build-dist/wine.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
work=$root/build-dist/wine
rm -rf "$work"
mkdir -p "$work/home"
inside="docker run --rm --user $(id -u):$(id -g) -v $root:$root -w $root --network none"
status=0
$inside --name catandmouse-package-probe catandmouse-package rustc --edition 2024 -O -C strip=symbols --target x86_64-pc-windows-gnu -o "$work/probe.exe" desktop/windows/test/probe.rs
timeout 400 $inside --name catandmouse-package-wine --shm-size 256m -e HOME="$work/home" -e WINEPREFIX="$work/prefix" -e WINEDEBUG=-all \
    -e WINEDLLOVERRIDES="mscoree,mshtml=" -e DISPLAY=:7 -e LANG="${LANGUAGE:-zh_TW.UTF-8}" -e PATH="$work:/usr/bin" -e PYTHONDONTWRITEBYTECODE=1 catandmouse-windows sh -c "
    printf '#!/bin/sh\n' > '$work/xdg-open'; chmod +x '$work/xdg-open'
    Xvfb :7 -screen 0 1280x800x24 -nolisten tcp > /dev/null 2>&1 &
    sleep 1
    openbox > /dev/null 2>&1 &
    picom --config /dev/null --backend xrender > /dev/null 2>&1 &
    wineboot -i > /dev/null 2>&1
    wine '$work/probe.exe' show desktop 0 60 1280 740 > /dev/null 2>&1 &   # Wine has no desktop outside of its windows
    xdotool mousemove 300 300
    python -I dist/test/windows.py '$work' '$work/probe.exe' build-dist/windows/CatAndMouse-*/catandmouse.exe dist/out/CatAndMouse-*-setup.exe" || status=$?
rm -rf "$work/prefix"
exit $status

#!/bin/bash
# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
# Tests the extension in headless gnome-shells inside containers: run.sh FOLDER [GROUP...]
# FOLDER is what build.sh has filled; results and screenshots go to FOLDER/test. Needs the images catandmouse-gnome, which
# Dockerfile makes, and catandmouse-package from dist.
set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
project=$(realpath "$here/../..")
build=$(realpath "$1")
shift
(($#)) || set -- pointer reactions pauses screens lifecycle settings load

run() {   # image, name, command...
    timeout 120 docker run --rm --name "catandmouse-gnome-test-$2-$$" --user "$(id -u):$(id -g)" --cpus 2 --network none --tmpfs /tmp/.X11-unix:mode=1777 \
        -v "$project:/src:ro" -v "$build:/build" "$1" "${@:3}"
}

if [ ! -x "$build/pilot" ]; then
    run catandmouse-package pilot bash -euc '
        mkdir -p /tmp/p && cd /tmp/p && shared=/usr/share/wayland-protocols
        for file in /src/tests/nested/protocol/{fake-input,pointer-constraints-unstable-v1}.xml $shared/staging/cursor-shape/cursor-shape-v1.xml \
                $shared/unstable/tablet/tablet-unstable-v2.xml $shared/staging/xdg-activation/xdg-activation-v1.xml $shared/stable/xdg-shell/xdg-shell.xml; do
            name=$(basename $file .xml | sed "s/-unstable//; s/-v[0-9]$//")
            wayland-scanner client-header $file $name.h && wayland-scanner private-code $file $name.c
        done
        gcc -O1 -I. -o /build/pilot /src/tests/nested/pilot.c *.c -lwayland-client -lwayland-cursor -lm' || exit 2
fi

failed=0
declare -A pids
for group in "$@"; do
    out=test/$group
    rm -rf "${build:?}/$out"
    mkdir -p "$build/$out"
    run catandmouse-gnome "$group" /src/gnome/tests/inside.sh /src/gnome/tests/test.py "$group" "/build/$out" >"$build/$out/result" 2>&1 &
    pids[$group]=$!
done
for group in "$@"; do
    wait "${pids[$group]}" && verdict=passed || { verdict=FAILED; failed=1; }
    echo "== $group: $verdict"
    grep -v "^dbus-daemon\|^$\|evolution\|Gtk-WARNING\|Gdk-Message\|GITypeInfo" "$build/test/$group/result"
done
exit $failed

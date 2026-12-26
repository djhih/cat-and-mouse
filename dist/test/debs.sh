#!/bin/bash
# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
# Installs the packages from dist/out in fresh Ubuntu containers, which shows whether their dependencies are right, then
# uses them for a moment and removes them again. Usage: debs.sh [x11|gnome]     Logs and pictures: build-dist/debs
# Nothing that a package only recommends is installed, so it has to work without. The network is needed for apt.
# shellcheck disable=SC2317,SC2329   # many functions are only called by check() and until_true()
set -uo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)

if [ -z "${INSIDE:-}" ]; then
    (($#)) || set -- x11 gnome
    declare -A pids
    for kind; do
        log=$root/build-dist/debs/$kind
        mkdir -p "$log"
        timeout 1500 docker run --rm --name "catandmouse-package-$kind" -v "$root:$root:ro" -v "$log:/log" -e INSIDE=1 -e OWNER="$(id -u):$(id -g)" \
            ubuntu:26.10 "$root/dist/test/debs.sh" "$kind" >"$log/all.txt" 2>&1 &
        pids[$kind]=$!
    done
    failed=0
    for kind; do
        verdict=passed
        wait "${pids[$kind]}" || { verdict="FAILED ($?)"; failed=1; }   # 124: took too long
        echo "== $kind: $verdict"
        grep -E "^(ok|FAIL|W:|E:|      )" "$root/build-dist/debs/$kind/all.txt"
    done
    exit $failed
fi

failures=0
check() {   # name, command...
    if "${@:2}"; then echo "ok    $1"; else echo "FAIL  $1"; failures=$((failures + 1)); fi
}
until_true() { for _ in {1..100}; do "$@" && return; sleep 0.1; done; return 1; }
none() { ! "$@"; }
install() { apt-get install -y --no-install-recommends "$@" >>/log/apt.txt 2>&1; }
remove() { apt-get remove -y "$@" >>/log/apt.txt 2>&1; }
export DEBIAN_FRONTEND=noninteractive
trap 'chown -R "$OWNER" /log' EXIT
: >/log/apt.txt
apt-get update >>/log/apt.txt 2>&1
user=ubuntu   # comes with the image

case $1 in
x11)
    name=catandmouse
    check "installs" install "$root"/dist/out/catandmouse_*_amd64.deb
    ((failures == 0)) || exit 1
    echo "      $(dpkg-query -W -f '${Package} ${Version} needs ${Depends}; ${Installed-Size} kB' $name)"
    check "all libraries are there" none grep -q "not found" <(ldd /usr/bin/catandmouse)
    check "starts without complaints" [ "$(runuser -u "$user" -- catandmouse --version 2>&1)" = "$(dpkg-query -W -f '${Version}' $name)" ]
    dpkg -L $name >/log/files.txt
    install xvfb x11-utils xdotool desktop-file-utils
    check "menu entry" desktop-file-validate /usr/share/applications/catandmouse.desktop

    # Xvfb draws the pointer into its picture of the screen, which is a file here.
    mkdir -m 777 /tmp/screen
    screen() { cp /tmp/screen/Xvfb_screen0 "/log/$1.xwd"; }
    same() { screen now; cmp -s /log/before.xwd /log/now.xwd; }
    windows() { runuser -u "$user" -- xwininfo -display :5 -root -tree | grep -c '"Cat and Mouse"'; }
    here() { [ "$(windows)" = 2 ]; }
    runuser -u "$user" -- Xvfb :5 -screen 0 800x600x24 -fbdir /tmp/screen -nolisten tcp >/dev/null 2>&1 &
    export DISPLAY=:5 HOME=/tmp
    until_true xdotool mousemove 300 300
    sleep 1
    screen before
    running() { pgrep -x catandmouse >/dev/null; }
    program() { runuser -u "$user" -- catandmouse "$@"; }
    program 2>/log/program.txt &
    until_true here
    sleep 1
    check "the cat is there" none same
    screen cat
    program --quit
    check "and gone after --quit, with the pointer as before" until_true same
    program 2>>/log/program.txt &
    until_true here
    sleep 1
    check "removing the package" remove $name
    check "ends the cat" until_true none running
    check "and brings the pointer back" until_true same
    ;;
gnome)
    name=gnome-shell-extension-catandmouse
    check "installs" install "$root"/dist/out/gnome-shell-extension-catandmouse_*_all.deb
    ((failures == 0)) || exit 1
    echo "      $(dpkg-query -W -f '${Package} ${Version} needs ${Depends}; ${Installed-Size} kB' $name) with $(dpkg-query -W -f 'gnome-shell ${Version}' gnome-shell)"
    dpkg -L $name >/log/files.txt
    install python3 python3-dbus dbus dbus-daemon libgl1-mesa-dri adwaita-icon-theme yaru-theme-icon   # only for looking at it
    mkdir -p /tmp/out /tmp/.X11-unix
    chmod 1777 /tmp/out /tmp/.X11-unix
    check "works in GNOME Shell" runuser -u "$user" -- "$root/gnome/tests/inside.sh" "$root/dist/test/gnome.py" /tmp/out
    cp /tmp/out/* /log
    check "removing the package" remove $name
    ;;
esac
left() { while read -r file; do [ -d "$file" ] && ! [[ $file = *catandmouse* ]] || ! [ -e "$file" ] || echo "$file"; done </log/files.txt; }
check "nothing is left" [ -z "$(left)" ]
install lintian
check "follows Debian's rules" lintian --allow-root --fail-on error "$root"/dist/out/"$name"_*.deb
exit $((failures > 0))

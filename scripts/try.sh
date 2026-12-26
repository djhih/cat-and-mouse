#!/bin/bash
# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
# 建置貓與滑鼠，並在一個視窗裡的獨立 KWin 中試用。不會安裝任何東西，也不會動到你的桌面和設定。
# 只會寫入專案裡的 build-try 與 .sandbox-try 這兩個資料夾。
#
# The KWin inside the window has its own bus, configuration and runtime directory, all in .sandbox-try. It gets
# two things from the real session: the Wayland socket it needs to open its window, and a copy of the colours.
set -eu
project=$(dirname "$(dirname "$(realpath "$0")")")
build=$project/build-try
sandbox=$project/.sandbox-try

host=${WAYLAND_DISPLAY:-}
[[ $host == /* ]] || host=${XDG_RUNTIME_DIR:-/run/user/$UID}/$host
[ -S "$host" ] || { echo "請在 Wayland 桌面裡執行（找不到 $host）。" >&2; exit 1; }
[ -x /usr/bin/bwrap ] || { echo "請先安裝 bubblewrap。" >&2; exit 1; }

# KWin ignores a plugin that was built for another version. make would not notice an update, because it compares dates
# and the headers of the new KWin can be older than the last build here.
version=$(kwin_wayland --version)
[ "$(cat "$build/kwin-version" 2>/dev/null)" = "$version" ] || rm -rf "${build:?}"
cmake -S "$project" -B "$build" -DBUILD_TESTING=OFF >/dev/null
echo "$version" >"$build/kwin-version"
cmake --build "$build" -j4

rm -rf "${sandbox:?}"
mkdir -p "$sandbox"/{home,runtime,config,data,cache,state,tmp}
chmod 700 "$sandbox/runtime"
ln -s "$host" "$sandbox/runtime/host"
# Smart placement keeps the two windows apart.
printf '[Plugins]\ncatandmouseEnabled=true\n[Windows]\nPlacement=Smart\n' >"$sandbox/config/kwinrc"
printf '[Mouse]\ncursorTheme=breeze_cursors\n' >"$sandbox/config/kcminputrc"
# A copy of the colours and fonts, so that a dark desktop gets dark windows.
cp "${XDG_CONFIG_HOME:-$HOME/.config}/kdeglobals" "$sandbox/config/" 2>/dev/null || true

echo "貓咪在新視窗裡。關掉視窗，或在這裡按 Ctrl+C，就會結束。KWin 的訊息在 $sandbox/kwin.log"
exec 3>&2   # lets playground.sh write to this terminal
# Everything not listed here, such as DISPLAY and the address of the real bus, stays outside. The process namespace makes
# sure that nothing is left running, however this ends: closing the window, Ctrl+C or closing the terminal.
exec env -i PATH=/usr/bin LANG="${LANG:-zh_TW.UTF-8}" HOME="$sandbox/home" TMPDIR="$sandbox/tmp" \
    XDG_RUNTIME_DIR="$sandbox/runtime" XDG_CONFIG_HOME="$sandbox/config" XDG_DATA_HOME="$sandbox/data" \
    XDG_CACHE_HOME="$sandbox/cache" XDG_STATE_HOME="$sandbox/state" \
    DBUS_SYSTEM_BUS_ADDRESS="unix:path=$sandbox/runtime/no-system-bus" QT_PLUGIN_PATH="$build/bin" QT_FORCE_STDERR_LOGGING=1 \
    bwrap --dev-bind / / --unshare-pid --proc /proc --die-with-parent \
    dbus-run-session -- kwin_wayland --wayland-display host --width 1450 --height 770 --no-lockscreen \
    --socket wayland-cat --exit-with-session "\"$project/scripts/playground.sh\"" >"$sandbox/kwin.log" 2>&1

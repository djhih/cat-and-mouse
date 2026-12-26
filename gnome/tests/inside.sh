#!/bin/bash
# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
# Inside the container: a home and a session bus of its own, then the given Python program.
set -e
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/run XDG_CURRENT_DESKTOP=ubuntu:GNOME XDG_SESSION_TYPE=wayland PYTHONDONTWRITEBYTECODE=1
export NO_AT_BRIDGE=1 GTK_A11Y=none LIBGL_ALWAYS_SOFTWARE=1 LP_NUM_THREADS=1
mkdir -p "$HOME/.icons/breeze_cursors" && mkdir -p -m 700 "$XDG_RUNTIME_DIR"
ln -sfn /usr/share/icons/Yaru/cursors "$HOME/.icons/breeze_cursors/cursors"   # the theme that pilot.c asks for
# GNOME does not start without a system bus. An empty one will do.
export DBUS_SYSTEM_BUS_ADDRESS=unix:path=$XDG_RUNTIME_DIR/system
dbus-daemon --session --address="$DBUS_SYSTEM_BUS_ADDRESS" --fork --nopidfile 2>/dev/null
exec timeout "${LIMIT:-100}" dbus-run-session -- python3 "$@"

#!/bin/bash
# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
# Runs inside the nested KWin of try.sh: a window to play in, next to the settings page of the effect.

# try.sh hides which desktop this is, so ask for the theme that follows the colour scheme of the configuration. Naming the
# desktop instead would also start its portals in here.
export QT_QPA_PLATFORMTHEME=kde

kcmshell6 kwin/effects/configs/kwin_catandmouse_config &
settings=$!

# KWin ignores a plugin it cannot use without a word. try.sh has passed on its terminal as descriptor 3.
loaded() { [ "$(busctl --user call org.kde.KWin /Effects org.kde.kwin.Effects isEffectLoaded s catandmouse)" = "b true" ]; }
for _ in {1..20}; do loaded && break; sleep 0.25; done
loaded || echo "貓咪沒有載入，視窗裡只會有一般游標。KWin 拒絕了這個外掛：可能是版本不同，或這裡無法使用 OpenGL。" >&3

# Plasma is not running in here to announce volume changes, so pass on what the slider in the window says.
/usr/lib/qt6/bin/qml "$(dirname "$0")/playground.qml" 2>&1 | while read -r line; do
    volume=${line#*VOLUME }
    case $line in
    *"VOLUME 0") busctl --user emit /org/kde/osdService org.kde.osdService osdText ss audio-volume-muted "" ;;
    *VOLUME*) busctl --user emit /org/kde/osdService org.kde.osdService osdProgress siis audio-volume-medium "$volume" 100 "" ;;
    *) echo "$line" ;;
    esac
done
kill $settings 2>/dev/null
exit 0

# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
# The newest Ubuntu, for run.sh: docker build -t catandmouse-gnome gnome/tests
FROM ubuntu:26.10
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        gnome-shell gjs dbus dbus-daemon python3 python3-dbus python3-pil gnome-shell-extension-prefs libgl1-mesa-dri adwaita-icon-theme \
        yaru-theme-icon gir1.2-gtk-3.0 gir1.2-gtk-4.0 gir1.2-adw-1 pulseaudio xwayland fonts-noto-cjk \
    && rm -rf /var/lib/apt/lists/*

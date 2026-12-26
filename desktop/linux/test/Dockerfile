# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
# X servers, window managers, compositors, both sound servers and Cinnamon, a shell that still runs on X11, for run.sh.
FROM ubuntu:26.10
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    xvfb xserver-xorg-core xserver-xorg-video-dummy x11-xserver-utils \
    openbox picom i3-wm xfwm4 xfce4-settings marco mate-settings-daemon-common cinnamon libgl1-mesa-dri \
    adwaita-icon-theme breeze-cursor-theme dbus dbus-bin libglib2.0-bin python3-dbus python3-dbusmock python3-gi python3-xlib python3-pil \
    pulseaudio pulseaudio-utils pipewire-pulse wireplumber \
    && rm -rf /var/lib/apt/lists/* && (getent passwd 1000 || useradd -m -u 1000 tester)

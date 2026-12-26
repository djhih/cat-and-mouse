# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
# A current Wine with a virtual screen and a virtual sound card, whose volume the cat watches, for run.sh. Nothing of it
# touches the desktop of the host.
FROM archlinux:base
RUN pacman -Syu --disable-download-timeout --noconfirm --needed wine xorg-server-xvfb xorg-xdpyinfo xorg-xprop xorg-xwininfo xorg-xrandr xdotool imagemagick \
    openbox picom python python-pillow ttf-dejavu wqy-zenhei \
    && rm -rf /var/cache/pacman/pkg/* /var/lib/pacman/sync/*
RUN sed -i '/^NoExtract.*i18n/d' /etc/pacman.conf && pacman -Sy --disable-download-timeout --noconfirm glibc pulseaudio \
    && rm -rf /var/cache/pacman/pkg/* /var/lib/pacman/sync/* \
    && echo zh_TW.UTF-8 UTF-8 >> /etc/locale.gen && locale-gen

#!/bin/bash
# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
# Tries the settings page out in a headless Chrome and attacks its server.
# Usage: run.sh PROGRAM [part of the name of a test]     PROGRAM is the catandmouse to be tested, built for Linux.
# Needs bubblewrap, Node 22 and Chrome or Chromium. Everything runs without network and without access to your session or
# your files, except for the folder .sandbox-settings, where the screenshots are.
set -eu
here=$(dirname "$(realpath "$0")")
program=$(realpath "$1")
work=$(realpath "$here/../../../..")/.sandbox-settings/test
rm -rf "$work"
mkdir -p "$work"/{tmp,bin}
# Instead of opening a page, it is only written down which one.
printf '#!/bin/sh\necho "$1" >>/tmp/opened\n' >"$work/bin/xdg-open"
chmod +x "$work/bin/xdg-open"
exec timeout -k 5 300 bwrap --die-with-parent --unshare-all --clearenv --new-session \
    --ro-bind /usr /usr --symlink usr/bin /bin --symlink usr/lib /lib --symlink usr/lib64 /lib64 --ro-bind /etc /etc --ro-bind-try /opt /opt \
    --proc /proc --dev /dev --bind "$work/tmp" /tmp --ro-bind "$work/bin" /run/bin --ro-bind "$here" /run/test --ro-bind "$program" /run/catandmouse \
    --setenv PATH /run/bin:/usr/bin --setenv HOME /tmp --setenv LANG en_US.UTF-8 --chdir /tmp node /run/test/test.mjs "${2:-}"

#!/bin/bash
# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
# End-to-end test of the built effect in throwaway KWin sessions, one per group, all at the same time.
# Usage: tests/nested/run.sh [BUILD_DIR [SANDBOX_DIR [GROUP...]]]
# Results, KWin logs and screenshots stay in SANDBOX_DIR/<group>. Set PRELOAD=/usr/lib/libasan.so for a sanitizer build.
#
# Each session runs in its own mount, network and process namespace. It sees the system read-only and has no way to reach
# the real desktop, its buses or the screen lock program (and with it PAM); only the GPU is shared.
# The folders of the test are bound again because they may be inside /tmp or /run, which are replaced.
set -u
here=$(dirname "$(realpath "$0")")
project=$(dirname "$(dirname "$here")")
build=$(realpath "${1:-$project/build}")
sandbox=$(realpath -m "${2:-$project/.sandbox-nested}")
shift $(($# < 2 ? $# : 2))
groups=${*:-reactions cursor settings screens lifecycle lock}
[ -f "$build/bin/kwin/effects/plugins/catandmouse.so" ] || { echo "no effect in $build, build it first" >&2; exit 2; }

tools=$sandbox/tools
mkdir -p "$tools"
qt=/usr/share/qt6/wayland/protocols
sources=()
for protocol in "$here"/protocol/fake-input.xml "$here"/protocol/pointer-constraints-unstable-v1.xml \
        $qt/cursor-shape/cursor-shape-v1.xml $qt/tablet/tablet-unstable-v2.xml $qt/xdg-activation/xdg-activation-v1.xml $qt/xdg-shell/xdg-shell.xml; do
    name=$(basename "$protocol" .xml)
    name=$tools/${name%-*v[0-9]}
    name=${name%-unstable}
    wayland-scanner client-header "$protocol" "$name.h" && wayland-scanner private-code "$protocol" "$name.c" || exit 2
    sources+=("$name.c")
done
TMPDIR=$tools gcc -Wall -O1 -I "$tools" -o "$tools/pilot" "$here/pilot.c" "${sources[@]}" -lwayland-client -lwayland-cursor -lm || exit 2

declare -A pids
for group in $groups; do
    dir=$sandbox/$group
    rm -rf "${dir:?}"
    mkdir -p "$dir"/{home,runtime,config,data,cache,state,tmp,shots}
    chmod 700 "$dir/runtime"
    printf '[Mouse]\ncursorTheme=breeze_cursors\n' >"$dir/config/kcminputrc"
    printf '#!/bin/sh\nexec "%s" greeter "%s"\n' "$tools/pilot" "$dir/unlock" >"$dir/greeter"
    chmod +x "$dir/greeter"
    timeout -k 5 150 bwrap --unshare-all --die-with-parent --new-session --clearenv \
        --ro-bind / / --proc /proc --dev /dev --dev-bind /dev/dri /dev/dri --tmpfs /run --tmpfs /tmp \
        --ro-bind "$project" "$project" --ro-bind "$build" "$build" --ro-bind "$tools" "$tools" --bind "$dir" "$dir" --ro-bind "$dir/greeter" /usr/lib/kscreenlocker_greet \
        --setenv PATH /usr/bin --setenv LANG C.UTF-8 --setenv HOME "$dir/home" --setenv TMPDIR "$dir/tmp" \
        --setenv XDG_RUNTIME_DIR "$dir/runtime" --setenv XDG_CONFIG_HOME "$dir/config" --setenv XDG_DATA_HOME "$dir/data" \
        --setenv XDG_CACHE_HOME "$dir/cache" --setenv XDG_STATE_HOME "$dir/state" \
        --setenv QT_PLUGIN_PATH "$build/bin" --setenv QT_FORCE_STDERR_LOGGING 1 \
        --setenv KWIN_SCREENSHOT_NO_PERMISSION_CHECKS 1 --setenv KWIN_WAYLAND_NO_PERMISSION_CHECKS 1 \
        --setenv PRELOAD "${PRELOAD:-}" --setenv PILOT "$tools/pilot" \
        dbus-run-session -- python3 -B "$here/nested.py" "$group" "$dir" >"$dir/result.log" 2>&1 &
    pids[$group]=$!
done

failed=0
for group in $groups; do
    if wait "${pids[$group]}"; then verdict=passed; else verdict=FAILED; failed=1; fi
    echo "== $group $verdict"
    grep -v '^ok' "$sandbox/$group/result.log"
done
exit $failed

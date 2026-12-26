#!/bin/bash
# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
# Makes the zip file that "gnome-extensions install" takes. Needs what core/web/build.sh does, glib-compile-schemas and
# python3. Argument: where to put it, build-gnome by default.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=$(realpath -m "${1:-$here/../build-gnome}")
uuid=$(sed -n 's/.*"uuid": "\(.*\)".*/\1/p' "$here/metadata.json")

cd "$here/.."
rm -rf "${out:?}/$uuid"
mkdir -p "$out/$uuid/schemas"
core/web/build.sh "$out/$uuid/catcore.wasm"
cp core/web/core.js gnome/metadata.json gnome/*.js LICENSES/GPL-2.0-or-later.txt "$out/$uuid"
cp gnome/schemas/*.xml "$out/$uuid/schemas"
glib-compile-schemas --strict "$out/$uuid/schemas"
rm -f "$out/$uuid.shell-extension.zip"
(cd "$out/$uuid" && python3 -m zipfile -c "$out/$uuid.shell-extension.zip" ./*)
ls -l "$out/$uuid.shell-extension.zip"

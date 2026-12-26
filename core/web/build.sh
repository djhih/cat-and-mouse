#!/bin/sh
# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
# Makes the core as WebAssembly. Needs only rustc with the target wasm32-unknown-unknown (rustup target add ...).
#   build.sh FILE     writes catcore.wasm there
#   build.sh          renews catcore.wasm.gz, which the settings page carries, so that building a program does not need
#                     that target. To be repeated whenever ../src changes; it may be made on any system.
#   build.sh check    tells whether catcore.wasm.gz still belongs to ../src
set -eu
here=$(dirname "$(realpath "$0")")
cd "$here/../.."
sources() { cat core/src/*.rs | sha256sum | cut -c 1-64; }
if [ "${1:-}" = check ]; then
    [ "$(cat "$here/catcore.source")" = "$(sources)" ] && echo "catcore.wasm.gz is up to date" && exit
    echo "core/src has changed: run core/web/build.sh" >&2
    exit 1
fi
file=${1:-$here/catcore.wasm}
# It is quick enough when optimised for size. Error messages contain the paths of the sources, but nobody needs to know
# where they were.
rustc --crate-name catcore --crate-type cdylib --edition 2024 --target wasm32-unknown-unknown -C opt-level=s -C lto=fat -C codegen-units=1 \
    -C panic=abort -C strip=symbols --remap-path-prefix="$PWD=." -o "$file" core/src/lib.rs
if [ -z "${1:-}" ]; then
    gzip -9nf "$file"
    sources >"$here/catcore.source"
fi
ls -l "$file"*

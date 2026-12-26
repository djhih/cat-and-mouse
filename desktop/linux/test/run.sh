#!/bin/sh
# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
# Runs the program on X servers of its own, inside a container, and looks at what they show.
# usage: run.sh path/to/catandmouse [name-of-a-test ...]
# Build the image first: docker build -t catandmouse-x11 - < Dockerfile
# OUT=... says where the pictures go.
set -e
here=$(cd "$(dirname "$0")" && pwd)
program=$(realpath "$1"); shift
out=${OUT:-$PWD/x11-test}
mkdir -p "$out"
exec timeout 300 docker run --pull never --rm --init --name "catandmouse-x11-test-$$" --user "$(id -u):$(id -g)" --network none --shm-size 512m \
  -v "$here:/test:ro" -v "$program:/opt/catandmouse:ro" -v "$out:/out" -e HOME=/tmp/home -e LANG=C.UTF-8 catandmouse-x11 \
  python3 -B /test/test.py "$@"

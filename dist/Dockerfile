# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
# Everything needed to build for Ubuntu and Windows, to type-check for macOS, and to build the helpers of the tests:
#   docker build -t catandmouse-package dist
# A program for Linux needs a glibc at least as new as the one it may have used here, so this is the Ubuntu it is meant for.
# macOS programs cannot be linked here: Apple's SDK may only be used on Apple computers.
FROM ubuntu:26.10
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    ca-certificates curl gcc libc6-dev gcc-mingw-w64-x86-64 dpkg-dev libglib2.0-bin libwayland-dev wayland-protocols nsis python3 \
    && rm -rf /var/lib/apt/lists/*
ENV RUSTUP_HOME=/opt/rust CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:$PATH
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal -c clippy \
    -t x86_64-pc-windows-gnu -t wasm32-unknown-unknown -t aarch64-apple-darwin -t x86_64-apple-darwin \
    && chmod -R a+rwX /opt/cargo /opt/rust

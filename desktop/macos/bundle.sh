#!/bin/sh
# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
# Builds "Cat and Mouse.app" for Apple silicon and Intel and packs it. Needs a Mac with Rust (rustup) and Xcode's command
# line tools. Without a certificate the signature only says that the file is undamaged, which macOS insists on:
#   SIGN="Developer ID Application: Name (TEAM)" desktop/macos/bundle.sh      signed; notarize the .zip afterwards
set -eu
cd "$(dirname "$0")/../.."
export MACOSX_DEPLOYMENT_TARGET=13.0
target=${CARGO_TARGET_DIR:-target}
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' desktop/Cargo.toml | head -n 1)
app="$target/macos/Cat and Mouse.app"
contents="$app/Contents"
# Error messages contain the paths of the sources, but nobody needs to know where they were. Unlike in RUSTFLAGS, spaces
# are allowed in them here.
CARGO_ENCODED_RUSTFLAGS=$(printf '%s\037%s' "--remap-path-prefix=$PWD=." "--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}/registry/src=crates")
export CARGO_ENCODED_RUSTFLAGS

for arch in aarch64 x86_64; do
    rustup target add "$arch-apple-darwin"
    cargo build --release --locked -p catandmouse --target "$arch-apple-darwin"
done
rm -rf "$app"
mkdir -p "$contents/MacOS" "$contents/Resources/en.lproj" "$contents/Resources/zh-Hant.lproj"
lipo -create -output "$contents/MacOS/catandmouse" "$target/aarch64-apple-darwin/release/catandmouse" "$target/x86_64-apple-darwin/release/catandmouse"
sed "s/VERSION/$version/" desktop/macos/Info.plist > "$contents/Info.plist"
cp desktop/macos/icon.icns LICENSES/GPL-2.0-or-later.txt "$contents/Resources/"
python3 dist/licenses.py aarch64-apple-darwin > "$contents/Resources/THIRD-PARTY.txt"
# These folders also tell AppKit in which languages its own texts may appear.
echo 'CFBundleDisplayName = "Cat and Mouse";' > "$contents/Resources/en.lproj/InfoPlist.strings"
echo 'CFBundleDisplayName = "貓與滑鼠";' > "$contents/Resources/zh-Hant.lproj/InfoPlist.strings"
plutil -lint "$contents/Info.plist" "$contents"/Resources/*.lproj/InfoPlist.strings

if [ -n "${SIGN:-}" ]; then
    codesign --force --options runtime --timestamp --sign "$SIGN" "$app"
else
    codesign --force --sign - "$app"
fi
codesign --verify --strict "$app"
zip="$target/macos/CatAndMouse-$version-macos.zip"
rm -f "$zip"
ditto -c -k --keepParent "$app" "$zip"   # unlike zip it keeps everything the signature covers
echo "$zip"

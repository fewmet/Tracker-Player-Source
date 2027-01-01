#!/bin/sh
# Builds dist/Tracker-Player.dmg for both kinds of Mac.
set -e
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=14.0
unset TRACKER_PLAYER_TEST
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin
rm -rf dist/mac
mkdir -p dist/mac
lipo -create -output dist/tracker-player target/aarch64-apple-darwin/release/tracker-player target/x86_64-apple-darwin/release/tracker-player
sh mac/bundle.sh dist/tracker-player dist/mac
ln -s /Applications dist/mac/Applications
hdiutil create -volname "Tracker Player" -srcfolder dist/mac -ov -format UDZO dist/Tracker-Player.dmg
hdiutil verify dist/Tracker-Player.dmg

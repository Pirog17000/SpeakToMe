#!/bin/sh
# Copyright (c) Michael Susha aka Pirog, 2026
# Собирает dist/SpeakToMe.app для Apple Silicon и Intel и zip для релиза.
set -e
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=13.0
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cargo build --release --bin SpeakToMe --target aarch64-apple-darwin --target x86_64-apple-darwin
APP=dist/SpeakToMe.app/Contents
rm -rf dist/SpeakToMe.app
mkdir -p $APP/MacOS $APP/Resources
lipo -create target/aarch64-apple-darwin/release/SpeakToMe target/x86_64-apple-darwin/release/SpeakToMe -output $APP/MacOS/SpeakToMe
sed "s/VERSION/$VERSION/" mac/Info.plist > $APP/Info.plist
cp -R Model LICENSE $APP/Resources/
codesign --force --sign - dist/SpeakToMe.app
codesign --verify --strict dist/SpeakToMe.app
ditto -c -k --keepParent dist/SpeakToMe.app "dist/SpeakToMe-$VERSION-macos.zip"

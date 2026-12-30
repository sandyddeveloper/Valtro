#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
APP="$ROOT/dist/Valtro.app"
DMG="$ROOT/dist/Valtro-macOS.dmg"

cargo build -p valtro-mac --release
rm -rf "$APP" "$DMG"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$ROOT/target/release/valtro-mac" "$APP/Contents/MacOS/valtro-mac"
cp "$ROOT/package/macos/Info.plist" "$APP/Contents/Info.plist"
hdiutil create -volname "Valtro" -srcfolder "$APP" -ov -format UDZO "$DMG"
echo "Built $DMG"

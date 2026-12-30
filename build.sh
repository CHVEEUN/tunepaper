#!/bin/bash
# Builds the app on this Mac, installs it in ~/Applications and opens it.
#   build.sh --check         build only, install nothing
#   build.sh --output DIR    put Tunepaper.app in DIR instead of installing it
set -euo pipefail
cd "$(dirname "$0")"
xcrun --find swiftc >/dev/null 2>&1 || { echo "The Xcode command line tools are required: xcode-select --install"; exit 1; }
tmp="$(mktemp -d)"; app="$tmp/Tunepaper.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$app/Contents/Frameworks"
xcrun swiftc -O -swift-version 5 -target "$(uname -m)-apple-macos14.0" main.swift Look.swift NowPlaying.swift Strings.swift PullRequests.swift YouTubeCover.swift Migration.swift Volume.swift Playlists.swift Lyrics.swift -o "$app/Contents/MacOS/Tunepaper"
cp Info.plist "$app/Contents/Info.plist"
cp panel.html background.html calendar.html stage.html controls.html lists.html fonts/Ballet.ttf icon/Tunepaper.icns "$app/Contents/Resources/"
cp -R en.lproj ko.lproj "$app/Contents/Resources/"
bash vendor/build-adapter.sh "$app/Contents/Frameworks"
cp vendor/mediaremote-adapter/bin/mediaremote-adapter.pl "$app/Contents/Resources/"
cp vendor/mediaremote-adapter/LICENSE "$app/Contents/Resources/mediaremote-adapter-LICENSE.txt"
cp fonts/OFL.txt "$app/Contents/Resources/Ballet-OFL.txt"
codesign --force --sign - "$app"
[ "${1:-}" = "--check" ] && { echo "Build check passed: $app"; exit 0; }
[ "${1:-}" = "--output" ] && { mkdir -p "$2"; mv "$app" "$2/"; echo "Built: $2/Tunepaper.app"; exit 0; }
pkill -x Tunepaper 2>/dev/null || true
# Open the new app only after the old one has quit (up to 5 seconds).
for _ in $(seq 50); do pgrep -x Tunepaper >/dev/null || break; sleep 0.1; done
mkdir -p "$HOME/Applications"
rm -rf "$HOME/Applications/Tunepaper.app"
mv "$app" "$HOME/Applications/"
sleep 1
open "$HOME/Applications/Tunepaper.app" || { sleep 2; open "$HOME/Applications/Tunepaper.app"; }
echo "Installed: ~/Applications/Tunepaper.app"

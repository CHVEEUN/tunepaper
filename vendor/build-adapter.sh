#!/bin/bash
# Builds mediaremote-adapter with clang and puts MediaRemoteAdapter.framework in folder $1 (no CMake needed).
set -euo pipefail
out="$1"; src="$(cd "$(dirname "$0")" && pwd)/mediaremote-adapter"; fw="$out/MediaRemoteAdapter.framework"
mkdir -p "$fw/Versions/A/Resources"
xcrun clang -dynamiclib -O2 -fobjc-arc -fvisibility=default -w -arch "$(uname -m)" -mmacosx-version-min=14.0 \
  -I "$src/include" -I "$src/src" "$src"/src/adapter/*.m "$src"/src/private/*.m "$src"/src/utility/*.m \
  -framework Foundation -framework AppKit -framework ImageIO -framework UniformTypeIdentifiers \
  -install_name @rpath/MediaRemoteAdapter.framework/Versions/A/MediaRemoteAdapter -o "$fw/Versions/A/MediaRemoteAdapter"
cat > "$fw/Versions/A/Resources/Info.plist" <<'P'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>com.vandenbe.MediaRemoteAdapter</string>
<key>CFBundleExecutable</key><string>MediaRemoteAdapter</string>
<key>CFBundleName</key><string>MediaRemoteAdapter</string>
<key>CFBundlePackageType</key><string>FMWK</string>
<key>CFBundleShortVersionString</key><string>0.9.1</string>
<key>CFBundleVersion</key><string>0.9.1</string>
</dict></plist>
P
ln -s A "$fw/Versions/Current"; ln -s Versions/Current/MediaRemoteAdapter "$fw/MediaRemoteAdapter"; ln -s Versions/Current/Resources "$fw/Resources"
codesign --force --sign - "$fw"

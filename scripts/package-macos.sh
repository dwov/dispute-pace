#!/usr/bin/env bash
set -euo pipefail

version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
staging=$(mktemp -d)
trap 'rm -rf "$staging"' EXIT
app="$staging/Dispute Pace.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$staging/AppIcon.iconset" dist

lipo -create \
    target/aarch64-apple-darwin/release/dispute-pace \
    target/x86_64-apple-darwin/release/dispute-pace \
    -output "$app/Contents/MacOS/dispute-pace"
chmod +x "$app/Contents/MacOS/dispute-pace"
lipo "$app/Contents/MacOS/dispute-pace" -verify_arch arm64 x86_64

for size in 16 32 128 256 512; do
    sips -z "$size" "$size" assets/app-icon.png --out "$staging/AppIcon.iconset/icon_${size}x${size}.png" >/dev/null
    double=$((size * 2))
    sips -z "$double" "$double" assets/app-icon.png --out "$staging/AppIcon.iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$staging/AppIcon.iconset" -o "$app/Contents/Resources/AppIcon.icns"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key><string>dispute-pace</string>
    <key>CFBundleIdentifier</key><string>com.dwov.dispute-pace</string>
    <key>CFBundleName</key><string>Dispute Pace</string>
    <key>CFBundleDisplayName</key><string>Dispute Pace</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>CFBundleIconFile</key><string>AppIcon</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict "$app"

# Keep the DMG clean: only the app and an Applications shortcut.
mkdir "$staging/dmg"
mv "$app" "$staging/dmg/"
ln -s /Applications "$staging/dmg/Applications"
hdiutil create -volname 'Dispute Pace' -srcfolder "$staging/dmg" -ov -format UDZO dist/Dispute-Pace-macOS-universal.dmg

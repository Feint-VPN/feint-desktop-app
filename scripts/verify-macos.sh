#!/bin/bash
set -exuo pipefail
pkgutil --expand-full dist/Feint-macOS-*.pkg "$RUNNER_TEMP/feint-product"
cd "$RUNNER_TEMP/feint-product"
find Resources -type f | sort
for lang in en ru es de; do
  for name in welcome.html conclusion.html Feint.png; do
    test -s "Resources/$lang.lproj/$name"
  done
done
test -s Resources/RippleLight.png
test -s Resources/RippleDark.png
cd FeintCore.pkg/Payload
for path in Applications/Feint.app/Contents/MacOS/Feint Library/PrivilegedHelperTools/cloud.feint.{tunnel,sing-box}; do
  test -x "$path"
done
app=Applications/Feint.app/Contents
test "$(plutil -extract CFBundleIconFile raw "$app/Info.plist")" = Feint.icns
iconutil -c iconset "$app/Resources/Feint.icns" -o "$RUNNER_TEMP/verified.iconset"
xcrun swift "$GITHUB_WORKSPACE/scripts/check-mac-art.swift" "$RUNNER_TEMP/verified.iconset" "$app/Resources"
cd "$GITHUB_WORKSPACE"
hdiutil verify dist/Feint-macOS-*.dmg
mount="$RUNNER_TEMP/feint-image"
hdiutil attach -readonly -nobrowse -mountpoint "$mount" dist/Feint-macOS-*.dmg
trap 'hdiutil detach "$mount"' EXIT
test -s "$mount/.DS_Store"
test -s "$mount/.background.tiff"
test -s "$mount/.VolumeIcon.icns"
test "$(readlink "$mount/Applications")" = /Applications
codesign --verify --deep --strict "$mount/Feint.app"

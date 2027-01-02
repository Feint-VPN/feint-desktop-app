#!/bin/bash
set -exuo pipefail
pkgutil --expand-full dist/Feint-macOS-*.pkg "$RUNNER_TEMP/feint-product"
cd "$RUNNER_TEMP/feint-product"
python3 - <<'PY'
import base64
import re
from pathlib import Path

for lang in ("en", "ru", "es", "de"):
    for name in ("welcome.html", "conclusion.html"):
        page = Path("Resources", lang + ".lproj", name)
        image = re.search(r'data:image/png;base64,([^"]+)', page.read_text(encoding="utf-8"))
        if not image or not base64.b64decode(image[1], validate=True).startswith(b"\x89PNG\r\n\x1a\n"):
            raise SystemExit(f"Missing or invalid Feint icon in {page}")
PY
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

#!/usr/bin/env bash
# Package an already-built native release binary. No credentials are required.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"
target="${1:?Usage: bash scripts/package-macos.sh <Rust target>}"
case "$target" in
  aarch64-apple-darwin) arch=arm64 ;;
  x86_64-apple-darwin) arch=x64 ;;
  *) echo "Unsupported macOS target: $target" >&2; exit 1 ;;
esac

binary="$root/target/$target/release/ghostie"
[[ -f "$binary" ]] || { echo "Build the release binary first: $binary" >&2; exit 1; }
version="$(cargo metadata --no-deps --format-version 1 --locked | python3 -c \
  'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"] == "ghostie"))')"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
app="$work/image/Ghostie.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$root/dist"
ditto "$binary" "$app/Contents/MacOS/ghostie"
chmod 755 "$app/Contents/MacOS/ghostie"
ditto assets/icon.icns "$app/Contents/Resources/Ghostie.icns"
ditto LICENSE "$app/Contents/Resources/LICENSE"

python3 - "$app/Contents/Info.plist" "$version" "${MACOSX_DEPLOYMENT_TARGET:-11.0}" <<'PY'
import plistlib, sys
with open(sys.argv[1], 'wb') as output:
    plistlib.dump({
        'CFBundleName': 'Ghostie',
        'CFBundleDisplayName': 'Ghostie',
        'CFBundleIdentifier': 'com.geekg.ghostie',
        'CFBundleExecutable': 'ghostie',
        'CFBundleIconFile': 'Ghostie.icns',
        'CFBundlePackageType': 'APPL',
        'CFBundleShortVersionString': sys.argv[2],
        'CFBundleVersion': sys.argv[2],
        'LSMinimumSystemVersion': sys.argv[3],
        'LSApplicationCategoryType': 'public.app-category.photography',
        'NSHighResolutionCapable': True,
        'NSHumanReadableCopyright': 'Copyright © 2026 Ghostie contributors. MIT License.',
    }, output)
PY

# Re-sign the complete bundle after adding Info.plist and resources. Apple
# Silicon requires a valid signature even when no Developer ID is available.
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
plutil -lint "$app/Contents/Info.plist"
ln -s /Applications "$work/image/Applications"
dmg="$root/dist/Ghostie-macos-$arch.dmg"
hdiutil create -ov -volname Ghostie -srcfolder "$work/image" -format UDZO "$dmg"
hdiutil verify "$dmg"
echo "Created $dmg (Ghostie $version)"

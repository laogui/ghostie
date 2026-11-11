#!/usr/bin/env bash
# Package an already-built native release binary into an ad-hoc signed DMG.
# Requires the NSH 0.4.0 CLI for the app resource bundle. No Apple credentials.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"
target="${1:?Usage: bash scripts/package-macos.sh <Rust target>}"
case "$target" in
  aarch64-apple-darwin) arch=arm64 ;;
  x86_64-apple-darwin) arch=x64 ;;
  *) echo "Unsupported macOS target: $target" >&2; exit 1 ;;
esac

nsh_bin="${NSH_BIN:-nsh}"
case "$("$nsh_bin" --version)" in
  'nsh 0.4.0 '*) ;;
  *) echo 'Packaging requires NSH CLI 0.4.0.' >&2; exit 1 ;;
esac

binary="$root/target/$target/release/ghostie"
[[ -f "$binary" ]] || { echo "Build the release binary first: $binary" >&2; exit 1; }
version="$(cargo metadata --no-deps --format-version 1 --locked | python3 -c \
  'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"] == "ghostie"))')"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
# NSH's generated runner defaults to 1200×800 and its icon conversion fails on
# this host. Keep its resource registry, then install our binary and ICNS.
"$nsh_bin" package crates/ghostie --target macos --out "$work/pkg" \
  --name Ghostie --id com.geekg.ghostie --app-version "$version"
app="$(find "$work/pkg" -name 'Ghostie.app' -type d -print -quit)"
[[ -d "$app" ]] || { echo "NSH did not produce Ghostie.app" >&2; exit 1; }
executable="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$app/Contents/Info.plist")"
cp "$binary" "$app/Contents/MacOS/$executable"
chmod 755 "$app/Contents/MacOS/$executable"
cp assets/icon.icns "$app/Contents/Resources/Ghostie.icns"
cp LICENSE "$app/Contents/Resources/LICENSE"
cp crates/ghostie/assets/icons/LICENSE "$app/Contents/Resources/LICENSE-LUCIDE"

python3 - "$app/Contents/Info.plist" <<'PY'
import plistlib, sys
path = sys.argv[1]
with open(path, 'rb') as source:
    info = plistlib.load(source)
assert info['CFBundleIdentifier'] == 'com.geekg.ghostie'
info['CFBundleIconFile'] = 'Ghostie.icns'
info['LSMinimumSystemVersion'] = '14.0'
info['LSApplicationCategoryType'] = 'public.app-category.photography'
info['NSHumanReadableCopyright'] = 'Copyright © 2026 Ghostie contributors. MIT License.'
info.pop('NSMicrophoneUsageDescription', None)
info.pop('NSSpeechRecognitionUsageDescription', None)
with open(path, 'wb') as output:
    plistlib.dump(info, output)
PY

test -s "$app/Contents/Resources/nsh/assets/@ghostie/icon.png"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
plutil -lint "$app/Contents/Info.plist"

mkdir -p "$work/image" "$root/dist"
ditto "$app" "$work/image/Ghostie.app"
ln -s /Applications "$work/image/Applications"
dmg="$root/dist/Ghostie-macos-$arch.dmg"
hdiutil create -ov -volname Ghostie -srcfolder "$work/image" -format UDZO "$dmg"
hdiutil verify "$dmg"
echo "Created $dmg (Ghostie $version)"

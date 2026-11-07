#!/usr/bin/env bash
# NSH candidate for the host architecture only. Never writes Ghostie-* releases.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"
nsh_bin="${NSH_BIN:-nsh}"
case "$("$nsh_bin" --version)" in
  'nsh 0.4.0 '*) ;;
  *) echo 'The candidate packager requires NSH CLI 0.4.0.' >&2; exit 1 ;;
esac
export MACOSX_DEPLOYMENT_TARGET=14.0
# iconutil fails on this host with NSH's generated iconset. Reuse the existing
# checked-in ICNS after NSH packages the real Rust UI and its asset registry.
"$nsh_bin" package crates/ghostie-nsh --target macos --out "$root/dist/nsh-preview"
app="$root/dist/nsh-preview/Ghostie NSH Preview.app"
# NSH 0.4's generated runner defaults to 1200×800. Ship our own Rust entry
# point so packaged and cargo-run windows both use the original 580×660 size.
# The generated bundle still supplies NSH's resource registry and assets.
cargo build --manifest-path crates/ghostie-nsh/Cargo.toml --release --locked
candidate_binary="$(cargo metadata --manifest-path crates/ghostie-nsh/Cargo.toml --no-deps --format-version 1 --locked | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"] + "/release/ghostie-nsh")')"
executable="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$app/Contents/Info.plist")"
test -x "$candidate_binary"
cp "$candidate_binary" "$app/Contents/MacOS/$executable"
cp assets/icon.icns "$app/Contents/Resources/Ghostie.icns"
cp LICENSE "$app/Contents/Resources/LICENSE"
cp crates/ghostie-nsh/assets/icons/LICENSE "$app/Contents/Resources/LICENSE-LUCIDE"
python3 - "$app/Contents/Info.plist" <<'PY'
import plistlib, sys
path = sys.argv[1]
with open(path, 'rb') as source:
    info = plistlib.load(source)
assert info['CFBundleIdentifier'] == 'com.ghostie.nsh-preview'
info['CFBundleIconFile'] = 'Ghostie.icns'
info['LSMinimumSystemVersion'] = '14.0'
# The generated host supports speech, but Ghostie does not use it.
info.pop('NSMicrophoneUsageDescription', None)
info.pop('NSSpeechRecognitionUsageDescription', None)
with open(path, 'wb') as output:
    plistlib.dump(info, output)
PY
test -s "$app/Contents/Resources/nsh/assets/@ghostie-nsh/icon.png"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
plutil -lint "$app/Contents/Info.plist"
echo "Created candidate: $app"

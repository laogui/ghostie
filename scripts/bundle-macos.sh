#!/usr/bin/env bash
# Release .app + .dmg, signed with the Developer ID in this repo's .env.
# Does not notarize. APPLE_API_* in .env is there for a later notarization step.

set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

env_file="$root/.env"
if [[ ! -f "$env_file" ]]; then
  echo "找不到 $env_file" >&2
  echo "按 .env.example 填写，并把 App Store Connect 的 AuthKey.p8 放到 signing/。" >&2
  exit 1
fi
set -a
# shellcheck disable=SC1091
source "$env_file"
set +a

if [[ -z "${APPLE_SIGNING_IDENTITY}" ]]; then
  echo "APPLE_SIGNING_IDENTITY 为空。" >&2
  exit 1
fi

for cmd in cargo codesign hdiutil ditto; do
  if ! command -v "$cmd" >/dev/null 2>&1; then
    echo "缺少命令: $cmd" >&2
    exit 1
  fi
done

if ! cargo bundle --version >/dev/null 2>&1; then
  echo "需要 cargo-bundle: cargo install cargo-bundle" >&2
  exit 1
fi

echo "签名身份: ${APPLE_SIGNING_IDENTITY}"
cargo bundle -p ghostie --release --format osx

app="$root/target/release/bundle/osx/Ghostie.app"
if [[ ! -d "$app" ]]; then
  echo "未找到 $app" >&2
  exit 1
fi

echo "签名 $app"
codesign --force --options runtime --timestamp \
  --sign "$APPLE_SIGNING_IDENTITY" \
  "$app"
codesign --verify --deep --strict --verbose=2 "$app"

dmg_dir="$root/target/release/bundle/dmg"
dmg="$dmg_dir/Ghostie.dmg"
mkdir -p "$dmg_dir"
rm -f "$dmg"

work="$(mktemp -d)"
mount_point=""
cleanup() {
  if [[ -n "$mount_point" ]]; then
    hdiutil detach "$mount_point" >/dev/null 2>&1 \
      || diskutil eject "$mount_point" >/dev/null 2>&1 \
      || true
  fi
  rm -rf "$work"
}
trap cleanup EXIT

staging="$work/staging.dmg"
app_kb="$(du -sk "$app" | awk '{print $1}')"
size_mb="$(((app_kb + 51200) / 1024 + 20))"

hdiutil create -ov -fs HFS+ -size "${size_mb}m" -volname Ghostie "$staging"
attach_out="$(hdiutil attach -nobrowse -noverify -noautoopen "$staging")"
mount_point="$(printf '%s\n' "$attach_out" | awk '/\/Volumes\// { print $NF }' | tail -1)"
if [[ -z "$mount_point" || ! -d "$mount_point" ]]; then
  echo "无法挂载 staging 磁盘映像。" >&2
  printf '%s\n' "$attach_out" >&2
  exit 1
fi

ditto "$app" "$mount_point/Ghostie.app"
ln -s /Applications "$mount_point/Applications"
codesign --verify --deep --strict "$mount_point/Ghostie.app"
sync
hdiutil detach "$mount_point"
mount_point=""

hdiutil convert "$staging" -ov -format UDZO -imagekey zlib-level=9 -o "$dmg"
codesign --force --timestamp --sign "$APPLE_SIGNING_IDENTITY" "$dmg"
codesign --verify --verbose=2 "$dmg"

echo "完成:"
echo "  $app"
echo "  $dmg"

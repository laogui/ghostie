#!/usr/bin/env bash
# Build macOS packages locally, publish a GitHub Release, and deploy the
# updated landing page to Cloudflare Pages in one command.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

TARGETS_CSV="aarch64-apple-darwin,x86_64-apple-darwin"
WITH_WINDOWS=0
SKIP_CHECKS=0
SKIP_RELEASE=0
SKIP_WEBSITE=0
DRY_RUN=0
ALLOW_DIRTY=0

usage() {
  cat <<'EOF'
Usage: bash scripts/release-local.sh [options]

Options:
  --targets <list>   Comma-separated macOS Rust targets
                     (default: aarch64-apple-darwin,x86_64-apple-darwin)
  --with-windows     Include Ghostie-windows-x64-{setup.exe,portable.zip} from dist/
  --skip-checks      Skip cargo fmt, clippy, and cargo test
  --skip-release     Skip git tag push and GitHub Release upload
  --skip-website     Skip Cloudflare Pages deployment
  --dry-run          Build, package, and prepare dist/website without pushing or deploying
  --allow-dirty      Allow publishing when tracked files have uncommitted changes
  -h, --help         Show this help message
EOF
}

die() {
  echo "error: $*" >&2
  exit 1
}

parse_args() {
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --targets)
        [[ $# -ge 2 ]] || die "--targets requires a value"
        TARGETS_CSV="$2"
        shift 2
        ;;
      --with-windows) WITH_WINDOWS=1; shift ;;
      --skip-checks) SKIP_CHECKS=1; shift ;;
      --skip-release) SKIP_RELEASE=1; shift ;;
      --skip-website) SKIP_WEBSITE=1; shift ;;
      --dry-run) DRY_RUN=1; shift ;;
      --allow-dirty) ALLOW_DIRTY=1; shift ;;
      -h|--help) usage; exit 0 ;;
      *) die "Unknown option: $1" ;;
    esac
  done
}

dmg_for_target() {
  case "$1" in
    aarch64-apple-darwin) echo "Ghostie-macos-arm64.dmg" ;;
    x86_64-apple-darwin) echo "Ghostie-macos-x64.dmg" ;;
    *) die "Unsupported macOS target: $1" ;;
  esac
}

read_version() {
  cargo metadata --no-deps --format-version 1 --locked | python3 -c '
import json, sys
metadata = json.load(sys.stdin)
cargo_ver = next(p["version"] for p in metadata["packages"] if p["name"] == "ghostie")
with open("crates/ghostie/nsh.json", "r", encoding="utf-8") as f:
    nsh_ver = json.load(f)["version"]
if cargo_ver != nsh_ver:
    raise SystemExit(f"Version mismatch: Cargo.toml={cargo_ver} vs crates/ghostie/nsh.json={nsh_ver}")
print(cargo_ver)
'
}

check_prerequisites() {
  local cmd
  for cmd in cargo rustup python3 shasum; do
    command -v "$cmd" >/dev/null 2>&1 || die "Missing required tool: $cmd"
  done

  local nsh_bin="${NSH_BIN:-nsh}"
  command -v "$nsh_bin" >/dev/null 2>&1 || die "Missing NSH CLI (set NSH_BIN or add nsh 0.4.0 to PATH)"
  case "$("$nsh_bin" --version)" in
    'nsh 0.4.0 '*) ;;
    *) die "Packaging requires NSH CLI 0.4.0" ;;
  esac

  if [[ "$DRY_RUN" -eq 0 && "$SKIP_RELEASE" -eq 0 ]]; then
    command -v gh >/dev/null 2>&1 || die "Missing GitHub CLI (gh)"
    gh auth status >/dev/null 2>&1 || die "gh is not authenticated; run 'gh auth login'"
    if [[ "$ALLOW_DIRTY" -eq 0 ]]; then
      git diff --quiet && git diff --cached --quiet || die "Tracked files have uncommitted changes (pass --allow-dirty to override)"
    fi
  fi

  if [[ "$DRY_RUN" -eq 0 && "$SKIP_WEBSITE" -eq 0 ]]; then
    if ! command -v wrangler >/dev/null 2>&1 && ! command -v npx >/dev/null 2>&1; then
      die "Missing wrangler or npx for Cloudflare Pages deployment"
    fi
  fi
}

load_env() {
  if [[ -f "$ROOT/.env" ]]; then
    set -a
    # shellcheck disable=SC1091
    source "$ROOT/.env"
    set +a
  fi
}

run_checks() {
  if [[ "$SKIP_CHECKS" -eq 1 ]]; then
    echo "==> Skipping fmt, clippy, and tests (--skip-checks)"
    return
  fi
  echo "==> Checking formatting, running clippy, and running release tests"
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets --release --locked -- -D warnings
  cargo test --workspace --release --locked
}

build_and_package() {
  local release_dir="$1"
  rm -rf "$release_dir"
  mkdir -p "$release_dir"

  local installed_targets
  installed_targets="$(rustup target list --installed)"

  local targets=()
  IFS=',' read -r -a targets <<< "$TARGETS_CSV"
  [[ ${#targets[@]} -gt 0 ]] || die "No targets specified"

  export MACOSX_DEPLOYMENT_TARGET=14.0
  local target dmg
  for target in "${targets[@]}"; do
    dmg="$(dmg_for_target "$target")"
    if ! grep -qx "$target" <<<"$installed_targets"; then
      die "Rust target '$target' is not installed; run: rustup target add $target"
    fi
    echo "==> Building release binary for $target"
    cargo build -p ghostie --release --locked --target "$target"
    echo "==> Packaging $dmg"
    bash scripts/package-macos.sh "$target"
    cp "$ROOT/dist/$dmg" "$release_dir/$dmg"
  done

  if [[ "$WITH_WINDOWS" -eq 1 ]]; then
    local win_file
    for win_file in Ghostie-windows-x64-setup.exe Ghostie-windows-x64-portable.zip; do
      [[ -f "$ROOT/dist/$win_file" ]] || die "Missing Windows package: dist/$win_file"
      cp "$ROOT/dist/$win_file" "$release_dir/$win_file"
    done
  fi

  (
    cd "$release_dir"
    shasum -a 256 Ghostie-* > SHA256SUMS.txt
  )
}

write_release_notes() {
  local release_dir="$1"
  local notes_file="$release_dir/release-notes.md"
  {
    echo "## Downloads"
    [[ -f "$release_dir/Ghostie-macos-arm64.dmg" ]] && echo "- Apple Silicon Mac: \`Ghostie-macos-arm64.dmg\`"
    [[ -f "$release_dir/Ghostie-macos-x64.dmg" ]] && echo "- Intel Mac: \`Ghostie-macos-x64.dmg\`"
    [[ -f "$release_dir/Ghostie-windows-x64-setup.exe" ]] && echo "- Windows x64 installer: \`Ghostie-windows-x64-setup.exe\`"
    [[ -f "$release_dir/Ghostie-windows-x64-portable.zip" ]] && echo "- Windows x64 portable: \`Ghostie-windows-x64-portable.zip\`"
    echo ""
    echo "macOS 14 or later. Packages use ad-hoc signing and are not notarized by Apple."
    if [[ -f "$release_dir/Ghostie-windows-x64-setup.exe" ]]; then
      echo "Windows 10 1809 or later. Windows packages are not code-signed. Your system may show a security warning on first launch."
    fi
  } > "$notes_file"
}

ensure_remote_tag() {
  local tag="$1"
  local head_sha ls_out remote_sha
  head_sha="$(git rev-parse HEAD)"
  ls_out="$(git ls-remote --tags origin "refs/tags/$tag" "refs/tags/$tag^{}")"
  remote_sha="$(awk -v peeled="refs/tags/$tag^{}" -v raw="refs/tags/$tag" '
    $2 == peeled { p = $1 }
    $2 == raw    { r = $1 }
    END { print (p != "" ? p : r) }
  ' <<<"$ls_out")"

  if [[ -n "$remote_sha" && "$remote_sha" != "$head_sha" ]]; then
    die "Remote tag $tag already points to $remote_sha (HEAD is $head_sha); bump version or delete remote tag first"
  fi

  if [[ -z "$remote_sha" ]]; then
    git tag -f "$tag" "$head_sha" >/dev/null
    echo "==> Pushing tag $tag ($head_sha)"
    git push origin "refs/tags/$tag"
  else
    echo "==> Tag $tag already points to HEAD ($head_sha)"
  fi
}

publish_github_release() {
  local tag="$1"
  local release_dir="$2"
  write_release_notes "$release_dir"

  if [[ "$DRY_RUN" -eq 1 || "$SKIP_RELEASE" -eq 1 ]]; then
    echo "==> Skipping GitHub Release upload"
    return
  fi

  ensure_remote_tag "$tag"
  local head_sha
  head_sha="$(git rev-parse HEAD)"

  if ! gh release view "$tag" >/dev/null 2>&1; then
    echo "==> Creating GitHub Release $tag"
    if [[ "$tag" == *-* ]]; then
      gh release create "$tag" --verify-tag --target "$head_sha" \
        --title "Ghostie $tag" --notes-file "$release_dir/release-notes.md" --prerelease
    else
      gh release create "$tag" --verify-tag --target "$head_sha" \
        --title "Ghostie $tag" --notes-file "$release_dir/release-notes.md"
    fi
  fi

  echo "==> Uploading packages and SHA256SUMS.txt to $tag"
  gh release upload "$tag" "$release_dir"/Ghostie-* "$release_dir/SHA256SUMS.txt" --clobber
}

deploy_website() {
  local tag="$1"
  if [[ "$tag" == *-* ]]; then
    echo "==> Prerelease $tag: skipping production website update"
    return
  fi

  local label="最新版本已发布"
  if [[ "$DRY_RUN" -eq 1 || "$SKIP_RELEASE" -eq 1 ]]; then
    if ! gh release view "$tag" >/dev/null 2>&1; then
      label="首个版本即将发布"
    fi
  fi

  echo "==> Preparing website ($tag: $label)"
  rm -rf "$ROOT/dist/website"
  python3 "$ROOT/scripts/prepare-website.py" "$ROOT/dist/website" "$tag" "$label"

  if [[ "$DRY_RUN" -eq 1 || "$SKIP_WEBSITE" -eq 1 ]]; then
    echo "==> Skipping Cloudflare Pages deploy (output ready at dist/website)"
    return
  fi

  echo "==> Deploying dist/website to Cloudflare Pages project 'ghostie'"
  if command -v wrangler >/dev/null 2>&1; then
    wrangler pages deploy "$ROOT/dist/website" --project-name=ghostie --branch=main --commit-dirty=true
  else
    npx --yes wrangler pages deploy "$ROOT/dist/website" --project-name=ghostie --branch=main --commit-dirty=true
  fi
}

main() {
  parse_args "$@"
  load_env
  check_prerequisites

  local version tag release_dir
  version="$(read_version)"
  tag="v$version"
  release_dir="$ROOT/dist/release-$tag"

  echo "==> Local release pipeline for Ghostie $tag (targets: $TARGETS_CSV)"
  run_checks
  build_and_package "$release_dir"
  publish_github_release "$tag" "$release_dir"
  deploy_website "$tag"
  echo "==> Done! Artifacts staged in dist/release-$tag"
}

main "$@"

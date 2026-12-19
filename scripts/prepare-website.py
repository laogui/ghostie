#!/usr/bin/env python3
"""Copy the static website, resolve latest release metadata, and render available download links."""

import argparse
import html
import json
import re
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Iterable, Optional, Set, Tuple

VERSION_TOKEN = "__GHOSTIE_VERSION__"
LABEL_TOKEN = "__GHOSTIE_RELEASE_LABEL__"
VERSION_PATTERN = re.compile(r"^v\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$")
RELEASE_VERSION_ATTR_PATTERN = re.compile(r"(<b\b[^>]*\bdata-release-version\b[^>]*>)[^<]*(</b>)")
RELEASE_LABEL_ATTR_PATTERN = re.compile(r"(<span\b[^>]*\bdata-release-label\b[^>]*>)[^<]*(</span>)")
INLINE_RELEASE_PATTERN = re.compile(
    r"(<b>)(v\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)(</b>)([^<]*)(<i>)"
)
RELEASE_BASE = "https://github.com/laogui/ghostie/releases/latest/download/"
RELEASES_LATEST_URL = "https://github.com/laogui/ghostie/releases/latest"

ASSET_MAC_ARM64 = "Ghostie-macos-arm64.dmg"
ASSET_MAC_X64 = "Ghostie-macos-x64.dmg"
ASSET_WIN_SETUP = "Ghostie-windows-x64-setup.exe"
ASSET_WIN_PORTABLE = "Ghostie-windows-x64-portable.zip"
ALL_KNOWN_ASSETS = (
    ASSET_MAC_ARM64,
    ASSET_MAC_X64,
    ASSET_WIN_SETUP,
    ASSET_WIN_PORTABLE,
)

DOWNLOAD_BTN_PATTERN = re.compile(
    r'\s*<a\b[^>]*\bdata-os="(?:mac|win)"[^>]*\bdata-asset="([^"]+)"[^>]*>.*?</a>',
    re.DOTALL,
)
HERO_META_PATTERN = re.compile(r'<p class="meta" data-hero-meta>.*?</p>', re.DOTALL)
CTA_NOTE_PATTERN = re.compile(r'<p class="note" data-cta-note>.*?</p>', re.DOTALL)
DOWNLOADS_JS_PATTERN = re.compile(
    r"/\* __GHOSTIE_DOWNLOADS_START__ \*/.*?/\* __GHOSTIE_DOWNLOADS_END__ \*/",
    re.DOTALL,
)


def read_workspace_version(repo_root: Path) -> str:
    """Read `[workspace.package].version` from Cargo.toml without requiring Python 3.11+."""
    cargo_toml = repo_root / "Cargo.toml"
    raw = cargo_toml.read_text(encoding="utf-8")
    try:
        import tomllib  # type: ignore[import-not-found]

        return "v" + tomllib.loads(raw)["workspace"]["package"]["version"]
    except ImportError:
        in_workspace_pkg = False
        for line in raw.splitlines():
            stripped = line.strip()
            if stripped.startswith("["):
                in_workspace_pkg = stripped == "[workspace.package]"
                continue
            if in_workspace_pkg:
                m = re.match(r'^version\s*=\s*"([^"]+)"', stripped)
                if m:
                    return "v" + m.group(1)
        raise ValueError(f"Could not find [workspace.package].version in {cargo_toml}")


def _is_github_404(output: str) -> bool:
    return (
        "HTTP/2 404" in output
        or "HTTP/1.1 404" in output
        or "(HTTP 404)" in output
        or '"status": "404"' in output
        or '"status":"404"' in output
    )


def resolve_latest_release(repo: str, repo_root: Optional[Path] = None) -> Tuple[str, str, str]:
    """Query GitHub for the latest stable release.

    Returns `(version, label, assets_csv)`.
    Only an explicit HTTP 404 is treated as "no stable release yet"; any other
    failure (network, auth, 5xx, rate limit) raises RuntimeError so callers do
    not silently overwrite the website with an upcoming-release banner.
    """
    root = repo_root or Path(__file__).resolve().parent.parent
    proc = subprocess.run(
        ["gh", "api", "-i", f"repos/{repo}/releases/latest"],
        capture_output=True,
        text=True,
    )
    if proc.returncode == 0:
        _, _, body = proc.stdout.partition("\r\n\r\n")
        if not body:
            _, _, body = proc.stdout.partition("\n\n")
        payload_text = body.strip() or proc.stdout.strip()
        data = json.loads(payload_text)
        version = data["tag_name"]
        if not VERSION_PATTERN.fullmatch(version):
            raise RuntimeError(f"Unexpected tag_name from GitHub API: {version!r}")
        assets = [
            a["name"]
            for a in data.get("assets", [])
            if isinstance(a, dict) and str(a.get("name", "")).startswith("Ghostie-")
        ]
        return version, "最新版本已发布", ",".join(assets)

    combined = f"{proc.stdout}\n{proc.stderr}"
    if _is_github_404(combined):
        return read_workspace_version(root), "首个版本即将发布", ""

    raise RuntimeError(
        f"Failed to query latest release for {repo} (exit {proc.returncode}): {combined.strip()}"
    )


def _render_available_assets(content: str, assets: Set[str]) -> str:
    """Prune or rewrite download links so only actually published assets are advertised."""
    # Determine primary macOS asset (prefer arm64, fall back to x64 when only x64 is present).
    mac_primary_asset = ASSET_MAC_ARM64 if ASSET_MAC_ARM64 in assets else (
        ASSET_MAC_X64 if ASSET_MAC_X64 in assets else None
    )
    win_primary_asset = ASSET_WIN_SETUP if ASSET_WIN_SETUP in assets else (
        ASSET_WIN_PORTABLE if ASSET_WIN_PORTABLE in assets else None
    )

    def replace_btn(match: re.Match) -> str:
        block = match.group(0)
        orig_asset = match.group(1)
        if orig_asset == ASSET_MAC_ARM64:
            if mac_primary_asset is None:
                return ""
            if mac_primary_asset == ASSET_MAC_X64:
                block = block.replace(ASSET_MAC_ARM64, ASSET_MAC_X64)
                block = block.replace("Apple 芯片", "Intel 芯片")
            return block
        if orig_asset == ASSET_WIN_SETUP:
            if win_primary_asset is None:
                return ""
            if win_primary_asset == ASSET_WIN_PORTABLE:
                block = block.replace(ASSET_WIN_SETUP, ASSET_WIN_PORTABLE)
                block = block.replace("安装版", "便携版")
            if mac_primary_asset is None:
                block = block.replace('class="btn"', 'class="btn primary"', 1)
            return block
        return block if orig_asset in assets else ""

    content = DOWNLOAD_BTN_PATTERN.sub(replace_btn, content)

    # Secondary links: only list secondary packages that actually exist and aren't already primary.
    secondary_hero = []
    secondary_cta = []
    if ASSET_MAC_X64 in assets and mac_primary_asset != ASSET_MAC_X64:
        secondary_hero.append(
            f'<a data-asset="{ASSET_MAC_X64}" href="{RELEASE_BASE}{ASSET_MAC_X64}">Intel Mac 版</a>'
        )
        secondary_cta.append(
            f'<a data-asset="{ASSET_MAC_X64}" href="{RELEASE_BASE}{ASSET_MAC_X64}">Intel Mac</a>'
        )
    if ASSET_WIN_PORTABLE in assets and win_primary_asset != ASSET_WIN_PORTABLE:
        secondary_hero.append(
            f'<a data-asset="{ASSET_WIN_PORTABLE}" href="{RELEASE_BASE}{ASSET_WIN_PORTABLE}">Windows 免安装便携版</a>'
        )
        secondary_cta.append(
            f'<a data-asset="{ASSET_WIN_PORTABLE}" href="{RELEASE_BASE}{ASSET_WIN_PORTABLE}">Windows 便携版</a>'
        )

    if secondary_hero:
        joined_hero = " 与 ".join(secondary_hero)
        hero_meta = (
            '<p class="meta" data-hero-meta>\n'
            f'          也提供 {joined_hero}，或查看 <a href="{RELEASES_LATEST_URL}" target="_blank" rel="noopener">所有发布包</a>\n'
            "        </p>"
        )
    else:
        hero_meta = (
            '<p class="meta" data-hero-meta>\n'
            f'          查看 <a href="{RELEASES_LATEST_URL}" target="_blank" rel="noopener">GitHub Releases 所有发布包</a>\n'
            "        </p>"
        )
    content = HERO_META_PATTERN.sub(hero_meta, content, count=1)

    if secondary_cta:
        joined_cta = " · ".join(secondary_cta)
        cta_note = (
            '<p class="note" data-cta-note>\n'
            f'          其他版本：{joined_cta} · 安装包暂未签名，首次打开如遇安全提示，<a href="https://github.com/laogui/ghostie#下载" target="_blank" rel="noopener">看这里怎么处理</a>\n'
            "        </p>"
        )
    else:
        cta_note = (
            '<p class="note" data-cta-note>\n'
            '          安装包暂未签名，首次打开如遇安全提示，<a href="https://github.com/laogui/ghostie#下载" target="_blank" rel="noopener">看这里怎么处理</a>\n'
            "        </p>"
        )
    content = CTA_NOTE_PATTERN.sub(cta_note, content, count=1)

    # Update inline JS DOWNLOADS map so no unavailable filename remains in HTML.
    js_entries = []
    if mac_primary_asset is not None:
        js_entries.append(f"      mac: RELEASE + '{mac_primary_asset}',")
    if win_primary_asset is not None:
        js_entries.append(f"      win: RELEASE + '{win_primary_asset}',")
    downloads_block = (
        "/* __GHOSTIE_DOWNLOADS_START__ */\n"
        f"    const RELEASE = '{RELEASE_BASE}';\n"
        "    const DOWNLOADS = {\n"
        + ("\n".join(js_entries) + "\n" if js_entries else "")
        + "    };\n"
        "    /* __GHOSTIE_DOWNLOADS_END__ */"
    )
    content = DOWNLOADS_JS_PATTERN.sub(lambda _: downloads_block, content, count=1)
    return content


def render_index(
    content: str,
    version: str,
    label: str,
    assets: Optional[Iterable[str]] = None,
) -> str:
    """Render release version, label, and optionally filter available download assets."""
    escaped_version = html.escape(version)
    escaped_label = html.escape(label)

    if VERSION_TOKEN in content or LABEL_TOKEN in content:
        for token, value in ((VERSION_TOKEN, escaped_version), (LABEL_TOKEN, escaped_label)):
            if content.count(token) != 1:
                raise ValueError(f"Expected exactly one {token} in website/index.html")
            content = content.replace(token, value)
    elif "data-release-version" in content or "data-release-label" in content:
        for pattern, name, value in (
            (RELEASE_VERSION_ATTR_PATTERN, "data-release-version", escaped_version),
            (RELEASE_LABEL_ATTR_PATTERN, "data-release-label", escaped_label),
        ):
            matches = list(pattern.finditer(content))
            if len(matches) != 1:
                raise ValueError(f"Expected exactly one {name} element in website/index.html")
            match = matches[0]
            content = (
                content[: match.start()]
                + match.group(1)
                + value
                + match.group(2)
                + content[match.end() :]
            )
    else:
        matches = list(INLINE_RELEASE_PATTERN.finditer(content))
        if len(matches) != 1:
            raise ValueError(
                "Expected release tokens, release data attributes, or exactly one inline release pill in website/index.html"
            )
        match = matches[0]
        content = (
            content[: match.start()]
            + match.group(1)
            + escaped_version
            + match.group(3)
            + escaped_label
            + match.group(5)
            + content[match.end() :]
        )

    if assets is not None:
        asset_set = {a.strip() for a in assets if a.strip()}
        content = _render_available_assets(content, asset_set)

    return content


def prepare_website(
    output: Path,
    version: str,
    label: str,
    assets: Optional[Iterable[str]] = None,
) -> None:
    if not VERSION_PATTERN.fullmatch(version):
        raise ValueError(f"Invalid release version: {version!r}")

    source = Path(__file__).resolve().parent.parent / "website"
    resolved_output = output.resolve()
    if resolved_output == source or source in resolved_output.parents:
        raise ValueError("Output directory must be outside website/")

    if output.exists() or output.is_symlink():
        if not output.is_dir():
            raise ValueError(f"Output path exists and is not a directory: {output}")
        if any(output.iterdir()):
            raise ValueError(f"Output directory is not empty: {output}")

    shutil.copytree(source, output, dirs_exist_ok=True)
    index = output / "index.html"
    content = index.read_text(encoding="utf-8")
    index.write_text(render_index(content, version, label, assets=assets), encoding="utf-8")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", nargs="?", type=Path, help="Empty or nonexistent output directory")
    parser.add_argument("version", nargs="?", help="Release tag, for example v0.2.0")
    parser.add_argument("label", nargs="?", help="Text shown next to the release version")
    parser.add_argument(
        "--assets",
        default=None,
        help="Comma-separated list of available Ghostie-* release asset filenames (omit to keep all defaults)",
    )
    parser.add_argument(
        "--resolve-github-output",
        type=Path,
        default=None,
        help="Query GitHub latest release and append version/label/assets to this GITHUB_OUTPUT file",
    )
    parser.add_argument(
        "--repo",
        default=None,
        help="GitHub owner/repo for --resolve-github-output (defaults to GITHUB_REPOSITORY)",
    )
    args = parser.parse_args()

    if args.resolve_github_output is not None:
        import os

        repo = args.repo or os.environ.get("GITHUB_REPOSITORY", "")
        if not repo:
            raise SystemExit("error: --repo or GITHUB_REPOSITORY is required")
        try:
            version, label, assets_csv = resolve_latest_release(repo)
        except Exception as exc:
            sys.stderr.write(f"error: {exc}\n")
            raise SystemExit(1)
        with args.resolve_github_output.open("a", encoding="utf-8") as out:
            out.write(f"version={version}\n")
            out.write(f"label={label}\n")
            out.write(f"assets={assets_csv}\n")
        return

    if args.output is None or args.version is None or args.label is None:
        parser.error("output, version, and label are required unless --resolve-github-output is set")

    assets_list = None if args.assets is None else [a for a in args.assets.split(",") if a.strip()]
    prepare_website(args.output, args.version, args.label, assets=assets_list)


if __name__ == "__main__":
    main()

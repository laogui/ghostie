#!/usr/bin/env python3
"""Copy the static website and inject the latest stable release label."""

import argparse
import html
import re
import shutil
from pathlib import Path

VERSION_TOKEN = "__GHOSTIE_VERSION__"
LABEL_TOKEN = "__GHOSTIE_RELEASE_LABEL__"
VERSION_PATTERN = re.compile(r"^v\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$")
INLINE_VERSION_PATTERN = re.compile(r"v\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?")


def render_index(content: str, version: str, label: str) -> str:
    """Render release tokens, with compatibility for the original landing page."""
    if VERSION_TOKEN in content or LABEL_TOKEN in content:
        for token, value in ((VERSION_TOKEN, version), (LABEL_TOKEN, label)):
            if content.count(token) != 1:
                raise ValueError(f"Expected exactly one {token} in website/index.html")
            content = content.replace(token, html.escape(value))
        return content

    versions = list(INLINE_VERSION_PATTERN.finditer(content))
    if len(versions) != 1:
        raise ValueError("Expected release tokens or exactly one version in website/index.html")
    return content[: versions[0].start()] + html.escape(version) + content[versions[0].end() :]


def prepare_website(output: Path, version: str, label: str) -> None:
    if not VERSION_PATTERN.fullmatch(version):
        raise ValueError(f"Invalid release version: {version!r}")

    source = Path(__file__).resolve().parent.parent / "website"
    resolved_output = output.resolve()
    if resolved_output == source or source in resolved_output.parents:
        raise ValueError("Output directory must be outside website/")

    shutil.copytree(source, output)
    index = output / "index.html"
    content = index.read_text(encoding="utf-8")
    index.write_text(render_index(content, version, label), encoding="utf-8")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="Empty or nonexistent output directory")
    parser.add_argument("version", help="Release tag, for example v0.2.0")
    parser.add_argument("label", help="Text shown next to the release version")
    args = parser.parse_args()
    prepare_website(args.output, args.version, args.label)


if __name__ == "__main__":
    main()

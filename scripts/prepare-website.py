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
RELEASE_VERSION_ATTR_PATTERN = re.compile(r"(<b\b[^>]*\bdata-release-version\b[^>]*>)[^<]*(</b>)")
RELEASE_LABEL_ATTR_PATTERN = re.compile(r"(<span\b[^>]*\bdata-release-label\b[^>]*>)[^<]*(</span>)")
INLINE_RELEASE_PATTERN = re.compile(
    r"(<b>)(v\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)(</b>)([^<]*)(<i>)"
)


def render_index(content: str, version: str, label: str) -> str:
    """Render release version and label via tokens, data attributes, or inline markup."""
    escaped_version = html.escape(version)
    escaped_label = html.escape(label)

    if VERSION_TOKEN in content or LABEL_TOKEN in content:
        for token, value in ((VERSION_TOKEN, escaped_version), (LABEL_TOKEN, escaped_label)):
            if content.count(token) != 1:
                raise ValueError(f"Expected exactly one {token} in website/index.html")
            content = content.replace(token, value)
        return content

    if "data-release-version" in content or "data-release-label" in content:
        for pattern, name, value in (
            (RELEASE_VERSION_ATTR_PATTERN, "data-release-version", escaped_version),
            (RELEASE_LABEL_ATTR_PATTERN, "data-release-label", escaped_label),
        ):
            matches = list(pattern.finditer(content))
            if len(matches) != 1:
                raise ValueError(f"Expected exactly one {name} element in website/index.html")
            match = matches[0]
            content = content[: match.start()] + match.group(1) + value + match.group(2) + content[match.end() :]
        return content

    matches = list(INLINE_RELEASE_PATTERN.finditer(content))
    if len(matches) != 1:
        raise ValueError("Expected release tokens, release data attributes, or exactly one inline release pill in website/index.html")
    match = matches[0]
    return (
        content[: match.start()]
        + match.group(1)
        + escaped_version
        + match.group(3)
        + escaped_label
        + match.group(5)
        + content[match.end() :]
    )


def prepare_website(output: Path, version: str, label: str) -> None:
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

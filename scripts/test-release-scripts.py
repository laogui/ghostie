#!/usr/bin/env python3
"""Regression tests for release and website scripts (Python 3.9+ stdlib only)."""

import importlib.util
import json
import os
import re
import shutil
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
PREPARE_WEBSITE = REPO_ROOT / "scripts" / "prepare-website.py"
RELEASE_LOCAL = REPO_ROOT / "scripts" / "release-local.sh"
WEBSITE_INDEX = REPO_ROOT / "website" / "index.html"
NSH_JSON = REPO_ROOT / "crates" / "ghostie" / "nsh.json"


def load_prepare_website_module():
    spec = importlib.util.spec_from_file_location("prepare_website", PREPARE_WEBSITE)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def make_executable(path: Path, content: str) -> None:
    path.write_text(content, encoding="utf-8")
    path.chmod(path.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)


def run_release_local_fn(
    body: str,
    *,
    cwd: Path = REPO_ROOT,
    env: dict = None,
) -> subprocess.CompletedProcess:
    """Source scripts/release-local.sh without executing main and run `body`."""
    script_text = RELEASE_LOCAL.read_text(encoding="utf-8")
    # Strip trailing unguarded `main "$@"` if present so sourcing only loads functions.
    script_text = re.sub(r'\nmain "\$@"\s*$', "\n", script_text)

    with tempfile.TemporaryDirectory() as tmp:
        lib_path = Path(tmp) / "release-local-lib.sh"
        lib_path.write_text(script_text, encoding="utf-8")
        runner = (
            'source "$1"\n'
            'ROOT="$2"\n'
            'cd "$3"\n'
            'eval "$4"\n'
        )
        run_env = os.environ.copy() if env is None else env.copy()
        return subprocess.run(
            ["/bin/bash", "-c", runner, "_", str(lib_path), str(REPO_ROOT), str(cwd), body],
            env=run_env,
            capture_output=True,
            text=True,
        )


def init_git_repo_with_remote(base: Path):
    """Create a bare origin repo and a working clone with one commit."""
    origin = base / "origin.git"
    work = base / "work"
    git_env = {
        **os.environ,
        "GIT_AUTHOR_NAME": "Ghostie Test",
        "GIT_AUTHOR_EMAIL": "test@example.com",
        "GIT_COMMITTER_NAME": "Ghostie Test",
        "GIT_COMMITTER_EMAIL": "test@example.com",
    }
    subprocess.run(["git", "init", "--bare", str(origin)], check=True, capture_output=True, env=git_env)
    subprocess.run(["git", "clone", str(origin), str(work)], check=True, capture_output=True, env=git_env)
    (work / "README.txt").write_text("hello\n", encoding="utf-8")
    subprocess.run(["git", "add", "README.txt"], cwd=work, check=True, capture_output=True, env=git_env)
    subprocess.run(["git", "commit", "-m", "initial"], cwd=work, check=True, capture_output=True, env=git_env)
    subprocess.run(["git", "push", "-u", "origin", "HEAD"], cwd=work, check=True, capture_output=True, env=git_env)
    return origin, work, git_env


class TestPrepareWebsite(unittest.TestCase):
    def test_updates_version_and_latest_release_label(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "site"
            res = subprocess.run(
                ["/usr/bin/python3", str(PREPARE_WEBSITE), str(out), "v0.2.0", "最新版本已发布"],
                capture_output=True,
                text=True,
            )
            self.assertEqual(res.returncode, 0, res.stderr)
            html = (out / "index.html").read_text(encoding="utf-8")
            m = re.search(r'<a class="release-link"[^>]*>(.*?)</a>', html, re.DOTALL)
            self.assertIsNotNone(m, "release-link anchor missing")
            link_inner = m.group(1)
            self.assertIn("v0.2.0", link_inner)
            self.assertIn("最新版本已发布", link_inner)
            self.assertNotIn("首个版本已发布", link_inner)

    def test_updates_version_and_upcoming_release_label(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "site"
            res = subprocess.run(
                ["/usr/bin/python3", str(PREPARE_WEBSITE), str(out), "v0.1.0", "首个版本即将发布"],
                capture_output=True,
                text=True,
            )
            self.assertEqual(res.returncode, 0, res.stderr)
            html = (out / "index.html").read_text(encoding="utf-8")
            m = re.search(r'<a class="release-link"[^>]*>(.*?)</a>', html, re.DOTALL)
            self.assertIsNotNone(m, "release-link anchor missing")
            link_inner = m.group(1)
            self.assertIn("v0.1.0", link_inner)
            self.assertIn("首个版本即将发布", link_inner)
            self.assertNotIn("首个版本已发布", link_inner)

    def test_website_index_has_no_raw_tokens_and_render_supports_tokens_and_escaping(self):
        raw = WEBSITE_INDEX.read_text(encoding="utf-8")
        self.assertNotIn("__GHOSTIE_VERSION__", raw)
        self.assertNotIn("__GHOSTIE_RELEASE_LABEL__", raw)

        mod = load_prepare_website_module()
        token_html = '<a class="release-link"><b>__GHOSTIE_VERSION__</b>__GHOSTIE_RELEASE_LABEL__<i>→</i></a>'
        rendered_tokens = mod.render_index(token_html, "v1.2.3", "A <B> & C")
        self.assertIn("<b>v1.2.3</b>", rendered_tokens)
        self.assertIn("A &lt;B&gt; &amp; C", rendered_tokens)

        legacy_inline_html = '<a class="release-link"><b>v0.1.0</b>首个版本已发布<i>→</i></a>'
        rendered_inline = mod.render_index(legacy_inline_html, "v0.3.0", "最新版本已发布")
        self.assertIn("<b>v0.3.0</b>最新版本已发布<i>→</i>", rendered_inline)

    def test_accepts_existing_empty_output_directory(self):
        with tempfile.TemporaryDirectory() as empty_dir:
            res = subprocess.run(
                ["/usr/bin/python3", str(PREPARE_WEBSITE), empty_dir, "v0.2.0", "最新版本已发布"],
                capture_output=True,
                text=True,
            )
            self.assertEqual(res.returncode, 0, res.stderr)
            self.assertTrue((Path(empty_dir) / "index.html").is_file())
            self.assertTrue((Path(empty_dir) / "assets" / "icon.png").is_file())

    def test_rejects_existing_non_empty_output_directory(self):
        with tempfile.TemporaryDirectory() as non_empty_dir:
            sentinel = Path(non_empty_dir) / "keep.txt"
            sentinel.write_text("existing", encoding="utf-8")
            res = subprocess.run(
                ["/usr/bin/python3", str(PREPARE_WEBSITE), non_empty_dir, "v0.2.0", "最新版本已发布"],
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(res.returncode, 0)
            self.assertEqual(sentinel.read_text(encoding="utf-8"), "existing")

    def test_rejects_existing_file_as_output(self):
        with tempfile.TemporaryDirectory() as tmp:
            target_file = Path(tmp) / "not-a-dir"
            target_file.write_text("data", encoding="utf-8")
            res = subprocess.run(
                ["/usr/bin/python3", str(PREPARE_WEBSITE), str(target_file), "v0.2.0", "最新版本已发布"],
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(res.returncode, 0)


class TestReleaseLocalSh(unittest.TestCase):
    def test_check_prerequisites_requires_wrangler_or_npx_even_with_api_token(self):
        with tempfile.TemporaryDirectory() as tmp:
            fake_bin = Path(tmp) / "bin"
            fake_bin.mkdir()
            for tool in ("cargo", "rustup", "python3", "shasum"):
                make_executable(fake_bin / tool, "#!/bin/sh\nexit 0\n")
            make_executable(fake_bin / "nsh", "#!/bin/sh\necho 'nsh 0.4.0 (test)'\n")

            restricted_env = {
                "PATH": f"{fake_bin}:/usr/bin:/bin",
                "HOME": os.environ.get("HOME", tmp),
                "CLOUDFLARE_API_TOKEN": "dummy-token",
            }
            # Verify neither wrangler nor npx exists in restricted PATH
            probe = subprocess.run(
                ["/bin/bash", "-c", "command -v wrangler || command -v npx"],
                env=restricted_env,
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(probe.returncode, 0, "Test PATH unexpectedly contains wrangler or npx")

            res = run_release_local_fn(
                "DRY_RUN=0; SKIP_RELEASE=1; SKIP_WEBSITE=0; check_prerequisites",
                env=restricted_env,
            )
            self.assertNotEqual(res.returncode, 0, "check_prerequisites should fail without wrangler/npx")
            self.assertIn("Missing wrangler or npx", res.stderr)

            # Adding wrangler should make check_prerequisites succeed.
            make_executable(fake_bin / "wrangler", "#!/bin/sh\nexit 0\n")
            res_ok = run_release_local_fn(
                "DRY_RUN=0; SKIP_RELEASE=1; SKIP_WEBSITE=0; check_prerequisites",
                env=restricted_env,
            )
            self.assertEqual(res_ok.returncode, 0, res_ok.stderr)

    def test_ensure_remote_tag_accepts_annotated_tag_on_head(self):
        with tempfile.TemporaryDirectory() as tmp:
            _, work, git_env = init_git_repo_with_remote(Path(tmp))
            subprocess.run(
                ["git", "tag", "-a", "v0.1.0", "-m", "Release v0.1.0"],
                cwd=work,
                check=True,
                capture_output=True,
                env=git_env,
            )
            subprocess.run(
                ["git", "push", "origin", "refs/tags/v0.1.0"],
                cwd=work,
                check=True,
                capture_output=True,
                env=git_env,
            )

            res = run_release_local_fn("ensure_remote_tag v0.1.0", cwd=work, env=git_env)
            self.assertEqual(res.returncode, 0, f"stdout={res.stdout!r} stderr={res.stderr!r}")
            self.assertIn("already points to HEAD", res.stdout)

    def test_ensure_remote_tag_rejects_annotated_tag_on_other_commit(self):
        with tempfile.TemporaryDirectory() as tmp:
            _, work, git_env = init_git_repo_with_remote(Path(tmp))
            subprocess.run(
                ["git", "tag", "-a", "v0.1.0", "-m", "Release v0.1.0"],
                cwd=work,
                check=True,
                capture_output=True,
                env=git_env,
            )
            subprocess.run(
                ["git", "push", "origin", "refs/tags/v0.1.0"],
                cwd=work,
                check=True,
                capture_output=True,
                env=git_env,
            )
            (work / "README.txt").write_text("second commit\n", encoding="utf-8")
            subprocess.run(["git", "commit", "-am", "second"], cwd=work, check=True, capture_output=True, env=git_env)

            res = run_release_local_fn("ensure_remote_tag v0.1.0", cwd=work, env=git_env)
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("already points to", res.stderr)

    def test_ensure_remote_tag_lightweight_and_missing(self):
        with tempfile.TemporaryDirectory() as tmp:
            _, work, git_env = init_git_repo_with_remote(Path(tmp))
            # Missing tag should be created and pushed
            res_new = run_release_local_fn("ensure_remote_tag v0.2.0", cwd=work, env=git_env)
            self.assertEqual(res_new.returncode, 0, res_new.stderr)
            self.assertIn("Pushing tag v0.2.0", res_new.stdout)

            # Lightweight tag on HEAD should be accepted
            res_existing = run_release_local_fn("ensure_remote_tag v0.2.0", cwd=work, env=git_env)
            self.assertEqual(res_existing.returncode, 0, res_existing.stderr)
            self.assertIn("already points to HEAD", res_existing.stdout)

    def test_read_version_works_on_stock_macos_python39(self):
        cargo_path = shutil.which("cargo")
        self.assertIsNotNone(cargo_path, "cargo must be available to run test")
        cargo_dir = str(Path(cargo_path).parent)
        expected_version = json.loads(NSH_JSON.read_text(encoding="utf-8"))["version"]

        stock_env = {
            **os.environ,
            "PATH": f"/usr/bin:/bin:{cargo_dir}",
        }
        res = run_release_local_fn("read_version", cwd=REPO_ROOT, env=stock_env)
        self.assertEqual(res.returncode, 0, f"stderr={res.stderr!r}")
        self.assertEqual(res.stdout.strip(), expected_version)


if __name__ == "__main__":
    unittest.main()

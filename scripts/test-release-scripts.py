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

    def test_build_workflow_gates_release_and_website_on_push_event(self):
        workflow = (REPO_ROOT / ".github" / "workflows" / "build.yml").read_text(encoding="utf-8")
        self.assertIn(
            "if: github.event_name == 'push' && startsWith(github.ref, 'refs/tags/v')",
            workflow,
        )
        self.assertIn(
            "if: github.event_name == 'push' && startsWith(github.ref, 'refs/tags/v') && !contains(github.ref_name, '-')",
            workflow,
        )

    def test_ensure_remote_tag_preserves_local_annotated_tag_and_rejects_mismatched_local_tag(self):
        with tempfile.TemporaryDirectory() as tmp:
            _, work, git_env = init_git_repo_with_remote(Path(tmp))
            subprocess.run(
                ["git", "tag", "-a", "v0.1.1", "-m", "Annotated release"],
                cwd=work,
                check=True,
                capture_output=True,
                env=git_env,
            )
            res = run_release_local_fn("ensure_remote_tag v0.1.1", cwd=work, env=git_env)
            self.assertEqual(res.returncode, 0, f"stdout={res.stdout!r} stderr={res.stderr!r}")
            tag_type = subprocess.check_output(
                ["git", "cat-file", "-t", "v0.1.1"], cwd=work, env=git_env, text=True
            ).strip()
            self.assertEqual(tag_type, "tag", "local annotated tag must not be flattened")

            # Advance HEAD so a pre-existing local tag points to a different commit.
            (work / "README.txt").write_text("next\n", encoding="utf-8")
            subprocess.run(
                ["git", "commit", "-am", "next"],
                cwd=work,
                check=True,
                capture_output=True,
                env=git_env,
            )
            subprocess.run(
                ["git", "tag", "-a", "v0.1.2", "HEAD~1", "-m", "Old commit tag"],
                cwd=work,
                check=True,
                capture_output=True,
                env=git_env,
            )
            conflict = run_release_local_fn("ensure_remote_tag v0.1.2", cwd=work, env=git_env)
            self.assertNotEqual(conflict.returncode, 0)
            self.assertIn("Local tag v0.1.2 already points to", conflict.stderr)

    def test_prepare_website_filters_download_links_for_available_assets(self):
        with tempfile.TemporaryDirectory() as tmp:
            # 1) macOS-only manifest (no Windows links anywhere in HTML or JS)
            mac_out = Path(tmp) / "mac-only"
            res = subprocess.run(
                [
                    "/usr/bin/python3",
                    str(PREPARE_WEBSITE),
                    str(mac_out),
                    "v0.2.0",
                    "最新版本已发布",
                    "--assets",
                    "Ghostie-macos-arm64.dmg,Ghostie-macos-x64.dmg",
                ],
                capture_output=True,
                text=True,
            )
            self.assertEqual(res.returncode, 0, res.stderr)
            mac_html = (mac_out / "index.html").read_text(encoding="utf-8")
            self.assertIn("Ghostie-macos-arm64.dmg", mac_html)
            self.assertIn("Ghostie-macos-x64.dmg", mac_html)
            self.assertNotIn("Ghostie-windows-x64-setup.exe", mac_html)
            self.assertNotIn("Ghostie-windows-x64-portable.zip", mac_html)

            # 2) Single-arch arm64 only
            arm_out = Path(tmp) / "arm-only"
            res2 = subprocess.run(
                [
                    "/usr/bin/python3",
                    str(PREPARE_WEBSITE),
                    str(arm_out),
                    "v0.2.0",
                    "最新版本已发布",
                    "--assets",
                    "Ghostie-macos-arm64.dmg",
                ],
                capture_output=True,
                text=True,
            )
            self.assertEqual(res2.returncode, 0, res2.stderr)
            arm_html = (arm_out / "index.html").read_text(encoding="utf-8")
            self.assertIn("Ghostie-macos-arm64.dmg", arm_html)
            self.assertNotIn("Ghostie-macos-x64.dmg", arm_html)
            self.assertNotIn("Ghostie-windows-x64-setup.exe", arm_html)

            # 3) All four assets present
            all_out = Path(tmp) / "all-four"
            res3 = subprocess.run(
                [
                    "/usr/bin/python3",
                    str(PREPARE_WEBSITE),
                    str(all_out),
                    "v0.2.0",
                    "最新版本已发布",
                    "--assets",
                    "Ghostie-macos-arm64.dmg,Ghostie-macos-x64.dmg,Ghostie-windows-x64-setup.exe,Ghostie-windows-x64-portable.zip",
                ],
                capture_output=True,
                text=True,
            )
            self.assertEqual(res3.returncode, 0, res3.stderr)
            all_html = (all_out / "index.html").read_text(encoding="utf-8")
            for name in (
                "Ghostie-macos-arm64.dmg",
                "Ghostie-macos-x64.dmg",
                "Ghostie-windows-x64-setup.exe",
                "Ghostie-windows-x64-portable.zip",
            ):
                self.assertIn(name, all_html)

    def test_deploy_website_skip_release_uses_latest_published_release(self):
        with tempfile.TemporaryDirectory() as tmp:
            fake_bin = Path(tmp) / "bin"
            fake_bin.mkdir()
            make_executable(
                fake_bin / "gh",
                '#!/bin/sh\n'
                'printf "HTTP/2 200\\r\\n\\r\\n"\n'
                'printf \'{"tag_name":"v0.1.0","assets":[{"name":"Ghostie-macos-arm64.dmg"},{"name":"Ghostie-macos-x64.dmg"}]}\'\n',
            )
            site_root = Path(tmp) / "repo"
            shutil.copytree(REPO_ROOT / "scripts", site_root / "scripts")
            shutil.copytree(REPO_ROOT / "website", site_root / "website")
            env = {**os.environ, "PATH": f"{fake_bin}:{os.environ['PATH']}"}
            res = run_release_local_fn(
                f'ROOT="{site_root}"; SKIP_RELEASE=1; SKIP_WEBSITE=1; deploy_website v0.1.1',
                cwd=site_root,
                env=env,
            )
            self.assertEqual(res.returncode, 0, f"stdout={res.stdout!r} stderr={res.stderr!r}")
            rendered = (site_root / "dist" / "website" / "index.html").read_text(encoding="utf-8")
            self.assertIn("v0.1.0", rendered)
            self.assertIn("最新版本已发布", rendered)
            self.assertNotIn("v0.1.1", rendered)
            self.assertNotIn("首个版本即将发布", rendered)
            self.assertNotIn("Ghostie-windows-x64-setup.exe", rendered)

    def test_skip_release_404_deploy_hides_staged_downloads(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            shutil.copytree(REPO_ROOT / "website", root / "website")
            shutil.copytree(REPO_ROOT / "scripts", root / "scripts")
            staged = root / "dist" / "release-v0.1.1"
            staged.mkdir(parents=True)
            (staged / "Ghostie-macos-arm64.dmg").touch()
            make_executable(root / "gh", "#!/bin/sh\necho 'HTTP/2 404' >&2\nexit 1\n")
            make_executable(root / "wrangler", "#!/bin/sh\ntouch deployed\n")
            result = run_release_local_fn(
                'ROOT="$PWD"; DRY_RUN=0; SKIP_RELEASE=1; SKIP_WEBSITE=0; deploy_website v0.1.1',
                cwd=root, env={**os.environ, "PATH": f"{root}:{os.environ['PATH']}"},
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertTrue((root / "deployed").exists())
            rendered = (root / "dist/website/index.html").read_text(encoding="utf-8")
            self.assertIn("首个版本即将发布", rendered)
            self.assertNotIn("Ghostie-macos-arm64.dmg", rendered)
            self.assertNotIn("data-asset=", rendered)

    def test_resolve_latest_release_distinguishes_404_from_api_errors(self):
        with tempfile.TemporaryDirectory() as tmp:
            # 1) API 200 success
            bin_ok = Path(tmp) / "bin_ok"
            bin_ok.mkdir()
            make_executable(
                bin_ok / "gh",
                '#!/bin/sh\n'
                'printf "HTTP/2 200\\r\\n\\r\\n"\n'
                'printf \'{"tag_name":"v0.2.0","assets":[{"name":"Ghostie-macos-arm64.dmg"}]}\'\n',
            )
            out_ok = Path(tmp) / "out_ok"
            r_ok = subprocess.run(
                [
                    "/usr/bin/python3",
                    str(PREPARE_WEBSITE),
                    "--resolve-github-output",
                    str(out_ok),
                    "--repo",
                    "local/sim",
                ],
                env={**os.environ, "PATH": f"{bin_ok}:{os.environ['PATH']}"},
                capture_output=True,
                text=True,
            )
            self.assertEqual(r_ok.returncode, 0, r_ok.stderr)
            self.assertIn("version=v0.2.0", out_ok.read_text(encoding="utf-8"))
            self.assertIn("label=最新版本已发布", out_ok.read_text(encoding="utf-8"))
            self.assertIn("assets=Ghostie-macos-arm64.dmg", out_ok.read_text(encoding="utf-8"))

            # 2) Explicit HTTP 404 (no stable release yet)
            bin_404 = Path(tmp) / "bin_404"
            bin_404.mkdir()
            make_executable(
                bin_404 / "gh",
                '#!/bin/sh\n'
                'printf "HTTP/2 404\\r\\n\\r\\n{\\"message\\":\\"Not Found\\",\\"status\\":\\"404\\"}" >&2\n'
                'exit 1\n',
            )
            out_404 = Path(tmp) / "out_404"
            r_404 = subprocess.run(
                [
                    "/usr/bin/python3",
                    str(PREPARE_WEBSITE),
                    "--resolve-github-output",
                    str(out_404),
                    "--repo",
                    "local/sim",
                ],
                env={**os.environ, "PATH": f"{bin_404}:{os.environ['PATH']}"},
                capture_output=True,
                text=True,
            )
            self.assertEqual(r_404.returncode, 0, r_404.stderr)
            self.assertIn("label=首个版本即将发布", out_404.read_text(encoding="utf-8"))

            # 3) Non-404 API/network/auth failure must abort (exit != 0)
            bin_err = Path(tmp) / "bin_err"
            bin_err.mkdir()
            make_executable(bin_err / "gh", "#!/bin/sh\necho 'network timeout' >&2\nexit 1\n")
            out_err = Path(tmp) / "out_err"
            r_err = subprocess.run(
                [
                    "/usr/bin/python3",
                    str(PREPARE_WEBSITE),
                    "--resolve-github-output",
                    str(out_err),
                    "--repo",
                    "local/sim",
                ],
                env={**os.environ, "PATH": f"{bin_err}:{os.environ['PATH']}"},
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(r_err.returncode, 0)
            self.assertFalse(out_err.exists())


if __name__ == "__main__":
    unittest.main()

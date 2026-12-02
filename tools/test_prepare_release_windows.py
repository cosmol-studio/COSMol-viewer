"""Check release patch selection without modifying the repository or Cargo cache."""
import contextlib
import io
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import prepare_release_windows as release


class WindowsReleasePatchTests(unittest.TestCase):
    def prepare(self, target, wrong_version=False):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            packages = []
            for name, version, patch_name in release.PATCHES + release.ARM64_PATCHES:
                source = root / "registry" / name
                source.mkdir(parents=True)
                (source / "Cargo.toml").write_text("[package]\n", encoding="utf-8")
                patches = root / "tools/patches"
                patches.mkdir(parents=True, exist_ok=True)
                (patches / patch_name).write_text("fixture patch\n", encoding="utf-8")
                packages.append({
                    "name": name,
                    "version": "0.9.4" if wrong_version and name == "yep-cache-line-size" else version,
                    "source": "registry+https://github.com/rust-lang/crates.io-index",
                    "manifest_path": str(source / "Cargo.toml"),
                })
            with patch.object(release.subprocess, "check_output", return_value=json.dumps({"packages": packages})) as metadata, \
                 patch.object(release.subprocess, "run") as run, contextlib.redirect_stdout(io.StringIO()):
                if wrong_version:
                    with self.assertRaisesRegex(RuntimeError, "Review the release patch"):
                        release.prepare(root, target)
                    self.assertFalse((root / ".cargo/config.toml").exists())
                    return
                release.prepare(root, target)
                self.assertEqual(metadata.call_args.args[0][-1], target)
                config = (root / ".cargo/config.toml").read_text(encoding="utf-8")
                arm64 = target == "aarch64-pc-windows-msvc"
                self.assertEqual("yep-cache-line-size" in config, arm64)
                self.assertIn("surfman", config)
                self.assertIn("iceoryx2-pal-posix", config)
                update = run.call_args_list[-1].args[0]
                self.assertEqual("--offline" in update, not arm64)
                self.assertEqual("yep-cache-line-size" in update, arm64)
                self.assertEqual(len(run.call_args_list), 2 * (3 if arm64 else 2) + 1)

    def test_arm64_applies_cache_line_fix_and_resolves_new_dependency(self):
        self.prepare("aarch64-pc-windows-msvc")

    def test_x64_retains_existing_patches(self):
        self.prepare("x86_64-pc-windows-msvc")

    def test_dependency_version_change_requires_patch_review(self):
        self.prepare("aarch64-pc-windows-msvc", wrong_version=True)

    def test_patch_is_applied_inside_an_ignored_target_directory(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            subprocess.run(["git", "init", "--quiet", str(root)], check=True)
            (root / ".gitignore").write_text("target/\n", encoding="utf-8")
            source = root / "registry"
            source.mkdir()
            (source / "Cargo.toml").write_text("before\n", encoding="utf-8")
            patches = root / "tools/patches"
            patches.mkdir(parents=True)
            (patches / "fixture.patch").write_text(
                "diff --git a/Cargo.toml b/Cargo.toml\n--- a/Cargo.toml\n+++ b/Cargo.toml\n"
                "@@ -1 +1 @@\n-before\n+after\n", encoding="utf-8")
            metadata = {"packages": [{"name": "fixture", "version": "1.0.0",
                        "source": "registry+test", "manifest_path": str(source / "Cargo.toml")}]}
            real_run = subprocess.run

            def run(command, **kwargs):
                if command[0] == "git":
                    return real_run(command, **kwargs)
                return subprocess.CompletedProcess(command, 0)

            with patch.object(release, "PATCHES", (("fixture", "1.0.0", "fixture.patch"),)), \
                 patch.object(release.subprocess, "check_output", return_value=json.dumps(metadata)), \
                 patch.object(release.subprocess, "run", side_effect=run), contextlib.redirect_stdout(io.StringIO()):
                release.prepare(root)
            self.assertEqual((root / "target/release-patches/fixture-1.0.0/Cargo.toml").read_text(encoding="utf-8"), "after\n")
            self.assertEqual((source / "Cargo.toml").read_text(encoding="utf-8"), "before\n")


if __name__ == "__main__":
    unittest.main()

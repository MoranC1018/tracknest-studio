"""Exercise the source gate in isolated, disposable Git histories."""
from pathlib import Path, PureWindowsPath
import json
import os
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import bundle

CHECK = Path(__file__).with_name("check_source.py").resolve()


class HelpCheck(unittest.TestCase):
    def test_versioned_feature_wiki(self):
        import check_help
        check_help.validate(CHECK.parents[1])

    def test_missing_guide_section_and_escaping_link_fail(self):
        import check_help
        site = {"docs/Guide.md": {"a-voice"}}
        check_help.validate_target(site, "docs/Features.md", "Guide.md#a-voice")
        for target in ["Guide.md#missing", "Moved.md", "../../outside.md", "file://example"]:
            with self.assertRaises(ValueError):
                check_help.validate_target(site, "docs/Features.md", target)


class LaunchCheck(unittest.TestCase):
    def test_native_error_survives_the_package_log_tail(self):
        target = Path("Example.nest")
        with patch("bundle.subprocess.run") as launch:
            launch.return_value = subprocess.CompletedProcess(
                [], 1, stderr=b"Error: AppCreation(loader failed)\n"
            )
            with self.assertRaisesRegex(RuntimeError, r"Example\.nest .*AppCreation"):
                bundle.verify_open(Path("Tracknest.exe"), target)
        self.assertEqual(launch.call_args.args[0][-1], "--verify-open")

    def test_native_check_does_not_accept_an_unexplained_failure(self):
        with patch("bundle.subprocess.run") as launch:
            launch.return_value = subprocess.CompletedProcess([], 3, stderr=b"")
            with self.assertRaisesRegex(RuntimeError, "exit 3"):
                bundle.verify_open(Path("Tracknest.exe"), Path("Example.nest"))


class NativeRendererCheck(unittest.TestCase):
    def setUp(self):
        scratch = CHECK.parents[1] / ".build" / "tmp"
        scratch.mkdir(parents=True, exist_ok=True)
        temp = tempfile.TemporaryDirectory(dir=scratch, prefix="renderer-test-")
        self.addCleanup(temp.cleanup)
        self.exe = Path(temp.name) / "Tracknest.exe"
        self.driver = self.exe.with_name("test-data.bin")
        self.driver.write_bytes(b"synthetic test data only")
        self.target = self.exe.with_name("opengl32.dll")
        env = patch.dict(os.environ, GITHUB_ACTIONS="true", RUNNER_ENVIRONMENT="github-hosted",
                         TRACKNEST_CI_OPENGL=str(self.driver))
        env.start()
        self.addCleanup(env.stop)

    def test_local_checks_use_windows_graphics(self):
        del os.environ["TRACKNEST_CI_OPENGL"]
        with bundle.native_renderer(self.exe, False):
            self.assertFalse(self.target.exists())

    def test_refuse_driver_outside_hosted_disposable_check(self):
        with self.assertRaisesRegex(ValueError, "hosted"):
            with bundle.native_renderer(self.exe, False):
                self.fail("A regular review package must never load a CI driver")
        os.environ["RUNNER_ENVIRONMENT"] = "self-hosted"
        with self.assertRaisesRegex(ValueError, "hosted"):
            with bundle.native_renderer(self.exe, True):
                self.fail("A local checkpoint must use the machine graphics driver")
        self.assertFalse(self.target.exists())

    def test_changed_renderer_is_rejected_before_launch(self):
        with self.assertRaisesRegex(ValueError, "checksum"):
            with bundle.native_renderer(self.exe, True):
                self.fail("Unverified renderer")
        self.assertFalse(self.target.exists())

    def test_renderer_lifetime_is_limited_to_native_opens(self):
        with patch.object(bundle, "RENDERER_SHA256", bundle.checksum(self.driver)):
            with self.assertRaisesRegex(RuntimeError, "launch failed"):
                with bundle.native_renderer(self.exe, True):
                    self.assertEqual(self.target.read_bytes(), self.driver.read_bytes())
                    raise RuntimeError("launch failed")
            self.assertFalse(self.target.exists())
            with bundle.native_renderer(self.exe, True):
                self.assertTrue(self.target.is_file())
            self.assertFalse(self.target.exists())

    def test_never_replace_an_existing_driver(self):
        self.target.write_bytes(b"already present")
        with patch.object(bundle, "RENDERER_SHA256", bundle.checksum(self.driver)):
            with self.assertRaises(FileExistsError):
                with bundle.native_renderer(self.exe, True):
                    self.fail("Existing driver")
        self.assertEqual(self.target.read_bytes(), b"already present")


class SourceCheck(unittest.TestCase):
    def setUp(self):
        scratch = CHECK.parents[1] / ".build" / "tmp"
        scratch.mkdir(parents=True, exist_ok=True)
        temp = tempfile.TemporaryDirectory(dir=scratch, prefix="gate-test-")
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        self.env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull)
        self.git("init", "--quiet", "-b", "dev/tracknest")
        self.git("config", "user.name", "Test maintainer")
        self.git("config", "user.email", "maintainer@example.invalid")
        self.write("README.md", "Project\n")
        self.base = self.commit("Start project")

    def git(self, *args):
        return subprocess.check_output(
            ["git", *args], cwd=self.root, env=self.env, text=True
        ).strip()

    def write(self, name, text):
        (self.root / name).write_text(text, encoding="utf-8", newline="\n")

    def commit(self, message):
        self.git("add", "-A")
        self.git("commit", "-qm", message)
        return self.git("rev-parse", "HEAD")

    def check(self, expected, code=1):
        run = subprocess.run(
            [sys.executable, "-B", str(CHECK), self.base, self.git("rev-parse", "HEAD")],
            cwd=self.root, env=self.env, text=True, capture_output=True,
        )
        log = run.stdout + run.stderr
        self.assertEqual(code, run.returncode, log)
        self.assertIn(expected, log)
        return log

    def hosted_base(self, event, base, head):
        return subprocess.run(
            [sys.executable, "-B", str(CHECK), "--review-base", event, base, head],
            cwd=self.root, env=self.env, text=True, capture_output=True,
        )

    def test_review_range_for_new_and_existing_development_pushes(self):
        self.git("update-ref", "refs/remotes/origin/main", self.base)
        self.write("README.md", "Song controls\n")
        previous = self.commit("Describe transport")
        self.write("README.md", "Song and mix controls\n")
        tip = self.commit("Describe mixing")
        for before, expected in [("0"*40, self.base), (previous, previous)]:
            run = self.hosted_base("push", before, tip)
            self.assertEqual(run.returncode, 0, run.stderr)
            self.assertEqual(run.stdout.strip(), expected)
        self.assertNotEqual(self.hosted_base("push", self.base, previous).returncode, 0)

    def test_review_a_branch_tip_against_a_diverged_pr_target(self):
        self.write("README.md", "Song controls\n")
        target = self.commit("Improve instructions")
        self.git("switch", "-q", "-c", "dev/mix", self.base)
        self.write("CHANGELOG.md", "Mix controls\n")
        tip = self.commit("Describe the mixer")
        run = self.hosted_base("pull_request", target, tip)
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(run.stdout.strip(), self.base)
        for event in ["push", "pull_request_target"]:
            self.assertNotEqual(self.hosted_base(event, target, tip).returncode, 0)

    def test_package_requires_the_named_compatibility_passes(self):
        for missing in bundle.PROJECT_CHECKS:
            with self.assertRaisesRegex(ValueError, "compatibility"):
                bundle.check_project_tests(bundle.PROJECT_CHECKS - {missing}, "release")
        bundle.check_project_tests(bundle.PROJECT_CHECKS, "debug")

    def test_clean_assisted_commit(self):
        self.write("README.md", "Project guide\n")
        self.commit("Explain playback\n\nCo-authored-by: Tracknest Development "
                    "<tracknest-development@tracknest.invalid>")
        self.check("1 outgoing", 0)

    def test_only_reviewed_documentation_build_files_are_source(self):
        (self.root / "site").mkdir()
        self.write("site/build.py", "# Render the wiki\n")
        self.commit("Build documentation")
        self.check("1 outgoing", 0)
        self.write("site/index.html", "Generated output\n")
        self.commit("Unexpected HTML")
        self.check("unreviewed source path")

    def test_only_the_reviewed_legacy_wiki_pin_is_allowed(self):
        (self.root / "site").mkdir()
        self.write("site/source.txt", "a88d4ac42a705804177b36330b7bdbcd3d83c324\n")
        self.commit("Record the reviewed public wiki source")
        self.check("1 outgoing", 0)
        self.write("site/source.txt", "0" * 40 + "\n")
        self.commit("Change the legacy pin")
        self.check("unreviewed source path")

    def test_reject_main_even_from_the_active_development_branch(self):
        plan = self.root / "proposed-refs"
        plan.write_text(
            f"refs/heads/dev/tracknest {self.base} refs/heads/main {self.base}\n",
            encoding="ascii",
        )
        hooks = CHECK.parents[1] / ".githooks"
        run = subprocess.run(
            ["git", "-c", f"core.hooksPath={hooks}", "hook", "run",
             f"--to-stdin={plan}", "pre-push", "--", "origin",
             "https://github.com/MoranC1018/tracknest-studio"],
            cwd=self.root, env=self.env, text=True, capture_output=True,
        )
        self.assertNotEqual(run.returncode, 0)
        self.assertIn("may update dev/tracknest", run.stderr)

    def test_recording_removed_before_push(self):
        self.write("clip.wav", "Synthetic placeholder")
        self.commit("Accidentally include audio")
        (self.root / "clip.wav").unlink()
        self.commit("Remove file from tip")
        self.check("unreviewed source path")

    def test_restored_whitespace(self):
        self.write("README.md", "Project  \n")
        self.commit("Introduce spaces")
        self.write("README.md", "Project\n")
        self.commit("Restore content")
        self.check("whitespace")

    def test_private_path_in_message(self):
        self.write("README.md", "Guide\n")
        example = PureWindowsPath("X:/", "Users", "test-person", "music")
        self.commit(f"Local copy at {example}")
        self.check("local path")

    def test_credential_is_never_printed(self):
        marker = "ghp_" + "1234567890" * 4
        self.write("README.md", marker + "\n")
        self.commit("Bad example")
        self.assertNotIn(marker, self.check("credential"))

    def test_credential_in_allowed_filename(self):
        marker = "ghp_" + "abcdefgh" * 5
        (self.root / "docs").mkdir()
        self.write(f"docs/{marker}.md", "Plain text\n")
        self.commit("Accidental file name")
        self.assertNotIn(marker, self.check("credential"))

    def test_quoted_password_in_documentation(self):
        marker = "synthetic-" + "0" * 18
        self.write("README.md", json.dumps({"password": marker}) + "\n")
        self.commit("Accidental credential in JSON")
        self.assertNotIn(marker, self.check("credential"))

    def test_disallowed_filename_is_redacted(self):
        private_name = "personal-title" + ".wav"
        self.write(private_name, "test\n")
        self.commit("Accidental media")
        self.assertNotIn(private_name, self.check("unreviewed source path"))

    def test_dirty_checkout(self):
        self.write("README.md", "Unsaved work\n")
        self.check("clean checkout")

    def test_binary_in_source(self):
        self.write("README.md", "RIFF\0hidden")
        self.commit("Bad content")
        self.check("binary")


if __name__ == "__main__":
    unittest.main()

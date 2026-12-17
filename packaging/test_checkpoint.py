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

    def test_clean_assisted_commit(self):
        self.write("README.md", "Project guide\n")
        self.commit("Explain playback\n\nCo-authored-by: Tracknest Development "
                    "<tracknest-development@tracknest.invalid>")
        self.check("1 outgoing", 0)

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

"""Contract checks for the public Markdown staging and published HTML."""
import importlib
import tempfile
import unittest
from pathlib import Path

SHA = "a" * 40
SVG = b"<svg xmlns='http://www.w3.org/2000/svg'/>"
CARGO = b'[package]\nversion = "0.2.0-rc27"\n'
STORAGE = b'const MAGIC: &[u8; 8] = b"TRACKN02";\nconst ANALOGUE: &[u8; 8] = b"TRACKN26";\npub const LATEST: u8 = number(ANALOGUE);\n'
GUIDE = "# Guide\n\n## Opening\n\nThis build reads .nest formats 2 through 22.\n"
RAW = {
    "docs/Features.md": b"# Wiki\n\n[Opening](Guide.md#opening)\n\n| Label | Key |\n| --- | --- |\n| [Push](Guide.md#opening) | Ctrl+P |\n",
    "docs/Guide.md": GUIDE.encode(),
    "docs/Workflows.md": b"# Workflows\n\n[Status](Production-Readiness.md#scope)\n",
    "app/Cargo.toml": CARGO,
    "app/src/storage.rs": STORAGE,
    "app/assets/Tracknest-Takeoff-C.svg": SVG,
}


class StagingTest(unittest.TestCase):
    def stage(self, **changes):
        self.assertTrue(Path(__file__).with_name("build.py").is_file(), "Documentation staging entry point is not implemented")
        build = importlib.import_module("build")
        requests = []
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        stage = Path(tmp.name)
        sources = {**RAW, **changes}
        data = build.stage_docs(SHA, stage, lambda path: requests.append(path) or sources[path])
        return build, data, stage, requests

    def test_exact_public_allowlist_and_documented_build(self):
        _, data, stage, requested = self.stage()
        self.assertCountEqual(requested, RAW)
        self.assertSetEqual(
            {p.relative_to(stage).as_posix() for p in stage.glob("**/*") if p.is_file()},
            {"Features.md", "Guide.md", "Workflows.md", "index.md", "assets/tracknest.svg", "assets/tracknest.css"},
        )
        self.assertEqual(data["version"], "0.2.0-rc27")
        self.assertIn(SHA, (stage / "index.md").read_text())

    def test_internal_links_remain_native_and_outside_link_uses_public_commit(self):
        _, _, stage, _ = self.stage()
        self.assertIn("(Guide.md#opening)", (stage / "Features.md").read_text())
        self.assertIn(f"https://github.com/MoranC1018/tracknest-studio/blob/{SHA}/docs/Production-Readiness.md#scope",
                      (stage / "Workflows.md").read_text())

    def test_reader_erratum_is_separate_from_canonical_guide(self):
        _, data, stage, _ = self.stage()
        self.assertEqual((stage / "Guide.md").read_bytes(), RAW["docs/Guide.md"])
        self.assertEqual(data["guide_range"], "2–22")
        self.assertEqual(data["reader_range"], "2–26")
        _, fixed, _, _ = self.stage(**{"docs/Guide.md": GUIDE.replace("22", "26").encode()})
        self.assertEqual(fixed["guide_range"], "")
        self.assertEqual(fixed["reader_range"], "2–26")

    def test_only_immutable_shas_are_allowed(self):
        build, _, stage, _ = self.stage()
        for bad in ["main", SHA + "/../HEAD", SHA.upper(), "a" * 39]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                build.stage_docs(bad, stage, lambda path: self.fail(f"unexpected read: {path}"))


if __name__ == "__main__":
    unittest.main()

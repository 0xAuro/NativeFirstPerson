"""Unit tests for release helper scripts."""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import changelog_section
import sync_readme_download_badge as badge


class BadgeScriptTests(unittest.TestCase):
    def test_bump_versions_does_not_rewrite_unrelated_version_strings(self) -> None:
        sample = (
            "Uses larp-loader v0.1.1 and "
            "NativeFirstPerson-v0.1.1.zip "
            "https://example.com/releases/tag/v0.1.1 "
            "https://img.shields.io/badge/foo%2Fv0.1.1"
        )
        out = badge._bump_versions(sample, "0.1.1", "0.2.0")
        self.assertIn("Uses larp-loader v0.1.1", out)
        self.assertIn("NativeFirstPerson-v0.2.0.zip", out)
        self.assertIn("releases/tag/v0.2.0", out)
        self.assertIn("%2Fv0.2.0", out)


class ChangelogSectionTests(unittest.TestCase):
    def test_extracts_requested_version_body(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp) / "CHANGELOG.md"
            p.write_text(
                "# Changelog\n\n## [0.2.0] - 2026-12-18\n\n- Second\n\n## [0.1.1] - 2026-12-16\n\n- First\n",
                encoding="utf-8",
            )
            old_argv = sys.argv
            try:
                sys.argv = ["changelog_section.py", str(p), "0.1.1"]
                self.assertEqual(changelog_section.main(), 0)
            finally:
                sys.argv = old_argv


if __name__ == "__main__":
    unittest.main()

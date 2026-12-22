"""Unit tests for release helper scripts."""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import changelog_section
import sync_issue_templates as issue_tpl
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


class IssueTemplateSyncTests(unittest.TestCase):
    SAMPLE = (
        "body:\n"
        "  - type: input\n"
        "    id: version\n"
        "    attributes:\n"
        "      label: NativeFirstPerson version\n"
        "      placeholder: e.g. v0.2.1\n"
        "  - type: input\n"
        "    id: port_and_vise\n"
        "    attributes:\n"
        "      label: Port / host and VISE version\n"
        "      placeholder: e.g. Vodka (latest), VISE v0.8.0\n"
    )

    def test_updates_mod_and_vise_placeholders_from_compat_file(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tpl = Path(tmp) / "bug_report.yml"
            compat = Path(tmp) / "vise-compat.json"
            tpl.write_text(self.SAMPLE, encoding="utf-8")
            compat.write_text(
                '{"min_vise_version": "0.9.5", "recommended_vise_version": "0.9.7"}\n',
                encoding="utf-8",
            )
            old_argv = sys.argv
            try:
                sys.argv = ["sync_issue_templates.py", str(tpl), str(compat), "0.4.1"]
                self.assertEqual(issue_tpl.main(), 0)
            finally:
                sys.argv = old_argv
            result = tpl.read_text(encoding="utf-8")
            self.assertIn("placeholder: e.g. v0.4.1", result)
            self.assertIn("placeholder: e.g. Vodka (latest), VISE v0.9.7", result)

    def test_falls_back_to_min_vise_version_when_recommended_missing(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            compat = Path(tmp) / "vise-compat.json"
            compat.write_text('{"min_vise_version": "0.9.6"}\n', encoding="utf-8")
            self.assertEqual(issue_tpl._read_vise_version(compat), "0.9.6")

    def test_rejects_invalid_version(self) -> None:
        with self.assertRaises(ValueError):
            issue_tpl.sync_template_text(self.SAMPLE, "not-a-ver", "0.9.7")


if __name__ == "__main__":
    unittest.main()

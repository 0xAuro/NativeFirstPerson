"""Unit tests for release_contributors.py."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import release_contributors as rc


class ReleaseContributorsTests(unittest.TestCase):
    def test_formats_zero_one_two_and_three_contributors(self) -> None:
        self.assertEqual(rc.format_thank_you([]), "")
        self.assertEqual(
            rc.format_thank_you(["Alice"]),
            "And a special thank you to @Alice for contributing to this release.",
        )
        self.assertEqual(
            rc.format_thank_you(["Alice", "Bob"]),
            "And a special thank you to @Alice and @Bob for contributing to this release.",
        )
        self.assertEqual(
            rc.format_thank_you(["Alice", "Bob", "Carol"]),
            "And a special thank you to @Alice, @Bob, and @Carol for contributing to this release.",
        )

    def test_filters_owner_bots_and_duplicates(self) -> None:
        compare = {
            "commits": [
                {"author": {"login": "0xAuro", "type": "User"}},
                {"author": {"login": "release-please[bot]", "type": "Bot"}},
                {"author": {"login": "JGtm", "type": "User"}},
                {"author": {"login": "jgtm", "type": "User"}},
                {"author": {"login": "dependabot[bot]", "type": "User"}},
                {"author": None},
                {"author": {"login": "SomeDev", "type": "User"}},
            ]
        }
        self.assertEqual(rc.collect_contributors(compare, "0xAuro"), ["JGtm", "SomeDev"])

    def test_collects_coauthors_from_commit_messages(self) -> None:
        compare = {
            "commits": [
                {
                    "author": {"login": "0xAuro", "type": "User"},
                    "commit": {
                        "message": (
                            "fix(quit): save and close without a host overlay (#62)\n\n"
                            "Co-authored-by: Smiles <174334180+Smiiiles@users.noreply.github.com>\n"
                            "Co-authored-by: 0xAuro <370074974+0xAuro@users.noreply.github.com>\n"
                            "Co-authored-by: dependabot[bot] <49699333+dependabot[bot]@users.noreply.github.com>\n"
                            "Co-authored-by: GitHub <noreply@github.com>\n"
                        )
                    },
                },
                {
                    "author": {"login": "Smiiiles", "type": "User"},
                    "commit": {"message": "follow-up fix"},
                },
            ]
        }
        self.assertEqual(rc.collect_contributors(compare, "0xAuro"), ["Smiiiles"])
        self.assertEqual(
            rc.format_thank_you(["Smiiiles"]),
            "And a special thank you to @Smiiiles for contributing to this release.",
        )

    def test_coauthor_display_name_with_space_omits_at_prefix(self) -> None:
        compare = {
            "commits": [
                {
                    "author": {"login": "0xAuro", "type": "User"},
                    "commit": {"message": "fix: tweak\n\nCo-Authored-By: Jane Doe <jane@example.com>"},
                }
            ]
        }
        self.assertEqual(rc.collect_contributors(compare, "0xAuro"), ["Jane Doe"])
        self.assertEqual(
            rc.format_thank_you(["Jane Doe"]),
            "And a special thank you to Jane Doe for contributing to this release.",
        )


if __name__ == "__main__":
    unittest.main()

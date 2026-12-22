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


if __name__ == "__main__":
    unittest.main()

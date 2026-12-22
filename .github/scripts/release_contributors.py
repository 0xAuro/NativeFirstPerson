"""Format a grammatical contributor thank-you line from a GitHub compare response.

Reads JSON from ``gh api repos/<owner>/<repo>/compare/<prev>...<tag>`` on stdin,
filters out the repository owner and bot accounts, and prints a thank-you line
with proper commas and ``and`` (Oxford comma for 3+ contributors). Prints
nothing if there are no external contributors.
"""

from __future__ import annotations

import json
import sys


def _is_bot(login: str, user_type: str | None = None) -> bool:
    lower = login.lower()
    return (user_type or "").lower() == "bot" or lower.endswith("[bot]")


def collect_contributors(compare_data: dict, owner: str) -> list[str]:
    """Return unique external contributor logins in commit order."""
    owner_lower = owner.strip().lower()
    seen: set[str] = set()
    contributors: list[str] = []

    for commit in compare_data.get("commits") or []:
        author = commit.get("author")
        if not isinstance(author, dict):
            continue
        login = str(author.get("login") or "").strip()
        if not login:
            continue
        if _is_bot(login, author.get("type")):
            continue
        key = login.lower()
        if key == owner_lower or key in seen:
            continue
        seen.add(key)
        contributors.append(login)

    return contributors


def format_list(names: list[str]) -> str:
    """Join names with natural English grammar and an Oxford comma."""
    if not names:
        return ""
    if len(names) == 1:
        return names[0]
    if len(names) == 2:
        return f"{names[0]} and {names[1]}"
    return f"{', '.join(names[:-1])}, and {names[-1]}"


def format_thank_you(contributors: list[str]) -> str:
    """Return the full Markdown thank-you line, or empty string if none."""
    if not contributors:
        return ""
    mentions = [f"@{login}" for login in contributors]
    return f"And a special thank you to {format_list(mentions)} for contributing to this release."


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: release_contributors.py OWNER", file=sys.stderr)
        return 2

    owner = sys.argv[1]
    raw = sys.stdin.read().strip()
    if not raw:
        return 0

    try:
        data = json.loads(raw)
    except json.JSONDecodeError as exc:
        print(f"invalid JSON from compare API: {exc}", file=sys.stderr)
        return 1

    line = format_thank_you(collect_contributors(data, owner))
    if line:
        print(line)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

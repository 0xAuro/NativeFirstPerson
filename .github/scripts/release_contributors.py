"""Format a grammatical contributor thank-you line from a GitHub compare response.

Reads JSON from ``gh api repos/<owner>/<repo>/compare/<prev>...<tag>`` on stdin,
filters out the repository owner and bot accounts, and prints a thank-you line
with proper commas and ``and`` (Oxford comma for 3+ contributors). Parses both
commit authors and ``Co-authored-by:`` trailers (extracting GitHub logins from
``users.noreply.github.com`` emails). Prints nothing if there are no external
contributors.
"""

from __future__ import annotations

import json
import re
import sys

_COAUTHOR_RE = re.compile(r"^\s*co-authored-by:\s*(.*?)\s*<([^>]+)>\s*$", re.IGNORECASE)
_NOREPLY_RE = re.compile(r"^(?:\d+\+)?([^@]+)@users\.noreply\.github\.com$", re.IGNORECASE)


def _is_bot(login: str, user_type: str | None = None) -> bool:
    lower = login.lower()
    return (user_type or "").lower() == "bot" or lower.endswith("[bot]")


def _add_contributor(
    login: str,
    owner_lower: str,
    seen: set[str],
    contributors: list[str],
    user_type: str | None = None,
) -> None:
    cleaned = login.strip()
    if not cleaned or _is_bot(cleaned, user_type):
        return
    key = cleaned.lower()
    if key == owner_lower or key in seen:
        return
    seen.add(key)
    contributors.append(cleaned)


def _coauthor_logins(message: str) -> list[str]:
    """Extract contributor logins (or display names) from Co-authored-by trailers."""
    found: list[str] = []
    for line in message.splitlines():
        match = _COAUTHOR_RE.match(line)
        if not match:
            continue
        name, email = match.group(1).strip(), match.group(2).strip()
        if email.lower() == "noreply@github.com":
            continue
        noreply = _NOREPLY_RE.match(email)
        if noreply:
            found.append(noreply.group(1))
        elif name:
            found.append(name)
    return found


def collect_contributors(compare_data: dict, owner: str) -> list[str]:
    """Return unique external contributor logins in commit order."""
    owner_lower = owner.strip().lower()
    seen: set[str] = set()
    contributors: list[str] = []

    for commit in compare_data.get("commits") or []:
        author = commit.get("author")
        if isinstance(author, dict):
            login = str(author.get("login") or "").strip()
            _add_contributor(login, owner_lower, seen, contributors, author.get("type"))
        inner = commit.get("commit")
        if isinstance(inner, dict):
            message = str(inner.get("message") or "")
            for coauthor in _coauthor_logins(message):
                _add_contributor(coauthor, owner_lower, seen, contributors)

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
    mentions = [name if " " in name else f"@{name}" for name in contributors]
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

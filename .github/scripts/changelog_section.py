"""Print the body under ## [version] in CHANGELOG.md (Keep a Changelog)."""

from __future__ import annotations

import re
import sys
from pathlib import Path


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    if len(sys.argv) != 3:
        print("usage: changelog_section.py CHANGELOG.md VERSION", file=sys.stderr)
        return 2
    path = Path(sys.argv[1])
    ver = sys.argv[2]
    text = path.read_text(encoding="utf-8")
    m = re.search(
        rf"^## (?:\[{re.escape(ver)}\]|{re.escape(ver)}\b).*?(?=^## (?:\[|\d)|\Z)",
        text,
        flags=re.MULTILINE | re.DOTALL,
    )
    if not m:
        return 0
    lines = m.group(0).strip().splitlines()
    if lines and lines[0].startswith("## "):
        lines = lines[1:]
    body = "\n".join(lines).strip()
    if body:
        print(body)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
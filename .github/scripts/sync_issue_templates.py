"""Sync version placeholders in .github/ISSUE_TEMPLATE/bug_report.yml on release.

Reads the released mod version (argv) and the target VISE version from
``vise-compat.json`` (preferring ``recommended_vise_version``, falling back to
``min_vise_version``), and updates both placeholders in ``bug_report.yml``.
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

VER_RE = re.compile(r"^[0-9]+\.[0-9]+\.[0-9]+$")
MOD_PLACEHOLDER_RE = re.compile(
    r"(id:\s*version\b[\s\S]*?placeholder:\s*e\.g\.\s*v)(\d+\.\d+\.\d+)"
)
VISE_PLACEHOLDER_RE = re.compile(
    r"(id:\s*port_and_vise\b[\s\S]*?placeholder:[^\r\n]*?\bVISE\s+v)(\d+\.\d+\.\d+)"
)


def _fail(message: str) -> int:
    print(message, file=sys.stderr)
    return 1


def _read_vise_version(compat_path: Path) -> str:
    data = json.loads(compat_path.read_text(encoding="utf-8"))
    raw = data.get("recommended_vise_version") or data.get("min_vise_version") or ""
    ver = str(raw).strip().lstrip("v")
    if not VER_RE.fullmatch(ver):
        raise ValueError(
            f"{compat_path} must contain a valid recommended_vise_version or "
            f"min_vise_version (got: {raw!r})"
        )
    return ver


def sync_template_text(text: str, mod_ver: str, vise_ver: str) -> str:
    if not VER_RE.fullmatch(mod_ver):
        raise ValueError(f"VERSION must look like 0.1.0 (got: {mod_ver!r})")
    if not VER_RE.fullmatch(vise_ver):
        raise ValueError(f"VISE version must look like 0.9.7 (got: {vise_ver!r})")

    updated, mod_count = MOD_PLACEHOLDER_RE.subn(rf"\g<1>{mod_ver}", text, count=1)
    if mod_count != 1:
        raise ValueError("bug_report.yml is missing the `id: version` placeholder")

    updated, vise_count = VISE_PLACEHOLDER_RE.subn(rf"\g<1>{vise_ver}", updated, count=1)
    if vise_count != 1:
        raise ValueError("bug_report.yml is missing the `id: port_and_vise` VISE placeholder")

    return updated


def main() -> int:
    if len(sys.argv) != 4:
        print(
            "usage: sync_issue_templates.py BUG_REPORT_YML VISE_COMPAT_JSON VERSION",
            file=sys.stderr,
        )
        return 2

    template_path = Path(sys.argv[1])
    compat_path = Path(sys.argv[2])
    mod_ver = sys.argv[3].strip().lstrip("v")

    try:
        vise_ver = _read_vise_version(compat_path)
        original = template_path.read_text(encoding="utf-8")
        updated = sync_template_text(original, mod_ver, vise_ver)
    except (OSError, json.JSONDecodeError, ValueError) as exc:
        return _fail(str(exc))

    if updated == original:
        print(
            f"{template_path} already at mod v{mod_ver} and VISE v{vise_ver}"
        )
        return 0

    with template_path.open("w", encoding="utf-8", newline="") as fh:
        fh.write(updated)
    print(f"updated {template_path}: mod v{mod_ver}, VISE v{vise_ver}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

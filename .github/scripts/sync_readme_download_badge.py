"""Bump README release version strings after a new zip is published.

Invoked by the Release workflow ``sync-readme-badge`` job after a successful upload.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ZIP_IN_README_RE = re.compile(r"NativeFirstPerson-v(\d+\.\d+\.\d+)\.zip")
MOD_SIZE_SEGMENT_RE = re.compile(r"Mod_Size-[^?&\"')\s>]+", re.IGNORECASE)
VER_RE = re.compile(r"^[0-9]+\.[0-9]+\.[0-9]+$")


def _fail(message: str) -> int:
    print(message, file=sys.stderr)
    return 1


def _mod_size_segment(size_label: str) -> str:
    msg = size_label.strip().replace(" ", "_")
    return f"Mod_Size-{msg}-0891b2"


def _detect_old_ver(text: str) -> str:
    versions = set(ZIP_IN_README_RE.findall(text))
    if not versions:
        return ""
    if len(versions) > 1:
        raise ValueError(
            "README has multiple NativeFirstPerson-vX.Y.Z.zip versions "
            f"(found: {', '.join(sorted(versions))})"
        )
    return versions.pop()


def _bump_versions(text: str, old_ver: str, new_ver: str) -> str:
    if old_ver == new_ver:
        bumped = text
    else:
        bumped = text.replace(
            f"NativeFirstPerson-v{old_ver}.zip",
            f"NativeFirstPerson-v{new_ver}.zip",
        )
        bumped = bumped.replace(f"%2Fv{old_ver}", f"%2Fv{new_ver}")
        bumped = bumped.replace(f"v{old_ver}", f"v{new_ver}")
    return bumped


def _update_mod_size(text: str, size_label: str) -> tuple[str, bool]:
    if not MOD_SIZE_SEGMENT_RE.search(text):
        return text, False
    segments = {m.group(0) for m in MOD_SIZE_SEGMENT_RE.finditer(text)}
    if len(segments) > 1:
        raise ValueError(
            "README has multiple distinct Mod_Size- shields segments (ambiguous)"
        )
    new_seg = _mod_size_segment(size_label)
    new_text = MOD_SIZE_SEGMENT_RE.sub(new_seg, text)
    return new_text, new_text != text


def main() -> int:
    if len(sys.argv) != 4:
        print(
            "usage: sync_readme_download_badge.py README.md VERSION ZIP_SIZE_LABEL",
            file=sys.stderr,
        )
        return 2

    path = Path(sys.argv[1])
    new_ver = sys.argv[2]
    size_label = sys.argv[3]

    if not VER_RE.fullmatch(new_ver):
        print(f"VERSION must look like 0.1.0 (got: {new_ver})", file=sys.stderr)
        return 2
    if not size_label.strip():
        print("ZIP_SIZE_LABEL must be non-empty (e.g. 138.2 KiB)", file=sys.stderr)
        return 2

    text = path.read_text(encoding="utf-8")
    try:
        old_ver = _detect_old_ver(text)
    except ValueError as exc:
        return _fail(str(exc))
    if not old_ver:
        return _fail(
            "README has no NativeFirstPerson-vX.Y.Z.zip filename to detect current version"
        )

    original = text
    try:
        new_text = _bump_versions(text, old_ver, new_ver)
        version_changed = new_text != text
        new_text, mod_changed = _update_mod_size(new_text, size_label)
    except ValueError as exc:
        return _fail(str(exc))

    if new_text == original:
        print(
            f"README already at version {new_ver} "
            f"(from zip NativeFirstPerson-v{old_ver}.zip), mod size unchanged"
        )
        return 0

    path.write_text(new_text, encoding="utf-8")
    parts = []
    if version_changed and old_ver != new_ver:
        parts.append(f"v{old_ver} -> v{new_ver}")
    elif version_changed:
        parts.append(f"version strings refreshed for {new_ver}")
    if mod_changed:
        parts.append(f"mod size {size_label!r}")
    print(f"updated README release strings: {', '.join(parts)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
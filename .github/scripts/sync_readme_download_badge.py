"""Rewrite the README latest-zip shields badge inside marker comments for a release version."""

from __future__ import annotations

import re
import sys
from pathlib import Path
from urllib.parse import quote

START = "<!-- NFP_RELEASE_DOWNLOAD_BADGE_START -->"
END = "<!-- NFP_RELEASE_DOWNLOAD_BADGE_END -->"
ZIP_RE = re.compile(r"NativeFirstPerson-v[0-9]+\.[0-9]+\.[0-9]+\.zip")
LINK_RE = re.compile(r"link=[^&\s\"']+")
IMG_RE = re.compile(r"<img\b[^>]*>", flags=re.IGNORECASE)
SRC_ATTR_RE = re.compile(r'src="([^"]*)"', flags=re.IGNORECASE)

REPO_RELEASE_TAG = (
    "https://github.com/0xAuro/NativeFirstPerson/releases/tag/v{ver}"
)


def _fail(message: str) -> int:
    print(message, file=sys.stderr)
    return 1


def _encoded_release_link(ver: str) -> str:
    url = REPO_RELEASE_TAG.format(ver=ver)
    return f"link={quote(url, safe='')}"


def _update_img(img: str, ver: str) -> str:
    if not ZIP_RE.search(img):
        raise ValueError(
            "latest-zip badge <img> src must contain NativeFirstPerson-vX.Y.Z.zip"
        )
    zip_name = f"NativeFirstPerson-v{ver}.zip"
    new_img = ZIP_RE.sub(zip_name, img)
    tag_link = _encoded_release_link(ver)
    if LINK_RE.search(new_img):
        return LINK_RE.sub(tag_link, new_img, count=1)
    src_m = SRC_ATTR_RE.search(new_img)
    if not src_m:
        raise ValueError("latest-zip badge <img> is missing src=\"...\"")
    src = src_m.group(1)
    sep = "&" if "?" in src else "?"
    new_src = f"{src}{sep}{tag_link}"
    return SRC_ATTR_RE.sub(f'src="{new_src}"', new_img, count=1)


def main() -> int:
    if len(sys.argv) != 3:
        print(
            "usage: sync_readme_download_badge.py README.md VERSION",
            file=sys.stderr,
        )
        return 2
    path = Path(sys.argv[1])
    ver = sys.argv[2]
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", ver):
        print(f"VERSION must look like 0.1.0 (got: {ver})", file=sys.stderr)
        return 2

    text = path.read_text(encoding="utf-8")
    start_i = text.find(START)
    end_i = text.find(END)
    if start_i == -1 or end_i == -1 or end_i < start_i:
        return _fail(
            "README is missing NFP_RELEASE_DOWNLOAD_BADGE_START/END marker comments"
        )

    head = text[: start_i + len(START)]
    block = text[start_i + len(START) : end_i]
    tail = text[end_i:]

    img_m = IMG_RE.search(block)
    if not img_m:
        return _fail("README marker block must contain a shields.io <img> badge")

    try:
        new_img = _update_img(img_m.group(0), ver)
    except ValueError as exc:
        return _fail(str(exc))

    new_block = block[: img_m.start()] + new_img + block[img_m.end() :]
    new_text = head + new_block + tail
    if new_text == text:
        print(
            f"README latest-zip badge already at {ver} "
            f"with release link {_encoded_release_link(ver)}"
        )
        return 0

    path.write_text(new_text, encoding="utf-8")
    print(
        f"updated README latest-zip badge to NativeFirstPerson-v{ver}.zip "
        f"and {_encoded_release_link(ver)}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
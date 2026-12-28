#!/usr/bin/env python3
"""Writes the logos of the Xbox packages (docs/porting/uwp-xbox.md, section 5).

    python3 scripts/uwp/make-logos.py <Assets folder> [controller|catalog]

Plain PNG files of the standard library alone: the dark background with a green controller
mark or a blue four-tile catalog mark, at the sizes the manifest names. They are made
when the package is built and are not kept in the repository.
"""

import struct
import sys
import zlib
from pathlib import Path

BACKGROUND = (0x1B, 0x1B, 0x1B)
CONTROLLER_MARK = (0x10, 0x7C, 0x10)
CATALOG_MARK = (0x00, 0x7D, 0xF9)

# The file name and the size (width, height) of each logo of samples/XboxController/AppxManifest.xml.
LOGOS = {
    "Square44x44Logo.png": (44, 44),
    "Square150x150Logo.png": (150, 150),
    "Wide310x150Logo.png": (310, 150),
    "StoreLogo.png": (50, 50),
    "SplashScreen.png": (620, 300),
}


def chunk(kind: bytes, data: bytes) -> bytes:
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)


def png(width: int, height: int, catalog: bool) -> bytes:
    """An RGB image of the mark, a third of the shorter side."""
    side = min(width, height) // 3
    left, top = (width - side) // 2, (height - side) // 2
    mark = CATALOG_MARK if catalog else CONTROLLER_MARK
    gap = max(1, side // 10)
    rows = bytearray()
    for y in range(height):
        rows.append(0)  # no filter
        for x in range(width):
            inside = left <= x < left + side and top <= y < top + side
            if catalog:
                inside = inside and min(abs(x - left - side // 2), abs(y - top - side // 2)) >= gap
            rows.extend(mark if inside else BACKGROUND)
    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(bytes(rows), 9)) + chunk(b"IEND", b"")


def main() -> int:
    if len(sys.argv) not in (2, 3) or (len(sys.argv) == 3 and sys.argv[2] not in ("controller", "catalog")):
        print(__doc__, file=sys.stderr)
        return 2
    catalog = len(sys.argv) == 3 and sys.argv[2] == "catalog"
    folder = Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=True)
    for name, (width, height) in LOGOS.items():
        (folder / name).write_bytes(png(width, height, catalog))
        print(f"{name}: {width} x {height}")
    return 0


if __name__ == "__main__":
    sys.exit(main())

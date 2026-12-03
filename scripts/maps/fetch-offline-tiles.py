#!/usr/bin/env python3
"""Fetches the offline map tiles bundled with the samples: the standard tile layer of
openstreetmap.org for zoom levels 0 to 2 (1 + 4 + 16 = 21 tiles).

The tiles are stored as `<z>/<x>/<y>.png` under `samples/ControlCatalog/Media/MapTiles/`, which the
offline fallback of the map pages reads (`samples/WinUIGallery/map_tiles.rs` and
`samples/ControlCatalog/Pages/map_control_page.rs`, both with `include_bytes!`). Run it only to
refresh the tiles, rarely:

    python3 scripts/maps/fetch-offline-tiles.py [--out <folder>] [--max-zoom 2] [--delay 2]

It follows the tile usage policy of the OpenStreetMap Foundation
(https://operations.osmfoundation.org/policies/tiles/): it names itself with a user agent of its
own (the map control sample of FerroUI and its version, no personal data), asks for each tile once,
one request at a time with a pause between them, and stops at the first error. The tiles are data:
map data (c) OpenStreetMap contributors under the ODbL, the tiles under CC BY-SA 2.0, as the
attribution file next to them says. Keep that file when refreshing the tiles.
"""

import argparse
import pathlib
import re
import sys
import time
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parents[2]
DEFAULT_OUT = ROOT / "samples" / "ControlCatalog" / "Media" / "MapTiles"
URL = "https://tile.openstreetmap.org/{z}/{x}/{y}.png"
PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"


def workspace_version() -> str:
    """The version of the workspace (`[workspace.package] version` of the root Cargo.toml)."""
    text = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    section = text.split("[workspace.package]", 1)[1]
    match = re.search(r'^version\s*=\s*"([^"]+)"', section, re.MULTILINE)
    if not match:
        raise SystemExit("no workspace version in Cargo.toml")
    return match.group(1)


def user_agent() -> str:
    """The user agent of the requests: the map control sample and its version, and the project."""
    return (f"FerroUI-MapControl-Sample/{workspace_version()} "
            "(+https://github.com/wieslawsoltes/FerroUI)")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=pathlib.Path, default=DEFAULT_OUT,
                        help="the folder of the tiles (default: the MapTiles folder of the samples)")
    parser.add_argument("--max-zoom", type=int, default=2, choices=range(0, 3),
                        help="the last zoom level to fetch (0 to 2, default 2)")
    parser.add_argument("--delay", type=float, default=2.0,
                        help="seconds between two requests (at least 1, default 2)")
    args = parser.parse_args()
    delay = max(args.delay, 1.0)
    agent = user_agent()
    print(f"user agent: {agent}")
    total = 0
    first = True
    for z in range(args.max_zoom + 1):
        for x in range(1 << z):
            for y in range(1 << z):
                if not first:
                    time.sleep(delay)
                first = False
                url = URL.format(z=z, x=x, y=y)
                request = urllib.request.Request(url, headers={"User-Agent": agent})
                with urllib.request.urlopen(request, timeout=30) as response:
                    body = response.read()
                if not body.startswith(PNG_SIGNATURE):
                    print(f"{url}: not a PNG image, stopping", file=sys.stderr)
                    return 1
                path = args.out / str(z) / str(x) / f"{y}.png"
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(body)
                total += len(body)
                print(f"{z}/{x}/{y}.png {len(body)} bytes")
    print(f"{total} bytes in all")
    return 0


if __name__ == "__main__":
    sys.exit(main())

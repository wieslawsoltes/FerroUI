# Map scripts

## fetch-offline-tiles.py

Fetches the offline map tiles that the samples bundle for the MapControl (#556): the standard tile
layer of openstreetmap.org for zoom levels 0 to 2, 21 PNG tiles of 256 by 256 pixels (77,863 bytes
when last fetched). They are stored as `<z>/<x>/<y>.png` in `samples/ControlCatalog/Media/MapTiles/`
and compiled into the samples with `include_bytes!`:

- `samples/ControlCatalog/Pages/map_control_page.rs`: the ControlCatalog page, which makes no
  network requests and shows these tiles only.
- `samples/WinUIGallery/map_tiles.rs`: the fallback of the WinUI Gallery page when OpenStreetMap
  cannot be reached or its switch is off.

The tiles are refetched rarely, by hand, never in CI or in a build:

```sh
python3 scripts/maps/fetch-offline-tiles.py
```

Options: `--out <folder>` writes elsewhere (to compare a new fetch first), `--max-zoom` stops at an
earlier level (0 to 2), `--delay` sets the seconds between two requests (at least 1, default 2).

How it follows the tile usage policy of the OpenStreetMap Foundation
(https://operations.osmfoundation.org/policies/tiles/):

- It sends a user agent of its own, `FerroUI-MapControl-Sample/<workspace version>` with the
  project address. It names no person, machine or application and sends no other personal data.
- It asks for each tile once, one request at a time, with a pause between requests, and stops at the
  first error or at a response that is not a PNG image.
- It asks for nothing beyond zoom level 2; the online map of the WinUI Gallery loads further tiles
  only as they are shown, through the HTTP loader of `ferroui-controls-map`.

The tiles are data under the licences of OpenStreetMap: map data © OpenStreetMap contributors under
the Open Database License (ODbL), the tiles under CC BY-SA 2.0. Keep `ATTRIBUTION.md` next to them
when refreshing, and keep the attribution of the tile source on the map (`TileSource::open_street_map`
draws "© OpenStreetMap contributors").

# Map tiles: attribution and licence

© OpenStreetMap contributors

The 21 PNG tiles in this folder (`<z>/<x>/<y>.png`, zoom levels 0 to 2) are the standard tile layer
of openstreetmap.org, fetched once from `https://tile.openstreetmap.org/{z}/{x}/{y}.png` by
`scripts/maps/fetch-offline-tiles.py`, unchanged. They are the offline fallback of the MapControl
pages of the ControlCatalog and the WinUI Gallery samples, which show the attribution on the map.

- Map data: © OpenStreetMap contributors, available under the Open Database License (ODbL 1.0),
  https://opendatacommons.org/licenses/odbl/.
- Tiles (the cartography): CC BY-SA 2.0, https://creativecommons.org/licenses/by-sa/2.0/, as
  https://www.openstreetmap.org/copyright states.

Copyright and licence details: https://www.openstreetmap.org/copyright. The tiles are data of the
samples only; they are not part of any crate of the framework and are not under the licence of the
FerroUI source code.

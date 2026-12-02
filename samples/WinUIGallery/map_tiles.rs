//! The map tiles bundled with the gallery: the tiles of OpenStreetMap for zoom levels 0 to 2 (21
//! tiles), which the MapControl page shows when there is no network.
//!
//! The table is written by `scripts/maps/fetch-offline-tiles.py`, which fetches the tiles once
//! from tile.openstreetmap.org with the map control's user agent and stores them under
//! `Assets/MapTiles/<z>/<x>/<y>.png` with their attribution and licence: map data
//! © OpenStreetMap contributors, available under the Open Database License (ODbL); the tiles
//! as OpenStreetMap publishes them, under CC BY-SA 2.0. Until the tiles are fetched the table is
//! empty and the offline map shows its background, the pins and the attribution.

use ferroui_controls_map::EmbeddedTile;

pub(crate) static OFFLINE_TILES: &[EmbeddedTile] = &[];

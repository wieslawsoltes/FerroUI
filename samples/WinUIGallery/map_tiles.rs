//! The map tiles bundled with the gallery: the tiles of OpenStreetMap for zoom levels 0 to 2 (21
//! tiles, 77,863 bytes), which the MapControl page shows when there is no network.
//!
//! The tiles are the files of `samples/ControlCatalog/Media/MapTiles/<z>/<x>/<y>.png`, shared with
//! the ControlCatalog, fetched once from tile.openstreetmap.org by
//! `scripts/maps/fetch-offline-tiles.py` with a user agent of the map control sample. Their
//! attribution and licence are in `ATTRIBUTION.md` next to them: map data © OpenStreetMap
//! contributors, available under the Open Database License (ODbL); the tiles under CC BY-SA 2.0,
//! as OpenStreetMap states. The map draws the attribution of its tile source.

use ferroui_controls_map::EmbeddedTile;

/// The table of the bundled tiles, each from `include_bytes!`.
macro_rules! offline_tiles {
    ($(($z:literal, $x:literal, $y:literal)),* $(,)?) => {
        &[$(EmbeddedTile {
            zoom: $z,
            x: $x,
            y: $y,
            bytes: include_bytes!(concat!(
                "../ControlCatalog/Media/MapTiles/", $z, "/", $x, "/", $y, ".png"
            )),
        }),*]
    };
}

#[rustfmt::skip]
pub(crate) static OFFLINE_TILES: &[EmbeddedTile] = offline_tiles![
    (0, 0, 0),
    (1, 0, 0), (1, 0, 1), (1, 1, 0), (1, 1, 1),
    (2, 0, 0), (2, 0, 1), (2, 0, 2), (2, 0, 3),
    (2, 1, 0), (2, 1, 1), (2, 1, 2), (2, 1, 3),
    (2, 2, 0), (2, 2, 1), (2, 2, 2), (2, 2, 3),
    (2, 3, 0), (2, 3, 1), (2, 3, 2), (2, 3, 3),
];

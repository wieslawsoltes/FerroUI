//! ferroui-controls-map
//!
//! WinUI's `MapControl` for FerroUI (#556): a map of raster tiles from a source the application
//! configures (no provider is built in), with a cache of the tiles in memory and on disk, map
//! elements (`MapIcon`, `MapPolyline`, `MapPolygon` in `MapElementsLayer`s), and pan (with
//! inertia), zoom and rotate input from the pointer, the wheel, the keyboard and pinch gestures.
//! An OpenStreetMap preset (`TileSource::open_street_map`), an HTTPS loader that follows its tile
//! usage policy (the feature `http`) and a loader of tiles bundled with the application are
//! there for applications that opt into them. Tiles are bitmaps drawn as textures and elements
//! geometry, through the drawing context: the GPU path of every backend. An application that does
//! not use the map links none of this crate.

// The markup of other crates names the types of this crate by the name of the crate.
extern crate self as ferroui_controls_map;

mod automation;
mod elements;
mod geo;
#[cfg(all(feature = "http", not(target_family = "wasm")))]
mod http;
mod map_control;
mod osm;
mod register_types;
mod rust_paths;
mod tiles;

pub use elements::{MapElement, MapElementsLayer, MapIcon, MapPolygon, MapPolyline};
pub use geo::{
    project, unproject, visible_tiles, world_size, BasicGeoposition, Geopoint, TileId,
    MAX_LATITUDE, TILE_SIZE,
};
#[cfg(all(feature = "http", not(target_family = "wasm")))]
pub use http::HttpTileLoader;
pub use automation::MapControlAutomationPeer;
pub use map_control::{MapControl, MapInteractionMode};
pub use osm::{
    open_street_map_loader, EmbeddedTile, EmbeddedTileLoader, FallbackTileLoader,
    TileRequestPolicy, OPEN_STREET_MAP_ATTRIBUTION, OPEN_STREET_MAP_CACHE_AGE,
    OPEN_STREET_MAP_URL, USER_AGENT,
};
pub use register_types::{register_types, ASSEMBLY};
pub use tiles::{quadkey, FolderTileLoader, ITileLoader, TileCache, TileResult, TileSource};

#[cfg(test)]
mod tests;

//! ferroui-controls-map
//!
//! WinUI's `MapControl` for FerroUI (#556): a map of raster tiles from a source the application
//! configures (no provider is built in), with a cache of the tiles in memory and on disk, map
//! elements (`MapIcon`, `MapPolyline`, `MapPolygon` in `MapElementsLayer`s), and pan (with
//! inertia), zoom and rotate input from the pointer, the wheel and the keyboard. Tiles are
//! bitmaps drawn as textures and elements geometry, through the drawing context: the GPU path of
//! every backend. An application that does not use the map links none of this crate.

// The markup of other crates names the types of this crate by the name of the crate.
extern crate self as ferroui_controls_map;

mod elements;
mod geo;
mod map_control;
mod register_types;
mod rust_paths;
mod tiles;

pub use elements::{MapElement, MapElementsLayer, MapIcon, MapPolygon, MapPolyline};
pub use geo::{
    project, unproject, visible_tiles, world_size, BasicGeoposition, Geopoint, TileId,
    MAX_LATITUDE, TILE_SIZE,
};
pub use map_control::{MapControl, MapInteractionMode};
pub use register_types::{register_types, ASSEMBLY};
pub use tiles::{quadkey, FolderTileLoader, ITileLoader, TileCache, TileResult, TileSource};

#[cfg(test)]
mod tests;

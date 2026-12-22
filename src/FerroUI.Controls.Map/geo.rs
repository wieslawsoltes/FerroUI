//! Geographic positions, the Web Mercator projection of the tiles and the tile grid.
//!
//! A world of zoom `z` is `256 * 2^z` pixels wide and high (`TILE_SIZE` pixels a tile); the
//! longitude grows to the right and the latitude upwards, clamped to the latitudes the
//! projection shows (about 85.05 degrees).

/// The side of a tile, in pixels.
pub const TILE_SIZE: f64 = 256.0;

/// The largest latitude Web Mercator shows, in degrees.
pub const MAX_LATITUDE: f64 = 85.051_128_779_806_59;

/// A geographic position (WinUI's `BasicGeoposition`), in degrees and metres.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BasicGeoposition {
    pub latitude: f64,
    pub longitude: f64,
    pub altitude: f64,
}

impl BasicGeoposition {
    pub const fn new(latitude: f64, longitude: f64) -> Self {
        Self {
            latitude,
            longitude,
            altitude: 0.0,
        }
    }
}

/// A point on the Earth (WinUI's `Geopoint`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Geopoint {
    pub position: BasicGeoposition,
}

ferroui_base::styled_value!(shared Geopoint);

impl Geopoint {
    pub const fn new(position: BasicGeoposition) -> Self {
        Self { position }
    }

    /// A point at `latitude` and `longitude`, in degrees.
    pub const fn from_degrees(latitude: f64, longitude: f64) -> Self {
        Self {
            position: BasicGeoposition::new(latitude, longitude),
        }
    }
}

/// The size of the world at `zoom`, in pixels.
pub fn world_size(zoom: f64) -> f64 {
    TILE_SIZE * zoom.exp2()
}

/// The point of the world at `zoom` of a position, in pixels from the north-west corner.
pub fn project(position: BasicGeoposition, zoom: f64) -> (f64, f64) {
    let size = world_size(zoom);
    let latitude = position
        .latitude
        .clamp(-MAX_LATITUDE, MAX_LATITUDE)
        .to_radians();
    let x = (position.longitude + 180.0) / 360.0 * size;
    let y =
        (1.0 - (latitude.tan() + 1.0 / latitude.cos()).ln() / std::f64::consts::PI) / 2.0 * size;
    (x, y)
}

/// The position of a point of the world at `zoom`; the longitude wraps to [-180, 180).
pub fn unproject(x: f64, y: f64, zoom: f64) -> BasicGeoposition {
    let size = world_size(zoom);
    let longitude = (x / size * 360.0 - 180.0 + 180.0).rem_euclid(360.0) - 180.0;
    let n = std::f64::consts::PI * (1.0 - 2.0 * (y / size).clamp(0.0, 1.0));
    let latitude = n.sinh().atan().to_degrees();
    BasicGeoposition::new(latitude, longitude)
}

/// A tile of the grid: its zoom level and column and row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TileId {
    pub zoom: u8,
    pub x: u32,
    pub y: u32,
}

impl TileId {
    pub const fn new(zoom: u8, x: u32, y: u32) -> Self {
        Self { zoom, x, y }
    }

    /// The number of tiles on a side at `zoom`.
    pub fn count(zoom: u8) -> u32 {
        1u32 << zoom.min(30)
    }

    /// The tile that contains a position at `zoom`.
    pub fn containing(position: BasicGeoposition, zoom: u8) -> Self {
        let (x, y) = project(position, f64::from(zoom));
        let last = Self::count(zoom) - 1;
        Self::new(
            zoom,
            ((x / TILE_SIZE).floor().max(0.0) as u32).min(last),
            ((y / TILE_SIZE).floor().max(0.0) as u32).min(last),
        )
    }

    /// The tile of the level above that covers this one.
    pub fn parent(self) -> Option<Self> {
        (self.zoom > 0).then(|| Self::new(self.zoom - 1, self.x / 2, self.y / 2))
    }
}

/// The tiles of zoom level `zoom` that cover a rectangle of the world at the same level
/// (`left`, `top`, `right`, `bottom` in pixels), in rows from the top; columns wrap around the
/// antimeridian and rows outside the world are left out. Each tile comes with the x offset, in
/// whole worlds, at which it is drawn.
pub fn visible_tiles(zoom: u8, left: f64, top: f64, right: f64, bottom: f64) -> Vec<(TileId, i64)> {
    let count = i64::from(TileId::count(zoom));
    let first_x = (left / TILE_SIZE).floor() as i64;
    let last_x = (right / TILE_SIZE).ceil() as i64 - 1;
    let first_y = ((top / TILE_SIZE).floor() as i64).max(0);
    let last_y = ((bottom / TILE_SIZE).ceil() as i64 - 1).min(count - 1);
    let mut tiles = Vec::new();
    if last_x < first_x || last_y < first_y || last_x - first_x > 4096 {
        return tiles;
    }
    for y in first_y..=last_y {
        for x in first_x..=last_x {
            let wrapped = x.rem_euclid(count);
            tiles.push((
                TileId::new(zoom, wrapped as u32, y as u32),
                x.div_euclid(count),
            ));
        }
    }
    tiles
}

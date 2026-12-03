//! The OpenStreetMap preset of a tile source, the user agent the map sends to tile servers, and
//! the loaders that combine sources: a fallback for when the network is not there, and tiles
//! bundled into the application.
//!
//! The map control stays free of any provider: these are presets an application opts into. The
//! tiles of openstreetmap.org come with its tile usage policy, which the HTTP loader of this crate
//! follows: it names itself with [`USER_AGENT`], asks only for the tiles the map shows (it never
//! prefetches), keeps a small number of connections at a modest rate, and the map keeps the
//! tiles in its cache.

use crate::geo::TileId;
use crate::tiles::{ITileLoader, TileResult, TileSource};
use std::io;
use std::rc::Rc;
use std::time::Duration;

/// The user agent of the map's requests: the map control and its version, and where the project
/// is. It names no user, machine or application.
pub const USER_AGENT: &str = concat!(
    "FerroUI-MapControl/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/wieslawsoltes/FerroUI)"
);

/// The attribution the tiles of OpenStreetMap require.
pub const OPEN_STREET_MAP_ATTRIBUTION: &str = "\u{a9} OpenStreetMap contributors";

/// The address of the standard tile layer of openstreetmap.org.
pub const OPEN_STREET_MAP_URL: &str = "https://tile.openstreetmap.org/{z}/{x}/{y}.png";

/// How long a tile of OpenStreetMap is kept on disk before it is asked for again: the policy asks
/// for a cache of at least seven days when the server does not say otherwise.
pub const OPEN_STREET_MAP_CACHE_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

impl TileSource {
    /// The standard tile layer of openstreetmap.org (zoom levels 0 to 19), with its attribution.
    ///
    /// The tiles are free to use within the tile usage policy of the OpenStreetMap Foundation:
    /// an application that shows many maps, or needs bulk downloads, should use a tile server of
    /// its own or a commercial provider with this crate's `TileSource::new`.
    pub fn open_street_map() -> Self {
        Self {
            url_template: OPEN_STREET_MAP_URL.to_owned(),
            subdomains: Vec::new(),
            min_zoom: 0,
            max_zoom: 19,
            attribution: OPEN_STREET_MAP_ATTRIBUTION.to_owned(),
        }
    }

    /// Whether the source is the tile layer of openstreetmap.org.
    pub fn is_open_street_map(&self) -> bool {
        self.url_template.contains("tile.openstreetmap.org")
    }
}

/// How a loader over the network treats a tile server: how many requests run at once, the least
/// time between two requests, how many tiles may wait, and how long a request may take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileRequestPolicy {
    /// The requests that run at once (two, which the OpenStreetMap policy allows).
    pub max_concurrent: usize,
    /// The least time between the starts of two requests.
    pub min_interval: Duration,
    /// The tiles that may wait; beyond them the oldest is dropped (the map asks again if it
    /// still shows it), so a fast pan does not build a backlog of tiles no longer shown.
    pub max_queued: usize,
    /// The longest a request may take.
    pub timeout: Duration,
    /// The largest tile accepted, in bytes.
    pub max_size: usize,
    /// After a failure to reach the server, how long the loader answers at once that the
    /// network is not there, instead of trying again for every tile.
    pub offline_backoff: Duration,
}

impl Default for TileRequestPolicy {
    fn default() -> Self {
        Self {
            max_concurrent: 2,
            min_interval: Duration::from_millis(50),
            max_queued: 256,
            timeout: Duration::from_secs(15),
            max_size: 1024 * 1024,
            offline_backoff: Duration::from_secs(30),
        }
    }
}

/// Loads a tile from `primary` and, when that fails, from `fallback`: the network first, and the
/// tiles bundled with the application when there is no network.
///
/// A tile the primary loader dropped (an error of kind `Interrupted`) is not asked of the
/// fallback: the map asks for it again when it still shows it.
#[derive(Clone)]
pub struct FallbackTileLoader {
    pub primary: Rc<dyn ITileLoader>,
    pub fallback: Rc<dyn ITileLoader>,
}

impl FallbackTileLoader {
    pub fn new(primary: Rc<dyn ITileLoader>, fallback: Rc<dyn ITileLoader>) -> Self {
        Self { primary, fallback }
    }
}

impl ITileLoader for FallbackTileLoader {
    fn load(&self, source: &TileSource, tile: TileId, done: Box<dyn FnOnce(TileResult)>) {
        let fallback = self.fallback.clone();
        let fallback_source = source.clone();
        self.primary.load(
            source,
            tile,
            Box::new(move |result| match result {
                Ok(bytes) => done(Ok(bytes)),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => done(Err(error)),
                Err(_) => fallback.load(&fallback_source, tile, done),
            }),
        );
    }
}

/// A tile built into the application: its level, column and row, and the bytes of its image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmbeddedTile {
    pub zoom: u8,
    pub x: u32,
    pub y: u32,
    pub bytes: &'static [u8],
}

/// A loader of tiles built into the application (`include_bytes!`), such as the first levels of
/// a map for when there is no network. A tile it does not have is an error of kind `NotFound`.
#[derive(Clone, Copy, Debug, Default)]
pub struct EmbeddedTileLoader {
    pub tiles: &'static [EmbeddedTile],
}

impl EmbeddedTileLoader {
    pub const fn new(tiles: &'static [EmbeddedTile]) -> Self {
        Self { tiles }
    }

    /// The bytes of a tile, if the table has it.
    pub fn get(&self, tile: TileId) -> Option<&'static [u8]> {
        self.tiles
            .iter()
            .find(|t| t.zoom == tile.zoom && t.x == tile.x && t.y == tile.y)
            .map(|t| t.bytes)
    }
}

impl ITileLoader for EmbeddedTileLoader {
    fn load(&self, _source: &TileSource, tile: TileId, done: Box<dyn FnOnce(TileResult)>) {
        done(
            self.get(tile)
                .map(<[u8]>::to_vec)
                .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound)),
        );
    }
}

/// The loader for [`TileSource::open_street_map`]: over HTTPS with the default policy (the
/// feature `http`, not in the browser), falling back to `offline` tiles bundled with the
/// application; without the feature, the bundled tiles only.
pub fn open_street_map_loader(offline: &'static [EmbeddedTile]) -> Rc<dyn ITileLoader> {
    let bundled: Rc<dyn ITileLoader> = Rc::new(EmbeddedTileLoader::new(offline));
    #[cfg(all(feature = "http", not(target_family = "wasm")))]
    {
        let online: Rc<dyn ITileLoader> = Rc::new(crate::http::HttpTileLoader::default());
        Rc::new(FallbackTileLoader::new(online, bundled))
    }
    #[cfg(not(all(feature = "http", not(target_family = "wasm"))))]
    {
        bundled
    }
}

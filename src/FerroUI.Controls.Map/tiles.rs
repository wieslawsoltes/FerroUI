//! Raster tile sources, the loading of their tiles and their cache in memory and on disk.
//!
//! No provider is built in: an application gives the URL template of its tiles and their
//! attribution, and a loader that fetches the bytes of a tile (its own HTTP client, a local
//! folder, the assets of the application). The map control asks for the tiles it shows and
//! draws each one when it arrives.

use crate::geo::TileId;
use ferroui_base::media::imaging::Bitmap;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::io;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

/// The source of the raster tiles of a map: the template of the address of a tile, its zoom
/// levels and its attribution.
///
/// The template names the tile with `{x}`, `{y}` and `{z}` (`{zoomlevel}` as WinUI's
/// `HttpMapTileDataSource` does), and a subdomain with `{s}`, which turns through
/// `subdomains`; `{quadkey}` is the quadkey of the tile.
#[derive(Clone, Debug, PartialEq)]
pub struct TileSource {
    pub url_template: String,
    pub subdomains: Vec<String>,
    pub min_zoom: u8,
    pub max_zoom: u8,
    /// The text the map shows for the source of its tiles (the provider's terms usually require
    /// it).
    pub attribution: String,
}

ferroui_base::styled_value!(shared TileSource);

impl TileSource {
    /// A source with the zoom levels 0 to 19 and no subdomains.
    pub fn new(url_template: impl Into<String>, attribution: impl Into<String>) -> Self {
        Self {
            url_template: url_template.into(),
            subdomains: Vec::new(),
            min_zoom: 0,
            max_zoom: 19,
            attribution: attribution.into(),
        }
    }

    /// The address of a tile.
    pub fn url(&self, tile: TileId) -> String {
        let mut url = self
            .url_template
            .replace("{x}", &tile.x.to_string())
            .replace("{y}", &tile.y.to_string())
            .replace("{z}", &tile.zoom.to_string())
            .replace("{zoomlevel}", &tile.zoom.to_string());
        if url.contains("{quadkey}") {
            url = url.replace("{quadkey}", &quadkey(tile));
        }
        if !self.subdomains.is_empty() {
            let index = (tile.x as usize + tile.y as usize) % self.subdomains.len();
            url = url.replace("{s}", &self.subdomains[index]);
        }
        url
    }
}

/// The quadkey of a tile: one digit a level, from the top.
pub fn quadkey(tile: TileId) -> String {
    (1..=tile.zoom)
        .rev()
        .map(|level| {
            let mask = 1u32 << (level - 1);
            let digit = u8::from(tile.x & mask != 0) + 2 * u8::from(tile.y & mask != 0);
            char::from(b'0' + digit)
        })
        .collect()
}

/// The answer of a loader for a tile.
pub type TileResult = io::Result<Vec<u8>>;

/// Fetches the bytes of tiles. `load` may answer at once or later, on the UI thread, by calling
/// `done`; a tile that does not exist is an error of kind `NotFound`.
pub trait ITileLoader {
    fn load(&self, source: &TileSource, tile: TileId, done: Box<dyn FnOnce(TileResult)>);
}

/// A loader of tiles stored in a folder as `<z>/<x>/<y>.<extension>`: an offline map, or tiles
/// an application downloaded itself.
#[derive(Clone, Debug)]
pub struct FolderTileLoader {
    pub root: PathBuf,
    pub extension: String,
}

impl ITileLoader for FolderTileLoader {
    fn load(&self, _source: &TileSource, tile: TileId, done: Box<dyn FnOnce(TileResult)>) {
        let path = self
            .root
            .join(tile.zoom.to_string())
            .join(tile.x.to_string())
            .join(format!("{}.{}", tile.y, self.extension));
        done(std::fs::read(path));
    }
}

/// A cache of the tiles in memory (the decoded bitmaps of the most recent `capacity` tiles) and,
/// with a folder, on disk (the bytes of every tile loaded, so a later run loads them from the
/// disk).
pub struct TileCache {
    capacity: usize,
    memory: RefCell<HashMap<(String, TileId), Rc<Bitmap>>>,
    order: RefCell<VecDeque<(String, TileId)>>,
    folder: Option<PathBuf>,
    max_age: Cell<Option<Duration>>,
}

impl fmt::Debug for TileCache {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TileCache")
            .field("capacity", &self.capacity)
            .field("len", &self.len())
            .field("folder", &self.folder)
            .field("max_age", &self.max_age.get())
            .finish()
    }
}

impl TileCache {
    /// A cache of `capacity` tiles in memory, and on disk in `folder`.
    pub fn new(capacity: usize, folder: Option<PathBuf>) -> Self {
        Self {
            capacity: capacity.max(1),
            memory: RefCell::new(HashMap::new()),
            order: RefCell::new(VecDeque::new()),
            folder,
            max_age: Cell::new(None),
        }
    }

    /// How long a tile on disk is used before it is loaded again (none: for ever). A provider's
    /// terms may set it: `OPEN_STREET_MAP_CACHE_AGE` for OpenStreetMap.
    pub fn max_age(&self) -> Option<Duration> {
        self.max_age.get()
    }
    pub fn set_max_age(&self, value: Option<Duration>) {
        self.max_age.set(value);
    }

    /// The number of tiles in memory.
    pub fn len(&self) -> usize {
        self.memory.borrow().len()
    }

    /// Whether no tile is in memory.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn key(source: &TileSource, tile: TileId) -> (String, TileId) {
        (source.url_template.clone(), tile)
    }

    /// The bitmap of a tile in memory; a hit makes it the most recent.
    pub fn get(&self, source: &TileSource, tile: TileId) -> Option<Rc<Bitmap>> {
        let key = Self::key(source, tile);
        let bitmap = self.memory.borrow().get(&key).cloned()?;
        let mut order = self.order.borrow_mut();
        if let Some(index) = order.iter().position(|k| *k == key) {
            order.remove(index);
        }
        order.push_back(key);
        Some(bitmap)
    }

    /// Keeps the bitmap of a tile in memory, removing the least recent tile beyond the capacity.
    pub fn insert(&self, source: &TileSource, tile: TileId, bitmap: Rc<Bitmap>) {
        let key = Self::key(source, tile);
        let mut memory = self.memory.borrow_mut();
        let mut order = self.order.borrow_mut();
        if memory.insert(key.clone(), bitmap).is_some() {
            if let Some(index) = order.iter().position(|k| *k == key) {
                order.remove(index);
            }
        }
        order.push_back(key);
        while order.len() > self.capacity {
            if let Some(oldest) = order.pop_front() {
                memory.remove(&oldest);
            }
        }
    }

    /// The file of a tile in the folder of the cache.
    pub fn disk_path(&self, source: &TileSource, tile: TileId) -> Option<PathBuf> {
        let folder = self.folder.as_ref()?;
        // The source is named by a hash of its template, so two sources do not share files.
        let hash = source
            .url_template
            .bytes()
            .fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
                (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
            });
        Some(
            folder
                .join(format!("{hash:016x}"))
                .join(tile.zoom.to_string())
                .join(tile.x.to_string())
                .join(format!("{}.tile", tile.y)),
        )
    }

    /// The bytes of a tile on disk, unless the file is older than the `max_age`.
    pub fn read_disk(&self, source: &TileSource, tile: TileId) -> Option<Vec<u8>> {
        let path = self.disk_path(source, tile)?;
        if let Some(max_age) = self.max_age.get() {
            let age = std::fs::metadata(&path).ok()?.modified().ok()?.elapsed().ok()?;
            if age > max_age {
                return None;
            }
        }
        std::fs::read(path).ok()
    }

    /// Writes the bytes of a tile to disk; a failure leaves the tile out of the disk cache.
    pub fn write_disk(&self, source: &TileSource, tile: TileId, bytes: &[u8]) {
        if let Some(path) = self.disk_path(source, tile) {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(path, bytes);
        }
    }
}

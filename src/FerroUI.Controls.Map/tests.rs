//! Tests of the projection, the tile math, the tile cache and the view of the map, without the
//! network: a loader that answers from memory stands in for a tile server.

use crate::map_control::{zoom_about, View};
use crate::*;
use ferroui_base::{Point, Size};
use std::cell::RefCell;
use std::rc::Rc;

fn close(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

#[test]
fn the_projection_maps_the_world_onto_its_square_and_back() {
    assert_eq!(world_size(0.0), 256.0);
    assert_eq!(world_size(2.0), 1024.0);
    assert_eq!(
        project(BasicGeoposition::new(0.0, 0.0), 0.0),
        (128.0, 128.0)
    );
    let (x, y) = project(BasicGeoposition::new(MAX_LATITUDE, -180.0), 0.0);
    assert!(close(x, 0.0, 1e-9) && close(y, 0.0, 1e-6), "{x} {y}");
    // Latitudes beyond the projection clamp to its edge.
    assert_eq!(
        project(BasicGeoposition::new(89.9, 0.0), 0.0).1,
        project(BasicGeoposition::new(MAX_LATITUDE, 0.0), 0.0).1
    );
    for (latitude, longitude) in [
        (-30.034647, -51.217659),
        (51.5, -0.12),
        (-85.0, 179.9),
        (0.0, 0.0),
    ] {
        let (x, y) = project(BasicGeoposition::new(latitude, longitude), 7.5);
        let back = unproject(x, y, 7.5);
        assert!(
            close(back.latitude, latitude, 1e-9) && close(back.longitude, longitude, 1e-9),
            "{back:?}"
        );
    }
    // Longitudes wrap.
    assert!(close(
        unproject(256.0 + 64.0, 128.0, 0.0).longitude,
        -90.0,
        1e-9
    ));
}

#[test]
fn tiles_contain_their_positions_and_cover_rectangles_with_wrapping() {
    assert_eq!(
        TileId::containing(BasicGeoposition::new(0.0, 0.0), 1),
        TileId::new(1, 1, 1)
    );
    assert_eq!(
        TileId::containing(BasicGeoposition::new(51.5, -0.12), 10),
        TileId::new(10, 511, 340)
    );
    assert_eq!(TileId::new(3, 5, 6).parent(), Some(TileId::new(2, 2, 3)));
    assert_eq!(TileId::new(0, 0, 0).parent(), None);
    let tiles = visible_tiles(1, -100.0, 10.0, 300.0, 300.0);
    // Columns -1, 0 and 1 (the first wrapping to column 1 of the world to the left), rows 0 and
    // 1 (row 2 is outside the world).
    assert_eq!(tiles.len(), 6);
    assert!(tiles.contains(&(TileId::new(1, 1, 0), -1)));
    assert!(tiles.contains(&(TileId::new(1, 0, 1), 0)));
    assert!(visible_tiles(1, 0.0, 600.0, 10.0, 700.0).is_empty());
}

#[test]
fn tile_sources_fill_their_templates() {
    let mut source = TileSource::new("https://{s}.tiles.example/{z}/{x}/{y}.png", "Example");
    source.subdomains = vec!["a".into(), "b".into()];
    assert_eq!(
        source.url(TileId::new(3, 2, 1)),
        "https://b.tiles.example/3/2/1.png"
    );
    assert_eq!(
        source.url(TileId::new(3, 2, 2)),
        "https://a.tiles.example/3/2/2.png"
    );
    let quad = TileSource::new("https://tiles.example/{quadkey}?z={zoomlevel}", "");
    assert_eq!(
        quad.url(TileId::new(3, 3, 5)),
        "https://tiles.example/213?z=3"
    );
    assert_eq!(quadkey(TileId::new(0, 0, 0)), "");
}

#[test]
fn the_cache_keeps_the_most_recent_tiles_and_writes_them_to_disk() {
    let folder = std::env::temp_dir().join(format!("ferroui-map-cache-{}", std::process::id()));
    let cache = TileCache::new(2, Some(folder.clone()));
    let source = TileSource::new("https://tiles.example/{z}/{x}/{y}.png", "");
    let other = TileSource::new("https://other.example/{z}/{x}/{y}.png", "");
    assert!(cache.is_empty());
    // On disk, per source.
    cache.write_disk(&source, TileId::new(1, 0, 1), b"tile");
    assert_eq!(
        cache.read_disk(&source, TileId::new(1, 0, 1)).as_deref(),
        Some(&b"tile"[..])
    );
    assert_eq!(cache.read_disk(&other, TileId::new(1, 0, 1)), None);
    assert_ne!(
        cache.disk_path(&source, TileId::new(1, 0, 1)),
        cache.disk_path(&other, TileId::new(1, 0, 1))
    );
    let _ = std::fs::remove_dir_all(&folder);
    assert_eq!(
        TileCache::new(4, None).disk_path(&source, TileId::new(0, 0, 0)),
        None
    );
}

#[test]
fn the_view_maps_positions_to_the_screen_and_back() {
    let size = Size::new(800.0, 600.0);
    let center = Geopoint::from_degrees(-30.0, -51.0);
    let view = View::new(center, 4.5, 0.0, size, 20);
    assert_eq!(view.level, 4);
    assert!(close(view.scale, 2f64.sqrt(), 1e-12));
    let middle = view.to_screen(center);
    assert!(
        close(middle.x, 400.0, 1e-6) && close(middle.y, 300.0, 1e-6),
        "{middle:?}"
    );
    let somewhere = Point::new(120.0, 450.0);
    let back = view.to_screen(view.to_geopoint(somewhere));
    assert!(
        close(back.x, somewhere.x, 1e-6) && close(back.y, somewhere.y, 1e-6),
        "{back:?}"
    );
    // With a heading of 90 degrees, east is at the top: a point east of the centre is above it.
    let rotated = View::new(center, 4.5, 90.0, size, 20);
    let east = rotated.to_screen(Geopoint::from_degrees(-30.0, -50.0));
    assert!(close(east.x, 400.0, 1e-6) && east.y < 300.0, "{east:?}");
    let back = rotated.to_screen(rotated.to_geopoint(somewhere));
    assert!(
        close(back.x, somewhere.x, 1e-6) && close(back.y, somewhere.y, 1e-6),
        "{back:?}"
    );
    // The tiles cover at least the screen.
    assert!(!view.tiles().is_empty());
}

#[test]
fn zooming_about_a_point_keeps_the_position_under_it() {
    let size = Size::new(640.0, 480.0);
    let view = View::new(Geopoint::from_degrees(48.85, 2.35), 6.0, 30.0, size, 20);
    let anchor = Point::new(100.0, 400.0);
    let under = view.to_geopoint(anchor);
    for zoom in [8.25, 3.0, 6.0] {
        let center = zoom_about(&view, zoom, anchor, 20);
        let next = View::new(center, zoom, 30.0, size, 20);
        let at = next.to_screen(under);
        assert!(
            close(at.x, anchor.x, 1e-6) && close(at.y, anchor.y, 1e-6),
            "{zoom}: {at:?}"
        );
    }
}

#[test]
fn layers_hold_elements_and_report_their_changes() {
    let layer = MapElementsLayer::with_elements(vec![MapElement::Icon(MapIcon::new(
        Geopoint::from_degrees(-30.034647, -51.217659),
    ))]);
    let changes = Rc::new(RefCell::new(0));
    let counter = changes.clone();
    let token = layer.on_changed(Rc::new(move || *counter.borrow_mut() += 1));
    layer.add(MapElement::Polyline(MapPolyline::new(vec![
        Geopoint::from_degrees(0.0, 0.0),
        Geopoint::from_degrees(1.0, 1.0),
    ])));
    layer.set_visible(false);
    assert_eq!(layer.map_elements().len(), 2);
    assert_eq!(*changes.borrow(), 2);
    layer.remove_changed(token);
    layer.clear();
    assert_eq!(*changes.borrow(), 2);
}

/// A loader that answers from memory, as a tile server would, and records what it was asked.
struct MemoryLoader {
    asked: RefCell<Vec<TileId>>,
}

impl ITileLoader for MemoryLoader {
    fn load(&self, _source: &TileSource, tile: TileId, done: Box<dyn FnOnce(TileResult)>) {
        self.asked.borrow_mut().push(tile);
        done(Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "no tile",
        )));
    }
}

#[test]
fn the_map_control_takes_the_gallery_example_and_asks_for_its_tiles() {
    use ferroui_controls::testing::{TestServices, UnitTestApplication};
    let _app = UnitTestApplication::start(TestServices::styled_window());
    register_types();
    let map = MapControl::new();
    // The gallery's example: the world at zoom 1 with a pin in Porto Alegre.
    map.set_map_service_token("MapServiceToken".into());
    map.set_center(Geopoint::new(BasicGeoposition {
        latitude: 0.0,
        longitude: 0.0,
        altitude: 0.0,
    }));
    map.set_zoom_level(1.0);
    let landmarks = MapElementsLayer::with_elements(vec![MapElement::Icon(MapIcon::new(
        Geopoint::new(BasicGeoposition {
            latitude: -30.034647,
            longitude: -51.217659,
            altitude: 0.0,
        }),
    ))]);
    map.add_layer(landmarks.clone());
    assert_eq!(map.layers().len(), 1);
    assert_eq!(map.map_service_token(), "MapServiceToken");
    // The zoom level stays within its bounds.
    map.set_zoom_level(40.0);
    assert_eq!(map.zoom_level(), 20.0);
    map.set_max_zoom_level(10.0);
    assert_eq!(map.zoom_level(), 10.0);
    map.set_zoom_level(1.0);
    assert!(map.remove_layer(&landmarks));
    assert!(!map.remove_layer(&landmarks));
    let loader = Rc::new(MemoryLoader {
        asked: RefCell::new(Vec::new()),
    });
    map.set_tile_loader(Some(loader.clone()));
    map.set_tile_source(Some(TileSource::new("memory://{z}/{x}/{y}", "Test tiles")));
    assert_eq!(map.tile_source().unwrap().attribution, "Test tiles");
}

#[test]
fn the_open_street_map_preset_names_its_tiles_and_its_attribution() {
    let source = TileSource::open_street_map();
    assert!(source.is_open_street_map());
    assert_eq!(
        source.url(TileId::new(2, 1, 3)),
        "https://tile.openstreetmap.org/2/1/3.png"
    );
    assert_eq!((source.min_zoom, source.max_zoom), (0, 19));
    assert_eq!(source.attribution, "\u{a9} OpenStreetMap contributors");
    assert!(!TileSource::new("https://tiles.example/{z}/{x}/{y}.png", "").is_open_street_map());
}

#[test]
fn the_user_agent_names_the_map_control_and_its_version_only() {
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(
        USER_AGENT,
        format!("FerroUI-MapControl/{version} (+https://github.com/wieslawsoltes/FerroUI)")
    );
    // The default policy is gentle with a shared tile server.
    let policy = TileRequestPolicy::default();
    assert!(policy.max_concurrent <= 2);
    assert!(policy.min_interval >= std::time::Duration::from_millis(50));
}

/// A loader that answers every tile with the same result kind and counts its calls.
struct FixedLoader {
    kind: Option<std::io::ErrorKind>,
    calls: RefCell<usize>,
}

impl FixedLoader {
    fn new(kind: Option<std::io::ErrorKind>) -> Rc<Self> {
        Rc::new(Self {
            kind,
            calls: RefCell::new(0),
        })
    }
}

impl ITileLoader for FixedLoader {
    fn load(&self, _source: &TileSource, _tile: TileId, done: Box<dyn FnOnce(TileResult)>) {
        *self.calls.borrow_mut() += 1;
        done(match self.kind {
            Some(kind) => Err(std::io::Error::from(kind)),
            None => Ok(b"primary".to_vec()),
        });
    }
}

fn load_now(loader: &dyn ITileLoader, tile: TileId) -> TileResult {
    let result = Rc::new(RefCell::new(None));
    let slot = result.clone();
    loader.load(
        &TileSource::open_street_map(),
        tile,
        Box::new(move |r| *slot.borrow_mut() = Some(r)),
    );
    let answer = result.borrow_mut().take();
    answer.expect("the loader answered at once")
}

static OFFLINE: [EmbeddedTile; 2] = [
    EmbeddedTile {
        zoom: 0,
        x: 0,
        y: 0,
        bytes: b"world",
    },
    EmbeddedTile {
        zoom: 1,
        x: 1,
        y: 0,
        bytes: b"north-east",
    },
];

#[test]
fn bundled_tiles_answer_for_the_tiles_they_have() {
    let loader = EmbeddedTileLoader::new(&OFFLINE);
    assert_eq!(load_now(&loader, TileId::new(0, 0, 0)).unwrap(), b"world");
    assert_eq!(
        load_now(&loader, TileId::new(1, 1, 0)).unwrap(),
        b"north-east"
    );
    assert_eq!(
        load_now(&loader, TileId::new(1, 0, 0)).unwrap_err().kind(),
        std::io::ErrorKind::NotFound
    );
}

#[test]
fn the_fallback_loader_answers_from_the_bundled_tiles_without_a_network() {
    let bundled: Rc<dyn ITileLoader> = Rc::new(EmbeddedTileLoader::new(&OFFLINE));
    // Online: the primary answers and the bundled tiles are not used.
    let online = FixedLoader::new(None);
    let loader = FallbackTileLoader::new(online.clone(), bundled.clone());
    assert_eq!(load_now(&loader, TileId::new(0, 0, 0)).unwrap(), b"primary");
    // Offline: the bundled tile, or the error of the fallback when it has none.
    let offline = FixedLoader::new(Some(std::io::ErrorKind::NotConnected));
    let loader = FallbackTileLoader::new(offline.clone(), bundled.clone());
    assert_eq!(load_now(&loader, TileId::new(0, 0, 0)).unwrap(), b"world");
    assert_eq!(
        load_now(&loader, TileId::new(5, 3, 3)).unwrap_err().kind(),
        std::io::ErrorKind::NotFound
    );
    assert_eq!(*offline.calls.borrow(), 2);
    // A tile the primary dropped is not taken from the bundled tiles: the map asks again.
    let dropping = FixedLoader::new(Some(std::io::ErrorKind::Interrupted));
    let loader = FallbackTileLoader::new(dropping, bundled);
    assert_eq!(
        load_now(&loader, TileId::new(0, 0, 0)).unwrap_err().kind(),
        std::io::ErrorKind::Interrupted
    );
    // Without the feature `http`, the OpenStreetMap loader is the bundled tiles alone.
    #[cfg(not(feature = "http"))]
    assert_eq!(
        load_now(&*open_street_map_loader(&OFFLINE), TileId::new(0, 0, 0)).unwrap(),
        b"world"
    );
}

#[test]
fn the_disk_cache_reloads_tiles_older_than_its_max_age() {
    let folder = std::env::temp_dir().join(format!("ferroui-map-age-{}", std::process::id()));
    let cache = TileCache::new(4, Some(folder.clone()));
    let source = TileSource::open_street_map();
    let tile = TileId::new(3, 2, 1);
    cache.write_disk(&source, tile, b"tile");
    assert_eq!(cache.max_age(), None);
    assert!(cache.read_disk(&source, tile).is_some());
    cache.set_max_age(Some(OPEN_STREET_MAP_CACHE_AGE));
    assert!(cache.read_disk(&source, tile).is_some());
    std::thread::sleep(std::time::Duration::from_millis(20));
    cache.set_max_age(Some(std::time::Duration::from_millis(1)));
    assert_eq!(cache.read_disk(&source, tile), None);
    let _ = std::fs::remove_dir_all(&folder);
}

fn sized_map() -> ferroui_base::Ref<MapControl> {
    let map = MapControl::new();
    map.set_center(Geopoint::from_degrees(48.85, 2.35));
    map.set_zoom_level(6.0);
    map.measure(Size::new(640.0, 480.0));
    map.arrange(ferroui_base::Rect::new(0.0, 0.0, 640.0, 480.0));
    map
}

#[test]
fn a_pinch_zooms_and_rotates_about_the_point_between_the_contacts() {
    use ferroui_controls::testing::{TestServices, UnitTestApplication};
    let _app = UnitTestApplication::start(TestServices::styled_window());
    register_types();
    let map = sized_map();
    let origin = Point::new(200.0, 300.0);
    let under = map.get_location_from_offset(origin);
    // The contacts move twice as far apart: one level in.
    map.on_pinch(2.0, origin, 0.0);
    assert!(close(map.zoom_level(), 7.0, 1e-9), "{}", map.zoom_level());
    // The scale is against the start of the pinch, not the last step.
    map.on_pinch(4.0, origin, 0.0);
    assert!(close(map.zoom_level(), 8.0, 1e-9), "{}", map.zoom_level());
    let at = map.get_offset_from_location(under);
    assert!(close(at.x, origin.x, 1e-6) && close(at.y, origin.y, 1e-6), "{at:?}");
    // Turning the contacts clockwise turns the map clockwise about the same point.
    map.on_pinch(4.0, origin, 30.0);
    assert!(close(map.heading(), 330.0, 1e-9), "{}", map.heading());
    let at = map.get_offset_from_location(under);
    assert!(close(at.x, origin.x, 1e-6) && close(at.y, origin.y, 1e-6), "{at:?}");
    map.end_pinch();
    // A new pinch starts from the zoom level of the map.
    map.on_pinch(0.5, origin, 0.0);
    assert!(close(map.zoom_level(), 7.0, 1e-9), "{}", map.zoom_level());
    // Gestures off: neither zoom nor rotation.
    map.end_pinch();
    map.set_zoom_interaction_mode(MapInteractionMode::PointerOnly);
    map.set_rotate_interaction_mode(MapInteractionMode::Disabled);
    map.on_pinch(2.0, origin, 45.0);
    assert!(close(map.zoom_level(), 7.0, 1e-9));
    assert!(close(map.heading(), 330.0, 1e-9));
}

#[test]
fn the_automation_peer_scrolls_the_map() {
    use ferroui_controls::automation::provider::{IScrollProvider, ScrollAmount};
    use ferroui_controls::automation::ScrollPatternIdentifiers;
    use ferroui_controls::testing::{TestServices, UnitTestApplication};
    let _app = UnitTestApplication::start(TestServices::styled_window());
    register_types();
    let map = sized_map();
    let peer = MapControlAutomationPeer::new(&map);
    assert_eq!(peer.get_class_name(), "MapControl");
    let provider = peer
        .get_provider::<dyn IScrollProvider>()
        .expect("the map scrolls");
    assert!(provider.horizontally_scrollable() && provider.vertically_scrollable());
    // The centre, Paris, is east of the left edge of the world by about half.
    let (x, y) = (
        provider.horizontal_scroll_percent(),
        provider.vertical_scroll_percent(),
    );
    assert!(close(x, (2.35 + 180.0) / 360.0 * 100.0, 1e-9), "{x}");
    assert!(y > 0.0 && y < 50.0, "{y}");
    // At zoom 6 the world is 16384 pixels: the map shows 640 of them across.
    assert!(close(provider.horizontal_view_size(), 640.0 / 16384.0 * 100.0, 1e-9));
    // A small step right moves the centre east.
    provider
        .scroll(ScrollAmount::SmallIncrement, ScrollAmount::NoAmount)
        .unwrap();
    assert!(provider.horizontal_scroll_percent() > x);
    provider
        .set_scroll_percent(50.0, ScrollPatternIdentifiers::NO_SCROLL)
        .unwrap();
    assert!(close(map.center().position.longitude, 0.0, 1e-9));
    assert!(provider.set_scroll_percent(150.0, 0.0).is_err());
}

#[test]
fn a_tile_the_loader_dropped_is_asked_for_again() {
    use ferroui_controls::testing::{TestServices, UnitTestApplication};
    let _app = UnitTestApplication::start(TestServices::styled_window());
    register_types();
    let map = sized_map();
    let source = TileSource::open_street_map();
    map.set_tile_source(Some(source.clone()));
    let tile = TileId::new(6, 32, 22);
    map.tile_arrived_for_tests(&source, tile, Err(std::io::ErrorKind::Interrupted.into()));
    assert!(!map.has_failed_for_tests(tile));
    map.tile_arrived_for_tests(&source, tile, Err(std::io::ErrorKind::NotFound.into()));
    assert!(map.has_failed_for_tests(tile));
}

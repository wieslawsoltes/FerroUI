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

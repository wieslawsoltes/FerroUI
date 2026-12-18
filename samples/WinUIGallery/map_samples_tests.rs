//! The MapControl page: the source example on the native MapControl of `ferroui-controls-map`,
//! with the tiles of OpenStreetMap and the bundled fallback. No tile is fetched: the tests do not
//! draw the map, and the map asks for tiles only when it draws.

use crate::{examples, map_samples, tests::start};
use ferroui_base::Ref;
use ferroui_controls::{Control, ToggleSwitch};
use ferroui_controls_map::{EmbeddedTileLoader, MapControl, MapElement, TileId, TileSource};
use std::rc::Rc;

fn page() -> Ref<Control> {
    examples::create(examples::find("MapControl").unwrap()).unwrap()
}

#[test]
fn map_control_page_shows_the_world_with_a_pin_in_porto_alegre() {
    let _application = start();
    let root = page();
    let map = root.get_control::<MapControl>("map1");
    assert_eq!(map.map_service_token(), "MapServiceToken");
    assert_eq!(map.height(), 600.0);
    let center = map.center().position;
    assert_eq!((center.latitude, center.longitude), (0.0, 0.0));
    assert_eq!(map.zoom_level(), 1.0);
    let layers = map.layers();
    assert_eq!(layers.len(), 1);
    let elements = layers[0].map_elements();
    let [MapElement::Icon(icon)] = elements.as_slice() else {
        panic!("one pin: {elements:?}");
    };
    assert_eq!(icon.location.position.latitude, -30.034647);
    assert_eq!(icon.location.position.longitude, -51.217659);
    // The tiles of OpenStreetMap with their attribution, cached for the time its policy asks.
    let source = map.tile_source().unwrap();
    assert_eq!(source, TileSource::open_street_map());
    assert_eq!(source.attribution, "\u{a9} OpenStreetMap contributors");
    assert_eq!(
        map.tile_cache().max_age(),
        Some(ferroui_controls_map::OPEN_STREET_MAP_CACHE_AGE)
    );
    assert!(map.tile_loader().is_some());
}

#[test]
fn map_control_page_switches_between_online_and_bundled_tiles() {
    let _application = start();
    let root = page();
    let map = root.get_control::<MapControl>("map1");
    let toggle = root.get_control::<ToggleSwitch>("MapOnlineToggle");
    assert_eq!(toggle.is_checked(), Some(true));
    assert!(toggle.is_enabled());
    let online = map.tile_loader().unwrap();
    toggle.set_is_checked(Some(false));
    let offline = map.tile_loader().unwrap();
    assert!(!Rc::ptr_eq(&online, &offline));
    toggle.set_is_checked(Some(true));
    assert!(!Rc::ptr_eq(&offline, &map.tile_loader().unwrap()));
    // A host without the network (the capture of the gallery): the bundled tiles, switch off.
    map_samples::set_online_maps(false);
    let root = page();
    let toggle = root.get_control::<ToggleSwitch>("MapOnlineToggle");
    assert_eq!(toggle.is_checked(), Some(false));
    assert!(!toggle.is_enabled());
    map_samples::set_online_maps(true);
}

#[test]
fn the_bundled_tiles_are_the_png_tiles_of_open_street_map_for_zoom_levels_0_to_2() {
    let tiles = crate::map_tiles::OFFLINE_TILES;
    assert_eq!(tiles.len(), 21);
    let loader = EmbeddedTileLoader::new(tiles);
    for zoom in 0..=2u8 {
        for x in 0..1u32 << zoom {
            for y in 0..1u32 << zoom {
                let bytes = loader.get(TileId::new(zoom, x, y)).unwrap();
                assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "{zoom}/{x}/{y}");
            }
        }
    }
    assert!(loader.get(TileId::new(3, 0, 0)).is_none());
}

//! The code behind of WinUI Gallery's `MapControlPage.xaml.cs` (14061eea; see NOTICE.md) in Rust,
//! on the native MapControl of `ferroui-controls-map`: the world at zoom level 1 and a layer with
//! a pin in Porto Alegre.
//!
//! WinUI's map service has no counterpart; the page opts into the tiles of OpenStreetMap
//! (`TileSource::open_street_map`), loaded over HTTPS with the map control's user agent and the
//! usage policy of its tile servers, kept on disk for seven days, and falling back to the tiles
//! bundled with the gallery (`map_tiles.rs`) when there is no network. The switch on the page
//! turns the online tiles off; the capture of the gallery turns them off for every page
//! ([`set_online_maps`]).

use ferroui_base::Ref;
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::{Control, ToggleSwitch};
use ferroui_controls_map::{
    open_street_map_loader, BasicGeoposition, EmbeddedTileLoader, Geopoint, ITileLoader, MapControl,
    MapElement, MapElementsLayer, MapIcon, TileCache, TileSource, OPEN_STREET_MAP_CACHE_AGE,
};
use std::cell::Cell;
use std::rc::Rc;

ferroui_base::ferro_thread_local! {
    static ONLINE_MAPS: Cell<bool> = const { Cell::new(true) };
}

/// Whether the map pages may load tiles over the network (on by default). A host that must not
/// reach the network, such as the capture of the gallery, turns it off.
pub fn set_online_maps(enabled: bool) {
    ONLINE_MAPS.with(|online| online.set(enabled));
}

/// Whether the map pages may load tiles over the network.
pub fn online_maps() -> bool {
    ONLINE_MAPS.with(Cell::get)
}

pub(crate) fn wire(page_id: &str, root: &Ref<Control>) {
    if page_id == "MapControl" {
        wire_pin_map(root);
    }
}

/// The cache of the map tiles of the gallery: in memory, and on disk for the time the tile usage
/// policy of OpenStreetMap asks for.
fn tile_cache() -> Rc<TileCache> {
    #[cfg(not(target_family = "wasm"))]
    let folder = Some(std::env::temp_dir().join("ferroui-winui-gallery-map-tiles"));
    #[cfg(target_family = "wasm")]
    let folder = None;
    let cache = Rc::new(TileCache::new(256, folder));
    cache.set_max_age(Some(OPEN_STREET_MAP_CACHE_AGE));
    cache
}

/// The loader of the page: OpenStreetMap with the bundled tiles as the fallback, or the bundled
/// tiles alone.
pub(crate) fn tile_loader(online: bool) -> Rc<dyn ITileLoader> {
    if online {
        open_street_map_loader(crate::map_tiles::OFFLINE_TILES)
    } else {
        Rc::new(EmbeddedTileLoader::new(crate::map_tiles::OFFLINE_TILES))
    }
}

fn wire_pin_map(root: &Ref<Control>) {
    let Some(map) = root
        .find_control::<Control>("map1")
        .and_then(|control| control.cast::<MapControl>())
    else {
        return;
    };
    // The constructor of the page: the centre and the zoom level.
    let center_position = BasicGeoposition {
        latitude: 0.0,
        longitude: 0.0,
        altitude: 0.0,
    };
    map.set_center(Geopoint::new(center_position));
    map.set_zoom_level(1.0);
    // A layer with the pin.
    let position = BasicGeoposition {
        latitude: -30.034647,
        longitude: -51.217659,
        altitude: 0.0,
    };
    let icon = MapIcon::new(Geopoint::new(position));
    let landmarks = MapElementsLayer::with_elements(vec![MapElement::Icon(icon)]);
    map.add_layer(landmarks);
    // The tiles.
    map.set_tile_cache(tile_cache());
    let online = online_maps();
    map.set_tile_loader(Some(tile_loader(online)));
    map.set_tile_source(Some(TileSource::open_street_map()));
    let Some(toggle) = root
        .find_control::<Control>("MapOnlineToggle")
        .and_then(|control| control.cast::<ToggleSwitch>())
    else {
        return;
    };
    toggle.set_is_checked(Some(online));
    toggle.set_is_enabled(online_maps());
    let weak_toggle = toggle.downgrade();
    let weak_map = map.downgrade();
    toggle.property_changed(move |change| {
        if change.property() != ToggleButton::is_checked_property().as_property() {
            return;
        }
        if let (Some(toggle), Some(map)) = (weak_toggle.upgrade(), weak_map.upgrade()) {
            let online = toggle.is_checked() == Some(true) && online_maps();
            map.set_tile_loader(Some(tile_loader(online)));
        }
    }).detach();
}

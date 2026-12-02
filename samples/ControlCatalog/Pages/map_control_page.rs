//! Not from upstream: the page of the MapControl of `ferroui-controls-map` (#556), the class of
//! `Pages/MapControlPage.xaml`: the world with a pin in Porto Alegre, sliders bound to the zoom
//! level and the heading, and a button that resets the view.
//!
//! The catalog makes no network requests: the map shows the tiles of OpenStreetMap for zoom levels
//! 0 to 2 bundled with the samples (`Media/MapTiles`, fetched once by
//! `scripts/maps/fetch-offline-tiles.py`; map data © OpenStreetMap contributors, ODbL, the tiles
//! CC BY-SA 2.0, see `Media/MapTiles/ATTRIBUTION.md`), and the map draws their attribution.

use crate::markup::{content_page_class, xaml_class};
use ferroui_base::{ferro_class_info, instantiate, Ref};
use ferroui_controls::{Button, ContentPage};
use ferroui_controls_map::{
    EmbeddedTile, EmbeddedTileLoader, Geopoint, MapControl, MapElement, MapElementsLayer, MapIcon,
    TileSource,
};
use std::rc::Rc;

/// The table of the bundled tiles, each from `include_bytes!`.
macro_rules! offline_tiles {
    ($(($z:literal, $x:literal, $y:literal)),* $(,)?) => {
        &[$(EmbeddedTile {
            zoom: $z,
            x: $x,
            y: $y,
            bytes: include_bytes!(concat!("../Media/MapTiles/", $z, "/", $x, "/", $y, ".png")),
        }),*]
    };
}

/// The tiles of OpenStreetMap for zoom levels 0 to 2 (21 tiles, 77,863 bytes).
#[rustfmt::skip]
static OFFLINE_TILES: &[EmbeddedTile] = offline_tiles![
    (0, 0, 0),
    (1, 0, 0), (1, 0, 1), (1, 1, 0), (1, 1, 1),
    (2, 0, 0), (2, 0, 1), (2, 0, 2), (2, 0, 3),
    (2, 1, 0), (2, 1, 1), (2, 1, 2), (2, 1, 3),
    (2, 2, 0), (2, 2, 1), (2, 2, 2), (2, 2, 3),
    (2, 3, 0), (2, 3, 1), (2, 3, 2), (2, 3, 3),
];

#[repr(C)]
pub struct MapControlPage {
    base: ContentPage,
}

content_page_class!(MapControlPage);
ferro_class_info!(MapControlPage { new: MapControlPage::new });
xaml_class!(MapControlPage, "/Pages/MapControlPage.xaml");

impl MapControlPage {
    pub fn construct() -> Self {
        Self { base: ContentPage::construct() }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate(Self::construct());
        this.initialize_component();
        let map = this.find_control::<MapControl>("Map").expect("MapControlPage Map");
        map.set_tile_loader(Some(Rc::new(EmbeddedTileLoader::new(OFFLINE_TILES))));
        map.set_tile_source(Some(TileSource::open_street_map()));
        let pin = MapIcon::new(Geopoint::from_degrees(-30.034647, -51.217659));
        map.add_layer(MapElementsLayer::with_elements(vec![MapElement::Icon(pin)]));
        let weak = map.downgrade();
        this.find_control::<Button>("ResetMap")
            .expect("MapControlPage ResetMap")
            .click(move |_, _| {
                if let Some(map) = weak.upgrade() {
                    map.set_heading(0.0);
                    map.set_center(Geopoint::from_degrees(0.0, 0.0));
                    map.set_zoom_level(1.0);
                }
            });
        this
    }
}

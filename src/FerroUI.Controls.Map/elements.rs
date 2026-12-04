//! The map elements of WinUI's `MapControl` (`MapIcon`, `MapPolyline`, `MapPolygon`) and their
//! layers (`MapElementsLayer`). A change of an element or of a layer redraws the maps that show
//! it.

use crate::geo::Geopoint;
use ferroui_base::media::Color;
use ferroui_base::utilities::HandlerList;
use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

/// An element drawn on a map.
#[derive(Clone, Debug, PartialEq)]
pub enum MapElement {
    Icon(MapIcon),
    Polyline(MapPolyline),
    Polygon(MapPolygon),
}

/// A pin at a location, with an optional title under it.
#[derive(Clone, Debug, PartialEq)]
pub struct MapIcon {
    pub location: Geopoint,
    pub title: Option<String>,
    /// The point of the pin that is at the location, as fractions of its width and height
    /// (`NormalizedAnchorPoint`; the bottom middle by default).
    pub normalized_anchor_point: (f64, f64),
    pub visible: bool,
}

impl MapIcon {
    pub fn new(location: Geopoint) -> Self {
        Self {
            location,
            title: None,
            normalized_anchor_point: (0.5, 1.0),
            visible: true,
        }
    }
}

/// A line through positions.
#[derive(Clone, Debug, PartialEq)]
pub struct MapPolyline {
    pub path: Vec<Geopoint>,
    pub stroke_color: Color,
    pub stroke_thickness: f64,
    pub stroke_dashed: bool,
    pub visible: bool,
}

impl MapPolyline {
    pub fn new(path: Vec<Geopoint>) -> Self {
        Self {
            path,
            stroke_color: Color::from_rgb(0, 120, 215),
            stroke_thickness: 3.0,
            stroke_dashed: false,
            visible: true,
        }
    }
}

/// An area bounded by one or more rings of positions (the first the outline, the others holes).
#[derive(Clone, Debug, PartialEq)]
pub struct MapPolygon {
    pub paths: Vec<Vec<Geopoint>>,
    pub fill_color: Color,
    pub stroke_color: Color,
    pub stroke_thickness: f64,
    pub visible: bool,
}

impl MapPolygon {
    pub fn new(paths: Vec<Vec<Geopoint>>) -> Self {
        Self {
            paths,
            fill_color: Color::from_argb(96, 0, 120, 215),
            stroke_color: Color::from_rgb(0, 120, 215),
            stroke_thickness: 2.0,
            visible: true,
        }
    }
}

/// A layer of map elements (WinUI's `MapElementsLayer`). Elements draw in the order of the
/// list, later above earlier.
pub struct MapElementsLayer {
    elements: RefCell<Vec<MapElement>>,
    visible: std::cell::Cell<bool>,
    z_index: std::cell::Cell<i32>,
    changed: HandlerList<dyn Fn()>,
}

impl fmt::Debug for MapElementsLayer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MapElementsLayer")
            .field("elements", &self.elements.borrow().len())
            .finish()
    }
}

impl PartialEq for MapElementsLayer {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl MapElementsLayer {
    pub fn new() -> Rc<Self> {
        Rc::new(Self {
            elements: RefCell::new(Vec::new()),
            visible: std::cell::Cell::new(true),
            z_index: std::cell::Cell::new(0),
            changed: HandlerList::new(),
        })
    }

    /// A layer of `elements` (`MapElements`).
    pub fn with_elements(elements: Vec<MapElement>) -> Rc<Self> {
        let layer = Self::new();
        *layer.elements.borrow_mut() = elements;
        layer
    }

    /// The elements of the layer.
    pub fn map_elements(&self) -> Vec<MapElement> {
        self.elements.borrow().clone()
    }

    /// Replaces the elements of the layer.
    pub fn set_map_elements(&self, elements: Vec<MapElement>) {
        *self.elements.borrow_mut() = elements;
        self.raise_changed();
    }

    /// Adds an element above the others.
    pub fn add(&self, element: MapElement) {
        self.elements.borrow_mut().push(element);
        self.raise_changed();
    }

    /// Removes every element.
    pub fn clear(&self) {
        self.elements.borrow_mut().clear();
        self.raise_changed();
    }

    pub fn visible(&self) -> bool {
        self.visible.get()
    }
    pub fn set_visible(&self, value: bool) {
        self.visible.set(value);
        self.raise_changed();
    }
    /// The order of the layer among the layers of a map: higher draws above.
    pub fn z_index(&self) -> i32 {
        self.z_index.get()
    }
    pub fn set_z_index(&self, value: i32) {
        self.z_index.set(value);
        self.raise_changed();
    }

    pub(crate) fn on_changed(&self, handler: Rc<dyn Fn()>) -> u64 {
        self.changed.add(handler)
    }

    pub(crate) fn remove_changed(&self, token: u64) {
        self.changed.remove(token);
    }

    fn raise_changed(&self) {
        for (_, handler) in self.changed.snapshot().iter() {
            handler();
        }
    }
}

//! WinUI's `MapControl`: raster tiles of a configurable source under map elements, with pan,
//! zoom and rotate input from the pointer, the wheel and the keyboard.
//!
//! The tiles are bitmaps drawn as textures and the elements geometry, through the drawing
//! context: the GPU path of every backend. A tile is decoded once and kept in the cache; a tile
//! that has not arrived yet is drawn from a loaded tile of a lower zoom level, scaled up. Two
//! touch contacts zoom and rotate the map about the point between them.

use crate::elements::{MapElement, MapElementsLayer};
use crate::geo::{project, unproject, visible_tiles, world_size, Geopoint, TileId, TILE_SIZE};
use crate::tiles::{ITileLoader, TileCache, TileSource};
use ferroui_base::input::gesture_recognizers::PinchGestureRecognizer;
use ferroui_base::input::{
    InputElement, InputElementImpl, InputElementImplExt, Key, KeyEventArgs, KeyModifiers,
    PointerEventArgs, PointerPressedEventArgs, PointerReleasedEventArgs, PointerWheelEventArgs,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::imaging::Bitmap;
use ferroui_base::media::immutable::{ImmutablePen, ImmutableSolidColorBrush};
use ferroui_base::media::{
    Color, DrawingContext, FlowDirection, FormattedText, IBrush, IImage, IPen, PenLineCap,
    PenLineJoin, StreamGeometry, Typeface,
};
use ferroui_base::platform::IGeometryContext;
use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use ferroui_base::utilities::Locale;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_markup_enum, ferro_properties, ferro_property,
    instantiate, FerroObjectImpl, FerroObjectImplExt, FerroProperty, FerroPropertyChangedEventArgs,
    Matrix, Point, Rect, Ref, Size, StyledElementImpl, StyledProperty, StyledPropertyOptions,
    Visual, VisualImpl,
};
use ferroui_controls::automation::peers::AutomationPeer;
use ferroui_controls::{Control, ControlImpl};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

/// Which input changes the view of a map (WinUI's `MapInteractionMode`). FerroUI's map has no
/// on-screen controls, so the modes that name controls only allow the input they name besides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MapInteractionMode {
    #[default]
    Auto,
    Disabled,
    GestureOnly,
    PointerAndKeyboard,
    ControlOnly,
    GestureAndControl,
    PointerKeyboardAndControl,
    PointerOnly,
}

ferro_markup_enum!(MapInteractionMode {
    Auto,
    Disabled,
    GestureOnly,
    PointerAndKeyboard,
    ControlOnly,
    GestureAndControl,
    PointerKeyboardAndControl,
    PointerOnly,
}, { namespace: "FerroUI.Controls" });

impl MapInteractionMode {
    fn allows_pointer(self) -> bool {
        !matches!(self, Self::Disabled | Self::ControlOnly)
    }

    fn allows_gesture(self) -> bool {
        matches!(self, Self::Auto | Self::GestureOnly | Self::GestureAndControl)
    }

    fn allows_keyboard(self) -> bool {
        matches!(
            self,
            Self::Auto | Self::PointerAndKeyboard | Self::PointerKeyboardAndControl
        )
    }
}

/// The view of a map: where the screen is in the world of the tile level it draws.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct View {
    /// The tile level drawn.
    pub level: u8,
    /// The scale of that level on the screen (from 1 up to 2).
    pub scale: f64,
    /// The centre of the screen in the world of the level, in pixels.
    pub center: (f64, f64),
    pub heading_radians: f64,
    pub size: Size,
}

impl View {
    pub(crate) fn new(
        center: Geopoint,
        zoom: f64,
        heading: f64,
        size: Size,
        max_level: u8,
    ) -> Self {
        let level = zoom.floor().clamp(0.0, f64::from(max_level)) as u8;
        let scale = (zoom - f64::from(level)).exp2();
        Self {
            level,
            scale,
            center: project(center.position, f64::from(level)),
            heading_radians: heading.to_radians(),
            size,
        }
    }

    /// The transform from the world of the level to the screen.
    pub(crate) fn world_to_screen(&self) -> Matrix {
        Matrix::create_translation(-self.center.0, -self.center.1)
            * Matrix::create_scale(self.scale, self.scale)
            * Matrix::create_rotation(-self.heading_radians)
            * Matrix::create_translation(self.size.width / 2.0, self.size.height / 2.0)
    }

    pub(crate) fn to_screen(&self, point: Geopoint) -> Point {
        let (x, y) = project(point.position, f64::from(self.level));
        // The copy of the point nearest the centre, across the antimeridian.
        let size = world_size(f64::from(self.level));
        let x = x + ((self.center.0 - x) / size).round() * size;
        self.world_to_screen().transform(Point::new(x, y))
    }

    pub(crate) fn to_world(&self, screen: Point) -> (f64, f64) {
        let dx = screen.x - self.size.width / 2.0;
        let dy = screen.y - self.size.height / 2.0;
        let (sin, cos) = self.heading_radians.sin_cos();
        // The inverse rotation of the screen offset, then the scale.
        let (wx, wy) = (dx * cos - dy * sin, dx * sin + dy * cos);
        (
            self.center.0 + wx / self.scale,
            self.center.1 + wy / self.scale,
        )
    }

    pub(crate) fn to_geopoint(&self, screen: Point) -> Geopoint {
        let (x, y) = self.to_world(screen);
        Geopoint::new(unproject(x, y, f64::from(self.level)))
    }

    /// The tiles that cover the screen, with the whole-world offset of each.
    pub(crate) fn tiles(&self) -> Vec<(TileId, i64)> {
        let radius = (self.size.width.hypot(self.size.height) / 2.0) / self.scale;
        visible_tiles(
            self.level,
            self.center.0 - radius,
            self.center.1 - radius,
            self.center.0 + radius,
            self.center.1 + radius,
        )
    }
}

/// The centre of the map after zooming from `view` to `zoom` about the screen point `anchor`, so
/// that the position under it stays under it.
pub(crate) fn zoom_about(view: &View, zoom: f64, anchor: Point, max_level: u8) -> Geopoint {
    let position = view.to_geopoint(anchor);
    let mut next = View::new(
        Geopoint::new(unproject(
            view.center.0,
            view.center.1,
            f64::from(view.level),
        )),
        zoom,
        view.heading_radians.to_degrees(),
        view.size,
        max_level,
    );
    let (px, py) = project(position.position, f64::from(next.level));
    let dx = anchor.x - view.size.width / 2.0;
    let dy = anchor.y - view.size.height / 2.0;
    let (sin, cos) = view.heading_radians.sin_cos();
    let (wx, wy) = (dx * cos - dy * sin, dx * sin + dy * cos);
    next.center = (px - wx / next.scale, py - wy / next.scale);
    Geopoint::new(unproject(
        next.center.0,
        next.center.1,
        f64::from(next.level),
    ))
}

/// The velocity of a pan that keeps moving after the pointer is released, in pixels a
/// millisecond, and its decay a frame of 16 ms.
const INERTIA_DECAY: f64 = 0.9;
const INERTIA_MIN_SPEED: f64 = 0.02;

/// Displays a map of raster tiles with map elements (WinUI's `MapControl`).
///
/// No tile provider is built in: an application sets the `TileSource` and a tile loader
/// ([`MapControl::set_tile_loader`]). The `MapServiceToken` of WinUI has no meaning here and is
/// kept as given.
#[repr(C)]
pub struct MapControl {
    base: Control,
    layers: RefCell<Vec<(Rc<MapElementsLayer>, u64)>>,
    loader: RefCell<Option<Rc<dyn ITileLoader>>>,
    cache: RefCell<Rc<TileCache>>,
    pending: RefCell<HashSet<TileId>>,
    failed: RefCell<HashSet<TileId>>,
    drag: Cell<Option<(Point, f64)>>,
    velocity: Cell<(f64, f64)>,
    inertia: RefCell<Option<Rc<DispatcherTimer>>>,
    /// The zoom level at the start of a pinch.
    pinch_start: Cell<Option<f64>>,
}

ferro_class!(MapControl: Control);
ferroui_base::ferro_class_info!(MapControl {
    new: MapControl::new
});
ferro_impl_classes!(MapControl: StyledElementImpl, InteractiveImpl, LayoutableImpl);

#[ferroui_base::ferro_override]
impl ControlImpl for MapControl {
    fn on_create_automation_peer(this: &Self) -> Ref<AutomationPeer> {
        crate::automation::MapControlAutomationPeer::new(this).upcast()
    }
}

ferro_properties! { impl MapControl {
    ferro_property!(
        /// Defines the `Center` property: the position at the centre of the map.
        pub fn center_property() -> StyledProperty<Geopoint> {
            FerroProperty::register::<MapControl, _>("Center", Geopoint::from_degrees(0.0, 0.0))
        }
    );
    ferro_property!(
        /// Defines the `ZoomLevel` property: 1 shows the whole world in 512 pixels; each level
        /// doubles the scale.
        pub fn zoom_level_property() -> StyledProperty<f64> {
            FerroProperty::register_with::<MapControl, _>(
                "ZoomLevel",
                StyledPropertyOptions::new(1.0_f64).coerce(|object, value: f64| {
                    let map = object.downcast_ref::<MapControl>();
                    let (min, max) = map.map_or((0.0, 22.0), |m| (m.min_zoom_level(), m.max_zoom_level()));
                    if value.is_finite() { value.clamp(min, max.max(min)) } else { min }
                }),
            )
        }
    );
    ferro_property!(
        /// Defines the `MinZoomLevel` property.
        pub fn min_zoom_level_property() -> StyledProperty<f64> {
            FerroProperty::register::<MapControl, _>("MinZoomLevel", 1.0)
        }
    );
    ferro_property!(
        /// Defines the `MaxZoomLevel` property.
        pub fn max_zoom_level_property() -> StyledProperty<f64> {
            FerroProperty::register::<MapControl, _>("MaxZoomLevel", 20.0)
        }
    );
    ferro_property!(
        /// Defines the `Heading` property: the direction at the top of the map, in degrees
        /// clockwise from north.
        pub fn heading_property() -> StyledProperty<f64> {
            FerroProperty::register::<MapControl, _>("Heading", 0.0)
        }
    );
    ferro_property!(
        /// Defines the `PanInteractionMode` property.
        pub fn pan_interaction_mode_property() -> StyledProperty<MapInteractionMode> {
            FerroProperty::register::<MapControl, _>("PanInteractionMode", MapInteractionMode::Auto)
        }
    );
    ferro_property!(
        /// Defines the `ZoomInteractionMode` property.
        pub fn zoom_interaction_mode_property() -> StyledProperty<MapInteractionMode> {
            FerroProperty::register::<MapControl, _>("ZoomInteractionMode", MapInteractionMode::Auto)
        }
    );
    ferro_property!(
        /// Defines the `RotateInteractionMode` property.
        pub fn rotate_interaction_mode_property() -> StyledProperty<MapInteractionMode> {
            FerroProperty::register::<MapControl, _>("RotateInteractionMode", MapInteractionMode::Auto)
        }
    );
    ferro_property!(
        /// Defines the `MapServiceToken` property (WinUI's key of its map service; kept, unused).
        pub fn map_service_token_property() -> StyledProperty<String> {
            FerroProperty::register::<MapControl, _>("MapServiceToken", String::new())
        }
    );
    ferro_property!(
        /// Defines the `TileSource` property: where the raster tiles come from.
        pub fn tile_source_property() -> StyledProperty<Option<TileSource>> {
            FerroProperty::register::<MapControl, _>("TileSource", None)
        }
    );
} }

#[ferroui_base::ferro_override]
impl FerroObjectImpl for MapControl {
    fn constructed(this: &Self) {
        Self::parent_constructed(this);
        // Two touch contacts zoom (their distance) and rotate (their angle) the map.
        this.gesture_recognizers().add(PinchGestureRecognizer::new());
        this.add_handler(InputElement::pinch_event(), |sender, e| {
            if let Some(this) = sender.downcast_ref::<MapControl>() {
                this.on_pinch(e.scale(), e.scale_origin(), e.angle_delta());
                e.set_handled(true);
            }
        });
        this.add_handler(InputElement::pinch_ended_event(), |sender, _| {
            if let Some(this) = sender.downcast_ref::<MapControl>() {
                this.end_pinch();
            }
        });
    }

    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        let property = change.property();
        if property == Self::tile_source_property().as_property() {
            this.pending.borrow_mut().clear();
            this.failed.borrow_mut().clear();
        }
        if property == Self::min_zoom_level_property().as_property()
            || property == Self::max_zoom_level_property().as_property()
        {
            this.coerce_value(Self::zoom_level_property().as_property());
        }
        if property == Self::center_property().as_property()
            || property == Self::zoom_level_property().as_property()
            || property == Self::heading_property().as_property()
            || property == Self::tile_source_property().as_property()
        {
            this.invalidate_visual();
        }
    }
}

#[ferroui_base::ferro_override]
impl VisualImpl for MapControl {
    fn render(this: &Self, context: &mut DrawingContext) {
        let size = this.bounds().size();
        if size.width <= 0.0 || size.height <= 0.0 {
            return;
        }
        let background: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Color::from_rgb(
            0xEE, 0xEC, 0xE8,
        )));
        context.fill_rectangle(&background, Rect::from_size(size), 0.0);
        let view = this.view(size);
        if let Some(source) = this.tile_source() {
            this.draw_tiles(context, &view, &source);
        }
        this.draw_elements(context, &view);
        if let Some(source) = this.tile_source().filter(|s| !s.attribution.is_empty()) {
            draw_attribution(context, size, &source.attribution);
        }
    }
}

#[ferroui_base::ferro_override]
impl InputElementImpl for MapControl {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        Self::parent_on_pointer_pressed(this, e);
        let point = e.get_current_point(Some(this));
        if !point.properties.is_left_button_pressed || !this.pan_interaction_mode().allows_pointer()
        {
            return;
        }
        this.stop_inertia();
        this.drag.set(Some((point.position, Self::now())));
        this.velocity.set((0.0, 0.0));
        this.focus();
        e.set_handled(true);
    }

    fn on_pointer_moved(this: &Self, e: &PointerEventArgs) {
        Self::parent_on_pointer_moved(this, e);
        let Some((last, time)) = this.drag.get() else {
            return;
        };
        let position = e.get_position(Some(this));
        let now = Self::now();
        let (dx, dy) = (position.x - last.x, position.y - last.y);
        this.pan_by(dx, dy);
        let dt = (now - time).max(1.0);
        this.velocity.set((dx / dt, dy / dt));
        this.drag.set(Some((position, now)));
        e.set_handled(true);
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        Self::parent_on_pointer_released(this, e);
        if this.drag.take().is_some() {
            e.set_handled(true);
            let (vx, vy) = this.velocity.get();
            if vx.hypot(vy) > INERTIA_MIN_SPEED {
                this.start_inertia();
            }
        }
    }

    fn on_pointer_wheel_changed(this: &Self, e: &PointerWheelEventArgs) {
        Self::parent_on_pointer_wheel_changed(this, e);
        if !this.zoom_interaction_mode().allows_pointer() {
            return;
        }
        let delta = e.delta().y;
        if delta != 0.0 {
            let anchor = e.get_position(Some(this));
            this.zoom_to_about(this.zoom_level() + delta * 0.5, anchor);
            e.set_handled(true);
        }
    }

    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        Self::parent_on_key_down(this, e);
        if e.handled() {
            return;
        }
        let center = Point::new(this.bounds().width / 2.0, this.bounds().height / 2.0);
        let rotate = e.key_modifiers.contains(KeyModifiers::CONTROL);
        let handled = match e.key {
            Key::Left if rotate && this.rotate_interaction_mode().allows_keyboard() => {
                this.set_heading((this.heading() - 15.0).rem_euclid(360.0));
                true
            }
            Key::Right if rotate && this.rotate_interaction_mode().allows_keyboard() => {
                this.set_heading((this.heading() + 15.0).rem_euclid(360.0));
                true
            }
            Key::Left | Key::Right | Key::Up | Key::Down
                if this.pan_interaction_mode().allows_keyboard() =>
            {
                let step = 64.0;
                let (dx, dy) = match e.key {
                    Key::Left => (step, 0.0),
                    Key::Right => (-step, 0.0),
                    Key::Up => (0.0, step),
                    _ => (0.0, -step),
                };
                this.pan_by(dx, dy);
                true
            }
            Key::Add | Key::OemPlus if this.zoom_interaction_mode().allows_keyboard() => {
                this.zoom_to_about(this.zoom_level() + 1.0, center);
                true
            }
            Key::Subtract | Key::OemMinus if this.zoom_interaction_mode().allows_keyboard() => {
                this.zoom_to_about(this.zoom_level() - 1.0, center);
                true
            }
            _ => false,
        };
        if handled {
            e.set_handled(true);
        }
    }
}

fn draw_attribution(context: &mut DrawingContext<'_>, size: Size, text: &str) {
    let foreground: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Color::from_rgb(
        0x33, 0x33, 0x33,
    )));
    let formatted = FormattedText::new(
        text,
        Locale::UNKNOWN,
        FlowDirection::LeftToRight,
        Typeface::default(),
        11.0,
        Some(foreground),
    );
    let (width, height) = (formatted.width() + 8.0, formatted.height() + 4.0);
    let box_rect = Rect::new(
        (size.width - width).max(0.0),
        (size.height - height).max(0.0),
        width.min(size.width),
        height,
    );
    let background: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Color::from_argb(
        200, 255, 255, 255,
    )));
    context.fill_rectangle(&background, box_rect, 0.0);
    context.draw_text(&formatted, Point::new(box_rect.x + 4.0, box_rect.y + 2.0));
}

impl MapControl {
    fn static_constructor() {
        InputElement::focusable_property().override_default_value::<MapControl>(true);
        Visual::clip_to_bounds_property().override_default_value::<MapControl>(true);
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            layers: RefCell::new(Vec::new()),
            loader: RefCell::new(None),
            cache: RefCell::new(Rc::new(TileCache::new(256, None))),
            pending: RefCell::new(HashSet::new()),
            failed: RefCell::new(HashSet::new()),
            drag: Cell::new(None),
            velocity: Cell::new((0.0, 0.0)),
            inertia: RefCell::new(None),
            pinch_start: Cell::new(None),
        }
    }

    /// Creates a map of the whole world, without tiles.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    fn now() -> f64 {
        Dispatcher::ui_thread().now() as f64
    }

    pub fn center(&self) -> Geopoint {
        self.get_value(Self::center_property())
    }
    pub fn set_center(&self, value: Geopoint) {
        self.set_value(Self::center_property(), value);
    }
    pub fn zoom_level(&self) -> f64 {
        self.get_value(Self::zoom_level_property())
    }
    pub fn set_zoom_level(&self, value: f64) {
        self.set_value(Self::zoom_level_property(), value);
    }
    pub fn min_zoom_level(&self) -> f64 {
        self.get_value(Self::min_zoom_level_property())
    }
    pub fn set_min_zoom_level(&self, value: f64) {
        self.set_value(Self::min_zoom_level_property(), value);
    }
    pub fn max_zoom_level(&self) -> f64 {
        self.get_value(Self::max_zoom_level_property())
    }
    pub fn set_max_zoom_level(&self, value: f64) {
        self.set_value(Self::max_zoom_level_property(), value);
    }
    pub fn heading(&self) -> f64 {
        self.get_value(Self::heading_property())
    }
    pub fn set_heading(&self, value: f64) {
        self.set_value(Self::heading_property(), value);
    }
    pub fn pan_interaction_mode(&self) -> MapInteractionMode {
        self.get_value(Self::pan_interaction_mode_property())
    }
    pub fn set_pan_interaction_mode(&self, value: MapInteractionMode) {
        self.set_value(Self::pan_interaction_mode_property(), value);
    }
    pub fn zoom_interaction_mode(&self) -> MapInteractionMode {
        self.get_value(Self::zoom_interaction_mode_property())
    }
    pub fn set_zoom_interaction_mode(&self, value: MapInteractionMode) {
        self.set_value(Self::zoom_interaction_mode_property(), value);
    }
    pub fn rotate_interaction_mode(&self) -> MapInteractionMode {
        self.get_value(Self::rotate_interaction_mode_property())
    }
    pub fn set_rotate_interaction_mode(&self, value: MapInteractionMode) {
        self.set_value(Self::rotate_interaction_mode_property(), value);
    }
    pub fn map_service_token(&self) -> String {
        self.get_value(Self::map_service_token_property())
    }
    pub fn set_map_service_token(&self, value: String) {
        self.set_value(Self::map_service_token_property(), value);
    }
    pub fn tile_source(&self) -> Option<TileSource> {
        self.get_value(Self::tile_source_property())
    }
    pub fn set_tile_source(&self, value: Option<TileSource>) {
        self.set_value(Self::tile_source_property(), value);
    }

    /// The loader of the tiles of the `TileSource`.
    pub fn tile_loader(&self) -> Option<Rc<dyn ITileLoader>> {
        self.loader.borrow().clone()
    }
    pub fn set_tile_loader(&self, loader: Option<Rc<dyn ITileLoader>>) {
        *self.loader.borrow_mut() = loader;
        self.failed.borrow_mut().clear();
        self.invalidate_visual();
    }

    /// The cache of the tiles (256 tiles in memory and none on disk by default); maps can share
    /// one.
    pub fn tile_cache(&self) -> Rc<TileCache> {
        self.cache.borrow().clone()
    }
    pub fn set_tile_cache(&self, cache: Rc<TileCache>) {
        *self.cache.borrow_mut() = cache;
        self.invalidate_visual();
    }

    /// The layers of map elements (`Layers`), bottom first.
    pub fn layers(&self) -> Vec<Rc<MapElementsLayer>> {
        self.layers
            .borrow()
            .iter()
            .map(|(layer, _)| layer.clone())
            .collect()
    }

    /// Adds a layer above the others (`Layers.Add`).
    pub fn add_layer(&self, layer: Rc<MapElementsLayer>) {
        let weak = self.to_ref().downgrade();
        let token = layer.on_changed(Rc::new(move || {
            if let Some(this) = weak.upgrade() {
                this.invalidate_visual();
            }
        }));
        self.layers.borrow_mut().push((layer, token));
        self.invalidate_visual();
    }

    /// Removes a layer (`Layers.Remove`); returns whether the map had it.
    pub fn remove_layer(&self, layer: &Rc<MapElementsLayer>) -> bool {
        let removed = {
            let mut layers = self.layers.borrow_mut();
            let index = layers.iter().position(|(l, _)| Rc::ptr_eq(l, layer));
            index.map(|i| layers.remove(i))
        };
        if let Some((layer, token)) = &removed {
            layer.remove_changed(*token);
            self.invalidate_visual();
        }
        removed.is_some()
    }

    fn max_level(&self) -> u8 {
        self.tile_source().map_or(22, |s| s.max_zoom.min(22))
    }

    pub(crate) fn view(&self, size: Size) -> View {
        View::new(
            self.center(),
            self.zoom_level(),
            self.heading(),
            size,
            self.max_level(),
        )
    }

    /// The position at a point of the map (`GetLocationFromOffset`).
    pub fn get_location_from_offset(&self, offset: Point) -> Geopoint {
        self.view(self.bounds().size()).to_geopoint(offset)
    }

    /// The point of the map at a position (`GetOffsetFromLocation`).
    pub fn get_offset_from_location(&self, location: Geopoint) -> Point {
        self.view(self.bounds().size()).to_screen(location)
    }

    /// Moves the view by a screen offset: the map follows the pointer.
    pub fn pan_by(&self, dx: f64, dy: f64) {
        let size = self.bounds().size();
        let view = self.view(size);
        let center = Point::new(size.width / 2.0 - dx, size.height / 2.0 - dy);
        self.set_center(view.to_geopoint(center));
    }

    /// Zooms to `zoom` keeping the position under the screen point `anchor` in place.
    pub fn zoom_to_about(&self, zoom: f64, anchor: Point) {
        let zoom = zoom.clamp(
            self.min_zoom_level(),
            self.max_zoom_level().max(self.min_zoom_level()),
        );
        let view = self.view(self.bounds().size());
        let center = zoom_about(&view, zoom, anchor, self.max_level());
        self.set_center(center);
        self.set_zoom_level(zoom);
    }

    /// Rotates the map by `degrees` clockwise on the screen, keeping the position under the screen
    /// point `anchor` in place.
    pub fn rotate_about(&self, degrees: f64, anchor: Point) {
        if degrees == 0.0 || !degrees.is_finite() {
            return;
        }
        let position = self.get_location_from_offset(anchor);
        // The map turns clockwise when the direction at its top turns counterclockwise.
        self.set_heading((self.heading() - degrees).rem_euclid(360.0));
        let moved = self.get_offset_from_location(position);
        self.pan_by(anchor.x - moved.x, anchor.y - moved.y);
    }

    /// A step of a pinch: `scale` is the distance of the contacts against their distance at the
    /// start, `origin` the point between them at the start, and `angle_delta` how far their line
    /// turned clockwise since the last step.
    pub(crate) fn on_pinch(&self, scale: f64, origin: Point, angle_delta: f64) {
        self.stop_inertia();
        self.drag.set(None);
        let start = match self.pinch_start.get() {
            Some(start) => start,
            None => {
                let start = self.zoom_level();
                self.pinch_start.set(Some(start));
                start
            }
        };
        if self.zoom_interaction_mode().allows_gesture() && scale > 0.0 && scale.is_finite() {
            self.zoom_to_about(start + scale.log2(), origin);
        }
        if self.rotate_interaction_mode().allows_gesture() {
            self.rotate_about(angle_delta, origin);
        }
    }

    /// Ends a pinch (the contacts were lifted).
    pub(crate) fn end_pinch(&self) {
        self.pinch_start.set(None);
    }

    fn start_inertia(&self) {
        self.stop_inertia();
        let weak = self.to_ref().downgrade();
        let timer = DispatcherTimer::with_callback(
            Duration::from_millis(16),
            DispatcherPriority::RENDER,
            move |timer| {
                let Some(this) = weak.upgrade() else {
                    timer.stop();
                    return;
                };
                let (vx, vy) = this.velocity.get();
                if vx.hypot(vy) < INERTIA_MIN_SPEED {
                    timer.stop();
                    return;
                }
                this.pan_by(vx * 16.0, vy * 16.0);
                this.velocity.set((vx * INERTIA_DECAY, vy * INERTIA_DECAY));
            },
        );
        timer.start();
        *self.inertia.borrow_mut() = Some(timer);
    }

    fn stop_inertia(&self) {
        if let Some(timer) = self.inertia.borrow_mut().take() {
            timer.stop();
        }
    }

    fn draw_tiles(&self, context: &mut DrawingContext<'_>, view: &View, source: &TileSource) {
        let cache = self.tile_cache();
        let level = view
            .level
            .clamp(source.min_zoom, source.max_zoom.max(source.min_zoom));
        let view = View { level, ..*view };
        let transform = context.push_transform(view.world_to_screen());
        let world = world_size(f64::from(level));
        let mut missing = Vec::new();
        for (tile, wrap) in view.tiles() {
            let destination = Rect::new(
                f64::from(tile.x) * TILE_SIZE + wrap as f64 * world,
                f64::from(tile.y) * TILE_SIZE,
                TILE_SIZE,
                TILE_SIZE,
            );
            match cache.get(source, tile) {
                Some(bitmap) => draw_bitmap(context, &bitmap, None, destination),
                None => {
                    missing.push(tile);
                    // A loaded tile of a lower level, scaled up, until this one arrives.
                    let mut ancestor = tile;
                    for _ in 0..4 {
                        let Some(parent) = ancestor.parent() else {
                            break;
                        };
                        if let Some(bitmap) = cache.get(source, parent) {
                            let depth = tile.zoom - parent.zoom;
                            let span = TILE_SIZE / f64::from(1u32 << depth);
                            let part = Rect::new(
                                f64::from(tile.x - (parent.x << depth)) * span,
                                f64::from(tile.y - (parent.y << depth)) * span,
                                span,
                                span,
                            );
                            draw_bitmap(context, &bitmap, Some(part), destination);
                            break;
                        }
                        ancestor = parent;
                    }
                }
            }
        }
        context.pop(transform);
        if !missing.is_empty() {
            self.request_tiles(source, missing);
        }
    }

    /// Asks for the tiles not in memory: from the disk cache, else from the loader. Posted, so a
    /// loader that answers at once does not change the cache while the map draws.
    fn request_tiles(&self, source: &TileSource, tiles: Vec<TileId>) {
        let Some(loader) = self.loader.borrow().clone() else {
            return;
        };
        let tiles: Vec<TileId> = {
            let mut pending = self.pending.borrow_mut();
            let failed = self.failed.borrow();
            tiles
                .into_iter()
                .filter(|t| !failed.contains(t) && pending.insert(*t))
                .collect()
        };
        if tiles.is_empty() {
            return;
        }
        let weak = self.to_ref().downgrade();
        let source = source.clone();
        Dispatcher::ui_thread().post_local(
            move || {
                let Some(this) = weak.upgrade() else { return };
                let cache = this.tile_cache();
                for tile in tiles {
                    if let Some(bytes) = cache.read_disk(&source, tile) {
                        this.tile_arrived(&source, tile, Ok(bytes), false);
                        continue;
                    }
                    let weak = this.to_ref().downgrade();
                    let arrived_source = source.clone();
                    loader.load(
                        &source,
                        tile,
                        Box::new(move |result| {
                            if let Some(this) = weak.upgrade() {
                                this.tile_arrived(&arrived_source, tile, result, true);
                            }
                        }),
                    );
                }
            },
            DispatcherPriority::BACKGROUND,
        );
    }

    fn tile_arrived(
        &self,
        source: &TileSource,
        tile: TileId,
        result: std::io::Result<Vec<u8>>,
        store: bool,
    ) {
        self.pending.borrow_mut().remove(&tile);
        if self.tile_source().as_ref() != Some(source) {
            return;
        }
        let bitmap = result.and_then(|bytes| {
            let bitmap = Bitmap::from_stream(&mut std::io::Cursor::new(bytes.as_slice()))?;
            if store {
                self.tile_cache().write_disk(source, tile, &bytes);
            }
            Ok(bitmap)
        });
        match bitmap {
            Ok(bitmap) => {
                self.tile_cache().insert(source, tile, Rc::new(bitmap));
                self.invalidate_visual();
            }
            // A tile the loader dropped is asked for again while the map shows it.
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => {
                self.failed.borrow_mut().insert(tile);
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn tile_arrived_for_tests(
        &self,
        source: &TileSource,
        tile: TileId,
        result: std::io::Result<Vec<u8>>,
    ) {
        self.tile_arrived(source, tile, result, false);
    }

    #[cfg(test)]
    pub(crate) fn has_failed_for_tests(&self, tile: TileId) -> bool {
        self.failed.borrow().contains(&tile)
    }

    fn draw_elements(&self, context: &mut DrawingContext<'_>, view: &View) {
        let mut layers = self.layers();
        layers.sort_by_key(|layer| layer.z_index());
        for layer in layers.iter().filter(|l| l.visible()) {
            for element in layer.map_elements() {
                draw_element(context, view, &element);
            }
        }
    }
}

fn draw_bitmap(
    context: &mut DrawingContext<'_>,
    bitmap: &Bitmap,
    part: Option<Rect>,
    destination: Rect,
) {
    let size = bitmap.size();
    let source = match part {
        // The part is in tile pixels; the bitmap may be larger (a high resolution tile).
        Some(part) => Rect::new(
            part.x * size.width / TILE_SIZE,
            part.y * size.height / TILE_SIZE,
            part.width * size.width / TILE_SIZE,
            part.height * size.height / TILE_SIZE,
        ),
        None => Rect::from_size(size),
    };
    bitmap.draw(context, source, destination);
}

fn pen(color: Color, thickness: f64, dashed: bool) -> Rc<dyn IPen> {
    let brush = Rc::new(ImmutableSolidColorBrush::new(color));
    let dashes = dashed.then(|| {
        Rc::new(ferroui_base::media::immutable::ImmutableDashStyle::new(
            Some(&[2.0, 2.0]),
            0.0,
        ))
    });
    Rc::new(ImmutablePen::new(
        Some(brush),
        thickness,
        dashes,
        PenLineCap::Round,
        PenLineJoin::Round,
        10.0,
    ))
}

fn draw_element(context: &mut DrawingContext<'_>, view: &View, element: &MapElement) {
    match element {
        MapElement::Polyline(line) if line.visible && line.path.len() >= 2 => {
            let geometry = StreamGeometry::new();
            {
                let mut g = geometry.open();
                g.begin_figure(view.to_screen(line.path[0]), false);
                for point in &line.path[1..] {
                    g.line_to(view.to_screen(*point), true);
                }
                g.end_figure(false);
            }
            context.draw_geometry(
                None,
                Some(&pen(
                    line.stroke_color,
                    line.stroke_thickness,
                    line.stroke_dashed,
                )),
                &geometry.upcast(),
            );
        }
        MapElement::Polygon(polygon) if polygon.visible => {
            let geometry = StreamGeometry::new();
            {
                let mut g = geometry.open();
                g.set_fill_rule(ferroui_base::media::FillRule::EvenOdd);
                for ring in polygon.paths.iter().filter(|r| r.len() >= 3) {
                    g.begin_figure(view.to_screen(ring[0]), true);
                    for point in &ring[1..] {
                        g.line_to(view.to_screen(*point), true);
                    }
                    g.end_figure(true);
                }
            }
            let fill: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(polygon.fill_color));
            context.draw_geometry(
                Some(&fill),
                Some(&pen(polygon.stroke_color, polygon.stroke_thickness, false)),
                &geometry.upcast(),
            );
        }
        MapElement::Icon(icon) if icon.visible => {
            let at = view.to_screen(icon.location);
            // A pin of 22 by 30 pixels whose point is at the anchor.
            let (width, height) = (22.0, 30.0);
            let left = at.x - width * icon.normalized_anchor_point.0;
            let top = at.y - height * icon.normalized_anchor_point.1;
            let geometry = StreamGeometry::new();
            {
                let mut g = geometry.open();
                let (cx, cy, r) = (left + width / 2.0, top + width / 2.0, width / 2.0);
                g.begin_figure(Point::new(cx, top + height), true);
                g.line_to(Point::new(cx - r * 0.8, cy + r * 0.6), true);
                g.cubic_bezier_to(
                    Point::new(cx - r * 1.4, cy - r * 0.2),
                    Point::new(cx - r * 0.6, cy - r * 1.1),
                    Point::new(cx, cy - r),
                    true,
                );
                g.cubic_bezier_to(
                    Point::new(cx + r * 0.6, cy - r * 1.1),
                    Point::new(cx + r * 1.4, cy - r * 0.2),
                    Point::new(cx + r * 0.8, cy + r * 0.6),
                    true,
                );
                g.end_figure(true);
            }
            let fill: Rc<dyn IBrush> =
                Rc::new(ImmutableSolidColorBrush::new(Color::from_rgb(0, 120, 215)));
            context.draw_geometry(
                Some(&fill),
                Some(&pen(Color::from_rgb(255, 255, 255), 1.5, false)),
                &geometry.upcast(),
            );
            let dot: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Color::from_rgb(
                255, 255, 255,
            )));
            context.draw_ellipse(
                Some(&dot),
                None,
                Rect::new(left + width / 2.0 - 4.0, top + width / 2.0 - 4.0, 8.0, 8.0),
            );
            if let Some(title) = icon.title.as_deref().filter(|t| !t.is_empty()) {
                let brush: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(
                    Color::from_rgb(0x20, 0x20, 0x20),
                ));
                let text = FormattedText::new(
                    title,
                    Locale::UNKNOWN,
                    FlowDirection::LeftToRight,
                    Typeface::default(),
                    12.0,
                    Some(brush),
                );
                context.draw_text(
                    &text,
                    Point::new(at.x - text.width() / 2.0, top + height + 2.0),
                );
            }
        }
        _ => {}
    }
}

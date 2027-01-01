use crate::media::{FillRule, Geometry, GeometryImpl, Points};
use crate::platform::{self, IGeometryImpl};
use crate::reactive::Subscription;
use crate::{
    ferro_class, ferro_property, instantiate, DirectProperty, FerroObjectImpl, FerroProperty,
    Point, Ref, StyledProperty,
};
use std::cell::{Cell, RefCell};
use std::sync::Arc;

/// Represents the geometry of a polyline or polygon.
#[repr(C)]
pub struct PolylineGeometry {
    base: Geometry,
    points: RefCell<Option<Points>>,
    points_observer: RefCell<Option<Subscription>>,
    fill_rule: Cell<FillRule>,
}

ferro_class!(PolylineGeometry: Geometry);
crate::ferro_class_info!(PolylineGeometry { new: PolylineGeometry::new });

crate::ferro_impl_classes!(PolylineGeometry: FerroObjectImpl);

#[crate::ferro_override]
impl GeometryImpl for PolylineGeometry {
    fn clone_geometry(this: &Self) -> Ref<Geometry> {
        let result = PolylineGeometry::with_points_and_fill_rule(this.points().iter(), this.is_filled(), this.fill_rule());
        result.set_transform(this.transform());
        result.upcast()
    }

    fn create_defining_geometry(this: &Self) -> Option<Arc<dyn IGeometryImpl>> {
        let factory = platform::render_interface();
        let mut builder = factory.create_stream_geometry_builder(None);

        builder.set_fill_rule(this.fill_rule());
        // The points as they are now, read once: the figure is given to the backend as one run
        // of lines (section 9.95).
        let points = this.points().list().snapshot();
        let is_filled = this.is_filled();
        if let Some((first, rest)) = points.split_first() {
            builder.begin_figure(*first, is_filled);
            builder.lines_to(rest, true);
            builder.end_figure(is_filled);
        }

        let geometry = builder.to_geometry();
        builder.dispose();
        Some(geometry)
    }
}

crate::ferro_properties! { impl PolylineGeometry {
    ferro_property!(pub fn points_property() -> DirectProperty<PolylineGeometry, Option<Points>> {
        FerroProperty::register_direct::<PolylineGeometry, _>(
            "Points",
            |g| g.points.borrow().clone(),
            Some(|g, f| {
                g.set_and_raise(PolylineGeometry::points_property(), &g.points, f);
            }),
            None,
        )
    });

    ferro_property!(pub fn is_filled_property() -> StyledProperty<bool> {
        FerroProperty::register::<PolylineGeometry, _>("IsFilled", false)
    });
} }

impl PolylineGeometry {
    fn static_constructor() {
        Geometry::affects_geometry(&[Self::is_filled_property().as_property()]);
        Self::points_property().changed().add_class_handler::<PolylineGeometry>(|s, e| {
            s.on_points_changed(e.get_new_value::<Option<Points>>())
        }).detach();
    }

    /// Creates the class data.
    pub fn construct() -> Self {
        Self::construct_with(Points::new(), FillRule::EvenOdd)
    }

    fn construct_with(points: Points, fill_rule: FillRule) -> Self {
        Self {
            base: Geometry::construct(),
            points: RefCell::new(Some(points)),
            points_observer: RefCell::new(None),
            fill_rule: Cell::new(fill_rule),
        }
    }

    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }

    /// Creates a polyline geometry with a copy of the given points.
    pub fn with_points(points: impl IntoIterator<Item = Point>, is_filled: bool) -> Ref<Self> {
        Self::with_points_and_fill_rule(points, is_filled, FillRule::EvenOdd)
    }

    /// Creates a polyline geometry with a copy of the given points and the
    /// given fill rule.
    pub fn with_points_and_fill_rule(
        points: impl IntoIterator<Item = Point>,
        is_filled: bool,
        fill_rule: FillRule,
    ) -> Ref<Self> {
        let result = instantiate(Self::construct_with(Points::from_items(points), fill_rule));
        result.set_is_filled(is_filled);
        result
    }

    /// Creates a polyline geometry of a collection of points, which it follows: what a shape
    /// makes of its own points, without a copy of them that it would let go at once.
    pub fn of_points(points: Points, is_filled: bool, fill_rule: FillRule) -> Ref<Self> {
        let result = instantiate(Self::construct_with(points.clone(), fill_rule));
        result.on_points_changed(Some(points));
        result.set_is_filled(is_filled);
        result
    }

    /// The figure's points. Panics if the property has been cleared.
    pub fn points(&self) -> Points {
        self.points.borrow().clone().expect("Points is not set")
    }

    pub fn set_points(&self, value: Points) {
        self.set_and_raise(Self::points_property(), &self.points, Some(value));
    }

    /// Whether the geometry is filled.
    pub fn is_filled(&self) -> bool {
        self.get_value(Self::is_filled_property())
    }

    pub fn set_is_filled(&self, value: bool) {
        self.set_value(Self::is_filled_property(), value)
    }

    /// How the intersecting areas of the geometry are combined.
    pub fn fill_rule(&self) -> FillRule {
        self.fill_rule.get()
    }

    /// Sets how the intersecting areas of the geometry are combined.
    pub fn set_fill_rule(&self, value: FillRule) {
        if self.fill_rule.replace(value) != value {
            self.invalidate_geometry();
        }
    }

    fn on_points_changed(&self, new_value: Option<Points>) {
        if let Some(observer) = self.points_observer.take() {
            observer.dispose();
        }

        if let Some(new_value) = new_value {
            let weak = self.to_ref().downgrade();
            let observer = new_value.collection_changed(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.invalidate_geometry();
                }
            });
            *self.points_observer.borrow_mut() = Some(observer);
        }
    }
}

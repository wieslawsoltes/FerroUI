//! The gallery of preset shapes.

use crate::tiles::{line, solid, subscribe, DrawTile, Tile, TileGallery, TileGroup};
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::{Color, DrawingContext};
use ferroui_base::platform::{render_interface, IGeometryImpl};
use ferroui_base::reactive::Subscription;
use ferroui_base::utilities::HandlerList;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Matrix, Rect, Ref, Size, StyledElementImpl,
    VisualImpl,
};
use ferroui_controls::{Control, ControlImpl, Decorator};
use ferroui_drawingml::geometry::{build_geometry, PathFill, PresetShape, ShapeCategory};
use ferroui_drawingml::properties::Geometry;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// Draws a preset shape as a small picture: its outline in the color of an accent.
pub fn shape_icon(shape: PresetShape) -> DrawTile {
    type Made = Option<(Size, Vec<(Arc<dyn IGeometryImpl>, bool)>)>;
    let made: RefCell<Made> = RefCell::new(None);
    Rc::new(move |context: &mut DrawingContext, rect: Rect| {
        let area = rect.inflate(-rect.width.min(rect.height) * 0.18);
        let mut made = made.borrow_mut();
        let size = area.size();
        // The outline is made when it is first seen, and kept.
        let (_, outlines) = match made.take().filter(|(known, _)| *known == size) {
            Some(known) => made.insert(known),
            None => {
                let evaluated = Geometry::preset(shape).evaluate(size);
                let render = render_interface();
                let outlines = evaluated
                    .paths
                    .iter()
                    .map(|path| (build_geometry(&*render, [path], true), path.fill != PathFill::None))
                    .collect();
                made.insert((size, outlines))
            }
        };
        let (fill, pen) =
            (solid(Color::from_argb(0x40, 0x2B, 0x7C, 0xD3)), line(Color::from_rgb(0x2B, 0x7C, 0xD3), 1.0));
        let moved = context.push_transform(Matrix::create_translation(area.x, area.y));
        for (outline, is_filled) in outlines.iter() {
            context.draw_geometry_impl(is_filled.then_some(&fill), Some(&pen), outline);
        }
        context.pop(moved);
    })
}

/// The preset shapes in their groups.
#[repr(C)]
pub struct ShapeGallery {
    base: Decorator,
    gallery: Ref<TileGallery>,
    shapes: RefCell<Vec<PresetShape>>,
    picked: Rc<HandlerList<dyn Fn(PresetShape)>>,
}

ferro_class!(ShapeGallery: Decorator);
ferroui_base::ferro_class_info!(ShapeGallery { new: ShapeGallery::new, markup: { namespace: "FerroUI.Controls" } });
ferro_impl_classes!(ShapeGallery: StyledElementImpl, InteractiveImpl, FerroObjectImpl, ControlImpl, VisualImpl);
ferro_impl_classes!(ShapeGallery: LayoutableImpl, InputElementImpl);

impl ShapeGallery {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Decorator::construct(),
            gallery: TileGallery::new(),
            shapes: RefCell::default(),
            picked: Rc::new(HandlerList::new()),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.gallery.set_tile_size(26.0, 26.0);
        this.gallery.set_columns(12);
        this.set_child(Some(this.gallery.clone().upcast::<Control>()));
        this.set_categories(&ShapeCategory::all().collect::<Vec<_>>());
        let weak = this.downgrade();
        this.gallery
            .picked(move |index| {
                let Some(this) = weak.upgrade() else { return };
                if let Some(shape) = this.shape_at(index) {
                    this.gallery.set_selected(None);
                    for (_, handler) in this.picked.snapshot().iter() {
                        handler(shape);
                    }
                }
            })
            .detach();
        this
    }

    /// Shows only some of the groups.
    pub fn set_categories(&self, categories: &[ShapeCategory]) {
        let (mut all, mut groups) = (Vec::new(), Vec::new());
        for category in categories {
            let shapes: Vec<PresetShape> = category.shapes().collect();
            let tiles = shapes.iter().map(|shape| Tile { name: shape.label().to_owned(), draw: shape_icon(*shape) });
            groups.push(TileGroup::new(category.label(), tiles.collect()));
            all.extend(shapes);
        }
        self.shapes.replace(all);
        self.gallery.set_groups(groups);
    }

    /// The shape of a tile.
    pub fn shape_at(&self, index: usize) -> Option<PresetShape> {
        self.shapes.borrow().get(index).copied()
    }

    /// The gallery with the tiles.
    pub fn gallery(&self) -> &Ref<TileGallery> {
        &self.gallery
    }

    /// Calls a handler with a shape that was chosen.
    pub fn picked(&self, handler: impl Fn(PresetShape) + 'static) -> Subscription {
        subscribe(&self.picked, Rc::new(handler))
    }
}

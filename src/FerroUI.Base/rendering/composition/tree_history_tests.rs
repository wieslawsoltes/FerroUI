//! The tree of visuals and what is seen of it, after any history of changes.
//!
//! A frame draws only what changed, out of lists that are kept on two threads and changed in place. So the picture of a window follows from all the
//! frames before it, and not from the tree alone. The tests here make random histories: visuals move, get another size, clip, hide, change places,
//! leave and come back, and are drawn anew. The drawing commands of every frame are painted over the picture of the frame before, and after each one
//! the picture has to be the one that is painted anew from the tree, and a hit test has to find what a walk down the tree finds.
//!
//! A history that fails is cut down to the changes it needs, and a test prints one of each sort.

use super::*;
use crate::media::immutable::ImmutableSolidColorBrush;
use crate::media::{Color, ImmediateDrawingContext, SolidColorBrush};
use crate::media::imaging::BitmapEncoderOptions;
use crate::platform::surfaces::IPlatformRenderSurface;
use crate::platform::{
    IBitmapImpl, IDrawingContextImpl, IDrawingContextLayerImpl, IOptionalFeatureProvider, IPlatformRenderInterfaceContext,
    IRenderTarget,
};
use crate::rendering::composition::CompositionOptions;
use crate::rendering::scene_graph::ICustomDrawOperation;
use crate::rendering::testing::{DrawingLog, MockDrawingContextLayerImpl, MockRenderTarget};
use std::any::{Any, TypeId};
use std::fmt::Write as _;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A visual that draws a rectangle of each of its `colors`: the first is as large as the visual and `overdraw` more on every side, and each one
/// begins one unit lower than the one before, down to the last unit, so that something of each is seen.
#[repr(C)]
struct Tile {
    base: Visual,
    /// The numbers of its colors. It draws nothing with none.
    colors: RefCell<Vec<u32>>,
    /// The brush of the first rectangle where that gets another color without a new recording.
    live: RefCell<Option<Ref<SolidColorBrush>>>,
    overdraw: Cell<i32>,
    /// The corners it clips with.
    radius: Cell<f64>,
    /// Whether it has a composition visual whatever it sets.
    layer: Cell<bool>,
    /// Whether it draws one rectangle by itself, whose color says where in the window it is.
    placed: Cell<bool>,
}

/// What an application may draw by itself: another picture at each place of the window.
struct DrawnByPlace(Rect);

impl DrawnByPlace {
    /// The number of the color it has at `x`, `y`.
    fn number_at((x, y): (f64, f64)) -> u32 {
        0x8000 | (x as i32 as u32 & 0x7F) << 7 | y as i32 as u32 & 0x7F
    }
}

impl ICustomDrawOperation for DrawnByPlace {
    fn bounds(&self) -> Rect {
        self.0
    }

    fn hit_test(&self, point: Point) -> bool {
        self.0.contains(point)
    }

    fn render(&self, context: &mut ImmediateDrawingContext<'_>) {
        // The transform of the context itself counts from the drawing.
        let transform = context.platform_impl().transform();
        let color = color_of(Self::number_at((transform.m31, transform.m32)));
        context.fill_rectangle(&ImmutableSolidColorBrush::new(color), self.0, 0.0);
    }

    fn equals(&self, _other: &dyn ICustomDrawOperation) -> bool {
        false
    }

    fn dispose(&self) {}
}

ferro_class!(Tile: Visual);
ferro_impl_classes!(Tile: FerroObjectImpl, StyledElementImpl);

#[crate::ferro_override]
impl VisualImpl for Tile {
    fn render(this: &Self, context: &mut DrawingContext) {
        let (over, size) = (f64::from(this.overdraw.get()), this.bounds().size());
        if this.placed.get() && !this.colors.borrow().is_empty() {
            let rect = Rect::new(-over, -over, size.width + 2.0 * over, size.height + 2.0 * over);
            let operation: Arc<dyn ICustomDrawOperation> = Arc::new(DrawnByPlace(rect));
            return context.custom(&operation);
        }
        let live = this.live.borrow().clone();
        for (piece, color) in this.colors.borrow().iter().enumerate() {
            let brush: Rc<dyn IBrush> = match &live {
                Some(live) if piece == 0 => live.clone().into(),
                _ => Rc::new(ImmutableSolidColorBrush::new(color_of(*color))),
            };
            let height = size.height + 2.0 * over;
            let down = (piece as f64).min(height - 1.0);
            context.fill_rectangle(&brush, Rect::new(-over, down - over, size.width + 2.0 * over, height - down), 0.0);
        }
    }

    fn resize_changes_drawing(this: &Self, _old: Size, _new: Size) -> bool {
        !this.colors.borrow().is_empty()
    }

    fn clip_to_bounds_radius(this: &Self) -> Option<CornerRadius> {
        Some(CornerRadius::uniform(this.radius.get()))
    }

    fn requires_composition_visual(this: &Self) -> bool {
        this.layer.get()
    }
}

/// The width and the height of the picture, in cells of one unit.
const SIDE: i32 = 100;

/// A change of a tree. The numbers are taken modulo what there is, so that any part of a history is a history.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Change {
    /// The visual `.0` is at `.1`, `.2`, with the size it has.
    Place(u32, i32, i32),
    /// The visual `.0` has the size `.1`, `.2`, where it is.
    Resize(u32, i32, i32),
    /// The visual `.0` clips to its bounds, or no longer.
    Clip(u32),
    /// The visual `.0` draws `.1` rectangles of other colors.
    Fill(u32, u32),
    /// The brush of the visual `.0` has another color.
    Recolor(u32),
    /// The visual `.0` draws nothing.
    Empty(u32),
    /// The visual `.0` draws `.1` past its bounds.
    Overdraw(u32, i32),
    /// The visual `.0` is hidden, or shown.
    Hide(u32),
    /// The child `.1` of the visual `.0` is at the place `.2`.
    Move(u32, u32, u32),
    /// `.2` children of the visual `.0`, from `.1` on, are at the place `.3`.
    MoveRange(u32, u32, u32, u32),
    /// The children of the visual `.0` are in the opposite order.
    Reverse(u32),
    /// The child `.1` of the visual `.0` leaves the tree.
    Leave(u32, u32),
    /// Two children of the visual `.0` from `.1` on leave the tree.
    LeaveTwo(u32, u32),
    /// A visual that left comes back below the visual `.0` at the place `.1`.
    Return(u32, u32),
    /// The child `.1` of the visual `.0` is below the visual `.2` at the place `.3`.
    Reparent(u32, u32, u32, u32),
    /// The child `.1` of the visual `.0` is replaced by one that left.
    Replace(u32, u32),
    /// The visual `.0` has the Z index `.1`.
    ZIndex(u32, i32),
    /// The visual `.0` has an opacity of a half, or none: it has a composition visual of its own.
    Opacity(u32),
    /// The visual `.0` is drawn `.1`, `.2` from where it is: it has a composition visual of its own.
    Translate(u32, i32, i32),
    /// The visual `.0` of those that have a composition visual whatever they set is `.1`, `.2` from where it was, as one that is scrolled.
    Shift(u32, i32, i32),
    /// The visual `.0` clips with corners, or without.
    Round(u32),
    /// The visual `.0` is drawn again.
    Invalidate(u32),
    /// The visual `.0` is asked for a composition visual of its own.
    Ask(u32),
    /// The adorner `.0` follows the visual `.1`, or none, and is cut by what cuts that visual where `.2` is even.
    Follow(u32, u32, u32),
    /// What changed since the last batch is a batch of its own: the next frame has more than one.
    Commit,
    /// A hit test before the next frame.
    HitBefore(i32, i32),
    /// The frame is drawn, and what it shows is compared.
    Frame,
}

/// What a history is made of.
#[derive(Clone, Copy, Debug)]
struct Kind {
    visuals: usize,
    /// How many of the first visuals have children.
    parents: usize,
    /// One of so many visuals sets something that needs a composition visual; none with 0.
    layers: usize,
    /// Whether the dirty rectangles of a frame are drawn one at a time.
    apart: bool,
    /// Whether as many rectangles as there are places that changed cost the target nothing more.
    free: bool,
    z_index: bool,
    /// Whether clips have corners. The picture knows none, and no hit test is compared then.
    round: bool,
    /// Whether the layer moves the pixels of what only moved, and composition visuals often do.
    moves: bool,
    /// Whether some of the visuals draw by themselves, by their place in the window.
    placed: bool,
    /// Whether a visual that is drawn unchanged is drawn from a surface of its own, worth it or not.
    kept: bool,
    /// How many adorners are in a layer above the tree, each over one of the visuals.
    adorners: usize,
}

struct Dice(u64);

impl Dice {
    fn below(&mut self, below: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % below.max(1)
    }
    fn number(&mut self) -> u32 {
        self.below(1 << 20) as u32
    }
    fn place(&mut self) -> i32 {
        self.below(110) as i32 - 15
    }
    fn small(&mut self) -> i32 {
        self.below(50) as i32 - 8
    }
    fn size(&mut self) -> i32 {
        4 + self.below(40) as i32
    }
}

/// The color of a number: no two have the same, and none has a name.
fn color_of(number: u32) -> Color {
    assert!(number < 0x1_0000);
    Color::from_uint32(0xFF10_0001 | number << 4)
}

/// The number of a color as the log has it.
fn number_of(color: &str) -> Option<u32> {
    let value = u32::from_str_radix(color.strip_prefix('#')?, 16).ok()?;
    (value & 0xFFF0_000F == 0xFF10_0001).then_some(value >> 4 & 0xFFFF)
}

/// The commands that were drawn into each surface of a visual, by its number less one, and the size of the surface.
type KeptSurfaces = Arc<Mutex<Vec<(DrawingLog, PixelSize)>>>;

/// A surface a visual is kept in. What is drawn into it is not among the commands of the window.
struct KeptSurface(MockDrawingContextLayerImpl, i32);

impl IBitmapImpl for KeptSurface {
    fn dpi(&self) -> Vector {
        self.0.dpi()
    }

    fn pixel_size(&self) -> PixelSize {
        self.0.pixel_size()
    }

    fn version(&self) -> i32 {
        self.1
    }

    fn save(&self, stream: &mut dyn std::io::Write, options: &BitmapEncoderOptions) -> std::io::Result<()> {
        self.0.save(stream, options)
    }

    fn dispose(&self) {}

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IDrawingContextLayerImpl for KeptSurface {
    fn blit(&self, context: &mut dyn IDrawingContextImpl) {
        self.0.blit(context);
    }

    fn can_blit(&self) -> bool {
        true
    }

    fn is_corrupted(&self) -> bool {
        false
    }

    fn create_drawing_context(&self) -> Box<dyn IDrawingContextImpl> {
        self.0.create_drawing_context()
    }

    fn create_shared_snapshot(&self) -> Arc<crate::platform::SharedBitmapImpl> {
        self.0.create_shared_snapshot()
    }
}

/// A context that has surfaces for visuals, as one of a GPU.
struct SurfacesContext(DrawingLog, KeptSurfaces);

impl IOptionalFeatureProvider for SurfacesContext {
    fn try_get_feature(&self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
        None
    }
}

impl IPlatformRenderInterfaceContext for SurfacesContext {
    fn create_render_target(&self, _surfaces: &[Arc<dyn IPlatformRenderSurface>]) -> Rc<dyn IRenderTarget> {
        MockRenderTarget::new(self.0.clone())
    }

    fn create_offscreen_render_target(&self, size: PixelSize, _: Vector, _: bool) -> Rc<dyn IDrawingContextLayerImpl> {
        let mut surfaces = self.1.lock().expect("one thread");
        let log = DrawingLog::new();
        surfaces.push((log.clone(), size));
        Rc::new(KeptSurface(MockDrawingContextLayerImpl::new(log, size), surfaces.len() as i32))
    }

    fn is_lost(&self) -> bool {
        false
    }

    fn max_offscreen_render_target_pixel_size(&self) -> Option<PixelSize> {
        Some(PixelSize::new(4096, 4096))
    }

    fn dispose(&self) {}
}

struct Adorner {
    tile: Ref<Tile>,
    follows: Option<Ref<Tile>>,
    /// Whether it is cut by what cuts the visual it follows.
    is_cut: bool,
    /// Whether that visual was in the tree in a frame since the adorner follows it, or when it was told to.
    was_there: bool,
}

/// The tree a history changes, and the picture that is kept from frame to frame.
struct Scene {
    s: CompositorCanvas,
    all: Vec<Ref<Tile>>,
    out: Vec<Ref<Visual>>,
    /// What the first visuals are in, and the layer above it.
    content: Ref<Visual>,
    layer: Option<Ref<Visual>>,
    /// The adorners in the layer.
    adorners: Vec<Adorner>,
    colors: u32,
    picture: Vec<u32>,
    /// How many times pixels were moved.
    moved: usize,
    /// The surfaces visuals were kept in, and what is in those that were drawn from.
    kept: KeptSurfaces,
    kept_pictures: Vec<Vec<u32>>,
    /// How many times a visual was drawn from a surface of its own.
    drawn_from_kept: usize,
}

fn rect_of(text: &str) -> Option<[f64; 4]> {
    let mut numbers = text.split(',').map(|part| part.trim().parse::<f64>());
    let rect = [numbers.next()?.ok()?, numbers.next()?.ok()?, numbers.next()?.ok()?, numbers.next()?.ok()?];
    Some([rect[0], rect[1], rect[0] + rect[2], rect[1] + rect[3]])
}

fn meet(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]
}

/// The cells of a picture whose middle is in `rect`. A picture is as wide as it is high.
fn cells(picture: &[u32], rect: [f64; 4]) -> impl Iterator<Item = (i32, i32, usize)> {
    let side = picture.len().isqrt() as i32;
    let from = move |value: f64| (value - 0.5).ceil().clamp(0.0, f64::from(side)) as i32;
    (from(rect[1])..from(rect[3]))
        .flat_map(move |y| (from(rect[0])..from(rect[2])).map(move |x| (x, y, (y * side + x) as usize)))
}

/// Paints the cells whose middle is in `rect`.
fn fill(picture: &mut [u32], rect: [f64; 4], number: u32) {
    for (_, _, at) in cells(picture, rect) {
        picture[at] = number;
    }
}

/// What a surface shows where nothing was drawn into it.
const NOTHING: u32 = u32::MAX - 1;

const ALL: [f64; 4] = [0.0, 0.0, SIDE as f64, SIDE as f64];

impl Scene {
    fn new(kind: Kind, seed: u64) -> Scene {
        let options = CompositionOptions { use_region_dirty_rect_clipping: Some(kind.apart), ..Default::default() };
        let kept = KeptSurfaces::default();
        let surfaces = kept.clone();
        let s = CompositorCanvas::with_options(Size::new(f64::from(SIDE), f64::from(SIDE)), Some(options), |interface| {
            if kind.kept {
                interface.set_backend_context_factory(move |log, _| Rc::new(SurfacesContext(log.clone(), surfaces.clone())));
            }
        });
        s.render_interface.log().clip_regions_per_draw(kind.apart);
        s.render_interface.log().draw_rects_freely(kind.free);
        s.render_interface.log().move_layer_pixels(kind.moves);
        super::super::server::move_all_visuals(kind.moves);
        super::super::server::keep_all_visuals(kind.kept);
        // The frame of the empty canvas, which the picture begins with.
        s.render_interface.log().clear();
        let content = s.canvas.clone().upcast();
        let mut scene = Scene {
            s,
            all: Vec::new(),
            out: Vec::new(),
            content,
            layer: None,
            adorners: Vec::new(),
            colors: 1,
            picture: vec![0; (SIDE * SIDE) as usize],
            moved: 0,
            kept,
            kept_pictures: Vec::new(),
            drawn_from_kept: 0,
        };
        let mut random = Dice(seed | 1);
        if kind.adorners != 0 {
            // As a window has them: a manager without a composition visual, somewhere in a visual that has one, holds the content and the
            // layer above it.
            let holder = Self::tile(true, false);
            holder.set_bounds(Rect::new(4.0, 3.0, 90.0, 92.0));
            let manager = Self::tile(false, false);
            manager.set_bounds(Rect::new(2.0, 5.0, 86.0, 84.0));
            let (content, layer) = (Self::tile(false, false), Self::tile(false, false));
            for visual in [&content, &layer] {
                visual.set_bounds(Rect::new(0.0, 0.0, 86.0, 84.0));
                manager.visual_children().add(visual.clone().upcast());
            }
            holder.visual_children().add(manager.upcast());
            scene.s.canvas.visual_children().add(holder.upcast());
            (scene.content, scene.layer) = (content.upcast(), Some(layer.upcast()));
        }
        for index in 0..kind.visuals {
            let layer = kind.layers != 0 && random.below(kind.layers) == 0;
            let tile = Self::tile(layer, kind.placed && random.below(5) == 0);
            let is_top = index < 3;
            let (x, y) = if is_top { (random.place(), random.place()) } else { (random.small(), random.small()) };
            let (width, height) = (random.size() + if is_top { 25 } else { 0 }, random.size() + if is_top { 25 } else { 0 });
            tile.set_bounds(Rect::new(f64::from(x), f64::from(y), f64::from(width), f64::from(height)));
            if random.below(3) != 0 {
                scene.fill(&tile, 1);
            }
            tile.set_clip_to_bounds(random.below(3) == 0);
            let parent = if is_top { 0 } else { 1 + random.below(scene.all.len().min(kind.parents)) as u32 };
            let parent = scene.parent(parent, kind);
            parent.visual_children().add(tile.clone().upcast());
            scene.all.push(tile);
        }
        if let Some(layer) = scene.layer.clone() {
            for index in 0..kind.adorners as u32 {
                let adorner = Self::tile(false, false);
                adorner.set_bounds(Rect::new(f64::from(index) - 2.0, 1.0, 6.0 + f64::from(index), 7.0));
                scene.fill(&adorner, 1);
                layer.visual_children().add(adorner.clone().upcast());
                scene.adorners.push(Adorner { tile: adorner, follows: None, is_cut: false, was_there: false });
                scene.follow(index, random.number(), index + 1);
            }
        }
        scene
    }

    fn tile(layer: bool, placed: bool) -> Ref<Tile> {
        instantiate(Tile {
            base: Visual::construct(),
            colors: RefCell::new(Vec::new()),
            live: RefCell::new(None),
            overdraw: Cell::new(0),
            radius: Cell::new(0.0),
            layer: Cell::new(layer),
            placed: Cell::new(placed),
        })
    }

    fn follow(&mut self, adorner: u32, adorned: u32, cut: u32) {
        if self.adorners.is_empty() {
            return;
        }
        let adorned = (adorned % 8 != 0).then(|| self.at(adorned));
        let at = adorner as usize % self.adorners.len();
        let adorner = &mut self.adorners[at];
        adorner.tile.adorn(adorned.as_ref().map(|adorned| &**adorned as &Visual), cut % 2 == 0);
        adorner.was_there = adorned.as_ref().is_some_and(|adorned| adorned.is_attached_to_visual_tree());
        (adorner.follows, adorner.is_cut) = (adorned, cut % 2 == 0);
    }

    /// There was an update pass for the adorners that `is_told` says.
    fn look_at_adorned(&mut self, is_told: impl Fn(&Visual) -> bool) {
        for adorner in &mut self.adorners {
            let is_there = adorner.follows.as_ref().is_some_and(|adorned| adorned.is_attached_to_visual_tree());
            adorner.was_there |= is_there && is_told(&adorner.tile);
        }
    }

    /// Paints the adorners, which are above the tree: each where the visual is that it follows, wherever that is, and not at all where that left. One that
    /// follows none, or one that was in no tree yet, is where it is in the layer.
    fn paint_adorners(&self, picture: &mut Vec<u32>) {
        for Adorner { tile: adorner, follows, is_cut, was_there } in &self.adorners {
            let (mut x, mut y) = (0.0, 0.0);
            let mut above: Vec<Ref<Visual>> = Vec::new();
            let mut at = match follows.as_ref().filter(|_| *was_there) {
                Some(adorned) if !adorned.is_attached_to_visual_tree() => continue,
                Some(adorned) => Some(adorned.clone().upcast::<Visual>()),
                None => self.layer.clone(),
            };
            while let Some(visual) = at {
                at = visual.visual_parent();
                above.push(visual);
            }
            let mut clip = ALL;
            for (index, visual) in above.iter().enumerate().rev() {
                let place = Self::place_of(visual);
                (x, y) = (x + place.0, y + place.1);
                if *is_cut && index != 0 && visual.clip_to_bounds() {
                    clip = meet(clip, [x, y, x + visual.bounds().width, y + visual.bounds().height]);
                }
            }
            self.paint(adorner, (x, y), clip, picture);
        }
    }

    fn fill(&mut self, tile: &Tile, pieces: u32) {
        *tile.colors.borrow_mut() = (self.colors..self.colors + pieces).collect();
        *tile.live.borrow_mut() = None;
        self.colors += pieces;
        tile.invalidate_visual();
    }

    fn recolor(&mut self, tile: &Tile) {
        let Some(first) = tile.colors.borrow_mut().first_mut().map(|first| std::mem::replace(first, self.colors)) else { return };
        let live = tile.live.borrow().clone();
        let live = live.unwrap_or_else(|| {
            let live = SolidColorBrush::new();
            live.set_color(color_of(first));
            *tile.live.borrow_mut() = Some(live.clone());
            tile.invalidate_visual();
            live
        });
        live.set_color(color_of(self.colors));
        self.colors += 1;
    }

    fn at(&self, index: u32) -> Ref<Tile> {
        self.all[index as usize % self.all.len()].clone()
    }

    /// The visual `index` of those that have children, the canvas among them.
    fn parent(&self, index: u32, kind: Kind) -> Ref<Visual> {
        let count = kind.parents.min(self.all.len()) + 1;
        match index as usize % count {
            0 => self.content.clone(),
            index => self.all[index - 1].clone().upcast(),
        }
    }

    fn is_below(&self, visual: &Visual, above: &Visual) -> bool {
        let mut at = Some(visual.to_ref());
        while let Some(visual) = at {
            if std::ptr::eq(&*visual, above) {
                return true;
            }
            at = visual.visual_parent();
        }
        false
    }

    fn change(&mut self, change: Change, kind: Kind) -> Result<(), String> {
        match change {
            Change::Place(index, x, y) => {
                let tile = self.at(index);
                let bounds = tile.bounds();
                tile.set_bounds(Rect::new(f64::from(x), f64::from(y), bounds.width, bounds.height));
            }
            Change::Resize(index, width, height) => {
                let tile = self.at(index);
                let bounds = tile.bounds();
                tile.set_bounds(Rect::new(bounds.x, bounds.y, f64::from(width), f64::from(height)));
            }
            Change::Clip(index) => {
                let tile = self.at(index);
                tile.set_clip_to_bounds(!tile.clip_to_bounds());
            }
            Change::Fill(index, pieces) => self.fill(&self.at(index), pieces),
            Change::Recolor(index) => self.recolor(&self.at(index)),
            Change::Empty(index) => self.fill(&self.at(index), 0),
            Change::Overdraw(index, over) => {
                let tile = self.at(index);
                tile.overdraw.set(over);
                tile.invalidate_visual();
            }
            Change::Hide(index) => {
                let tile = self.at(index);
                tile.set_is_visible(!tile.is_visible());
            }
            Change::Move(parent, from, to) => {
                let parent = self.parent(parent, kind);
                let children = parent.visual_children();
                let count = children.count();
                if count > 1 {
                    children.move_item(from as usize % count, to as usize % count);
                }
            }
            Change::MoveRange(parent, from, length, to) => {
                let parent = self.parent(parent, kind);
                let children = parent.visual_children();
                let count = children.count();
                if count > 2 {
                    let length = 1 + length as usize % (count - 1);
                    let from = from as usize % (count - length + 1);
                    // After `from` the place is that of the last item (`FerroList::move_range`).
                    let to = to as usize % count;
                    if to <= from && to + length <= count || to > from && to + 1 >= length {
                        children.move_range(from, length, to);
                    }
                }
            }
            Change::Reverse(parent) => {
                let parent = self.parent(parent, kind);
                let children = parent.visual_children();
                let order: Vec<usize> = (0..children.count()).rev().collect();
                children.reorder_by_indices(&order);
            }
            Change::Leave(parent, child) => {
                let parent = self.parent(parent, kind);
                let children = parent.visual_children();
                if children.count() != 0 {
                    let child = children.get(child as usize % children.count());
                    children.remove(&child);
                    self.out.push(child);
                }
            }
            Change::LeaveTwo(parent, child) => {
                let parent = self.parent(parent, kind);
                let children = parent.visual_children();
                if children.count() > 2 {
                    let from = child as usize % (children.count() - 1);
                    self.out.extend(children.get_range(from, 2));
                    children.remove_range(from, 2);
                }
            }
            Change::Return(parent, place) => {
                let parent = self.parent(parent, kind);
                let Some(at) = self.out.iter().position(|child| !self.is_below(&parent, child)) else { return Ok(()) };
                let child = self.out.remove(at);
                let children = parent.visual_children();
                children.insert(place as usize % (children.count() + 1), child);
            }
            Change::Reparent(from, child, to, place) => {
                let (from, to) = (self.parent(from, kind), self.parent(to, kind));
                let children = from.visual_children();
                if children.count() == 0 {
                    return Ok(());
                }
                let child = children.get(child as usize % children.count());
                if self.is_below(&to, &child) {
                    return Ok(());
                }
                children.remove(&child);
                let children = to.visual_children();
                children.insert(place as usize % (children.count() + 1), child);
            }
            Change::Replace(parent, place) => {
                let parent = self.parent(parent, kind);
                let children = parent.visual_children();
                if children.count() == 0 {
                    return Ok(());
                }
                let Some(at) = self.out.iter().position(|child| !self.is_below(&parent, child)) else { return Ok(()) };
                let child = self.out.remove(at);
                let place = place as usize % children.count();
                self.out.push(children.get(place));
                children.set(place, child);
            }
            Change::ZIndex(index, value) => self.at(index).set_z_index(value),
            Change::Opacity(index) => {
                let tile = self.at(index);
                tile.set_opacity(if tile.opacity() == 1.0 { 0.5 } else { 1.0 });
            }
            Change::Translate(index, x, y) => {
                let by = Matrix::create_translation(f64::from(x), f64::from(y));
                let transform = (x, y) != (0, 0);
                self.at(index).set_render_transform(
                    transform.then(|| Rc::new(crate::media::immutable::ImmutableTransform::new(by)) as Rc<dyn crate::media::ITransform>),
                );
            }
            Change::Shift(index, x, y) => {
                let layers: Vec<_> = self.all.iter().filter(|tile| tile.layer.get()).cloned().collect();
                if !layers.is_empty() {
                    let tile = &layers[index as usize % layers.len()];
                    let bounds = tile.bounds();
                    tile.set_bounds(bounds.translate(Vector::new(f64::from(x), f64::from(y))));
                }
            }
            Change::Round(index) => {
                let tile = self.at(index);
                tile.radius.set(if tile.radius.get() == 0.0 { 3.0 } else { 0.0 });
                tile.invalidate_visual();
            }
            Change::Invalidate(index) => self.at(index).invalidate_visual(),
            Change::Ask(index) => drop(self.at(index).materialize_composition_visual()),
            Change::Follow(adorner, adorned, cut) => self.follow(adorner, adorned, cut),
            Change::HitBefore(x, y) => {
                let point = Point::new(f64::from(x) + 0.5, f64::from(y) + 0.5);
                self.s.renderer.hit_test(point, &self.s.root, None);
                self.s.renderer.hit_test_first(point, &self.s.root, None);
            }
            Change::Commit => {
                Dispatcher::ui_thread().run_jobs(None);
                self.s.compositor.commit();
                // Where a batch waits for the render thread there was no pass.
                self.look_at_adorned(|adorner| adorner.own_composition_visual().is_some_and(|own| own.is_shown_over_another()));
            }
            Change::Frame => return self.frame(kind),
        }
        Ok(())
    }

    /// The children of `visual` as they are painted.
    fn painted(visual: &Visual) -> Vec<Ref<Visual>> {
        let mut children = visual.visual_children().to_vec();
        children.sort_by_key(|child| child.z_index());
        children
    }

    /// Paints `visual`, which is at `x`, `y` of the picture, and what is below it.
    fn paint(&self, visual: &Visual, (x, y): (f64, f64), clip: [f64; 4], picture: &mut Vec<u32>) {
        // The adorners are painted last, each where the visual is that it follows.
        if !visual.is_visible() || self.layer.as_ref().is_some_and(|layer| std::ptr::eq(&**layer, visual)) {
            return;
        }
        let (bounds, place) = (visual.bounds(), Self::place_of(visual));
        let (x, y) = (x + place.0, y + place.1);
        let own = [x, y, x + bounds.width, y + bounds.height];
        let clip = if visual.clip_to_bounds() { meet(clip, own) } else { clip };
        if let Some(tile) = visual.downcast_ref::<Tile>() {
            let placed = [DrawnByPlace::number_at((x, y))];
            let colors = tile.colors.borrow();
            let colors = if tile.placed.get() && !colors.is_empty() { &placed[..] } else { &colors[..] };
            for (piece, color) in colors.iter().enumerate() {
                fill(picture, meet(clip, Self::drawn_by(tile, own, piece)), *color);
            }
        }
        for child in Self::painted(visual) {
            self.paint(&child, (x, y), clip, picture);
        }
    }

    /// The rectangle `piece` of `tile`, whose bounds are `own`.
    fn drawn_by(tile: &Tile, own: [f64; 4], piece: usize) -> [f64; 4] {
        let over = f64::from(tile.overdraw.get());
        let down = (piece as f64).min(own[3] - own[1] + 2.0 * over - 1.0);
        [own[0] - over, own[1] - over + down, own[2] + over, own[3] + over]
    }

    /// The visuals below the point, from the topmost.
    fn hit(&self, visual: &Visual, (x, y): (f64, f64), clip: [f64; 4], point: Point, hits: &mut Vec<Ref<Visual>>) {
        if !visual.is_visible() {
            return;
        }
        let (bounds, place) = (visual.bounds(), Self::place_of(visual));
        let (x, y) = (x + place.0, y + place.1);
        let own = [x, y, x + bounds.width, y + bounds.height];
        let clip = if visual.clip_to_bounds() { meet(clip, own) } else { clip };
        for child in Self::painted(visual).iter().rev() {
            self.hit(child, (x, y), clip, point, hits);
        }
        if let Some(tile) = visual.downcast_ref::<Tile>().filter(|tile| !tile.colors.borrow().is_empty()) {
            let area = meet(clip, Self::drawn_by(tile, own, 0));
            if point.x > area[0] && point.x < area[2] && point.y > area[1] && point.y < area[3] {
                hits.push(visual.to_ref());
            }
        }
    }

    /// Paints what the render thread drew over the picture of the frame before.
    fn show(&mut self) -> Result<Vec<String>, String> {
        let entries = self.s.render_interface.log().take();
        let mut picture = std::mem::take(&mut self.picture);
        let shown = self.replay(&entries, &mut picture, 0);
        self.picture = picture;
        shown.map(|()| entries)
    }

    /// The picture in the surface `number`, which is drawn part by part.
    fn kept_picture(&mut self, number: usize) -> Result<Vec<u32>, String> {
        let (log, size) = self.kept.lock().expect("one thread").get(number - 1).cloned().ok_or("a surface nobody made")?;
        let entries = log.take();
        self.kept_pictures.resize(self.kept_pictures.len().max(number), Vec::new());
        if !entries.is_empty() {
            let mut picture = std::mem::take(&mut self.kept_pictures[number - 1]);
            if picture.is_empty() {
                let side = size.width.max(size.height) as usize;
                picture = vec![NOTHING; side * side];
            }
            self.replay(&entries, &mut picture, NOTHING)?;
            self.kept_pictures[number - 1] = picture;
        }
        Ok(self.kept_pictures[number - 1].clone())
    }

    /// Paints what the commands `entries` draw. What is cleared is `clear` then.
    fn replay(&mut self, entries: &[String], picture: &mut Vec<u32>, clear: u32) -> Result<(), String> {
        let side = picture.len().isqrt() as f64;
        // One context after the other: the one that shows the layer draws nothing of the tree.
        for context in entries.split(|entry| entry == "Dispose").filter(|context| !context.iter().any(|entry| entry == "Blit")) {
            let (mut scale, mut offset) = ((1.0, 1.0), (0.0, 0.0));
            let mut clips = vec![[0.0, 0.0, side, side]];
            let mut bitmap = 0;
            for entry in context {
                let area = |rect: [f64; 4]| {
                    [
                        rect[0] * scale.0 + offset.0,
                        rect[1] * scale.1 + offset.1,
                        rect[2] * scale.0 + offset.0,
                        rect[3] * scale.1 + offset.1,
                    ]
                };
                let clip = clips.last().copied().ok_or("a clip is popped that was not pushed")?;
                if let Some(rest) = entry.strip_prefix("MovePixels ") {
                    let (area, by) = rest.split_once(" by ").ok_or_else(|| format!("moved nowhere: {entry}"))?;
                    let by = by.split_once(", ").ok_or_else(|| format!("moved nowhere: {entry}"))?;
                    let by = (by.0.parse::<f64>().expect("a number"), by.1.parse::<f64>().expect("a number"));
                    Self::move_pixels(picture, rect_of(area).ok_or_else(|| format!("no rectangle: {entry}"))?, by);
                    self.moved += 1;
                } else if let Some(matrix) = entry.strip_prefix("SetTransform ") {
                    let value = |name: &str| -> f64 {
                        let rest = &matrix[matrix.find(name).expect("a member") + name.len()..];
                        rest[..rest.find([' ', '}']).expect("its end")].parse().expect("a number")
                    };
                    (scale, offset) = ((value("M11:"), value("M22:")), (value("M31:"), value("M32:")));
                } else if let Some(rect) = entry.strip_prefix("PushClip ").or_else(|| entry.strip_prefix("PushRoundedClip ")) {
                    clips.push(meet(clip, area(rect_of(rect).ok_or_else(|| format!("no rectangle: {entry}"))?)));
                } else if entry == "PopClip" {
                    clips.pop();
                } else if entry.starts_with("Clear ") {
                    fill(picture, clip, clear);
                } else if let Some(rest) = entry.strip_prefix("DrawRectangle ") {
                    let mut parts = rest.splitn(3, ' ');
                    let (color, rect) = (parts.next().unwrap_or(""), parts.nth(1).unwrap_or(""));
                    let rect = rect_of(rect.split(" shadows").next().unwrap_or("")).ok_or_else(|| format!("no rectangle: {entry}"))?;
                    let number = number_of(color).ok_or_else(|| format!("no color of the test: {entry}"))?;
                    fill(picture, meet(clip, area(rect)), number);
                } else if let Some(number) = entry.strip_prefix("Bitmap ") {
                    bitmap = number.parse::<usize>().map_err(|_| format!("no number: {entry}"))?;
                } else if let Some(rest) = entry.strip_prefix("DrawBitmap ") {
                    let numbers: Vec<f64> = rest.split([',', ' ']).filter_map(|part| part.parse().ok()).collect();
                    let [_, left, top, width, height, x, y, w, h] = numbers[..] else {
                        return Err(format!("the test does not know {entry}"));
                    };
                    if (w, h) != (width, height) || scale != (1.0, 1.0) {
                        return Err(format!("a surface is stretched: {entry}"));
                    }
                    let kept = self.kept_picture(bitmap)?;
                    let kept_side = kept.len().isqrt() as i32;
                    let to = area([x, y, x + w, y + h]);
                    let first = (to[0] as i32 - left as i32, to[1] as i32 - top as i32);
                    for (column, row, at) in cells(picture, meet(clip, to)) {
                        let number = kept[((row - first.1) * kept_side + column - first.0) as usize];
                        if number != NOTHING {
                            picture[at] = number;
                        }
                    }
                    self.drawn_from_kept += 1;
                } else if entry.starts_with("PushClipRegion") || entry.starts_with("PushGeometryClip") {
                    return Err(format!("the test does not know {entry}"));
                }
            }
            if clips.len() != 1 {
                return Err(format!("{} clips are left", clips.len() - 1));
            }
        }
        Ok(())
    }

    /// Moves what is in `area` of the picture. What has nothing to be moved to it from inside of the area is spoiled: the frame has to draw it.
    fn move_pixels(picture: &mut Vec<u32>, area: [f64; 4], (x, y): (f64, f64)) {
        let before = picture.clone();
        fill(picture, area, u32::MAX);
        let kept = meet(area, [area[0] + x, area[1] + y, area[2] + x, area[3] + y]);
        for row in kept[1] as i32..kept[3] as i32 {
            for column in kept[0] as i32..kept[2] as i32 {
                let from = (row - y as i32) * SIDE + column - x as i32;
                picture[(row * SIDE + column) as usize] = before[from as usize];
            }
        }
    }

    fn name(&self, visual: &Visual) -> String {
        if std::ptr::eq(visual, &*self.s.root as &Visual) {
            return "root".into();
        }
        if std::ptr::eq(visual, &*self.s.canvas as &Visual) {
            return "canvas".into();
        }
        match self.all.iter().position(|tile| std::ptr::eq(&**tile as &Visual, visual)) {
            Some(index) => format!("{index}"),
            None => "?".into(),
        }
    }

    fn names(&self, visuals: &[Ref<Visual>]) -> String {
        visuals.iter().map(|visual| self.name(visual)).collect::<Vec<_>>().join(" ")
    }

    /// The visuals below `visual`, one on each line.
    fn tree(&self, visual: &Visual, depth: usize, text: &mut String) {
        let mut said = visual.downcast_ref::<Tile>().map_or_else(|| "draws nothing".into(), |tile| format!("draws {:?}", tile.colors.borrow()));
        if let Some(by) = visual.render_transform().map(|transform| transform.value()) {
            let _ = write!(said, " moved by {}, {}", by.m31, by.m32);
        }
        let radius = visual.clip_to_bounds_radius().map_or(0.0, |radius| radius.top_left);
        for (is_so, word) in [
            (visual.clip_to_bounds(), " clips"),
            (radius != 0.0, " with corners"),
            (!visual.is_visible(), " hidden"),
            (visual.has_composition_visual(), " own"),
        ] {
            said.push_str(if is_so { word } else { "" });
        }
        if visual.z_index() != 0 {
            let _ = write!(said, " z {}", visual.z_index());
        }
        if visual.composition_item().is_some() {
            said.push_str(" item");
        }
        let follows = |adorner: &&Adorner| std::ptr::eq(&*adorner.tile as &Visual, visual);
        if let Some(adorned) = self.adorners.iter().find(follows).and_then(|adorner| adorner.follows.as_ref()) {
            let _ = write!(said, " follows {}", self.name(adorned));
        }
        let _ = writeln!(text, "    {:depth$}{} at {} {said}", "", self.name(visual), visual.bounds());
        for child in visual.visual_children().to_vec() {
            self.tree(&child, depth + 2, text);
        }
    }

    /// Where a visual draws, in the visual above it.
    fn place_of(visual: &Visual) -> (f64, f64) {
        let by = visual.render_transform().map_or(Matrix::IDENTITY, |transform| transform.value());
        (visual.bounds().x + by.m31, visual.bounds().y + by.m32)
    }

    fn frame(&mut self, kind: Kind) -> Result<(), String> {
        self.s.run_jobs();
        // What was changed while a batch waited for the render thread is in the frame after.
        self.s.run_jobs();
        self.look_at_adorned(|_| true);
        let entries = self.show()?;
        let mut painted = vec![0; self.picture.len()];
        self.paint(&self.s.root, (0.0, 0.0), ALL, &mut painted);
        self.paint_adorners(&mut painted);
        if let Some(at) = (0..painted.len()).find(|&at| painted[at] != self.picture[at]) {
            let count = (0..painted.len()).filter(|&at| painted[at] != self.picture[at]).count();
            let mut tree = String::new();
            self.tree(&self.s.root, 0, &mut tree);
            // A visual still waits for its update pass where that ended in a panic, which the job of the frame keeps for itself.
            let is_unfinished = self.all.iter().any(|tile| self.s.renderer.has_pending_update_for_unit_tests(tile));
            let fault = if is_unfinished { "unfinished pass" } else { "picture" };
            return Err(format!(
                "{fault}: {count} cells, the first at {}, {}: shows {}, should show {}\n{tree}    drawn: {entries:?}",
                at as i32 % SIDE,
                at as i32 / SIDE,
                self.picture[at],
                painted[at]
            ));
        }
        // What is below the point is asked of the tree itself.
        for number in 0..if kind.round || kind.adorners != 0 { 0 } else { 12 } {
            let point = Point::new(f64::from(number * 37 % SIDE) + 0.5, f64::from(number * 61 % SIDE) + 0.5);
            let mut hits = Vec::new();
            self.hit(&self.s.root, (0.0, 0.0), [f64::NEG_INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::INFINITY], point, &mut hits);
            let found = self.s.renderer.hit_test(point, &self.s.root, None);
            let first = self.s.renderer.hit_test_first(point, &self.s.root, None);
            if found != hits || first != hits.first().cloned() {
                let mut tree = String::new();
                self.tree(&self.s.root, 0, &mut tree);
                return Err(format!(
                    "hit test at {point}: finds [{}], the first {:?}, should find [{}]\n{tree}",
                    self.names(&found),
                    first.map(|first| self.name(&first)),
                    self.names(&hits)
                ));
            }
        }
        Ok(())
    }
}

/// What a history shows that is not right, or how many times pixels were moved in it, or a visual drawn from its surface.
fn run(kind: Kind, seed: u64, changes: &[Change]) -> Result<usize, String> {
    let result = catch_unwind(AssertUnwindSafe(|| {
        let mut scene = Scene::new(kind, seed);
        scene.frame(kind).map_err(|error| format!("the first frame: {error}"))?;
        for change in changes {
            scene.change(*change, kind)?;
        }
        scene.frame(kind)?;
        Ok(if kind.kept { scene.drawn_from_kept } else { scene.moved })
    }));
    result.unwrap_or_else(|panic| {
        let text = panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|text| text.to_string()));
        Err(format!("panic: {}", text.unwrap_or_default()))
    })
}

fn history(kind: Kind, random: &mut Dice, frames: usize) -> Vec<Change> {
    let mut changes = Vec::new();
    for _ in 0..frames {
        // Mostly a few changes, and now and then so many that most of what a visual shows is another one.
        let count = if random.below(8) == 0 { 10 + random.below(30) } else { 1 + random.below(4) };
        for _ in 0..count {
            let (a, b, c, d) = (random.number(), random.number(), random.number(), random.number());
            changes.push(match random.below(32) {
                0..=2 => Change::Place(a, random.small(), random.small()),
                3 => Change::Place(a % 3, random.place(), random.place()),
                4 => Change::Resize(a, random.size(), random.size()),
                5 | 6 => Change::Clip(a),
                // Mostly one, and now and then more than a block for a recording has room for.
                7 => Change::Fill(a, [1, 1, 2, 5, 20, 44][b as usize % 6]),
                8 => Change::Empty(a),
                9 => Change::Overdraw(a, random.below(8) as i32),
                10 | 11 => Change::Hide(a),
                12 | 13 => Change::Move(a, b, c),
                14 => Change::MoveRange(a, b, c, d),
                15 => Change::Reverse(a),
                16 | 17 => Change::Leave(a, b),
                18 => Change::LeaveTwo(a, b),
                19 | 20 => Change::Return(a, b),
                21 => Change::Reparent(a, b, c, d),
                22 => Change::Replace(a, b),
                23 if kind.z_index => Change::ZIndex(a, random.below(3) as i32 - 1),
                23 if kind.layers != 0 && !kind.moves => Change::Ask(a),
                25 if kind.adorners != 0 => Change::Follow(a, b, c),
                24 if kind.layers != 0 => Change::Opacity(a),
                26 if kind.layers != 0 => Change::Translate(a, random.below(9) as i32 - 4, random.below(3) as i32 * 7),
                27 if kind.round => Change::Round(a),
                30 | 31 if kind.moves => Change::Shift(a, random.below(5) as i32 - 2, random.below(13) as i32 - 6),
                28 => Change::Recolor(a),
                29 => Change::Commit,
                25 => Change::HitBefore(random.below(100) as i32, random.below(100) as i32),
                _ => Change::Invalidate(a),
            });
        }
        changes.push(Change::Frame);
    }
    changes
}

/// The changes of `changes` that are needed for a fault that starts as `error` does. It is as good as it can be at `until`.
fn cut_down(kind: Kind, seed: u64, mut changes: Vec<Change>, error: &str, until: Instant) -> (Vec<Change>, String) {
    let sort = |error: &str| error.split([':', ' ']).next().unwrap_or("").to_string();
    let (sought, mut said) = (sort(error), error.to_string());
    let mut length = changes.len() / 2;
    while length != 0 {
        let mut at = 0;
        while at < changes.len() && Instant::now() < until {
            let mut less = changes.clone();
            less.drain(at..(at + length).min(changes.len()));
            match run(kind, seed, &less) {
                Err(error) if sort(&error) == sought => (changes, said) = (less, error),
                _ => at += length,
            }
        }
        length /= 2;
    }
    (changes, said)
}

/// Runs `histories` histories of `frames` frames, and says one of each sort of fault: those that need the same sorts of changes. How many times
/// pixels were moved in them. `FERROUI_TEST_SEEDS` runs so many times as many.
fn assert_histories(kind: Kind, histories: u64, frames: usize) -> usize {
    let histories = *crate::tree_tests::seeds(histories).end();
    let mut faults: Vec<(String, u32, String)> = Vec::new();
    let (mut failed, mut moved) = (0, 0);
    let until = Instant::now() + Duration::from_secs(30);
    for number in 1..=histories {
        let seed = number.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let changes = history(kind, &mut Dice(seed ^ 0x55), frames);
        let result = run(kind, seed, &changes);
        moved += result.as_ref().map_or(0, |moved| *moved);
        if let Err(error) = result {
            failed += 1;
            if Instant::now() < until {
                let limit = until.min(Instant::now() + Duration::from_secs(10));
                let (changes, error) = cut_down(kind, seed, changes, &error, limit);
                let mut sorts: Vec<String> =
                    changes.iter().map(|change| format!("{change:?}").split('(').next().unwrap_or("").to_string()).collect();
                sorts.sort();
                sorts.dedup();
                let sort = sorts.join(" ");
                match faults.iter_mut().find(|(known, ..)| *known == sort) {
                    Some((_, count, _)) => *count += 1,
                    None => faults.push((sort, 1, format!("history {number}: {changes:?}\n  {error}"))),
                }
            }
        }
    }
    let mut text = String::new();
    for (sort, count, fault) in &faults {
        let _ = writeln!(text, "SORT {sort}: {count} histories, one of them\n  {fault}");
    }
    assert!(failed == 0, "FAULTS {kind:?}: {failed} of {histories} histories\n{text}");
    moved
}

/// Drawings alone, few enough to be items of one composition visual.
#[test]
fn drawings_in_any_history_are_shown_and_hit_as_the_visuals_are() {
    assert_histories(Kind { visuals: 14, parents: 6, layers: 0, apart: false, free: false, z_index: false, round: false, moves: false, placed: false, kept: false, adorners: 0 }, 150, 40);
}

/// More drawings than a block of the hit tests and a range of the render thread have, with Z indexes.
#[test]
fn many_drawings_in_any_history_are_shown_and_hit_as_the_visuals_are() {
    assert_histories(Kind { visuals: 170, parents: 12, layers: 0, apart: true, free: false, z_index: true, round: false, moves: false, placed: false, kept: false, adorners: 0 }, 25, 40);
}

/// A frame drawn in a rectangle for each place that changed: nothing of the others is drawn over itself, and nothing that changed is left out.
#[test]
fn drawings_in_any_history_are_shown_where_only_what_changed_is_drawn() {
    assert_histories(Kind { visuals: 170, parents: 12, layers: 0, apart: true, free: true, z_index: true, round: false, moves: false, placed: false, kept: false, adorners: 0 }, 25, 40);
}

/// The same with composition visuals between the drawings.
#[test]
fn composition_visuals_in_any_history_are_shown_where_only_what_changed_is_drawn() {
    assert_histories(Kind { visuals: 60, parents: 15, layers: 7, apart: true, free: true, z_index: true, round: false, moves: false, placed: false, kept: false, adorners: 0 }, 50, 40);
}

/// Composition visuals that move by whole pixels, with others over them, behind them, in them and beside them that change: the layer moves their
/// pixels, and what the frame draws is all that the moved pixels do not show.
#[test]
fn moved_pixels_in_any_history_show_what_a_drawing_of_all_shows() {
    for free in [true, false] {
        let kind = Kind { visuals: 60, parents: 15, layers: 4, apart: true, free, z_index: true, round: false, moves: true, placed: false, kept: false, adorners: 0 };
        let moved = assert_histories(kind, 60, 40);
        assert!(moved > 100, "pixels were moved {moved} times only");
    }
}

/// The same with few visuals, that move often and seldom have another one in their place.
#[test]
fn moved_pixels_of_few_visuals_in_any_history_show_what_a_drawing_of_all_shows() {
    let kind = Kind { visuals: 8, parents: 4, layers: 2, apart: true, free: true, z_index: false, round: false, moves: true, placed: false, kept: false, adorners: 0 };
    let moved = assert_histories(kind, 200, 40);
    assert!(moved > 500, "pixels were moved {moved} times only");
}

/// An application that draws by itself is given its place in the window, and may draw something else at each: moved pixels do not show it.
#[test]
fn what_an_application_draws_by_its_place_is_right_in_moved_pixels() {
    for (visuals, parents, layers) in [(60, 15, 4), (8, 4, 2)] {
        let kind = Kind { visuals, parents, layers, apart: true, free: true, z_index: false, round: false, moves: true, placed: true, kept: false, adorners: 0 };
        let moved = assert_histories(kind, 100, 40);
        assert!(moved > 50, "pixels were moved {moved} times only");
    }
}

/// Visuals that are drawn from surfaces of their own, with others over them, behind them, in them and beside them that change, and that move
/// themselves: the picture is the one without the surfaces (docs/porting/desktop-performance.md, section 9.155).
#[test]
fn visuals_kept_in_surfaces_in_any_history_show_what_a_drawing_of_all_shows() {
    for (visuals, parents, layers) in [(60, 15, 4), (24, 9, 2)] {
        for (free, moves) in [(true, false), (false, false), (true, true)] {
            let kind = Kind { visuals, parents, layers, apart: true, free, z_index: true, round: false, moves, placed: false, kept: true, adorners: 0 };
            let kept = assert_histories(kind, 60, 40);
            assert!(kept > 500, "{kind:?}: visuals were drawn from surfaces {kept} times only");
        }
    }
}

/// The same with visuals that an application draws by their place in the window: no surface has them.
#[test]
fn what_an_application_draws_beside_visuals_kept_in_surfaces_shows_its_place_in_any_history() {
    for (visuals, parents, layers) in [(60, 15, 4), (24, 9, 2)] {
        for moves in [false, true] {
            let kind = Kind { visuals, parents, layers, apart: true, free: true, z_index: true, round: false, moves, placed: true, kept: true, adorners: 0 };
            let kept = assert_histories(kind, 60, 40);
            assert!(kept > 100, "{kind:?}: visuals were drawn from surfaces {kept} times only");
        }
    }
}

/// So many children that a visual with them has a composition visual for their number, and more in a clip than its item cuts.
#[test]
fn many_children_in_any_history_are_shown_and_hit_as_the_visuals_are() {
    assert_histories(Kind { visuals: 130, parents: 2, layers: 0, apart: false, free: false, z_index: false, round: false, moves: false, placed: false, kept: false, adorners: 0 }, 25, 40);
}

/// So many composition visuals below a few visuals that these have an index of them for the hit tests, wherever one of them comes, leaves or goes: with
/// surfaces of their own, and without.
#[test]
fn many_composition_visuals_in_any_history_are_shown_and_hit_as_the_visuals_are() {
    for kept in [false, true] {
        assert_histories(Kind { visuals: 110, parents: 2, layers: 1, apart: true, free: true, z_index: true, round: false, moves: false, placed: false, kept, adorners: 0 }, 25, 40);
    }
}

/// Many children of a few visuals, some of which have a composition visual or get one of their own later, with one or without one below them: what comes, leaves
/// or shows something else is listed again by itself, between drawings and composition visuals that stay (docs/porting/desktop-performance.md, section 9.230).
#[test]
fn many_children_that_get_composition_visuals_in_any_history_are_shown_and_hit_as_the_visuals_are() {
    for (visuals, parents, layers) in [(150, 2, 3), (180, 12, 8), (24, 9, 9)] {
        let kind = Kind { visuals, parents, layers, apart: true, free: true, z_index: false, round: false, moves: false, placed: false, kept: false, adorners: 0 };
        assert_histories(kind, 40, 40);
    }
}

/// Adorners over visuals that have a composition visual or none, get one, move, are clipped by others, leave and come back: each is where its visual is, and cut by what cuts
/// that one (docs/porting/desktop-performance.md, section 9.228).
#[test]
fn adorners_in_any_history_are_where_the_visuals_are_that_they_follow() {
    for (visuals, parents, layers) in [(60, 15, 7), (24, 9, 3), (14, 6, 0)] {
        for (moves, kept) in [(false, false), (true, false), (false, true)] {
            let kind = Kind { visuals, parents, layers, apart: true, free: true, z_index: false, round: false, moves, placed: false, kept, adorners: 4 };
            assert_histories(kind, 40, 40);
        }
    }
}

/// Composition visuals between the drawings.
#[test]
fn composition_visuals_between_drawings_are_shown_and_hit_as_the_visuals_are() {
    assert_histories(Kind { visuals: 24, parents: 9, layers: 9, apart: true, free: false, z_index: true, round: false, moves: false, placed: false, kept: false, adorners: 0 }, 100, 40);
}

/// Clips with corners, inside one another.
#[test]
fn clips_with_corners_in_any_history_cut_what_the_visuals_do() {
    assert_histories(Kind { visuals: 18, parents: 9, layers: 0, apart: false, free: false, z_index: false, round: true, moves: false, placed: false, kept: false, adorners: 0 }, 80, 40);
}

/// Drawings whose commands become longer than any block a recording is kept in (`MAX_SLICE_BYTES`), after some that are in one, and shorter again.
#[test]
fn drawings_that_grow_past_a_block_and_back_are_shown() {
    let kind = Kind { visuals: 3, parents: 1, layers: 0, apart: false, free: false, z_index: false, round: false, moves: false, placed: false, kept: false, adorners: 0 };
    let changes: Vec<Change> = [1, 60, 1, 30, 45, 2, 80].into_iter().flat_map(|pieces| [0, 1, 2].map(|visual| Change::Fill(visual, pieces)).into_iter().chain([Change::Frame])).collect();
    if let Err(error) = run(kind, 1, &changes) {
        panic!("{error}");
    }
}

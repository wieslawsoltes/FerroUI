//! Which unchanged content the compositor keeps in a surface of its own (docs/porting/desktop-performance.md,
//! sections 8.6 and 9.155).

use super::*;
use crate::media::{immutable::ImmutableSolidColorBrush, Color};
use crate::platform::surfaces::IPlatformRenderSurface;
use crate::platform::{
    IDrawingContextLayerImpl, IOptionalFeatureProvider, IPlatformGraphicsContext, IPlatformRenderInterfaceContext,
    IRenderTarget,
};
use crate::rendering::composition::server::{KEPT_IDLE_EVICT_FRAMES, KEPT_SETTLED_FRAMES};
use crate::rendering::testing::{DrawingLog, MockDrawingContextLayerImpl, MockRenderTarget};
use std::any::{Any, TypeId};

/// A context with surfaces for what is kept, as one of a GPU.
struct SurfacesContext(DrawingLog);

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
        Rc::new(MockDrawingContextLayerImpl::new(self.0.clone(), size))
    }

    fn is_lost(&self) -> bool {
        false
    }

    fn max_offscreen_render_target_pixel_size(&self) -> Option<PixelSize> {
        Some(PixelSize::new(4096, 4096))
    }

    fn dispose(&self) {}
}

/// A panel under a glass pane that moves in each frame, so that what is below the pane is drawn again unchanged.
struct Glass {
    s: CompositorCanvas,
    panel: Ref<TestBorder>,
    pane: Ref<TestBorder>,
    moved: Cell<f64>,
}

impl Glass {
    fn new() -> Self {
        let s = CompositorCanvas::with_size_and_setup(Size::new(1000.0, 1000.0), |render_interface| {
            render_interface.set_backend_context_factory(
                |log: &DrawingLog, _: Option<Rc<dyn IPlatformGraphicsContext>>| {
                    let context: Rc<dyn IPlatformRenderInterfaceContext> = Rc::new(SurfacesContext(log.clone()));
                    context
                },
            );
        });
        let panel = layer(Rect::new(0.0, 0.0, 600.0, 100.0));
        let pane = layer(Rect::new(0.0, 0.0, 600.0, 100.0));
        pane.set_background(Some(Rc::new(ImmutableSolidColorBrush::new(Color::from_argb(40, 0, 0, 0)))));
        s.canvas.add(&panel);
        s.canvas.add(&pane);
        s.run_jobs();
        Self { s, panel, pane, moved: Cell::new(0.0) }
    }

    /// Draws a frame with the pane over `width` of the panel, and returns how many tiles it drew.
    fn frame(&self, width: f64) -> usize {
        self.moved.set(1.0 - self.moved.get());
        self.pane.set_bounds(Rect::new(0.0, self.moved.get(), width, 90.0));
        self.tiles_drawn()
    }

    fn tiles_drawn(&self) -> usize {
        let log = self.s.render_interface.log();
        log.clear();
        self.s.run_jobs();
        log.count("DrawRectangle Red")
    }
}

/// A visual with a composition visual of its own.
fn layer(bounds: Rect) -> Ref<TestBorder> {
    let visual = TestBorder::new();
    visual.layer.set(true);
    visual.set_bounds(bounds);
    visual
}

/// Forty tiles, on a card at `x`.
fn card(x: f64) -> Ref<TestBorder> {
    let card = layer(Rect::new(x, 0.0, 200.0, 100.0));
    add_tiles(&card);
    card
}

fn add_tiles(to: &Ref<TestBorder>) {
    for i in 0..40 {
        to.add(&TestBorder::filled((i % 10) as f64 * 18.0, (i / 10) as f64 * 22.0, 16.0, 18.0));
    }
}

/// Section 9.155: the panel cannot be kept while a card of it is, and does not stand in the way of its other cards.
#[test]
fn a_card_is_kept_beside_one_that_is_kept_already() {
    let glass = Glass::new();
    let (first, second) = (card(0.0), card(300.0));
    glass.panel.add(&first);
    glass.panel.add(&second);
    glass.s.run_jobs();

    // The first card moves until it is kept; the second is not drawn meanwhile.
    for frame in 0..KEPT_SETTLED_FRAMES + 3 {
        first.set_bounds(Rect::new(f64::from(frame % 2), 0.0, 200.0, 100.0));
        glass.tiles_drawn();
    }
    first.set_bounds(Rect::new(4.0, 0.0, 200.0, 100.0));
    assert_eq!(0, glass.tiles_drawn(), "the first card is kept");

    assert_eq!(40, glass.frame(600.0), "the second one is not yet");
    for _ in 0..KEPT_SETTLED_FRAMES + 2 {
        glass.frame(600.0);
    }
    assert_eq!(0, glass.frame(600.0), "and is after as many frames as any other");
}

/// What shows the picture behind it is another one wherever something else is behind, and has none in a surface of its own: no part
/// with such a drawing is kept, whichever way it is drawn, and none above it. One beside it is.
#[test]
fn what_shows_what_is_behind_it_is_not_kept() {
    use crate::rendering::composition::{CompositionBrush, ElementComposition};
    type Shows = fn(&Glass, &Ref<TestBorder>);
    fn show_brush(glass: &Glass, card: &Ref<TestBorder>, brush: Rc<CompositionBrush>) {
        let sprite = glass.s.compositor.create_sprite_visual();
        sprite.set_size(crate::Vector::new(100.0, 50.0));
        sprite.set_brush(Some(brush));
        ElementComposition::set_element_child_visual(card, Some((*sprite).clone()));
    }
    let ways: [(&str, Shows); 4] = [
        ("a fill", |glass, card| {
            card.set_background(Some((*glass.s.compositor.create_backdrop_brush()).clone().as_brush()));
        }),
        ("a fill far below", |glass, card| {
            let (outer, inner) = (layer(Rect::new(0.0, 0.0, 100.0, 50.0)), TestBorder::filled(5.0, 5.0, 50.0, 20.0));
            inner.set_background(Some((*glass.s.compositor.create_backdrop_brush()).clone().as_brush()));
            outer.add(&inner);
            card.add(&outer);
        }),
        ("a visual of the compositor", |glass, card| {
            show_brush(glass, card, (*glass.s.compositor.create_backdrop_brush()).clone());
        }),
        ("what the window shows of the desktop", |glass, card| {
            show_brush(glass, card, (*glass.s.compositor.create_host_backdrop_brush()).clone());
        }),
    ];
    for (what, shows) in ways {
        let glass = Glass::new();
        let sheet = card(0.0);
        shows(&glass, &sheet);
        glass.panel.add(&sheet);
        let beside = layer(Rect::new(300.0, 0.0, 200.0, 100.0));
        for i in 0..40 {
            let tile = TestBorder::filled((i % 10) as f64 * 18.0, (i / 10) as f64 * 22.0, 16.0, 18.0);
            tile.set_background(Some(Brushes::green()));
            beside.add(&tile);
        }
        glass.panel.add(&beside);
        for _ in 0..3 * KEPT_SETTLED_FRAMES {
            // A backdrop far below shows some of the sheet a second time.
            assert!(glass.frame(600.0) >= 40, "{what}: the sheet is drawn in each frame");
        }
        assert_eq!(0, glass.s.render_interface.log().count("DrawRectangle Green"), "{what}: the card beside it is kept");
    }
}

/// The same for a part whose drawing that shows what is behind it was cut away in all frames before: it is found when the surface is
/// made, and the picture has what is behind it when it comes into view.
#[test]
fn what_shows_what_is_behind_it_out_of_view_is_not_kept() {
    let glass = Glass::new();
    // Green tiles are what is behind.
    let behind = TestBorder::filled(0.0, 0.0, 600.0, 100.0);
    behind.set_background(Some(Brushes::green()));
    let window = layer(Rect::new(0.0, 0.0, 200.0, 100.0));
    window.set_clip_to_bounds(true);
    let sheet = layer(Rect::new(0.0, 0.0, 400.0, 100.0));
    add_tiles(&sheet);
    let acrylic = TestBorder::filled(220.0, 0.0, 100.0, 50.0);
    acrylic.set_background(Some((*glass.s.compositor.create_backdrop_brush()).clone().as_brush()));
    sheet.add(&acrylic);
    window.add(&sheet);
    glass.panel.add(&behind);
    glass.panel.add(&window);
    for _ in 0..3 * KEPT_SETTLED_FRAMES {
        glass.frame(200.0);
    }
    let log = glass.s.render_interface.log();
    glass.frame(200.0);
    let without = log.count("DrawRectangle Green");
    sheet.set_bounds(Rect::new(-200.0, 0.0, 400.0, 100.0));
    glass.tiles_drawn();
    assert!(log.count("DrawRectangle Green") > without, "what is behind is drawn for the sheet as well: {:?}", log.entries());
}

/// A frame that draws little of a card, as one that moved its pixels, does not begin the count of the others again.
#[test]
fn a_card_of_which_only_some_frames_draw_much_is_kept() {
    let glass = Glass::new();
    glass.panel.add(&card(0.0));
    glass.s.run_jobs();
    for _ in 0..KEPT_SETTLED_FRAMES + 3 {
        // The pane leaves the card but for the tiles at its left, and is over all of it again.
        glass.frame(600.0);
        glass.frame(10.0);
        glass.frame(10.0);
    }
    assert_eq!(0, glass.frame(600.0));
}

/// A panel that was passed over for a card of it is kept whole some time after the card is gone.
#[test]
fn a_panel_is_kept_whole_when_nothing_in_it_is_kept_any_more() {
    let glass = Glass::new();
    let moving = card(0.0);
    glass.panel.add(&moving);
    glass.panel.add(&card(300.0));
    for frame in 0..KEPT_SETTLED_FRAMES + 3 {
        moving.set_bounds(Rect::new(f64::from(frame % 2), 0.0, 200.0, 100.0));
        glass.tiles_drawn();
    }
    glass.frame(600.0);
    glass.panel.visual_children().clear();
    // Tiles of the panel itself: none of them is worth a surface.
    add_tiles(&glass.panel);
    assert_eq!(40, glass.frame(600.0));
    for _ in 0..KEPT_IDLE_EVICT_FRAMES + u64::from(KEPT_SETTLED_FRAMES) + 4 {
        glass.frame(600.0);
    }
    assert_eq!(0, glass.frame(600.0));
}

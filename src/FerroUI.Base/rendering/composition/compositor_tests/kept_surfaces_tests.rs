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

//! Which unchanged content the compositor keeps in a surface of its own (docs/porting/desktop-performance.md,
//! sections 8.6 and 9.155).

use super::moved_pixels_tests::{own_drawing, taken};
use super::*;
use crate::media::{immutable::ImmutableSolidColorBrush, Color, ImmutableBlurEffect};
use crate::platform::surfaces::IPlatformRenderSurface;
use crate::platform::{
    IDrawingContextLayerImpl, IOptionalFeatureProvider, IPlatformGraphicsContext, IPlatformRenderInterfaceContext,
    IRenderTarget,
};
use crate::rendering::composition::server::{
    with_application_drawings, KEPT_IDLE_EVICT_FRAMES, KEPT_MOVES_FOR, KEPT_SETTLED_FRAMES,
};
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
        self.0.push("Surface");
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
        let s = CompositorCanvas::with_size_and_setup(Size::new(1000.0, 1000.0), has_surfaces);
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

fn has_surfaces(render_interface: &MockPlatformRenderInterface) {
    render_interface.set_backend_context_factory(|log: &DrawingLog, _: Option<Rc<dyn IPlatformGraphicsContext>>| {
        let context: Rc<dyn IPlatformRenderInterfaceContext> = Rc::new(SurfacesContext(log.clone()));
        context
    });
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

/// `count` tiles in rows of 40, on a card of the size `width`, `height`.
fn card_of(count: usize, (width, height): (f64, f64)) -> Ref<TestBorder> {
    let card = layer(Rect::new(0.0, 0.0, width, height));
    let (across, down) = (width / 40.0, height / count.div_ceil(40) as f64);
    for i in 0..count {
        card.add(&TestBorder::filled((i % 40) as f64 * across, (i / 40) as f64 * down, across - 1.0, down - 1.0));
    }
    card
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
    let ways: [(&str, Shows); 5] = [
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
        ("the place of a native view", |_, card| {
            card.add(&super::places_below_surface_tests::view_host());
        }),
    ];
    // Where an application draws by itself, most such parts are not kept for that alone.
    let mut kept = Vec::new();
    for (applications, (what, shows)) in [false, true].into_iter().flat_map(|applications| ways.map(|way| (applications, way))) {
        with_application_drawings(applications, || {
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
            // A backdrop far below shows some of the sheet a second time.
            if (0..3 * KEPT_SETTLED_FRAMES).filter(|_| glass.frame(600.0) < 40).count() != 0 {
                kept.push((what, applications));
            }
            assert_eq!(0, glass.s.render_interface.log().count("DrawRectangle Green"), "{what}: the card beside it is kept");
        });
    }
    assert!(kept.is_empty(), "the sheet is drawn in each frame, and not kept with {kept:?}");
}

/// The same for a part whose drawing that shows what is behind it was cut away in all frames before: it is found when the surface is
/// made, and the picture has what is behind it when it comes into view.
#[test]
fn what_shows_what_is_behind_it_out_of_view_is_not_kept() {
    for applications in [false, true] {
        with_application_drawings(applications, shows_what_is_behind_it_when_it_comes_into_view);
    }
}

fn shows_what_is_behind_it_when_it_comes_into_view() {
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
    // It is another one in each frame, so what holds it and the sheet is not kept instead of the sheet.
    let clock = TestBorder::filled(185.0, 90.0, 10.0, 5.0);
    window.add(&clock);
    glass.panel.add(&behind);
    glass.panel.add(&window);
    let frame = |index: usize| {
        clock.set_background(Some(if index % 2 == 0 { Brushes::blue() } else { Brushes::yellow() }));
        glass.frame(200.0)
    };
    let kept = (0..3 * KEPT_SETTLED_FRAMES as usize).filter(|index| frame(*index) < 40).count();
    let log = glass.s.render_interface.log();
    let without = log.count("DrawRectangle Green");
    sheet.set_bounds(Rect::new(-200.0, 0.0, 400.0, 100.0));
    glass.tiles_drawn();
    assert_eq!(0, kept, "the sheet is drawn in each frame");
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

/// What an application draws by itself may be another picture in each frame and at each place, and nobody says so: it is drawn in each frame, at the place in the
/// window where it is, and what is beside it is kept.
#[test]
fn what_an_application_draws_by_itself_is_not_kept() {
    let glass = Glass::new();
    let (first, second) = (card(0.0), card(300.0));
    let (drawing, places) = own_drawing(Rect::new(20.0, 30.0, 30.0, 8.0));
    first.add(&drawing);
    glass.panel.add(&first);
    glass.panel.add(&second);
    glass.s.run_jobs();
    for _ in 0..4 * KEPT_SETTLED_FRAMES {
        glass.frame(600.0);
    }
    for x in [0.0, 0.0, 3.0, 5.0, 5.0] {
        first.set_bounds(Rect::new(x, 0.0, 200.0, 100.0));
        taken(&places);
        assert_eq!(40, glass.frame(600.0), "the second card is kept, and the first one is not");
        let places = taken(&places);
        assert!(!places.is_empty() && places.iter().all(|at| *at == (20.0 + x, 30.0)), "drawn at {places:?} with the card at {x}");
    }
}

/// Section 9.188: how soon a visual has its surface follows from how much of it is drawn again, not from a number of frames.
#[test]
fn a_card_with_many_tiles_is_drawn_whole_three_times_at_most() {
    let glass = Glass::new();
    glass.panel.add(&card_of(400, (600.0, 80.0)));
    glass.s.render_interface.log().clear();
    let first = glass.tiles_drawn();
    let drawn: usize = (0..20).map(|_| glass.frame(600.0)).sum();
    assert_eq!((400, 800), (first, drawn), "drawn, drawn again, and drawn into its surface");
}

/// Section 9.219: what comes into sight of something that moves is drawn into its surface then, and once. So no frame draws more
/// than a part of a card that slides in, from whichever side it comes.
#[test]
fn a_card_that_slides_into_sight_is_drawn_part_by_part() {
    for (from, step) in [((0.0, -80.0), (0.0, 2.5)), ((0.0, 1000.0), (0.0, -2.5)), ((-600.0, 0.0), (18.75, 0.0)), ((1000.0, 0.0), (-18.75, 0.0))] {
        let s = CompositorCanvas::with_size_and_setup(Size::new(1000.0, 1000.0), has_surfaces);
        let card = card_of(400, (600.0, 80.0));
        s.canvas.add(&card);
        let log = s.render_interface.log();
        let mut frame = |at: u32| {
            card.set_bounds(Rect::new(from.0 + f64::from(at) * step.0, from.1 + f64::from(at) * step.1, 600.0, 80.0));
            log.clear();
            s.run_jobs();
            log.count("DrawRectangle Red")
        };
        let drawn: Vec<usize> = (0..=32).map(&mut frame).collect();
        let (all, most) = (drawn.iter().sum::<usize>(), drawn.iter().max());
        assert!(all <= 800 && most <= Some(&130), "from {from:?}: {all} in all, in each frame {drawn:?}");
        // All of it is in the surface then.
        assert_eq!(0, (24..40).map(&mut frame).sum::<usize>(), "from {from:?}");
    }
}

/// As above: what is never seen of something that is kept is never drawn.
#[test]
fn what_is_not_seen_of_a_card_is_not_drawn_into_its_surface() {
    let glass = Glass::new();
    // Three of its ten rows are above the window.
    glass.panel.set_bounds(Rect::new(0.0, -24.0, 600.0, 100.0));
    glass.panel.add(&card_of(400, (600.0, 80.0)));
    glass.s.render_interface.log().clear();
    let first = glass.tiles_drawn();
    let drawn: usize = (0..20).map(|_| glass.frame(600.0)).sum();
    // The surface has the seven that are seen and the one above them, which is in the same block of 16 pixels.
    assert_eq!((280, 280 + 320), (first, drawn), "drawn, drawn again, and drawn into its surface");
}

/// As above: an effect shows what is beside a part of the card in it, and what is outside of a part is not drawn. So such a card is drawn
/// into its surface at once.
#[test]
fn a_card_with_an_effect_is_drawn_into_its_surface_at_once() {
    let glass = Glass::new();
    // Three of its ten rows are above the window.
    glass.panel.set_bounds(Rect::new(0.0, -24.0, 600.0, 100.0));
    let card = card_of(400, (600.0, 80.0));
    let glow = layer(Rect::new(0.0, 0.0, 300.0, 80.0));
    glow.add(&TestBorder::filled(10.0, 20.0, 40.0, 40.0));
    glow.set_effect(Some(Rc::new(ImmutableBlurEffect::new(6.0))));
    card.add(&glow);
    glass.panel.add(&card);
    glass.s.render_interface.log().clear();
    glass.tiles_drawn();
    let drawn: Vec<usize> = (0..4).map(|_| glass.frame(600.0)).collect();
    assert_eq!(vec![281, 401, 0, 0], drawn, "drawn again, and all of it drawn into its surface");
    glass.panel.set_bounds(Rect::new(0.0, 0.0, 600.0, 100.0));
    assert_eq!(0, glass.tiles_drawn(), "what comes into sight is there");
}

/// A surface that is dropped before it was drawn from was made for nothing. A visual to which that happens is not kept so soon again.
#[test]
fn a_card_that_changes_whenever_it_has_a_surface_is_kept_less_and_less_often() {
    let glass = Glass::new();
    let card = card_of(400, (600.0, 80.0));
    let live = TestBorder::filled(0.0, 81.0, 5.0, 5.0);
    card.add(&live);
    glass.panel.add(&card);
    glass.s.run_jobs();
    let log = glass.s.render_interface.log().clone();
    let mut surfaces = 0;
    for frame in 0..90 {
        if frame % 3 == 0 {
            live.set_background(Some(if frame % 2 == 0 { Brushes::blue() } else { Brushes::green() }));
        }
        assert_eq!(400, glass.frame(600.0));
        surfaces += log.count("Surface");
    }
    assert!(surfaces <= 1, "{surfaces} surfaces were made for nothing");
    // Without the changes it has one, which is of use, and has the next one as soon as any other.
    for _ in 0..20 {
        glass.frame(600.0);
    }
    assert_eq!(0, glass.frame(600.0));
    live.set_background(Some(Brushes::blue()));
    for _ in 0..3 {
        glass.frame(600.0);
    }
    assert_eq!(0, glass.frame(600.0));
}

/// Where there is no room for the surfaces of all, those that are drawn from in each frame stay.
#[test]
fn a_surface_that_is_in_use_does_not_go_for_another_one() {
    let glass = Glass::new();
    // The panel is too wide to be kept whole. Four of the cards fill the room there is for surfaces.
    glass.panel.add(&TestBorder::filled(5000.0, 0.0, 10.0, 10.0));
    for _ in 0..6 {
        let card = card_of(40, (1000.0, 1000.0));
        glass.panel.add(&card);
    }
    glass.s.run_jobs();
    for _ in 0..2 * KEPT_SETTLED_FRAMES {
        glass.frame(1000.0);
    }
    for _ in 0..5 {
        assert_eq!(2 * 40, glass.frame(1000.0), "the two there is no room for");
    }
}

/// Section 9.194: a surface has the pixels of the window at the place it was made for. A visual that moves is drawn from it between
/// the pixels, and exactly as soon as it rests.
#[test]
fn what_is_kept_is_drawn_on_the_pixels_of_the_window_where_it_rests() {
    let glass = Glass::new();
    add_tiles(&glass.panel);
    let place = |x: f64| glass.panel.set_bounds(Rect::new(x, 0.0, 600.0, 100.0));
    place(0.5);
    for _ in 0..KEPT_SETTLED_FRAMES + 3 {
        glass.frame(600.0);
    }
    let log = glass.s.render_interface.log();
    assert_eq!(0, glass.frame(600.0), "the panel is kept");
    let from_half_a_pixel = "DrawBitmap 1 0, 0, 179, 84 -0.5, 0, 179, 84";
    assert_eq!(1, log.count(from_half_a_pixel), "with half a pixel at its edge, as in the window: {:?}", log.entries());

    place(1.0);
    assert_eq!(0, glass.tiles_drawn(), "it moves");
    assert_eq!(1, log.count(from_half_a_pixel), "{:?}", log.entries());

    std::thread::sleep(KEPT_MOVES_FOR);
    glass.tiles_drawn();
    assert_eq!(40, glass.tiles_drawn(), "it rests");
    assert_eq!(1, log.count("DrawBitmap 1 0, 0, 178, 84 0, 0, 178, 84"), "{:?}", log.entries());
    glass.tiles_drawn();
    assert!(log.entries().is_empty(), "and is drawn no more: {:?}", log.entries());
}

/// Section 9.219: a large card that comes to rest between the pixels is drawn in the window, in one frame. Its surface stays for when
/// it goes on, and it gets another one if it is drawn there again.
#[test]
fn a_large_card_that_rests_between_the_pixels_is_drawn_once_and_keeps_its_surface() {
    let glass = Glass::new();
    glass.panel.add(&card_of(1200, (600.0, 90.0)));
    let place = |x: f64| glass.panel.set_bounds(Rect::new(x, 0.0, 600.0, 100.0));
    for _ in 0..5 {
        glass.frame(600.0);
    }
    assert_eq!(0, glass.frame(600.0), "the panel is kept");
    let log = glass.s.render_interface.log();
    let from_surfaces = || log.entries().iter().filter(|entry| entry.starts_with("DrawBitmap")).count();
    for x in [0.5, 1.75, 7.25] {
        place(x);
        assert_eq!((0, 1), (glass.tiles_drawn(), from_surfaces()), "it moves to {x}");
        std::thread::sleep(KEPT_MOVES_FOR);
        assert_eq!(0, glass.tiles_drawn(), "it rests at {x}");
        assert_eq!((1200, 0, 0), (glass.tiles_drawn(), from_surfaces(), log.count("Surface")), "it is exact at {x}, in the frame after that");
        glass.tiles_drawn();
        assert!(log.entries().is_empty(), "and is drawn no more: {:?}", log.entries());
    }
    // Something moves over it: drawn, drawn again, and drawn into a surface.
    let drawn: usize = (0..6).map(|_| glass.frame(600.0)).sum();
    assert_eq!((2400, 0), (drawn, glass.frame(600.0)), "it is kept as it is there");
    place(8.25);
    assert_eq!(0, glass.tiles_drawn(), "and goes on");
}

/// As above: something small changes over such a card in each frame. The second frame that needs something of the card again draws the part it
/// needs into a surface of that place, and no frame after that draws anything of the card.
#[test]
fn a_small_change_over_a_large_card_that_rests_between_the_pixels_does_not_draw_it_in_each_frame() {
    let glass = Glass::new();
    glass.panel.add(&card_of(1200, (600.0, 90.0)));
    for _ in 0..5 {
        glass.frame(600.0);
    }
    glass.panel.set_bounds(Rect::new(0.5, 0.0, 600.0, 100.0));
    // Out of the way of the card.
    glass.pane.set_bounds(Rect::new(700.0, 0.0, 10.0, 10.0));
    glass.tiles_drawn();
    std::thread::sleep(KEPT_MOVES_FOR);
    glass.tiles_drawn();
    assert_eq!(1200, glass.tiles_drawn(), "it is drawn exactly");

    let log = glass.s.render_interface.log();
    let over = |at: usize| {
        glass.pane.set_bounds(Rect::new(310.0, 30.0 + (at % 2) as f64, 6.0, 6.0));
        (glass.tiles_drawn(), log.count("Surface"))
    };
    let (comes, second) = (over(0), over(1));
    assert!(comes.0 > 0 && comes.0 <= 12 && comes.1 == 0, "{comes:?}: what is under it is drawn");
    assert!(second.0 > 0 && second.0 <= 100 && second.1 == 1, "{second:?}: a part of the card is drawn into a surface");
    for at in 2..8 {
        assert_eq!((0, 0), over(at), "{at}");
    }
}

/// As above: where something moves over the card while it comes to rest, each frame needs the card there. So it is drawn into a surface of
/// that place at once, and not in the window first.
#[test]
fn a_large_card_that_comes_to_rest_under_something_that_moves_is_drawn_once() {
    let glass = Glass::new();
    glass.panel.add(&card_of(1200, (600.0, 90.0)));
    for _ in 0..5 {
        glass.frame(600.0);
    }
    glass.panel.set_bounds(Rect::new(0.5, 0.0, 600.0, 100.0));
    let moving: usize = (0..4).map(|_| glass.frame(600.0)).sum();
    assert_eq!(0, moving, "its surface shows it between the pixels");
    std::thread::sleep(KEPT_MOVES_FOR);
    let drawn: Vec<usize> = (0..6).map(|_| glass.frame(600.0)).collect();
    assert_eq!(1200, drawn.iter().sum::<usize>(), "drawn once: {drawn:?}");
}

/// As above: a row or a card that moves by whole pixels of the window, whatever the scale is and wherever between them it was when its
/// surface was made, is drawn from that surface at each place, and nothing is drawn when it rests.
#[test]
fn what_is_kept_and_moves_by_whole_pixels_keeps_its_surface() {
    // The scale, where the surface is made, and how far one step goes.
    for (scale, first, step) in [(1.0, 0.0, 1.0), (1.0, 0.5, 3.0), (1.25, 0.0, 0.8), (1.25, 2.0, 4.0)] {
        let case = format!("{scale} {first}");
        let glass = Glass::new();
        add_tiles(&glass.panel);
        glass.s.source.scaling.set(scale);
        let place = |x: f64| glass.panel.set_bounds(Rect::new(x, 0.0, 600.0, 100.0));
        place(first);
        for _ in 0..KEPT_SETTLED_FRAMES + 3 {
            glass.frame(600.0);
        }
        assert_eq!(0, glass.frame(600.0), "{case}: the panel is kept");
        // The surface of the panel is smaller than that of the window.
        let log = glass.s.render_interface.log();
        let from_surfaces = || -> Vec<String> {
            let width = |entry: &str| entry.split(", ").nth(2).and_then(|width| width.parse::<f64>().ok());
            let entries = log.entries().into_iter().filter(|entry| entry.starts_with("DrawBitmap"));
            entries.filter(|entry| width(entry).is_some_and(|width| width < 500.0)).collect()
        };
        let as_it_was = from_surfaces();
        assert_eq!(1, as_it_was.len(), "{case}: {:?}", log.entries());

        for steps in 1..=20 {
            place(first + f64::from(steps) * step);
            assert_eq!((0, 0), (glass.tiles_drawn(), log.count("Surface")), "{case}: {steps}");
            assert_eq!(as_it_was, from_surfaces(), "{case}: {steps}");
        }
        std::thread::sleep(KEPT_MOVES_FOR);
        for _ in 0..3 {
            glass.tiles_drawn();
            assert!(log.entries().is_empty(), "{case}: it rests: {:?}", log.entries());
        }
    }
}

/// As above: a kept visual is clipped to its bounds in its surface, where the clip cuts what it cuts in the window. Around the surface it
/// cuts that, which is another shape: between two pixels that is another row of them.
#[test]
fn what_is_kept_is_clipped_in_its_surface() {
    let glass = Glass::new();
    add_tiles(&glass.panel);
    let log = glass.s.render_interface.log();
    let size = |height: f64| glass.panel.set_bounds(Rect::new(0.0, 0.0, 600.0, height));
    // The last tiles end at 84.
    size(80.0);
    glass.panel.set_clip_to_bounds(true);
    let clip = "PushClip 0, 0, 600, 80";
    glass.frame(600.0);
    assert_eq!(1, log.count(clip), "{:?}", log.entries());
    for _ in 0..KEPT_SETTLED_FRAMES + 3 {
        glass.frame(600.0);
    }
    assert_eq!((0, 0), (glass.frame(600.0), log.count(clip)), "the panel is kept: {:?}", log.entries());
    assert_eq!(1, log.count("DrawBitmap 1 0, 0, 178, 80 0, 0, 178, 80"), "{:?}", log.entries());

    size(100.0);
    for _ in 0..KEPT_SETTLED_FRAMES + 3 {
        glass.frame(600.0);
    }
    for height in [100.0, 110.0, 90.0] {
        size(height);
        assert_eq!(0, glass.frame(600.0), "{height}: nothing is cut");
    }
    size(84.25);
    assert_eq!(40, glass.frame(600.0), "the clip is in the last row of pixels");
    assert_eq!(1, log.count("PushClip 0, 0, 600, 84.25"), "{:?}", log.entries());
    assert_eq!((0, 0), (glass.frame(600.0), log.count("PushClip 0, 0, 600, 84.25")), "{:?}", log.entries());
}

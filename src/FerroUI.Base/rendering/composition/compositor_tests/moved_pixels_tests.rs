//! What moved by whole pixels is moved in the layer and not drawn again (docs/porting/desktop-performance.md, section 9.152): how much a frame
//! draws then, and when nothing is moved. That the pixels are the right ones is what the random histories show (`tree_history_tests.rs`).

use super::*;
use crate::media::{ImmediateDrawingContext, ImmutableBlurEffect};
use crate::rendering::composition::server::move_all_visuals;
use crate::rendering::composition::{CompositionCustomVisualHandler, ICompositionCustomVisualHandler};
use crate::rendering::scene_graph::ICustomDrawOperation;
use std::sync::Mutex;

const ROW: f64 = 10.0;

/// A window of 400 x 400 with a list in it, at 50, 50 and 300 x 300, over a background of one color.
struct Page {
    // Dropped before the canvas.
    content: Ref<TestBorder>,
    viewport: Ref<TestBorder>,
    s: CompositorCanvas,
}

impl Page {
    fn new() -> Page {
        Self::with_setup(|_| {})
    }

    fn with_setup(setup: impl FnOnce(&MockPlatformRenderInterface)) -> Page {
        move_all_visuals(false);
        let options = crate::rendering::composition::CompositionOptions {
            use_region_dirty_rect_clipping: Some(true),
            ..Default::default()
        };
        let s = CompositorCanvas::with_options(Size::new(400.0, 400.0), Some(options), |interface| {
            interface.log().move_layer_pixels(true);
            interface.log().draw_rects_freely(true);
            setup(interface);
        });
        s.canvas.set_background(Some(Brushes::white()));
        let viewport = TestBorder::filled(50.0, 50.0, 300.0, 300.0);
        viewport.set_background(Some(Brushes::blue()));
        viewport.set_clip_to_bounds(true);
        viewport.layer.set(true);
        s.canvas.add(&viewport);
        // 200 rows of two drawings each.
        let content = TestBorder::new();
        content.set_bounds(Rect::new(0.0, 0.0, 300.0, 200.0 * ROW));
        content.layer.set(true);
        for index in 0..200 {
            let row = TestBorder::filled(0.0, f64::from(index) * ROW, 300.0, ROW);
            row.set_background(Some(if index % 2 == 0 { Brushes::red() } else { Brushes::green() }));
            let cell = TestBorder::filled(5.0, 2.0, 40.0, 6.0);
            cell.set_background(Some(Brushes::black()));
            row.add(&cell);
            content.add(&row);
        }
        viewport.add(&content);
        let list = Page { content, viewport, s };
        // Nothing is moved in the first frames, and nothing waits after them.
        list.s.run_jobs();
        list.s.run_jobs();
        list.s.render_interface.log().clear();
        list
    }

    /// The content of the list is `x`, `y` from where it was. The next frame shows it.
    fn scroll(&self, x: f64, y: f64) {
        self.content.set_bounds(self.content.bounds().translate(Vector::new(x, y)));
    }

    /// Draws the next frame: how many pixels were moved, as they are logged, and how many rectangles were drawn.
    fn frame(&self) -> (Vec<String>, usize) {
        self.s.run_jobs();
        let entries = self.s.render_interface.log().take();
        let moves = entries.iter().filter(|entry| entry.starts_with("MovePixels ")).cloned().collect();
        (moves, entries.iter().filter(|entry| entry.starts_with("DrawRectangle ")).count())
    }
}

/// Most of what a list shows is where it was, but for the scroll: only the rows that came into view are drawn.
#[test]
fn a_scrolled_list_draws_what_came_into_view() {
    let list = Page::new();
    list.scroll(0.0, -ROW);
    let (moves, drawn) = list.frame();
    assert_eq!(moves, ["MovePixels 50, 50, 300, 300 by 0, -10"]);
    // The strip is in one cell of the dirty area, or two: of the 30 rows few are drawn, and what is below the list.
    assert!(drawn < 24, "{drawn} rectangles are drawn");
    // And back, and by some rows at a time.
    list.scroll(0.0, ROW);
    assert_eq!(list.frame().0, ["MovePixels 50, 50, 300, 300 by 0, 10"]);
    list.scroll(0.0, -5.0 * ROW);
    assert_eq!(list.frame().0, ["MovePixels 50, 50, 300, 300 by 0, -50"]);
}

/// The same list where the layer moves nothing is drawn whole: the test above counts what the move saves.
#[test]
fn a_scrolled_list_is_drawn_whole_where_the_layer_moves_nothing() {
    let list = Page::new();
    list.s.render_interface.log().move_layer_pixels(false);
    list.scroll(0.0, -ROW);
    let (moves, drawn) = list.frame();
    assert_eq!(moves, [] as [String; 0]);
    assert!(drawn >= 60, "{drawn} rectangles are drawn");
}

/// What lies over the list and does not move is drawn where it is and where it was moved to, and no more of the list for it.
#[test]
fn what_lies_over_a_scrolled_list_is_drawn_again() {
    let list = Page::new();
    let badge = TestBorder::layer(200.0, 200.0, 20.0, 20.0);
    badge.set_background(Some(Brushes::purple()));
    list.s.canvas.add(&badge);
    list.frame();
    let without = {
        list.scroll(0.0, -ROW);
        list.frame()
    };
    assert_eq!(without.0.len(), 1);
    assert!(without.1 < 40, "{} rectangles are drawn", without.1);
    // A bar over the whole height of the list, of one color, is the same after the move: it costs nothing.
    list.s.canvas.remove(&badge);
    let bar = TestBorder::layer(340.0, 0.0, 10.0, 400.0);
    list.s.canvas.add(&bar);
    list.frame();
    list.scroll(0.0, -ROW);
    let (moves, drawn) = list.frame();
    assert_eq!(moves.len(), 1);
    assert!(drawn < 24, "{drawn} rectangles are drawn");
}

/// A panel of many small drawings, 10 beside each other, in a clip of `height`.
fn cells(x: f64, y: f64, height: f64) -> Ref<TestBorder> {
    let panel = TestBorder::layer(x, y, 100.0, height);
    panel.set_clip_to_bounds(true);
    for index in 0..100 {
        let cell = TestBorder::filled(f64::from(index % 10) * 10.0, f64::from(index / 10) * 10.0, 7.5, 7.5);
        cell.set_background(Some(Brushes::black()));
        panel.add(&cell);
    }
    panel
}

/// What ends where the list begins is not in its way: a clip there cuts the edges of its drawings, and none is seen in the list.
#[test]
fn what_is_clipped_at_the_edge_of_a_scrolled_list_costs_nothing() {
    let drawn = [false, true].map(|has_neighbour| {
        let list = Page::new();
        if has_neighbour {
            // Its cells go through the edge, and one row of them ends there.
            list.s.canvas.add(&cells(60.0, 5.0, 45.0));
            list.s.canvas.add(&cells(180.0, 2.5, 47.5));
        }
        list.frame();
        list.scroll(0.0, -ROW);
        let (moves, drawn) = list.frame();
        assert_eq!(moves.len(), 1, "with a neighbour: {has_neighbour}");
        drawn
    });
    assert_eq!(drawn[0], drawn[1]);
}

/// Many things over a part of the list are drawn again, and the rest of the list is not.
#[test]
fn many_things_over_a_scrolled_list_are_in_the_way_only_where_they_are() {
    let list = Page::new();
    list.s.canvas.add(&cells(200.0, 200.0, 100.0));
    list.frame();
    list.scroll(0.0, -ROW);
    let (moves, drawn) = list.frame();
    assert_eq!(moves.len(), 1);
    // The cells, the rows behind them and what came into view.
    assert!((100..160).contains(&drawn), "{drawn} rectangles are drawn");
}

/// Hundreds of things that change beside a list, in the frame in which it is scrolled, do not have it drawn whole.
#[test]
fn many_things_that_change_beside_a_scrolled_list_do_not_have_it_drawn() {
    let list = Page::new();
    // On both sides of it, one after the other in the tree.
    let beside: Vec<_> = (0..500)
        .map(|index| {
            let (side, place) = (index % 2, index / 2);
            let (x, y) = (f64::from(side * 360 + place % 5 * 7), f64::from(place / 5 * 8));
            let cell = TestBorder::filled(x, y, 5.0, 5.0);
            cell.set_background(Some(Brushes::black()));
            list.s.canvas.add(&cell);
            cell
        })
        .collect();
    list.frame();
    beside.iter().for_each(|cell| cell.set_background(Some(Brushes::purple())));
    list.scroll(0.0, -ROW);
    let (moves, drawn) = list.frame();
    assert_eq!(moves.len(), 1);
    // They, what is behind them and what came into view.
    assert!((500..540).contains(&drawn), "{drawn} rectangles are drawn");
}

/// A row that changes in the frame that scrolls is drawn with what came into view.
#[test]
fn a_row_that_changes_in_a_scrolled_list_is_drawn_and_the_others_are_not() {
    let list = Page::new();
    let row = list.content.visual_children().get(12);
    let row = row.downcast_ref::<TestBorder>().expect("a row is a border");
    row.set_background(Some(Brushes::purple()));
    list.scroll(0.0, -ROW);
    let (moves, drawn) = list.frame();
    assert_eq!(moves.len(), 1);
    assert!(drawn < 40, "{drawn} rectangles are drawn");
}

/// Where in the window the drawing was made each time, as an application is told it.
pub(super) type Places = Arc<Mutex<Vec<(f64, f64)>>>;

fn note_place(places: &Places, context: &mut ImmediateDrawingContext<'_>) {
    // The transform of the context itself counts from the drawing.
    let transform = context.platform_impl().transform();
    places.lock().expect("nothing panics with it").push((transform.m31, transform.m32));
}

/// What an application draws by itself in the bounds of a visual, which may be another picture at each place of the window.
struct OwnOperation {
    bounds: Rect,
    places: Places,
}

impl ICustomDrawOperation for OwnOperation {
    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn hit_test(&self, _point: Point) -> bool {
        false
    }

    fn render(&self, context: &mut ImmediateDrawingContext<'_>) {
        note_place(&self.places, context);
    }

    fn equals(&self, _other: &dyn ICustomDrawOperation) -> bool {
        false
    }

    fn dispose(&self) {}
}

/// A visual with such a drawing.
#[repr(C)]
pub(super) struct OwnDrawing {
    base: Visual,
    places: Places,
}

ferro_class!(OwnDrawing: Visual);
ferro_impl_classes!(OwnDrawing: FerroObjectImpl, StyledElementImpl);

#[crate::ferro_override]
impl VisualImpl for OwnDrawing {
    fn render(this: &Self, context: &mut DrawingContext) {
        let bounds = Rect::from_size(this.bounds().size());
        let operation: Arc<dyn ICustomDrawOperation> = Arc::new(OwnOperation { bounds, places: this.places.clone() });
        context.custom(&operation);
    }
}

pub(super) fn own_drawing(bounds: Rect) -> (Ref<OwnDrawing>, Places) {
    let places = Places::default();
    let drawing = instantiate(OwnDrawing { base: Visual::construct(), places: places.clone() });
    drawing.set_bounds(bounds);
    (drawing, places)
}

pub(super) fn taken(places: &Places) -> Vec<(f64, f64)> {
    std::mem::take(&mut *places.lock().expect("nothing panics with it"))
}

/// What an application draws by itself in a list is drawn at each place it is scrolled to, and with it no more of the list than what is there.
#[test]
fn what_an_application_draws_in_a_scrolled_list_is_drawn_at_its_new_place() {
    let list = Page::new();
    let (drawing, places) = own_drawing(Rect::new(100.0, 124.0, 30.0, 8.0));
    list.content.add(&drawing);
    list.frame();
    assert!(taken(&places).iter().any(|at| *at == (150.0, 174.0)));
    for (by, place) in [(-ROW, 164.0), (-ROW, 154.0), (ROW, 164.0)] {
        list.scroll(0.0, by);
        let (moves, drawn) = list.frame();
        assert_eq!(moves.len(), 1);
        assert!(drawn < 40, "{drawn} rectangles are drawn");
        let places = taken(&places);
        assert!(!places.is_empty() && places.iter().all(|at| *at == (150.0, place)), "drawn at {places:?}");
    }
    // One that is not seen is not in the way.
    drawing.set_bounds(Rect::new(100.0, 1500.0, 30.0, 8.0));
    list.frame();
    taken(&places);
    list.scroll(0.0, -ROW);
    let (moves, drawn) = list.frame();
    assert_eq!(moves.len(), 1);
    assert!(drawn < 24, "{drawn} rectangles are drawn");
    assert!(taken(&places).is_empty());
}

/// Where an application draws most of the list by itself, nothing is left that a move saves.
#[test]
fn a_list_that_an_application_draws_by_itself_is_drawn_whole() {
    let list = Page::new();
    let (drawing, places) = own_drawing(Rect::new(0.0, 0.0, 280.0, 2000.0));
    list.content.add(&drawing);
    list.frame();
    taken(&places);
    list.scroll(0.0, -ROW);
    let (moves, drawn) = list.frame();
    assert_eq!(moves, [] as [String; 0]);
    assert!(drawn >= 60, "{drawn} rectangles are drawn");
    assert_eq!(taken(&places).first(), Some(&(50.0, 40.0)));
}

/// The handler of a custom visual is an application that draws by itself, too. An effect around it shows it in more than its bounds: all that the
/// effect shows is drawn again.
#[test]
fn a_custom_visual_in_a_scrolled_list_is_drawn_at_its_new_place() {
    struct Handler {
        base: CompositionCustomVisualHandler,
        places: Places,
    }

    impl ICompositionCustomVisualHandler for Handler {
        fn handler_base(&self) -> &CompositionCustomVisualHandler {
            &self.base
        }

        fn on_render(&self, context: &mut ImmediateDrawingContext<'_>) {
            note_place(&self.places, context);
        }
    }

    for has_effect in [false, true] {
        let list = Page::new();
        let holder = TestBorder::layer(100.0, 124.0, 30.0, 8.0);
        if has_effect {
            holder.set_effect(Some(Rc::new(ImmutableBlurEffect::new(3.0))));
        }
        list.content.add(&holder);
        let places = Places::default();
        let of_handler = places.clone();
        let visual = list.s.compositor.create_custom_visual(move || {
            Rc::new(Handler { base: CompositionCustomVisualHandler::new(), places: of_handler }) as Rc<dyn ICompositionCustomVisualHandler>
        });
        visual.set_size(Vector::new(30.0, 8.0));
        ElementComposition::set_element_child_visual(&holder, Some((*visual).clone()));
        list.frame();
        list.frame();
        taken(&places);
        list.scroll(0.0, -ROW);
        let (moves, drawn) = list.frame();
        assert_eq!(moves.len(), 1, "with an effect: {has_effect}");
        assert!(drawn < 40, "{drawn} rectangles are drawn, with an effect: {has_effect}");
        let places = taken(&places);
        assert!(!places.is_empty() && places.iter().all(|at| *at == (150.0, 164.0)), "drawn at {places:?}, with an effect: {has_effect}");
    }
}

/// Where a copy would not show the same, or is not worth it, the list is drawn again as before.
#[test]
fn a_list_is_drawn_whole_where_its_pixels_cannot_be_moved() {
    type Prepare = fn(&Page);
    let cases: [(&str, Prepare); 7] = [
        ("a part of a pixel", |list| list.scroll(0.0, -9.5)),
        ("more than half of what is seen", |list| list.scroll(0.0, -200.0)),
        ("nothing", |_| {}),
        ("the opacity changes too", |list| {
            list.scroll(0.0, -ROW);
            list.content.set_opacity(0.5);
        }),
        ("the clip changes too", |list| {
            list.scroll(0.0, -ROW);
            list.viewport.set_bounds(Rect::new(50.0, 50.0, 300.0, 290.0));
        }),
        ("all is drawn again", |list| {
            list.scroll(0.0, -ROW);
            let target = list.s.renderer.composition_target().server();
            let target = list.s.compositor.server().get::<ServerCompositionTarget>(target).expect("the target is on the server");
            target.request_full_redraw();
        }),
        ("few drawings", |list| {
            let children = list.content.visual_children();
            children.remove_range(8, children.count() - 8);
            list.frame();
            list.scroll(0.0, -ROW);
        }),
    ];
    for (name, prepare) in cases {
        let list = Page::new();
        prepare(&list);
        assert_eq!(list.frame().0, [] as [String; 0], "{name}");
    }
    // An effect on the content, or around it, reads pixels beside its own.
    for is_around in [false, true] {
        let list = Page::new();
        let with_effect = if is_around { &list.viewport } else { &list.content };
        with_effect.set_effect(Some(Rc::new(ImmutableBlurEffect::new(3.0))));
        list.frame();
        list.scroll(0.0, -ROW);
        assert_eq!(list.frame().0, [] as [String; 0], "an effect, around the content: {is_around}");
    }
}

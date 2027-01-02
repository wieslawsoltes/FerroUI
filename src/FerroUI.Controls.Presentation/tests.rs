//! Tests of the controls with the pointer and the keys of a window that draws into memory.

use crate::{
    EditorTool, NodeCommand, PresentationFluentTheme, PresentationSession, SlideEditor, SlideList, MAX_ZOOM_FACTOR,
    MIN_ZOOM_FACTOR,
};
use ferroui_base::input::{Key, MouseButton, PhysicalKey, RawInputModifiers};
use ferroui_base::threading::{CancellationToken, Dispatcher};
use ferroui_base::{IntoRef, ObjectType, Point, Rect, Ref, Size, StaticType, Vector, Visual};
use ferroui_controls::{AppBuilder, Application, Control, Window};
use ferroui_drawingml::geometry::PresetShape;
use ferroui_drawingml::properties::Geometry;
use ferroui_drawingml::table::BuiltInStyle;
use ferroui_drawingml::transform::EmuRect;
use ferroui_openxml::units::pixels_to_emu;
use ferroui_openxml_charts::{ChartKind, Part, Stacking};
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessUnitTestSession, HeadlessWindowExtensions,
};
use ferroui_platform_integration::{HarfBuzzApplicationExtensions, VelloApplicationExtensions};
use ferroui_presentation::edit::{ConnectorKind, MediaFile, Selection, TextPlace};
use ferroui_presentation::model::{Presentation, Shape, ShapeContent, SheetRef};
use ferroui_themes_fluent::FluentTheme;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

/// A file that stands for a video.
pub(crate) fn video() -> MediaFile {
    MediaFile {
        data: Arc::from(&b"not really a video"[..]),
        extension: "mp4".into(),
        content_type: "video/mp4".into(),
        is_video: true,
        size: Size::new(400.0, 300.0),
        poster: Arc::from(PICTURE),
    }
}

/// All controls of a kind in something, as the tree has them.
pub(crate) fn all<T: ObjectType + StaticType>(root: &Ref<Visual>, found: &mut Vec<Ref<T>>) {
    for child in root.visual_children().to_vec() {
        if let Some(one) = child.cast::<T>() {
            found.push(one);
        }
        all(&child, found);
    }
}

/// Runs a test in the one application of the tests, one after the other.
#[track_caller]
pub(crate) fn run(test: impl FnOnce() + Send + 'static) {
    static SESSION: OnceLock<Arc<HeadlessUnitTestSession>> = OnceLock::new();
    let session = SESSION.get_or_init(|| {
        HeadlessUnitTestSession::start_new(|| {
            AppBuilder::configure::<Application>()
                .use_vello()
                .use_harfbuzz()
                .use_headless(FerroHeadlessPlatformOptions { use_headless_drawing: false, ..Default::default() })
                .after_setup(|_| {
                    let application = Application::current().unwrap();
                    application.styles().add(FluentTheme::new().as_style());
                    application.styles().add(PresentationFluentTheme::new().as_style());
                })
        })
    });
    session.dispatch(test, CancellationToken::none()).wait().expect("the test runs to its end");
}

/// Two pixels beside each other.
pub(crate) const PICTURE: &[u8] = b"\
        \x89PNG\x0d\x0a\x1a\x0a\x00\x00\x00\x0dIHDR\x00\x00\x00\x02\x00\x00\x00\x01\x08\x06\x00\x00\x00\xf4\x22\
        \x7f\x8a\x00\x00\x00\x0eIDATx\xdac\xf8\xcf\xc0\xf0\x1f\x04\x01\x10\xf8\x03\xfdS\xfd\x8f\x19\x00\x00\x00\
        \x00IEND\xaeB`\x82";

pub(crate) const NONE: RawInputModifiers = RawInputModifiers::NONE;
pub(crate) const SHIFT: RawInputModifiers = RawInputModifiers::SHIFT;
pub(crate) const CONTROL: RawInputModifiers = RawInputModifiers::CONTROL;

pub(crate) fn settle() {
    Dispatcher::ui_thread().run_jobs(None);
}

/// A window with a control and a session whose first slide is empty.
pub(crate) struct Stage<T: ferroui_base::ObjectType> {
    pub window: Ref<Window>,
    pub control: Ref<T>,
    pub session: Rc<PresentationSession>,
}

pub(crate) fn session() -> Rc<PresentationSession> {
    let mut document = Presentation::new();
    document.set_layout(0, 0, 6);
    document.change_slide(0, |sheet| sheet.shapes.clear());
    PresentationSession::new(document)
}

pub(crate) fn window_with(control: impl IntoRef<Control>, width: f64, height: f64) -> Ref<Window> {
    let window = Window::new();
    window.set_width(width);
    window.set_height(height);
    window.set_content(Some(Rc::new(control.into_ref())));
    window.show();
    settle();
    window
}

fn stage() -> Stage<SlideEditor> {
    let (session, control) = (session(), SlideEditor::new());
    control.set_session(Some(&session));
    let window = window_with(control.clone(), 1000.0, 700.0);
    Stage { window, control, session }
}

impl<T: ObjectType> Stage<T> {
    /// All controls of a kind in the window.
    pub fn all<U: ObjectType + StaticType>(&self) -> Vec<Ref<U>> {
        let mut found = Vec::new();
        all(&self.window.clone().upcast::<Visual>(), &mut found);
        found
    }

    pub fn key(&self, key: Key, modifiers: RawInputModifiers) {
        self.window.key_press(key, modifiers, PhysicalKey::None, None);
        self.window.key_release(key, modifiers, PhysicalKey::None, None);
        settle();
    }

    pub fn click_window(&self, at: Point, modifiers: RawInputModifiers) {
        self.window.mouse_move(at, modifiers);
        self.window.mouse_down(at, MouseButton::Left, modifiers);
        self.window.mouse_up(at, MouseButton::Left, modifiers);
        settle();
    }

    fn drag_window(&self, from: Point, to: Point, modifiers: RawInputModifiers) {
        self.window.mouse_move(from, NONE);
        self.window.mouse_down(from, MouseButton::Left, modifiers);
        for step in 1..=4 {
            let part = f64::from(step) / 4.0;
            let at = Point::new(from.x + (to.x - from.x) * part, from.y + (to.y - from.y) * part);
            self.window.mouse_move(at, modifiers | RawInputModifiers::LEFT_MOUSE_BUTTON);
            settle();
        }
        self.window.mouse_up(to, MouseButton::Left, modifiers);
        settle();
    }

    pub fn close(self) {
        self.window.set_content(None);
        self.window.close();
        settle();
    }
}

impl Stage<SlideEditor> {
    /// A point of the sheet in the window.
    fn at(&self, x: f64, y: f64) -> Point {
        self.control.to_viewport(Point::new(x, y))
    }

    fn click(&self, x: f64, y: f64, modifiers: RawInputModifiers) {
        self.click_window(self.at(x, y), modifiers);
    }

    fn drag(&self, from: (f64, f64), to: (f64, f64), modifiers: RawInputModifiers) {
        self.drag_window(self.at(from.0, from.1), self.at(to.0, to.1), modifiers);
    }

    fn add(&self, shape: PresetShape, x: f64, y: f64, width: f64, height: f64) -> u32 {
        let emu = pixels_to_emu;
        let drawn = Shape::drawn(Geometry::preset(shape), EmuRect::new(emu(x), emu(y), emu(width), emu(height)));
        let id = self.session.edit(|editor| {
            let id = editor.insert_shape("Insert Shape", drawn, shape.label());
            editor.select(Selection::default());
            id
        });
        settle();
        id.unwrap()
    }

    /// The place of a shape on the sheet, to a pixel.
    fn place(&self, id: u32) -> [f64; 4] {
        let bounds = self.session.read(|editor| editor.laid().shape(id).unwrap().bounds());
        [bounds.x, bounds.y, bounds.width, bounds.height].map(f64::round)
    }

    fn text(&self, id: u32) -> String {
        self.session.read(|editor| editor.sheet().shape(id).unwrap().text.as_ref().map(|text| text.text())).unwrap()
    }

    fn selected(&self) -> Vec<u32> {
        self.session.read(|editor| editor.selection().shapes.clone())
    }

    fn type_text(&self, text: &str) {
        self.window.key_text_input(text);
        settle();
    }
}

fn rectangle() -> PresetShape {
    PresetShape::from_name("rect").unwrap()
}

#[track_caller]
fn near(one: [f64; 4], two: [f64; 4]) {
    assert!(one.iter().zip(two).all(|(one, two)| (one - two).abs() <= 2.0), "{one:?} is not {two:?}");
}

#[test]
fn a_shape_is_selected_moved_and_moved_back() {
    run(|| {
        let stage = stage();
        let id = stage.add(rectangle(), 200.0, 200.0, 200.0, 100.0);
        stage.click(20.0, 20.0, NONE);
        assert!(stage.selected().is_empty());
        stage.drag((250.0, 250.0), (400.0, 330.0), NONE);
        assert_eq!(stage.selected(), [id]);
        near(stage.place(id), [350.0, 280.0, 200.0, 100.0]);
        stage.key(Key::Z, CONTROL);
        near(stage.place(id), [200.0, 200.0, 200.0, 100.0]);
        stage.key(Key::Y, CONTROL);
        near(stage.place(id), [350.0, 280.0, 200.0, 100.0]);
        stage.close();
    });
}

#[test]
fn escape_gives_up_a_drag() {
    run(|| {
        let stage = stage();
        let id = stage.add(rectangle(), 200.0, 200.0, 200.0, 100.0);
        let (from, to) = (stage.at(250.0, 250.0), stage.at(500.0, 400.0));
        stage.window.mouse_move(from, NONE);
        stage.window.mouse_down(from, MouseButton::Left, NONE);
        stage.window.mouse_move(to, RawInputModifiers::LEFT_MOUSE_BUTTON);
        settle();
        assert_ne!(stage.place(id)[0], 200.0);
        stage.key(Key::Escape, NONE);
        near(stage.place(id), [200.0, 200.0, 200.0, 100.0]);
        stage.window.mouse_up(to, MouseButton::Left, NONE);
        assert!(!stage.session.read(|editor| editor.is_in_gesture()));
        stage.close();
    });
}

#[test]
fn handles_change_the_size_and_turn() {
    run(|| {
        let stage = stage();
        let id = stage.add(rectangle(), 200.0, 200.0, 200.0, 100.0);
        stage.click(300.0, 250.0, NONE);
        stage.drag((400.0, 300.0), (500.0, 400.0), NONE);
        near(stage.place(id), [200.0, 200.0, 300.0, 200.0]);
        // With Shift the sides keep their ratio.
        stage.drag((500.0, 400.0), (650.0, 410.0), SHIFT);
        let [_, _, width, height] = stage.place(id);
        assert!((width / height - 1.5).abs() < 0.02, "{width} {height}");
        stage.key(Key::Z, CONTROL);
        // The handle to turn is above the middle.
        let turn = stage.at(350.0, 200.0);
        let center = stage.at(350.0, 300.0);
        let handle = Point::new(turn.x, turn.y - 26.0);
        stage.drag_window(handle, Point::new(center.x + (center.y - handle.y), center.y), SHIFT);
        let angle = stage.session.read(|editor| editor.sheet().shape(id).unwrap().transform().unwrap().rotation);
        assert_eq!(angle, 90 * 60_000);
        stage.close();
    });
}

#[test]
fn several_shapes_are_selected() {
    run(|| {
        let stage = stage();
        let first = stage.add(rectangle(), 100.0, 100.0, 100.0, 100.0);
        let second = stage.add(rectangle(), 300.0, 100.0, 100.0, 100.0);
        let third = stage.add(rectangle(), 300.0, 500.0, 100.0, 100.0);
        stage.click(150.0, 150.0, NONE);
        stage.click(350.0, 150.0, SHIFT);
        assert_eq!(stage.selected(), [first, second]);
        stage.click(150.0, 150.0, SHIFT);
        assert_eq!(stage.selected(), [second]);
        // A rectangle around two of them.
        stage.drag((280.0, 50.0), (450.0, 640.0), NONE);
        assert_eq!(stage.selected(), [second, third]);
        stage.key(Key::Delete, NONE);
        let left = stage.session.read(|editor| editor.sheet().shapes.len());
        assert_eq!(left, 1);
        stage.close();
    });
}

#[test]
fn text_is_typed_into_a_shape() {
    run(|| {
        let stage = stage();
        let id = stage.add(rectangle(), 200.0, 200.0, 400.0, 200.0);
        stage.click(250.0, 250.0, NONE);
        stage.type_text("Hello");
        stage.type_text(" ");
        stage.type_text("world");
        assert_eq!(stage.text(id), "Hello world");
        stage.key(Key::Left, CONTROL);
        stage.key(Key::Back, NONE);
        stage.key(Key::Enter, NONE);
        assert_eq!(stage.text(id), "Hello\nworld");
        stage.key(Key::Home, CONTROL);
        stage.key(Key::End, SHIFT);
        stage.type_text("Good evening");
        assert_eq!(stage.text(id), "Good evening\nworld");
        stage.key(Key::Escape, NONE);
        assert!(stage.session.read(|editor| editor.selection().text.is_none()));
        assert_eq!(stage.selected(), [id]);
        stage.close();
    });
}

#[test]
fn an_equation_is_edited_with_the_pointer_and_keys() {
    run(|| {
        let stage = stage();
        let id = stage.add(rectangle(), 200.0, 200.0, 400.0, 200.0);
        stage.click(250.0, 250.0, NONE);
        stage.type_text("so ");
        stage.session.edit(|editor| editor.insert_equation(None));
        stage.type_text("x^2+1/2 ");
        let equation = || stage.session.read(|editor| editor.equation().map(|(math, _)| math.to_linear()));
        assert_eq!(equation().as_deref(), Some("x^2+1/2"));
        stage.key(Key::Right, NONE);
        assert_eq!(equation(), None);
        stage.type_text("!");
        assert_eq!(stage.text(id), "so \u{FFFC}!");

        // A click goes into it, and a drag selects in it.
        let frame = {
            stage.key(Key::Left, NONE);
            stage.key(Key::Left, NONE);
            let marks = stage.session.read(|editor| editor.equation_marks()).unwrap();
            marks.frame.transform_to_aabb(marks.transform)
        };
        stage.click(250.0, 380.0, NONE);
        assert_eq!(equation(), None);
        // Not where the drag begins, which would be a double click.
        stage.click(frame.center().x, frame.center().y, NONE);
        assert!(equation().is_some());
        stage.drag((frame.x + 0.25, frame.center().y), (frame.right() - 0.25, frame.center().y), NONE);
        let part = stage.session.read(|editor| editor.equation().unwrap().1);
        assert!(!part.is_empty(), "{part:?}");
        stage.key(Key::Delete, NONE);
        assert_eq!(equation().as_deref(), Some(""));
        stage.key(Key::Z, CONTROL);
        assert_eq!(equation().as_deref(), Some("x^2+1/2"));
        let caret = stage.control.canvas().caret_line().unwrap();
        assert!((caret.0.y - caret.1.y).abs() > 5.0);
        stage.key(Key::Escape, NONE);
        assert_eq!(stage.selected(), [id]);
        stage.close();
    });
}

#[test]
fn parts_of_a_chart_are_selected_and_moved() {
    run(|| {
        let stage = stage();
        let id = stage.session.edit(|editor| editor.insert_chart(ChartKind::Column(Stacking::None))).unwrap();
        settle();
        let part = || stage.session.read(|editor| editor.chart_part());
        // The middle of a part on the sheet, without a change of what is selected.
        let middle = |part: Part| {
            stage.session.read(|editor| {
                let chart = editor.laid_chart().unwrap();
                let bounds = chart.drawing.regions(part).next().unwrap().bounds().unwrap();
                bounds.center() * editor.laid().shape(id).unwrap().matrix
            })
        };
        let click = |at: Point| stage.click(at.x, at.y, NONE);
        let bar = middle(Part::Point { group: 0, series: 0, point: 1 });
        click(bar);
        assert_eq!(part(), Some(Part::Series { group: 0, series: 0 }));
        // A second click is for the one bar. It is not a double click when the pointer was elsewhere.
        stage.window.mouse_move(stage.at(5.0, 5.0), NONE);
        stage.session.edit(|editor| editor.select_chart_part(Some(Part::Series { group: 0, series: 0 })));
        std::thread::sleep(std::time::Duration::from_millis(600));
        click(bar);
        assert_eq!(part(), Some(Part::Point { group: 0, series: 0, point: 1 }));
        stage.key(Key::Right, NONE);
        assert_eq!(part(), Some(Part::Point { group: 0, series: 0, point: 2 }));
        stage.key(Key::Up, NONE);
        assert!(!matches!(part(), None | Some(Part::Point { .. })));
        stage.key(Key::Escape, NONE);
        assert_eq!((part(), stage.selected()), (None, vec![id]));

        // The legend goes where it is dragged to, but not out of the chart.
        let legend = middle(Part::Legend);
        let place = stage.place(id);
        stage.drag((legend.x, legend.y), (legend.x + 40.0, legend.y - 60.0), NONE);
        let moved = middle(Part::Legend);
        assert!((moved.x - legend.x - 40.0).abs() < 2.0 && (moved.y - legend.y + 60.0).abs() < 2.0, "{moved:?}");
        assert_eq!((part(), stage.place(id)), (Some(Part::Legend), place));
        stage.drag((moved.x, moved.y), (moved.x, moved.y + 3_000.0), NONE);
        assert!(middle(Part::Legend).y < place[1] + place[3]);
        stage.key(Key::Z, CONTROL);
        stage.key(Key::Z, CONTROL);
        assert!((middle(Part::Legend).y - legend.y).abs() < 1.0);
        stage.key(Key::Delete, NONE);
        let has_legend = stage.session.read(|editor| editor.laid_chart().unwrap().space.chart.legend.is_some());
        assert!(!has_legend && stage.selected() == [id]);

        // The handles of the plot area change its size, and the ground moves the chart.
        stage.session.edit(|editor| editor.select_chart_part(Some(Part::PlotArea)));
        let plot = || stage.session.read(|editor| editor.laid_chart().unwrap().drawing.plot);
        let (before, matrix) = (plot(), stage.session.read(|editor| editor.laid().shape(id).unwrap().matrix));
        let (from, to) = (before.bottom_right() * matrix, before.center() * matrix);
        stage.drag((from.x, from.y), (to.x, to.y), NONE);
        let after = plot();
        assert!((after.width * 2.0 - before.width).abs() < 3.0 && (after.height * 2.0 - before.height).abs() < 3.0);
        stage.drag((place[0] + 60.0, place[1] + 14.0), (place[0] + 110.0, place[1] + 34.0), NONE);
        near(stage.place(id), [place[0] + 50.0, place[1] + 20.0, place[2], place[3]]);
        assert_eq!(part(), None);
        stage.close();
    });
}

#[test]
fn composed_text_is_in_the_slide_until_it_is_finished() {
    run(|| {
        let stage = stage();
        let id = stage.add(rectangle(), 200.0, 200.0, 400.0, 200.0);
        stage.click(250.0, 250.0, NONE);
        stage.type_text("To ");
        let canvas = stage.control.canvas();
        let client = canvas.text_client().unwrap();
        client.set_preedit_text(Some("に"));
        client.set_preedit_text(Some("にほん"));
        assert_eq!(stage.text(id), "To にほん");
        // What the input method gives up is gone, and what it finishes comes as typed text.
        client.set_preedit_text(None);
        assert_eq!(stage.text(id), "To ");
        client.set_preedit_text(Some("にほん"));
        stage.type_text("日本");
        assert_eq!(stage.text(id), "To 日本");
        assert!(client.cursor_rectangle().height > 1.0);
        stage.key(Key::Z, CONTROL);
        assert!(!stage.text(id).contains('に'));
        stage.close();
    });
}

#[test]
fn tools_draw_shapes() {
    run(|| {
        let stage = stage();
        let canvas = stage.control.canvas().clone();
        canvas.set_tool(EditorTool::Shape(PresetShape::from_name("ellipse").unwrap()));
        stage.drag((100.0, 100.0), (300.0, 250.0), NONE);
        assert_eq!(canvas.tool(), EditorTool::Select);
        let oval = stage.selected()[0];
        near(stage.place(oval), [100.0, 100.0, 200.0, 150.0]);

        canvas.set_tool(EditorTool::TextBox { is_vertical: false });
        stage.drag((500.0, 100.0), (800.0, 130.0), NONE);
        stage.type_text("A note");
        let note = stage.selected()[0];
        assert_eq!(stage.text(note), "A note");

        // A connector holds on to the shapes it starts and ends at.
        let end = stage.add(rectangle(), 600.0, 400.0, 100.0, 100.0);
        canvas.set_tool(EditorTool::Connector { kind: ConnectorKind::Elbow, start_arrow: false, end_arrow: true });
        stage.drag((300.0, 175.0), (600.0, 450.0), NONE);
        let connector = stage.selected()[0];
        let ends = stage.session.read(|editor| {
            let [start, end] = editor.sheet().shape(connector).unwrap().connections();
            (start.map(|start| start.shape), end.map(|end| end.shape))
        });
        assert_eq!(ends, (Some(oval), Some(end)));

        canvas.set_tool(EditorTool::Freeform);
        for (x, y) in [(100.0, 400.0), (200.0, 400.0), (200.0, 500.0), (100.0, 400.0)] {
            stage.click(x, y, NONE);
        }
        assert_eq!(canvas.tool(), EditorTool::Select);
        near(stage.place(stage.selected()[0]), [100.0, 400.0, 100.0, 100.0]);

        canvas.set_tool(EditorTool::Pen { color: 0xC00000, width: 3.0, is_highlighter: false });
        stage.drag((300.0, 500.0), (500.0, 600.0), NONE);
        assert!(matches!(canvas.tool(), EditorTool::Pen { .. }), "ink goes on until another tool is chosen");
        let count = stage.session.read(|editor| editor.sheet().shapes.len());
        canvas.set_tool(EditorTool::Eraser);
        stage.click(400.0, 550.0, NONE);
        assert_eq!(stage.session.read(|editor| editor.sheet().shapes.len()), count - 1);
        stage.close();
    });
}

#[test]
fn a_change_of_one_shape_draws_little_again() {
    run(|| {
        let stage = stage();
        let mut ids = Vec::new();
        for index in 0..120 {
            let (x, y) = (f64::from(index % 20) * 60.0 + 10.0, f64::from(index / 20) * 100.0 + 20.0);
            ids.push(stage.add(rectangle(), x, y, 40.0, 40.0));
        }
        settle();
        let surface = stage.control.canvas().surface();
        let before = surface.recorded();
        stage.session.edit(|editor| {
            editor.select(Selection::shape(ids[60]));
            editor.move_shapes(pixels_to_emu(5.0), 0);
        });
        settle();
        assert_eq!(surface.recorded() - before, 1, "only the visual with the shape is drawn again");
        // A zoom is a transform.
        stage.control.set_zoom_factor(2.0);
        settle();
        assert_eq!(surface.recorded() - before, 1);
        stage.close();
    });
}

#[test]
fn the_wheel_zooms_at_the_pointer_and_goes_to_the_next_slide() {
    run(|| {
        let stage = stage();
        stage.session.edit(|editor| {
            editor.new_slide(None);
            editor.set_view(SheetRef::Slide(0));
        });
        settle();
        assert!(stage.control.is_zoom_to_fit());
        // A sheet that is smaller than the window stays in its middle, so the point stays where it is
        // from a zoom on at which there is something to scroll.
        stage.control.set_zoom_factor(1.2);
        settle();
        assert!(!stage.control.is_zoom_to_fit());
        let at = stage.at(400.0, 300.0);
        for _ in 0..6 {
            stage.window.mouse_wheel(at, Vector::new(0.0, 1.0), CONTROL);
            settle();
        }
        assert!(stage.control.zoom_factor() > 2.0);
        let now = stage.at(400.0, 300.0);
        assert!((now.x - at.x).abs() < 2.0 && (now.y - at.y).abs() < 2.0, "{at:?} {now:?}");
        for _ in 0..100 {
            stage.window.mouse_wheel(at, Vector::new(0.0, -1.0), CONTROL);
        }
        assert_eq!(stage.control.zoom_factor(), MIN_ZOOM_FACTOR);
        stage.control.set_zoom_factor(50.0);
        assert_eq!(stage.control.zoom_factor(), MAX_ZOOM_FACTOR);
        stage.control.set_is_zoom_to_fit(true);
        settle();
        stage.window.mouse_wheel(at, Vector::new(0.0, -1.0), NONE);
        settle();
        assert_eq!(stage.session.read(|editor| editor.view()), SheetRef::Slide(1));
        stage.close();
    });
}

#[test]
fn two_fingers_zoom_and_one_moves_a_shape() {
    run(|| {
        let stage = stage();
        let id = stage.add(rectangle(), 200.0, 200.0, 400.0, 200.0);
        stage.control.set_zoom_factor(2.0);
        settle();
        let (from, to) = (stage.at(300.0, 300.0), stage.at(350.0, 320.0));
        let finger = stage.window.touch_begin(from, NONE);
        for step in 1..=5 {
            let part = f64::from(step) / 5.0;
            let at = Point::new(from.x + (to.x - from.x) * part, from.y + (to.y - from.y) * part);
            stage.window.touch_move(&*finger, at, NONE);
            settle();
        }
        stage.window.touch_end(&*finger, to, NONE);
        settle();
        let moved = stage.place(id);
        assert!((moved[0] - 250.0).abs() < 12.0 && (moved[1] - 220.0).abs() < 12.0, "{moved:?}");

        // Two fingers on the shape leave it where it is.
        stage.control.set_zoom_factor(1.0);
        settle();
        let place = stage.place(id);
        let middle = stage.at(450.0, 320.0);
        let beside = |x: f64| Point::new(middle.x + x, middle.y);
        let one = stage.window.touch_begin(beside(-50.0), NONE);
        let two = stage.window.touch_begin(beside(50.0), NONE);
        for step in 1..=5 {
            let x = 50.0 + 10.0 * f64::from(step);
            stage.window.touch_move(&*one, beside(-x), NONE);
            stage.window.touch_move(&*two, beside(x), NONE);
            settle();
        }
        stage.window.touch_end(&*one, beside(-100.0), NONE);
        stage.window.touch_end(&*two, beside(100.0), NONE);
        settle();
        assert!((stage.control.zoom_factor() - 2.0).abs() < 0.05, "{}", stage.control.zoom_factor());
        near(stage.place(id), place);
        stage.close();
    });
}

#[test]
fn a_table_is_edited() {
    run(|| {
        let stage = stage();
        let id = stage.session.edit(|editor| editor.insert_table(3, 3, None, BuiltInStyle::DEFAULT)).unwrap();
        settle();
        let cell = |row, column| {
            stage.session.read(|editor| {
                let laid = editor.laid();
                let shape = laid.shape(id).unwrap();
                let bounds = shape.table.as_ref().unwrap().cell(row, column).unwrap().bounds;
                bounds.transform_to_aabb(shape.to_sheet())
            })
        };
        let middle = |rect: Rect| (rect.center().x, rect.center().y);
        let first = middle(cell(0, 0));
        stage.click(first.0, first.1, NONE);
        stage.type_text("One");
        stage.key(Key::Tab, NONE);
        stage.type_text("Two");
        let text = |row, column| {
            stage.session.read(|editor| {
                let place = TextPlace { shape: id, cell: Some((row, column)) };
                editor.text_body(place).map(|body| body.text()).unwrap_or_default()
            })
        };
        assert_eq!((text(0, 0).as_str(), text(0, 1).as_str()), ("One", "Two"));
        // The line between two columns.
        let (one, before) = (cell(0, 0), cell(0, 1).width);
        let y = cell(1, 0).center().y;
        stage.drag((one.right(), y), (one.right() + 40.0, y), NONE);
        assert!((cell(0, 0).width - one.width - 40.0).abs() < 2.0, "{:?} {one:?}", cell(0, 0));
        assert!((cell(0, 1).width - before + 40.0).abs() < 2.0);
        // From one cell to another selects cells.
        stage.drag(middle(cell(1, 0)), middle(cell(2, 1)), NONE);
        let cells = stage.session.read(|editor| editor.selection().cells).unwrap();
        assert_eq!((cells.row, cells.column, cells.rows, cells.columns), (1, 0, 2, 2));
        stage.close();
    });
}

#[test]
fn a_picture_is_cropped() {
    run(|| {
        let stage = stage();
        let data: Arc<[u8]> = PICTURE.into();
        let id = stage.session.edit(|editor| editor.insert_picture(&data, "Picture", Some(Point::new(500.0, 300.0))));
        let id = id.unwrap();
        stage.session.edit(|editor| editor.set_size(Some(pixels_to_emu(200.0)), Some(pixels_to_emu(200.0)), false));
        settle();
        let [x, y, ..] = stage.place(id);
        assert!(stage.control.canvas().toggle_crop());
        stage.drag((x + 200.0, y + 100.0), (x + 100.0, y + 100.0), NONE);
        near(stage.place(id), [x, y, 100.0, 200.0]);
        let crop = stage.session.read(|editor| {
            let sheet = editor.sheet();
            let ShapeContent::Picture(fill) = &sheet.shape(id).unwrap().content else { panic!() };
            fill.crop
        });
        assert!((crop.right - 50_000).abs() < 1_500 && crop.left == 0, "{crop:?}");
        // The picture behind the edges is moved.
        stage.drag((x + 50.0, y + 100.0), (x + 25.0, y + 100.0), NONE);
        near(stage.place(id), [x, y, 100.0, 200.0]);
        stage.key(Key::Escape, NONE);
        assert_eq!(stage.control.canvas().cropped(), None);
        stage.close();
    });
}

#[test]
fn a_vector_image_is_inserted_with_its_pixels() {
    run(|| {
        let stage = stage();
        let source = r#"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100"><circle cx="50" cy="50" r="40"/></svg>"#;
        let data: Arc<[u8]> = source.as_bytes().into();
        let id = stage.session.edit(|editor| editor.insert_picture(&data, "Circle", Some(Point::new(400.0, 300.0))));
        let id = id.expect("the image is read");
        settle();
        near(stage.place(id), [300.0, 250.0, 200.0, 100.0]);
        stage.session.read(|editor| {
            let sheet = editor.sheet();
            let blip = &sheet.shape(id).unwrap().picture_fill().unwrap().blip;
            let data_of = |relationship: Option<&str>| {
                let relationship = sheet.relationships.get(relationship.unwrap()).unwrap();
                let uri = ferroui_openxml::resolve_target(&sheet.uri, &relationship.target);
                editor.document().package().part(&uri).unwrap().data().unwrap()
            };
            assert_eq!(&*data_of(blip.svg()), source.as_bytes());
            let pixels = data_of(blip.embed.as_deref());
            assert!(pixels.starts_with(b"\x89PNG") && pixels.len() > 500, "{}", pixels.len());
        });
        stage.close();
    });
}

#[test]
fn points_of_a_shape_are_moved() {
    run(|| {
        let stage = stage();
        let id = stage.add(rectangle(), 200.0, 200.0, 200.0, 100.0);
        stage.session.edit(|editor| editor.select(Selection::shape(id)));
        settle();
        let canvas = stage.control.canvas();
        assert!(canvas.toggle_points());
        assert_eq!(canvas.edited_points(), Some(id));
        // A corner is dragged away.
        stage.drag((400.0, 300.0), (450.0, 340.0), NONE);
        near(stage.place(id), [200.0, 200.0, 250.0, 140.0]);
        let nodes = || stage.session.read(|editor| editor.shape_outline(id).unwrap().nodes().count());
        assert_eq!(nodes(), 4);
        // A line gets a point where it is dragged.
        stage.drag((300.0, 200.0), (300.0, 150.0), NONE);
        assert_eq!(nodes(), 5);
        near(stage.place(id), [200.0, 150.0, 250.0, 190.0]);
        // The handle of a point that has lines makes a curve of one.
        stage.drag((333.3, 166.7), (420.0, 120.0), NONE);
        let curves = || {
            stage.session.read(|editor| {
                let outline = editor.shape_outline(id).unwrap();
                let curves = outline.nodes().filter(|(at, _)| outline.is_curve(*at) == Some(true)).count();
                curves
            })
        };
        assert_eq!((nodes(), curves()), (5, 1));
        stage.key(Key::Delete, NONE);
        assert_eq!((nodes(), canvas.edited_points()), (4, Some(id)));
        stage.click(200.0, 250.0, CONTROL);
        assert_eq!(nodes(), 5);
        stage.click(200.0, 250.0, CONTROL);
        assert_eq!(nodes(), 4);
        stage.key(Key::Z, CONTROL);
        stage.key(Key::Z, CONTROL);
        assert_eq!(nodes(), 4);
        stage.key(Key::Escape, NONE);
        assert_eq!(canvas.edited_points(), None);
        assert_eq!(stage.selected(), [id]);
        // A click beside the shape ends it too.
        assert!(canvas.toggle_points());
        stage.click(700.0, 450.0, NONE);
        assert_eq!(canvas.edited_points(), None);
        stage.close();
    });
}

#[test]
fn the_menu_of_a_point_says_what_it_is() {
    run(|| {
        let stage = stage();
        let id = stage.add(rectangle(), 200.0, 200.0, 200.0, 100.0);
        stage.session.edit(|editor| editor.select(Selection::shape(id)));
        settle();
        let canvas = stage.control.canvas();
        canvas.toggle_points();
        let ask = |x: f64, y: f64| {
            let at = stage.at(x, y);
            stage.window.mouse_down(at, MouseButton::Right, NONE);
            stage.window.mouse_up(at, MouseButton::Right, NONE);
            settle();
            canvas.node_commands()
        };
        let commands = ask(400.0, 200.0);
        assert!(
            commands.contains(&(NodeCommand::CornerPoint, true)) && commands.contains(&(NodeCommand::OpenPath, false))
        );
        assert!(canvas.run_node_command(NodeCommand::SmoothPoint));
        assert!(ask(400.0, 200.0).contains(&(NodeCommand::SmoothPoint, true)));
        let commands = ask(300.0, 300.0);
        assert!(commands.contains(&(NodeCommand::StraightSegment, true)));
        assert!(canvas.run_node_command(NodeCommand::DeleteSegment));
        let is_closed = stage.session.read(|editor| editor.shape_outline(id).unwrap().paths[0].figures[0].is_closed);
        assert!(!is_closed);
        assert_eq!(ask(300.0, 250.0), [(NodeCommand::ExitEditPoints, false)]);
        assert!(canvas.run_node_command(NodeCommand::ExitEditPoints));
        assert!(canvas.node_commands().is_empty());
        stage.close();
    });
}

#[test]
fn what_is_copied_is_pasted() {
    run(|| {
        let stage = stage();
        stage.add(rectangle(), 200.0, 200.0, 200.0, 100.0);
        stage.click(300.0, 250.0, NONE);
        stage.type_text("Copied");
        stage.key(Key::Escape, NONE);
        stage.key(Key::C, CONTROL);
        stage.key(Key::V, CONTROL);
        let shapes = stage.session.read(|editor| editor.sheet().shapes.len());
        assert_eq!(shapes, 2);
        assert_eq!(stage.text(stage.selected()[0]), "Copied");
        stage.close();
    });
}

fn list_stage(count: usize, width: f64) -> Stage<SlideList> {
    let (session, control) = (session(), SlideList::new());
    session.edit(|editor| {
        for _ in 1..count {
            editor.new_slide(None);
        }
        editor.select_slides(&[0], 0);
    });
    control.set_session(Some(&session));
    let window = window_with(control.clone(), width, 700.0);
    Stage { window, control, session }
}

impl Stage<SlideList> {
    fn middle_of(&self, slide: usize) -> Point {
        self.control.panel().place_of(slide).unwrap().center()
    }

    fn order(&self) -> Vec<u32> {
        self.session.read(|editor| {
            (0..editor.document().slide_count()).map(|slide| editor.document().slide_id(slide).unwrap()).collect()
        })
    }

    fn selected(&self) -> Vec<usize> {
        self.session.read(|editor| editor.selected_slides().to_vec())
    }
}

#[test]
fn slides_are_selected_and_moved_in_the_list() {
    run(|| {
        let stage = list_stage(6, 240.0);
        let order = stage.order();
        stage.click_window(stage.middle_of(1), NONE);
        assert_eq!(stage.session.read(|editor| editor.view()), SheetRef::Slide(1));
        stage.click_window(stage.middle_of(2), SHIFT);
        assert_eq!(stage.selected(), [1, 2]);
        // Both of them behind the fourth slide.
        let to = stage.middle_of(3);
        stage.drag_window(stage.middle_of(1), Point::new(to.x, to.y + 30.0), NONE);
        assert_eq!(stage.order(), [0, 3, 1, 2, 4, 5].map(|slide| order[slide]));
        assert_eq!(stage.selected(), [2, 3]);
        stage.key(Key::Z, CONTROL);
        assert_eq!(stage.order(), order);
        stage.key(Key::Home, NONE);
        stage.key(Key::Down, NONE);
        assert_eq!(stage.selected(), [1]);
        stage.key(Key::Up, CONTROL);
        assert_eq!(stage.order()[..2], [order[1], order[0]]);
        stage.key(Key::Delete, NONE);
        assert_eq!(stage.order().len(), 5);
        stage.key(Key::Enter, NONE);
        assert_eq!(stage.order().len(), 6);
        stage.close();
    });
}

#[test]
fn only_the_slides_that_are_seen_have_controls() {
    run(|| {
        let stage = list_stage(300, 240.0);
        let count = stage.control.items().len();
        assert!((4..20).contains(&count), "{count}");
        stage.session.edit(|editor| editor.select_slides(&[250], 250));
        settle();
        settle();
        let count = stage.control.items().len();
        assert!((4..24).contains(&count), "{count}");
        let seen = stage.control.panel().seen();
        assert!(seen.contains(&250), "{seen:?}");
        stage.close();
    });
}

#[test]
fn a_section_is_closed_and_selected() {
    run(|| {
        let stage = list_stage(5, 1000.0);
        stage.control.set_is_sorter(true);
        stage.session.edit(|editor| {
            editor.add_section(0, "First");
            editor.add_section(2, "Second")
        });
        settle();
        // The name of the second section is between the rows.
        let header = stage.middle_of(2);
        let top = stage.control.panel().place_of(2).unwrap().y;
        stage.click_window(Point::new(header.x + 60.0, top - 20.0), NONE);
        assert_eq!(stage.selected(), [2, 3, 4]);
        stage.click_window(Point::new(20.0, top - 20.0), NONE);
        assert!(stage.control.panel().place_of(2).is_none());
        assert!(stage.control.panel().place_of(1).is_some());
        stage.control.collapse_sections(false);
        settle();
        assert!(stage.control.panel().place_of(4).is_some());
        stage.close();
    });
}

#[test]
fn a_list_lays_every_slide_out_once() {
    run(|| {
        let stage = list_stage(120, 1000.0);
        stage.control.set_is_sorter(true);
        stage.control.set_item_width(90.0);
        settle();
        let pictures = || -> Vec<_> {
            stage.control.items().iter().map(|item| item.slide().sheet().expect("a picture")).collect()
        };
        // More than the editor keeps of slides that nothing shows.
        let before = pictures();
        assert!(before.len() > 40, "{}", before.len());
        // Another layout of the list, as a scroll makes it.
        stage.control.panel().invalidate_measure();
        settle();
        let after = pictures();
        assert_eq!(before.len(), after.len());
        assert!(before.iter().zip(&after).all(|(one, two)| Rc::ptr_eq(one, two)), "slides were laid out again");
        // A slide fills the whole pixels it has.
        let view = stage.control.items()[0].slide().clone();
        let surface = view
            .visual_children()
            .to_vec()
            .remove(0)
            .downcast::<crate::surface::SlideSurface>()
            .unwrap_or_else(|_| panic!());
        assert_eq!(surface.scale() * surface.bounds().width, view.bounds().width);
        stage.close();
    });
}

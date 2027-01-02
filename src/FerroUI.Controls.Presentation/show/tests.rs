//! Tests of running shows with the keys and the pointer of their windows.

use super::*;
use crate::tests::{run, settle, video, window_with, Stage, CONTROL, NONE};
use crate::{EditorStatus, PresentationEditor, PresentationSession};
use ferroui_base::input::{Key, MouseButton, RawInputModifiers};
use ferroui_base::media::Color;
use ferroui_base::{Point, Ref, Visual};
use ferroui_controls::Control;
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::properties::Geometry;
use ferroui_drawingml::text::Hyperlink;
use ferroui_drawingml::transform::EmuRect;
use ferroui_openxml::units::EMU_PER_INCH;
use ferroui_platform_integration::headless::HeadlessWindowExtensions;
use ferroui_presentation::edit::MediaStart;
use ferroui_presentation::model::{MediaBookmark, MediaCut, Presentation, Shape};
use ferroui_presentation::show::{Curtain, ShowKind, ShowLook, ShowSettings};
use ferroui_presentation::timing::{EffectClass, Interaction, Preset, Target, Timing, Trigger};
use ferroui_presentation::transition::{Transition, TransitionKind};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Duration;

/// Slides with a square of an inch at 1, 1, and the identifier of the square.
fn slides(count: usize) -> (Presentation, u32) {
    let mut document = Presentation::new();
    let mut id = 0;
    for index in 0..count {
        if index > 0 {
            assert!(document.insert_slide(index, 0, 6));
        }
        document.set_layout(index, 0, 6);
        document.change_slide(index, |sheet| {
            sheet.shapes.clear();
            let bounds = EmuRect::new(EMU_PER_INCH, EMU_PER_INCH, EMU_PER_INCH, EMU_PER_INCH);
            let mut shape = Shape::new(Geometry::rectangle(), bounds);
            shape.properties_mut().fill = Some(Fill::Solid(DrawingColor::rgb(0x20_6090)));
            id = sheet.add_shape(shape, "Square");
        });
    }
    (document, id)
}

fn animate(document: &mut Presentation, slide: usize, shape: u32, effects: &[(EffectClass, &str)]) {
    let mut timing = Timing::default();
    for (class, name) in effects {
        let preset = Preset::all().iter().find(|preset| preset.class == *class && preset.name == *name).unwrap();
        timing.effects.push(preset.build(&Target::Shape(shape), None, Trigger::Click));
    }
    document.change_slide(slide, |sheet| sheet.timing = timing.write(&*sheet).map(Arc::new));
}

fn set_transition(document: &mut Presentation, slide: usize, kind: TransitionKind) {
    document.change_slide(slide, |sheet| Transition::new(kind).set_on(sheet));
}

/// A show in a window, with a clock that goes on only when it is told.
struct Running {
    stage: Stage<SlideShowView>,
    show: Rc<ShowSession>,
    clock: Rc<Cell<f64>>,
}

impl Running {
    fn new(document: Presentation) -> Self {
        Self::with(document, |_| {})
    }

    fn with(document: Presentation, prepare: impl FnOnce(&Rc<ShowSession>)) -> Self {
        let session = PresentationSession::new(document);
        let show = ShowSession::new(session.renderer(), Arc::new(session.document()));
        let clock = Rc::new(Cell::new(0.0));
        let time = Rc::clone(&clock);
        show.set_clock(Some(Rc::new(move || time.get())));
        prepare(&show);
        let control = SlideShowView::new();
        control.set_session(Some(&show));
        // Twice as wide as high, so the slide of 16 to 9 has black at its sides.
        let window = window_with(control.clone(), 1600.0, 800.0);
        control.focus();
        show.start(0);
        settle();
        Self { stage: Stage { window, control, session }, show, clock }
    }

    fn pass(&self, milliseconds: f64) {
        self.clock.set(self.clock.get() + milliseconds);
        self.show.tick();
        settle();
    }

    fn key(&self, key: Key) {
        self.stage.key(key, NONE);
    }

    /// A point of the slide in the window.
    fn at(&self, x: f64, y: f64) -> Point {
        let (zero, one) =
            (self.stage.control.to_slide(Point::new(0.0, 0.0)), self.stage.control.to_slide(Point::new(1.0, 1.0)));
        Point::new((x - zero.x) / (one.x - zero.x), (y - zero.y) / (one.y - zero.y))
    }

    fn click(&self, x: f64, y: f64) {
        self.stage.click_window(self.at(x, y), NONE);
    }

    fn move_to(&self, x: f64, y: f64) {
        self.stage.window.mouse_move(self.at(x, y), NONE);
        settle();
    }

    fn drag(&self, from: (f64, f64), to: (f64, f64)) {
        let (from, to) = (self.at(from.0, from.1), self.at(to.0, to.1));
        let window = &self.stage.window;
        window.mouse_move(from, NONE);
        window.mouse_down(from, MouseButton::Left, NONE);
        for step in 1..=5 {
            let part = f64::from(step) / 5.0;
            let at = Point::new(from.x + (to.x - from.x) * part, from.y + (to.y - from.y) * part);
            window.mouse_move(at, RawInputModifiers::LEFT_MOUSE_BUTTON);
        }
        window.mouse_up(to, MouseButton::Left, NONE);
        settle();
    }

    /// The color of the window at a point of the slide.
    fn color(&self, x: f64, y: f64) -> Color {
        color_at(&self.stage.window, self.at(x, y))
    }

    fn close(self) {
        self.stage.control.set_session(None);
        self.stage.close();
    }
}

fn color_at(window: &ferroui_controls::Window, at: Point) -> Color {
    settle();
    let frame = window.capture_rendered_frame().expect("the window is drawn");
    let (x, y) = (at.x.round() as usize, at.y.round() as usize);
    let buffer = frame.lock();
    let mut color = Color::default();
    buffer.with_data(&mut |data| {
        let pixel = &data[y * buffer.row_bytes() as usize + x * 4..][..4];
        color = match buffer.format() == ferroui_base::platform::PixelFormat::RGBA8888 {
            true => Color::from_rgb(pixel[0], pixel[1], pixel[2]),
            false => Color::from_rgb(pixel[2], pixel[1], pixel[0]),
        };
    });
    color
}

const SQUARE: Color = Color::from_rgb(0x20, 0x60, 0x90);
const WHITE: Color = Color::from_rgb(255, 255, 255);
const BLACK: Color = Color::from_rgb(0, 0, 0);

#[test]
fn keys_and_clicks_lead_through_a_show() {
    run(|| {
        let running = Running::new(slides(4).0);
        let show = &running.show;
        assert_eq!(running.color(144.0, 144.0), SQUARE);
        assert_eq!(running.color(500.0, 400.0), WHITE);
        // Beside the slide it is black.
        assert_eq!(running.color(-20.0, 300.0), BLACK);
        for (key, slide) in [
            (Key::Space, 1),
            (Key::PageDown, 2),
            (Key::Back, 1),
            (Key::End, 3),
            (Key::Left, 2),
            (Key::Home, 0),
            (Key::N, 1),
            (Key::P, 0),
        ] {
            running.key(key);
            assert_eq!(show.slide(), Some(slide), "{key:?}");
        }
        running.click(500.0, 400.0);
        assert_eq!(show.slide(), Some(1));
        // A number and Enter.
        running.key(Key::D4);
        running.key(Key::Enter);
        assert_eq!(show.slide(), Some(3));
        // A black and a white screen, and back.
        running.key(Key::B);
        assert_eq!(show.read(|show| show.curtain()), Curtain::Black);
        assert_eq!(running.color(500.0, 400.0), BLACK);
        running.key(Key::W);
        assert_eq!(running.color(144.0, 144.0), WHITE);
        running.key(Key::W);
        assert_eq!(running.color(144.0, 144.0), SQUARE);
        // After the last slide there is a black one, and then the show is over.
        let ended = Rc::new(Cell::new(false));
        let has_ended = Rc::clone(&ended);
        let _ended = show.changed(move |change| has_ended.set(has_ended.get() | change.ended));
        running.key(Key::Right);
        assert!(show.is_over() && !ended.get());
        assert_eq!(running.color(144.0, 144.0), BLACK);
        running.key(Key::Right);
        assert!(ended.get());
        running.close();
    });
}

#[test]
fn shapes_that_move_are_not_recorded_again() {
    run(|| {
        let (mut document, square) = slides(1);
        animate(&mut document, 0, square, &[(EffectClass::Entrance, "Fly In"), (EffectClass::Emphasis, "Spin")]);
        let running = Running::new(document);
        let view = &running.stage.control;
        assert_eq!(running.color(144.0, 144.0), WHITE);
        let recorded = view.recorded();
        running.key(Key::Space);
        for _ in 0..5 {
            running.pass(50.0);
        }
        assert!(matches!(&*running.show.look(), ShowLook::Slide(_, states) if !states.is_empty()));
        running.pass(5_000.0);
        assert_eq!(running.color(144.0, 144.0), SQUARE);
        running.key(Key::Space);
        running.pass(300.0);
        // In the middle of the turn a corner is out of its place.
        assert_eq!(running.color(99.0, 99.0), WHITE);
        running.pass(5_000.0);
        assert_eq!(running.color(99.0, 99.0), SQUARE);
        assert_eq!(view.recorded(), recorded, "a shape that only moves was drawn again");
        running.close();
    });
}

#[test]
fn a_transition_passes_and_a_click_ends_it() {
    run(|| {
        let (mut document, _) = slides(3);
        document.change_slide(1, |sheet| {
            Arc::make_mut(&mut sheet.shapes[0]).properties_mut().fill = Some(Fill::Solid(DrawingColor::rgb(0xC0_2020)));
        });
        for slide in 1..3 {
            set_transition(&mut document, slide, TransitionKind::Fade { through_black: false });
        }
        let running = Running::new(document);
        running.key(Key::Space);
        assert!(matches!(*running.show.look(), ShowLook::Passing(_)));
        running.pass(300.0);
        let middle = running.color(144.0, 144.0);
        assert!(middle != SQUARE && middle != Color::from_rgb(0xC0, 0x20, 0x20), "{middle:?}");
        running.pass(5_000.0);
        assert_eq!(running.color(144.0, 144.0), Color::from_rgb(0xC0, 0x20, 0x20));
        running.key(Key::Space);
        running.key(Key::Space);
        // The second key ended the transition and did not go on.
        assert_eq!(running.show.slide(), Some(2));
        assert!(matches!(*running.show.look(), ShowLook::Slide(..)));
        running.close();
    });
}

#[test]
fn slides_come_by_themselves() {
    run(|| {
        let (mut document, _) = slides(3);
        document.change_slide(0, |sheet| {
            let mut transition = Transition::new(TransitionKind::None);
            transition.after = Some(2_000.0);
            transition.set_on(sheet);
        });
        let running = Running::new(document);
        running.pass(1_000.0);
        assert_eq!(running.show.slide(), Some(0));
        running.key(Key::S);
        running.pass(3_000.0);
        assert_eq!(running.show.slide(), Some(0), "the show is stopped");
        running.key(Key::S);
        running.pass(2_100.0);
        assert_eq!(running.show.slide(), Some(1));
        running.close();
    });
}

#[test]
fn ink_is_drawn_erased_and_hidden() {
    run(|| {
        let running = Running::new(slides(2).0);
        let show = &running.show;
        running.stage.key(Key::P, CONTROL);
        assert_eq!(show.tool(), ShowTool::Pen);
        running.drag((300.0, 300.0), (600.0, 300.0));
        assert_eq!(show.strokes().len(), 1);
        assert_eq!(show.slide(), Some(0), "a stroke does not go on");
        assert_eq!(running.color(450.0, 300.0), Color::from_rgb(255, 0, 0));
        running.stage.key(Key::M, CONTROL);
        assert_eq!(running.color(450.0, 300.0), WHITE);
        running.stage.key(Key::M, CONTROL);
        // Another slide has ink of its own.
        running.key(Key::Right);
        assert!(show.strokes().is_empty());
        assert_eq!(running.color(450.0, 300.0), WHITE);
        running.key(Key::Left);
        running.stage.key(Key::I, CONTROL);
        running.drag((300.0, 500.0), (600.0, 500.0));
        assert_eq!(show.strokes().len(), 2);
        running.stage.key(Key::E, CONTROL);
        running.click(450.0, 300.0);
        assert_eq!(show.strokes().len(), 1);
        running.key(Key::E);
        assert!(show.all_strokes().is_empty());
        // Escape puts the tool away before it ends the show.
        running.key(Key::Escape);
        assert_eq!(show.tool(), ShowTool::Arrow);
        assert!(!show.is_over());
        running.close();
    });
}

#[test]
fn the_laser_follows_the_pointer() {
    run(|| {
        let running = Running::new(slides(1).0);
        running.stage.key(Key::L, CONTROL);
        running.stage.window.mouse_move(running.at(400.0, 300.0), NONE);
        settle();
        let laser = running.show.laser().unwrap();
        assert!((laser.x - 400.0).abs() < 1.0 && (laser.y - 300.0).abs() < 1.0);
        assert_ne!(running.color(400.0, 300.0), WHITE);
        running.key(Key::Escape);
        assert!(running.show.laser().is_none());
        assert_eq!(running.color(400.0, 300.0), WHITE);
        running.close();
    });
}

#[test]
fn links_are_followed_with_the_pointer_and_the_keys() {
    run(|| {
        let (mut document, _) = slides(4);
        document.change_slide(0, |sheet| {
            Arc::make_mut(&mut sheet.shapes[0]).click =
                Some(Hyperlink::new("", Some("ppaction://hlinkshowjump?jump=lastslide"), None));
        });
        let running = Running::new(document);
        running.click(144.0, 144.0);
        assert_eq!(running.show.slide(), Some(3));
        running.key(Key::Home);
        running.key(Key::Tab);
        assert!(running.show.focused_link().is_some());
        running.key(Key::Enter);
        assert_eq!(running.show.slide(), Some(3));
        running.close();
    });
}

#[test]
fn the_pointer_over_a_shape_does_something_once() {
    run(|| {
        let (mut document, _) = slides(4);
        let link = |jump: &str| Some(Hyperlink::new("", Some(&format!("ppaction://hlinkshowjump?jump={jump}")), None));
        document.change_slide(0, |sheet| Arc::make_mut(&mut sheet.shapes[0]).hover = link("nextslide"));
        document.change_slide(1, |sheet| Arc::make_mut(&mut sheet.shapes[0]).hover = link("nextslide"));
        let running = Running::new(document);
        running.move_to(700.0, 500.0);
        assert_eq!(running.show.slide(), Some(0));
        running.move_to(144.0, 144.0);
        assert_eq!(running.show.slide(), Some(1));
        running.move_to(700.0, 500.0);
        assert_eq!(running.show.slide(), Some(1));
        running.move_to(144.0, 144.0);
        assert_eq!(running.show.slide(), Some(2), "it does it again when the pointer comes back");
        running.move_to(146.0, 146.0);
        assert_eq!(running.show.slide(), Some(2));
        running.close();
    });
}

#[test]
fn the_slide_is_made_larger_and_moved() {
    run(|| {
        let running = Running::new(slides(2).0);
        let (view, show) = (&running.stage.control, &running.show);
        view.toggle_zoom();
        running.click(144.0, 144.0);
        assert_eq!(show.slide(), Some(0), "the click was for the zoom");
        let (factor, area) = show.zoom();
        assert_eq!((factor, area.x, area.y), (2.0, 0.0, 0.0));
        assert_eq!(running.color(100.0, 100.0), SQUARE);
        running.drag((400.0, 300.0), (300.0, 300.0));
        assert!((show.zoom().1.x - 100.0).abs() < 2.0, "{:?}", show.zoom());
        assert_eq!(running.color(144.0, 144.0), SQUARE);
        running.key(Key::Escape);
        assert_eq!(show.zoom().0, 1.0);
        assert!(!show.is_over());
        running.close();
    });
}

#[test]
fn a_slide_is_chosen_from_all_slides() {
    run(|| {
        let running = Running::new(slides(6).0);
        running.key(Key::G);
        assert!(running.stage.control.has_all_slides());
        running.key(Key::Right);
        running.key(Key::Right);
        assert_eq!(running.show.slide(), Some(0), "the show waits");
        running.key(Key::Enter);
        assert!(!running.stage.control.has_all_slides());
        assert_eq!(running.show.slide(), Some(2));
        // Nothing can be deleted there.
        running.key(Key::G);
        running.key(Key::Delete);
        running.key(Key::Escape);
        assert!(!running.stage.control.has_all_slides());
        assert_eq!(running.show.presentation().slide_count(), 6);
        running.key(Key::Right);
        assert_eq!(running.show.slide(), Some(3));
        running.close();
    });
}

/// What was done with the players, and the last one of them.
#[derive(Default)]
struct Log(RefCell<Vec<String>>, RefCell<Weak<TestPlayer>>);

impl TestPlayer {
    /// The video is over.
    fn end(&self) {
        self.is_playing.set(false);
        let changed = self.changed.borrow().clone();
        changed.unwrap()();
    }
}

struct TestPlayer {
    log: Rc<Log>,
    control: Ref<Control>,
    is_playing: Cell<bool>,
    changed: RefCell<Option<Rc<dyn Fn()>>>,
}

impl ShowMedia for Log {
    fn open(&self, _file: &ShowMediaFile) -> Option<Rc<dyn ShowPlayer>> {
        None
    }
}

struct TestMedia(Rc<Log>);

impl ShowMedia for TestMedia {
    fn open(&self, file: &ShowMediaFile) -> Option<Rc<dyn ShowPlayer>> {
        self.0 .0.borrow_mut().push(format!("open {} {}", file.content_type, file.data.len()));
        let control = ferroui_controls::Border::new();
        control.set_name(Some("Player".to_owned()));
        let control = control.upcast();
        let player = Rc::new(TestPlayer {
            log: Rc::clone(&self.0),
            control,
            is_playing: Cell::new(false),
            changed: RefCell::default(),
        });
        *self.0 .1.borrow_mut() = Rc::downgrade(&player);
        Some(player)
    }
}

impl ShowPlayer for TestPlayer {
    fn control(&self) -> Option<Ref<Control>> {
        Some(self.control.clone())
    }

    fn play(&self, from: Option<Duration>) {
        self.is_playing.set(true);
        self.log.0.borrow_mut().push(format!("play {from:?}"));
    }

    fn pause(&self) {
        self.is_playing.set(false);
        self.log.0.borrow_mut().push("pause".to_owned());
    }

    fn is_playing(&self) -> bool {
        self.is_playing.get()
    }

    fn set_on_change(&self, changed: Rc<dyn Fn()>) {
        *self.changed.borrow_mut() = Some(changed);
    }
}

impl Drop for TestPlayer {
    fn drop(&mut self) {
        self.log.0.borrow_mut().push("close".to_owned());
    }
}

#[test]
fn a_video_plays_on_its_slide() {
    run(|| {
        let session = PresentationSession::new(slides(2).0);
        session.edit(|editor| editor.insert_media(&video(), "Video", None));
        let log = Rc::new(Log::default());
        let players: Rc<dyn ShowMedia> = Rc::new(TestMedia(Rc::clone(&log)));
        let running = Running::with(session.document(), |show| show.set_media(Some(players)));
        let sheet = running.show.read(|show| show.sheet().cloned()).unwrap();
        let center = sheet.shapes.last().unwrap().bounds().center();
        running.click(center.x, center.y);
        running.pass(50.0);
        running.click(center.x, center.y);
        assert_eq!(running.show.slide(), Some(0));
        running.key(Key::Right);
        assert_eq!(running.show.slide(), Some(1));
        let log = log.0.borrow();
        assert_eq!(*log, ["open video/mp4 18", "play Some(0ns)", "pause", "close"]);
        drop(log);
        running.close();
    });
}

#[test]
fn the_speaker_sees_what_comes_next() {
    run(|| {
        let (mut document, square) = slides(3);
        animate(&mut document, 0, square, &[(EffectClass::Entrance, "Appear")]);
        document.set_notes(0, &ferroui_drawingml::text::TextBody::new("Say hello"));
        let session = PresentationSession::new(document);
        let show = ShowSession::new(session.renderer(), Arc::new(session.document()));
        let presenter = PresenterView::new();
        presenter.set_session(Some(&show), false);
        let window = window_with(presenter.clone(), 1400.0, 900.0);
        presenter.view().focus();
        show.start(0);
        settle();
        assert_eq!((presenter.notes(), presenter.counter()), ("Say hello".to_owned(), "Slide 1 of 3".to_owned()));
        let stage = Stage { window, control: presenter.clone(), session };
        // The square comes with the next click, and is seen beside the slide already.
        let (sheet, _) = show.look_after_next().unwrap();
        assert!(Rc::ptr_eq(&sheet, &show.read(|show| show.sheet().cloned()).unwrap()));
        stage.key(Key::Right, NONE);
        let (sheet, _) = show.look_after_next().unwrap();
        assert!(!Rc::ptr_eq(&sheet, &show.read(|show| show.sheet().cloned()).unwrap()));
        stage.key(Key::Right, NONE);
        assert_eq!((presenter.notes(), presenter.counter()), (String::new(), "Slide 2 of 3".to_owned()));
        assert!(show.is_timer_running());
        show.set_is_timer_running(false);
        let elapsed = show.elapsed();
        show.restart_timer();
        assert!(show.elapsed() <= elapsed && !show.is_timer_running());
        presenter.set_session(None, false);
        stage.close();
    });
}

#[test]
fn what_keeps_still_asks_for_no_frames() {
    run(|| {
        let running = Running::new(slides(2).0);
        let changes = Rc::new(Cell::new(0));
        let count = Rc::clone(&changes);
        let _changed = running.show.changed(move |_| count.set(count.get() + 1));
        for _ in 0..3 {
            running.pass(100.0);
        }
        assert_eq!(changes.get(), 0);
        running.close();
    });
}

fn editor(document: Presentation) -> Stage<PresentationEditor> {
    let (session, control) = (PresentationSession::new(document), PresentationEditor::new());
    control.set_session(Some(&session));
    let window = window_with(control.clone(), 1200.0, 800.0);
    Stage { window, control, session }
}

#[test]
fn the_editor_starts_a_show_and_keeps_its_ink() {
    run(|| {
        let stage = editor(slides(3).0);
        stage.control.slide_editor().canvas().focus();
        stage.key(Key::F5, NONE);
        let show = stage.control.show().expect("the show runs");
        assert_eq!(show.slide(), Some(0));
        assert!(!stage.control.execute(crate::EditorCommand::ShowFromStart), "one show is enough");
        let host = stage.control.show_host().unwrap();
        let (audience, presenter) = host.views();
        assert!(presenter.is_none());
        let audience = audience.unwrap().clone();
        drop(host);
        show.next();
        show.set_tool(ShowTool::Pen);
        show.begin_stroke(Point::new(200.0, 200.0));
        show.extend_stroke(Point::new(400.0, 260.0));
        show.end_stroke();
        show.end();
        settle();
        assert!(stage.control.show().is_none() && audience.session().is_none());
        // The slide that was seen last is edited, and the ink can be kept.
        assert_eq!(stage.session.read(|editor| editor.slide()), Some(1));
        assert!(stage.control.has_dialog());
        stage.control.accept_dialog();
        let sheet = stage.session.read(|editor| editor.sheet());
        assert_eq!(sheet.shapes.len(), 2);
        assert!(stage.session.edit(|editor| editor.undo()));
        assert_eq!(stage.session.read(|editor| editor.sheet()).shapes.len(), 1);
        stage.close();
    });
}

#[test]
fn the_reading_view_is_a_show_in_a_window() {
    run(|| {
        let stage = editor(slides(3).0);
        stage.session.edit(|editor| editor.select_slides(&[1], 1));
        assert!(stage.control.execute(crate::EditorCommand::ReadingView));
        let show = stage.control.show().unwrap();
        assert_eq!((show.slide(), show.read(|show| show.settings().kind)), (Some(1), ShowKind::Browsed));
        show.next();
        show.end();
        settle();
        // What the presentation says about its show is as it was.
        assert_eq!(stage.session.read(|editor| editor.slide()), Some(2));
        assert!(
            stage.session.document().show_properties().is_none() && !stage.session.read(|editor| editor.is_modified())
        );
        stage.close();
    });
}

#[test]
fn a_rehearsal_gives_the_slides_their_times() {
    run(|| {
        let stage = editor(slides(2).0);
        assert!(stage.control.execute(crate::EditorCommand::RehearseTimings));
        let show = stage.control.show().unwrap();
        let clock = Rc::new(Cell::new(1.0e9));
        let time = Rc::clone(&clock);
        show.start(0);
        show.set_clock(Some(Rc::new(move || time.get())));
        show.tick();
        show.start(0);
        clock.set(1.0e9 + 4_000.0);
        show.next();
        clock.set(1.0e9 + 6_500.0);
        show.end();
        settle();
        assert_eq!(show.rehearsed().unwrap()[1], Some(2_500.0));
        stage.control.accept_dialog();
        let document = stage.session.document();
        assert_eq!(Transition::of_sheet(&document.slide(1)).after, Some(2_500.0));
        stage.close();
    });
}

#[test]
fn transitions_and_animations_play_in_the_editor() {
    run(|| {
        let (mut document, square) = slides(2);
        set_transition(&mut document, 1, TransitionKind::Fade { through_black: false });
        animate(&mut document, 1, square, &[(EffectClass::Entrance, "Wipe"), (EffectClass::Exit, "Fade")]);
        let stage = editor(document);
        stage.session.edit(|editor| editor.select_slides(&[1], 1));
        settle();
        for preview in [ShowPreview::Transition, ShowPreview::Animations, ShowPreview::Both] {
            assert!(stage.control.play(preview));
            settle();
            assert!(stage.control.is_playing(), "{preview:?}");
            // An edit ends it.
            stage.session.edit(|editor| editor.new_slide(None));
            settle();
            assert!(!stage.control.is_playing());
            stage.session.edit(|editor| editor.undo());
            settle();
        }
        let canvas = stage.control.slide_editor().canvas().clone();
        assert_eq!(canvas.clone().upcast::<Visual>().visual_children().count(), 3);
        stage.close();
    });
}

#[test]
fn a_preview_ends_by_itself() {
    run(|| {
        let (mut document, square) = slides(1);
        animate(&mut document, 0, square, &[(EffectClass::Entrance, "Fly In"), (EffectClass::Exit, "Fade")]);
        let session = PresentationSession::new(document);
        let show =
            ShowSession::preview(session.renderer(), Arc::new(session.document()), 0, ShowPreview::Animations, None);
        let clock = Rc::new(Cell::new(1.0e9));
        let time = Rc::clone(&clock);
        show.set_clock(Some(Rc::new(move || time.get())));
        let ended = Rc::new(Cell::new(false));
        let has_ended = Rc::clone(&ended);
        let _changes = show.changed(move |change| has_ended.set(has_ended.get() | change.ended));
        // The first effect starts at once.
        let mut steps = vec![show.read(|show| show.steps_left())];
        for _ in 0..200 {
            clock.set(clock.get() + 50.0);
            show.tick();
            let left = show.read(|show| show.steps_left());
            if steps.last() != Some(&left) {
                steps.push(left);
            }
            if ended.get() {
                break;
            }
        }
        assert!(ended.get());
        assert_eq!(steps, [1, 0]);
    });
}

#[test]
fn settings_choose_the_slides_and_the_pen() {
    run(|| {
        let (mut document, _) = slides(4);
        let mut settings = ShowSettings::default();
        settings.slides = ferroui_presentation::show::ShowSlides::Range(2, 3);
        settings.pen = Some(DrawingColor::rgb(0x00_80FF));
        document.set_show_properties(Some(settings.write()));
        let running = Running::new(document);
        assert_eq!(running.show.slide(), Some(1));
        assert_eq!(running.show.pen_color(), Color::from_rgb(0, 0x80, 0xFF));
        running.key(Key::End);
        assert_eq!(running.show.slide(), Some(2));
        running.close();
    });
}

#[test]
fn a_video_is_cut_and_fades() {
    let milliseconds = Duration::from_millis;
    let cut = MediaCut { start: 1_000.0, end: 2_000.0, fade_in: 500.0, fade_out: 1_000.0 };
    let file = ShowMediaFile {
        name: "/ppt/media/media1.mp4".to_owned(),
        content_type: "video/mp4".to_owned(),
        data: Arc::default(),
        is_video: true,
        is_looped: false,
        volume: 0.8,
        cut,
        rewinds: false,
    };
    let length = milliseconds(10_000);
    assert_eq!((file.start(), file.end(length)), (milliseconds(1_000), milliseconds(8_000)));
    let volume = |time| (file.volume_at(milliseconds(time), Some(length)) * 100.0).round();
    assert_eq!([1_000, 1_250, 1_500, 5_000, 7_500, 8_000].map(volume), [0.0, 40.0, 80.0, 80.0, 40.0, 0.0]);
    assert_eq!(file.volume_at(milliseconds(7_500), None), 0.8, "the length is not known yet");
    // What is cut off can be longer than the file.
    assert_eq!(file.end(milliseconds(500)), file.start());
}

/// The opacity and the width of the players that are in the window.
fn seen_players(stage: &Stage<SlideShowView>) -> Vec<(f64, f64)> {
    let all = stage.all::<ferroui_controls::Border>();
    let players = all.iter().filter(|border| border.name().as_deref() == Some("Player"));
    players.map(|border| (border.opacity(), border.bounds().width)).collect()
}

#[test]
fn a_video_fills_the_slide_while_it_plays() {
    run(|| {
        let session = PresentationSession::new(slides(2).0);
        session.edit(|editor| {
            editor.insert_media(&video(), "Video", None);
            editor.change_media_playback("All", |playback| {
                (playback.is_full_screen, playback.is_hidden) = (true, true);
                playback.start = MediaStart::Automatically;
                playback.cut.start = 1_500.0;
            })
        });
        let log = Rc::new(Log::default());
        let players = Rc::new(TestMedia(Rc::clone(&log)));
        let running = Running::with(session.document(), |show| show.set_media(Some(players)));
        running.pass(50.0);
        assert_eq!(*log.0.borrow(), ["open video/mp4 18", "play Some(1.5s)"]);
        let size = running.show.slide_size();
        assert_eq!(seen_players(&running.stage), [(1.0, size.height * 4.0 / 3.0)]);
        // It ends by itself, and is not seen any more, until a key goes on with it.
        let player = log.1.borrow().upgrade().unwrap();
        player.end();
        settle();
        assert_eq!(seen_players(&running.stage), [(0.0, 400.0)]);
        running.stage.key(Key::P, RawInputModifiers::ALT);
        assert_eq!(seen_players(&running.stage)[0].0, 1.0);
        running.close();
    });
}

#[test]
fn a_video_plays_in_the_editor() {
    run(|| {
        use crate::EditorCommand as C;
        let stage = editor(slides(1).0);
        stage.session.edit(|editor| editor.insert_media(&video(), "Video", None));
        settle();
        assert!(!stage.control.execute(C::PlayMedia), "nothing can play it");
        let log = Rc::new(Log::default());
        stage.control.set_show_media(Some(Rc::new(TestMedia(Rc::clone(&log)))));
        assert!(stage.control.execute(C::PlayMedia));
        settle();
        assert!(stage.control.is_playing() && stage.control.status().unwrap().is_checked(C::PlayMedia));
        assert!(stage.control.execute(C::PlayMedia));
        settle();
        assert!(!stage.control.is_playing() && !stage.control.status().unwrap().is_checked(C::PlayMedia));
        assert_eq!(*log.0.borrow(), ["open video/mp4 18", "play Some(0ns)", "close"]);

        for command in
            [C::PlayAcrossSlides, C::LoopMedia, C::RewindMedia, C::HideMedia, C::PlayFullScreen, C::MuteMedia]
        {
            let status = || stage.control.status().unwrap();
            assert!(status().is_enabled(command) && !status().is_checked(command), "{command:?}");
            assert!(EditorStatus::is_toggle(command));
            for is_on in [true, false] {
                assert!(stage.control.execute(command));
                assert_eq!(status().is_checked(command), is_on, "{command:?}");
            }
        }
        assert!(!stage.control.status().unwrap().is_enabled(C::PlayInBackground), "it is no sound");
        stage.close();
    });
}

#[test]
fn the_preview_of_a_video_ends_with_it() {
    run(|| {
        let session = PresentationSession::new(slides(1).0);
        let shape = session.edit(|editor| editor.insert_media(&video(), "Video", None)).unwrap();
        let log = Rc::new(Log::default());
        let media: Rc<dyn ShowMedia> = Rc::new(TestMedia(Rc::clone(&log)));
        let preview = ShowPreview::Media(shape);
        let show = ShowSession::preview(session.renderer(), Arc::new(session.document()), 0, preview, Some(media));
        let clock = Rc::new(Cell::new(1.0e9));
        let time = Rc::clone(&clock);
        show.set_clock(Some(Rc::new(move || time.get())));
        let ended = Rc::new(Cell::new(false));
        let has_ended = Rc::clone(&ended);
        let _changes = show.changed(move |change| has_ended.set(has_ended.get() | change.ended));
        let pass = |time: f64| {
            clock.set(clock.get() + time);
            show.tick();
        };
        pass(10_000.0);
        assert!(!ended.get());
        log.1.borrow().upgrade().unwrap().end();
        pass(100.0);
        assert!(!ended.get(), "its end is seen for a moment");
        pass(1_000.0);
        assert!(ended.get());
    });
}

#[test]
fn an_effect_waits_for_a_bookmark_of_a_video() {
    run(|| {
        let (document, square) = slides(1);
        let appear = |preset: &&Preset| (preset.class, preset.name) == (EffectClass::Entrance, "Appear");
        let appear = Preset::all().iter().find(appear).unwrap();
        let effect = appear.build(&Target::Shape(square), None, Trigger::Click);
        let session = PresentationSession::new(document);
        session.edit(|editor| editor.insert_media(&video(), "Video", None));
        let mut document = session.document();
        let id = document.change_slide(0, |sheet| {
            let video = Arc::make_mut(sheet.shapes.last_mut().unwrap());
            video.set_media_bookmarks(&[MediaBookmark { name: "Here".to_owned(), time: 1_000.0 }]);
            video.id
        });
        let id = id.unwrap();
        let waits = Interaction { bookmark: Some("Here".to_owned()), ..Interaction::click(id, vec![effect]) };
        document.change_slide(0, |sheet| {
            let mut timing = sheet.timing.as_ref().map(|timing| Timing::read(timing)).unwrap_or_default();
            timing.interactions.push(waits);
            sheet.timing = timing.write(&*sheet).map(Arc::new);
        });
        let log = Rc::new(Log::default());
        let players: Rc<dyn ShowMedia> = Rc::new(TestMedia(Rc::clone(&log)));
        let running = Running::with(document, |show| show.set_media(Some(players)));
        let is_seen = || running.color(144.0, 144.0) != Color::from_rgb(0xff, 0xff, 0xff);
        assert!(!is_seen());
        let sheet = running.show.read(|show| show.sheet().cloned()).unwrap();
        let center = sheet.shapes.last().unwrap().bounds().center();
        running.click(center.x, center.y);
        assert_eq!(running.show.media_position(id), Some(0.0));
        running.pass(600.0);
        assert!(!is_seen());
        // While it is stopped, it does not come nearer.
        running.click(center.x, center.y);
        running.pass(5_000.0);
        assert!(!is_seen());
        assert_eq!(running.show.media_position(id), Some(600.0));
        running.click(center.x, center.y);
        running.pass(450.0);
        assert!(is_seen());
        running.close();
    });
}

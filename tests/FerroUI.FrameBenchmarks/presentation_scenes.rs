//! The scenes of the presentation controls (the feature `presentation`): a full slide that is
//! typed into, moved on and zoomed, a deck that is paged and scrolled, and a show in the middle of
//! its transitions and animations. They are shown by name, and by the test `slides` of
//! `tests/frames.rs`; the lists of the harness do not have them.

use crate::clock::Clock;
use crate::scenes::Scene;
use ferroui_base::{Ref, Vector};
use ferroui_controls::{Control, Grid, ScrollViewer};
use ferroui_controls_presentation::{
    PresentationFluentTheme, PresentationSession, ShowSession, SlideEditor, SlideList, SlideShowView,
};
use ferroui_drawingml::geometry::PresetShape;
use ferroui_drawingml::properties::Geometry;
use ferroui_drawingml::text::{TextBody, TextPosition};
use ferroui_drawingml::transform::EmuRect;
use ferroui_presentation::edit::{Selection, TextPlace, TextSelection};
use ferroui_presentation::model::{Presentation, Shape};
use ferroui_presentation::timing::{EffectClass, Preset, Target, Timing, Trigger};
use ferroui_presentation::transition::{Transition, TransitionKind};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

/// The scenes, found by [`crate::scenes::scene`] like the others.
pub const PRESENTATION_SCENES: &[Scene] = &[
    Scene {
        name: "slides-type",
        build: typing,
        pointer: false,
        guards: "a character typed every frame into one of 60 shapes with text: the text of one shape is laid \
                 out and recorded again, and no other shape",
    },
    Scene {
        name: "slides-drag",
        build: dragging,
        pointer: false,
        guards: "one of 60 shapes moved every frame: its recorded scene is drawn at another place",
    },
    Scene {
        name: "slides-zoom",
        build: zooming,
        pointer: false,
        guards: "a slide with 60 shapes zoomed every frame: the recorded scenes are drawn at another scale",
    },
    Scene {
        name: "slides-pages",
        build: paging,
        pointer: false,
        guards: "another slide with 60 shapes every frame: the layout and the recording of a whole slide, and \
                 what is kept of slides that were shown",
    },
    Scene {
        name: "slides-list",
        build: list,
        pointer: false,
        guards: "the small pictures of 400 slides scrolled every frame: only those that are seen have controls, \
                 and a picture that was recorded is not recorded again",
    },
    Scene {
        name: "slides-transition",
        build: transitions,
        pointer: false,
        guards: "a show between two full slides: both are drawn from what was recorded of them",
    },
    Scene {
        name: "slides-animation",
        build: animations,
        pointer: false,
        guards: "a show with 60 shapes that fly in one after another: only what moves is recorded again",
    },
];

/// What the test `slides_open` shows once in a process: a presentation is read, and its first slide is
/// laid out, recorded and drawn.
pub const OPENING: Scene = Scene {
    name: "slides-open",
    build: opening,
    pointer: false,
    guards: "a file with 400 slides of 60 shapes opened in an editor, or the file that FERROUI_PRESENTATION \
             names: only the slide that is seen is laid out",
};

/// The shapes of a slide, in columns and rows.
const COLUMNS: i64 = 10;
const ROWS: i64 = 6;
/// The time a frame takes in a show, in milliseconds.
const FRAME: f64 = 1000.0 / 60.0;
/// The units of an inch.
const INCH: i64 = 914_400;

const SHAPES: [&str; 6] = ["rect", "roundRect", "ellipse", "rightArrow", "star5", "hexagon"];

/// A document of slides that are full of shapes with text.
fn document(slides: usize) -> Presentation {
    let mut document = Presentation::new();
    document.set_layout(0, 0, 6);
    document.change_slide(0, |sheet| sheet.shapes.clear());
    let session = PresentationSession::new(document);
    session.edit(|editor| {
        for row in 0..ROWS {
            for column in 0..COLUMNS {
                let number = row * COLUMNS + column;
                let place = EmuRect::new(
                    INCH / 2 + column * INCH * 5 / 4,
                    INCH / 2 + row * INCH * 11 / 10,
                    INCH * 23 / 20,
                    INCH * 19 / 20,
                );
                let shape = PresetShape::from_name(SHAPES[number as usize % SHAPES.len()]).expect("a preset shape");
                let mut shape = Shape::drawn(Geometry::preset(shape), place);
                *shape.text_mut() = TextBody::new(&format!("Shape {number}\nand its text"));
                editor.insert_shape("Insert Shape", shape, "Shape");
            }
        }
        for _ in 1..slides {
            editor.duplicate_slides();
        }
        editor.select_slides(&[0], 0);
        editor.select(Selection::default());
    });
    session.document()
}

fn root(control: Ref<Control>) -> Ref<Control> {
    let grid = Grid::new();
    grid.styles().add(PresentationFluentTheme::new().as_style());
    grid.children().add(control);
    grid.upcast()
}

/// An editor whose session does something every frame.
fn editing(
    document: Presentation,
    on_frame: impl Fn(&Ref<SlideEditor>, &PresentationSession, i32) + 'static,
) -> Ref<Control> {
    let (session, control) = (PresentationSession::new(document), SlideEditor::new());
    control.set_session(Some(&session));
    let editor = control.clone();
    Clock::follow(move |frame| on_frame(&editor, &session, frame));
    root(control.upcast())
}

/// The identifier of a shape on the first slide.
fn shape_at(document: &Presentation, index: usize) -> u32 {
    document.slide(0).shapes[index].id
}

/// The file that [`OPENING`] opens, which is made before the time is taken.
pub fn file() -> &'static [u8] {
    static FILE: OnceLock<Vec<u8>> = OnceLock::new();
    FILE.get_or_init(|| match std::env::var_os("FERROUI_PRESENTATION") {
        Some(path) => std::fs::read(path).expect("the presentation can be read"),
        None => document(400).save().expect("the presentation can be written"),
    })
}

fn opening() -> Ref<Control> {
    let document = Presentation::open(file()).expect("the presentation can be opened");
    let (session, control) = (PresentationSession::new(document), SlideEditor::new());
    control.set_session(Some(&session));
    root(control.upcast())
}

fn typing() -> Ref<Control> {
    let document = document(1);
    let place = TextPlace { shape: shape_at(&document, 33), cell: None };
    editing(document, move |_, session, frame| {
        session.edit(|editor| {
            // The text gets no longer than a shape has room for.
            if frame % 40 == 1 {
                let end = editor.text_body(place).map(|body| body.end()).unwrap_or_default();
                let all = TextSelection { anchor: TextPosition::default(), focus: end, ..TextSelection::default() };
                editor.select(Selection::text(place, all));
            }
            editor.insert_text(if frame % 6 == 0 { " " } else { "a" });
        });
    })
}

fn dragging() -> Ref<Control> {
    let document = document(1);
    let shape = shape_at(&document, 33);
    editing(document, move |_, session, frame| {
        session.edit(|editor| {
            if frame == 1 {
                editor.select(Selection::shape(shape));
                editor.begin_gesture();
            }
            let step = if frame / 60 % 2 == 0 { INCH / 24 } else { -INCH / 24 };
            editor.move_shapes(step, step / 2);
        });
    })
}

fn zooming() -> Ref<Control> {
    editing(document(1), |editor, _, frame| {
        let step = f64::from((frame % 240 - 120).abs()) / 120.0;
        editor.set_zoom_factor(0.5 + 1.5 * step);
    })
}

fn paging() -> Ref<Control> {
    let document = document(60);
    editing(document, |_, session, frame| {
        session.edit(|editor| {
            let count = editor.document().slide_count();
            let slide = frame.rem_euclid(count as i32) as usize;
            editor.select_slides(&[slide], slide);
        });
    })
}

fn list() -> Ref<Control> {
    let (session, control) = (PresentationSession::new(document(400)), SlideList::new());
    control.set_session(Some(&session));
    control.set_is_sorter(true);
    let list = control.clone();
    Clock::follow(move |frame| {
        // Down the list and back, ever a part of a tile.
        let viewer =
            list.get_visual_descendants().into_iter().find_map(|visual| visual.downcast::<ScrollViewer>().ok());
        let Some(viewer) = viewer else { return };
        let end = viewer.extent().height - viewer.viewport().height;
        let way = f64::from(frame) * 24.0 % (end * 2.0);
        viewer.set_offset(Vector::new(0.0, if way > end { end * 2.0 - way } else { way }));
    });
    root(control.upcast())
}

/// A show whose clock goes on with the frames, and that gets a click every so many of them.
fn showing(document: Presentation, clicks: i32) -> Ref<Control> {
    let session = PresentationSession::new(document);
    let show = ShowSession::new(session.renderer(), Arc::new(session.document()));
    let time = Rc::new(Cell::new(0.0));
    let clock = Rc::clone(&time);
    show.set_clock(Some(Rc::new(move || clock.get())));
    show.start(0);
    let control = SlideShowView::new();
    control.set_session(Some(&show));
    Clock::follow(move |frame| {
        time.set(f64::from(frame) * FRAME);
        if frame % clicks == 0 {
            show.next();
        }
        show.tick();
    });
    root(control.upcast())
}

fn transitions() -> Ref<Control> {
    let mut document = document(60);
    for slide in 0..document.slide_count() {
        document.change_slide(slide, |sheet| {
            let fade = Transition::new(TransitionKind::Fade { through_black: false });
            Transition { duration: 30.0 * FRAME, ..fade }.set_on(sheet);
        });
    }
    showing(document, 30)
}

fn animations() -> Ref<Control> {
    let mut document = document(20);
    let is_fly_in = |preset: &&Preset| preset.class == EffectClass::Entrance && preset.name == "Fly In";
    let preset = Preset::all().iter().find(is_fly_in).expect("the effect is there");
    for slide in 0..document.slide_count() {
        document.change_slide(slide, |sheet| {
            let mut timing = Timing::default();
            let shapes: Vec<u32> = sheet.shapes.iter().map(|shape| shape.id).collect();
            timing.effects =
                shapes.iter().map(|shape| preset.build(&Target::Shape(*shape), None, Trigger::After)).collect();
            sheet.timing = timing.write(&*sheet).map(Arc::new);
        });
    }
    showing(document, 10_000)
}

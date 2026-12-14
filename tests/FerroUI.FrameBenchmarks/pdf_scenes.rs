//! The scenes of the PDF control (the feature `pdf`): heavy pages scrolled and zoomed, drawn from
//! the GPU page textures of the control (#1757) and from their drawing commands, so that the two
//! paths are measured against each other on the same pages. They are in the window suite of the
//! gate only when `--window-scenes` names them (`scripts/perf/gate.py`), and they need a linked
//! PDFium (docs/pdf.md, section 6).

use crate::clock::Clock;
use crate::scenes::Scene;
use ferroui_base::{Ref, Upcast};
use ferroui_controls::{Control, Grid};
use ferroui_controls_pdf::{testing, PdfView, PdfViewFluentTheme};

/// The scenes, found by [`crate::scenes::scene`] like the others.
pub const PDF_SCENES: &[Scene] = &[
    Scene {
        name: "pdf-scroll",
        build: scroll,
        pointer: false,
        guards: "heavy PDF pages (maps, drawings, scanned pages) scrolled every frame, drawn from the GPU \
                 textures of the page cache: a frame moves textures and replays no drawing commands (#1757)",
    },
    Scene {
        name: "pdf-scroll-vector",
        build: scroll_vector,
        pointer: false,
        guards: "the pages of pdf-scroll drawn from their drawing commands: the path the page cache is \
                 measured against",
    },
    Scene {
        name: "pdf-zoom",
        build: zoom,
        pointer: false,
        guards: "heavy PDF pages zoomed in and out, with rests: textures scaled during the gesture and \
                 drawn again at each rest (#1757)",
    },
    Scene {
        name: "pdf-zoom-vector",
        build: zoom_vector,
        pointer: false,
        guards: "the zoom of pdf-zoom with every page drawn from its drawing commands",
    },
];

/// The pages of the scenes: the three kinds of heavy page in turn.
const PAGES: usize = 30;
/// How far the pages scroll a frame, in device-independent pixels.
const SCROLL_PER_FRAME: f64 = 30.0;
/// Where the scroll starts again: within the extent of the pages at a zoom of 1.
const SCROLL_RANGE: f64 = 30_000.0;
/// The zoom of a cycle of the zoom scenes: in from 0.75 to 2 over 120 frames, a rest of 60 frames,
/// out over 120 frames, a rest of 60 frames.
const ZOOM_CYCLE: i32 = 360;

fn view(cache: bool) -> Ref<PdfView> {
    let view = PdfView::new();
    view.set_is_page_cache_enabled(cache);
    if let Err(error) = view.load_from_bytes(testing::heavy_pages(PAGES), None) {
        panic!("the PDF scenes need a linked PDFium (docs/pdf.md, section 6): {error}");
    }
    view
}

fn root(view: &Ref<PdfView>) -> Ref<Control> {
    let grid = Grid::new();
    grid.styles().add(PdfViewFluentTheme::new().as_style());
    grid.children().add(view);
    grid.upcast()
}

fn scrolling(cache: bool) -> Ref<Control> {
    let view = view(cache);
    let follower = view.clone();
    Clock::follow(move |frame| follower.scroll_to_vertical_offset((f64::from(frame) * SCROLL_PER_FRAME) % SCROLL_RANGE));
    root(&view)
}

fn zooming(cache: bool) -> Ref<Control> {
    let view = view(cache);
    let follower = view.clone();
    Clock::follow(move |frame| follower.set_zoom_factor(zoom_at(frame)));
    root(&view)
}

/// The zoom of a frame of the zoom scenes.
fn zoom_at(frame: i32) -> f64 {
    let (low, high) = (0.75, 2.0);
    let step = frame.rem_euclid(ZOOM_CYCLE);
    match step {
        0..120 => low + (high - low) * f64::from(step) / 120.0,
        120..180 => high,
        180..300 => high - (high - low) * f64::from(step - 180) / 120.0,
        _ => low,
    }
}

fn scroll() -> Ref<Control> {
    scrolling(true)
}

fn scroll_vector() -> Ref<Control> {
    scrolling(false)
}

fn zoom() -> Ref<Control> {
    zooming(true)
}

fn zoom_vector() -> Ref<Control> {
    zooming(false)
}

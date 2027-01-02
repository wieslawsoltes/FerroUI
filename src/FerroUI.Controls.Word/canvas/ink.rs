//! Drawing on the pages with a pen, and wiping strokes away.

use super::pointer::Drag;
use super::{WordCanvas, WordTool};
use ferroui_base::input::{PointerPoint, PointerType};
use ferroui_base::media::DrawingContext;
use ferroui_base::{Matrix, Point, Rect};
use ferroui_controls_office::SceneTarget;
use ferroui_openxml::ink::{Ink, InkBrush, InkPoint, InkStroke, EMU_PER_INK_UNIT};
use ferroui_openxml::units::pixels_to_emu;
use ferroui_word_layout::{draw_stroke, Scene};
use ferroui_word_model::edit::{Editor, MOST_STROKES};
use ferroui_word_model::{Object, Position, StoryId};
use std::sync::Arc;

/// How far a stroke can be from others that it is put into one drawing with, in pixels.
const NEAR: f64 = 96.0;
/// How far from a stroke the eraser of whole strokes can be, in pixels of the screen.
const REACH: f64 = 4.0;

/// A pen for the pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WordPen {
    pub color: [u8; 3],
    /// The width of its lines in thousandths of a centimeter.
    pub width: u32,
    /// It marks text, which stays readable.
    pub is_highlighter: bool,
}

impl WordPen {
    /// The pen that is there at the start.
    pub const PEN: Self = Self {
        color: [0, 0, 0],
        width: 50,
        is_highlighter: false,
    };
    pub const HIGHLIGHTER: Self = Self {
        color: [0xFF, 0xFF, 0],
        width: 600,
        is_highlighter: true,
    };

    /// The widths that are offered for it.
    pub fn widths(self) -> [u32; 5] {
        match self.is_highlighter {
            true => [200, 400, 600, 800, 1_000],
            false => [25, 35, 50, 100, 200],
        }
    }

    pub fn brush(self) -> InkBrush {
        let width = f64::from(self.width);
        match self.is_highlighter {
            true => InkBrush::highlighter(self.color, width),
            false => InkBrush::pen(self.color, width),
        }
    }
}

/// The pens that are at hand.
#[derive(Clone, Copy, Debug)]
pub(super) struct Pens {
    pen: WordPen,
    highlighter: WordPen,
    eraser: Option<u32>,
}

impl Default for Pens {
    fn default() -> Self {
        Self {
            pen: WordPen::PEN,
            highlighter: WordPen::HIGHLIGHTER,
            eraser: None,
        }
    }
}

/// A stroke that is drawn. Its points are in the coordinates of the page.
pub(super) struct Stroke {
    page: usize,
    stroke: InkStroke,
}

/// Where a pen is on a page, in thousandths of a centimeter.
fn to_units(point: Point) -> (f64, f64) {
    let unit = EMU_PER_INK_UNIT as f64;
    let units = |length: f64| pixels_to_emu(length) as f64 / unit;
    (units(point.x), units(point.y))
}

impl WordCanvas {
    /// Has the pens of another view at hand.
    pub(crate) fn take_pens(&self, other: &Self) {
        self.pens.set(other.pens.get());
    }

    /// The pen, or the text marker, that is used when that tool is taken.
    pub fn pen(&self, is_highlighter: bool) -> WordPen {
        let pens = self.pens.get();
        match is_highlighter {
            true => pens.highlighter,
            false => pens.pen,
        }
    }

    /// Takes a pen, which is at hand from then on.
    pub fn take_pen(&self, pen: WordPen) {
        let mut pens = self.pens.get();
        match pen.is_highlighter {
            true => pens.highlighter = pen,
            false => pens.pen = pen,
        }
        self.pens.set(pens);
        self.set_tool(WordTool::Pen(pen));
    }

    /// How wide the eraser is, in thousandths of a centimeter; `None` for whole strokes.
    pub fn ink_eraser(&self) -> Option<u32> {
        self.pens.get().eraser
    }

    pub fn take_ink_eraser(&self, width: Option<u32>) {
        let eraser = width;
        self.pens.set(Pens {
            eraser,
            ..self.pens.get()
        });
        self.set_tool(WordTool::InkEraser(width));
    }

    /// A pen goes down, or what is used as one.
    pub(super) fn press_ink(&self, tool: &WordTool, at: Point) {
        let Some(page) = self.page_at(at).filter(|_| !self.is_read_only()) else {
            return;
        };
        match tool {
            WordTool::Pen(pen) => {
                let brush = Arc::new(pen.brush());
                let points = vec![self.ink_point(page, at, self.force.get())];
                let stroke = InkStroke { brush, points };
                self.start_drag(Drag::Ink(Box::new(Stroke { page, stroke })));
            }
            WordTool::InkEraser(width) => {
                // All that is wiped away until the pen goes up is one step.
                self.edit(Editor::end_typing);
                self.erase_ink_at(at, *width);
                self.start_drag(Drag::Erase(at, *width));
            }
            _ => {}
        }
    }

    fn ink_point(&self, page: usize, at: Point, force: Option<f64>) -> InkPoint {
        let (x, y) = to_units(self.to_page(page, at));
        let point = InkPoint::new(x.round() as i32, y.round() as i32);
        match force {
            Some(force) => point.with_force(force),
            None => point,
        }
    }

    /// The pen moves while it is down: all the places since the last time.
    pub(super) fn move_ink(&self, points: &[PointerPoint]) {
        if let Drag::Ink(drawn) = &mut *self.drag.borrow_mut() {
            let places = &mut drawn.stroke.points;
            for point in points {
                let point = self.ink_point(drawn.page, point.position, force_of(point));
                let is_same = places
                    .last()
                    .is_some_and(|last| (last.x, last.y) == (point.x, point.y));
                if !is_same {
                    places.push(point);
                }
            }
        }
        self.overlay.invalidate_visual();
    }

    /// The eraser moves while it is down.
    pub(super) fn erase_between(&self, from: Point, to: Point, width: Option<u32>) {
        let length = Point::distance(from, to);
        // Steps that leave nothing between two of them.
        let step = match width {
            Some(width) => self.on_screen(width) / 4.0,
            None => REACH,
        };
        let steps = (length / step.max(1.0)).ceil().clamp(1.0, 200.0);
        for index in 1..=steps as u32 {
            let part = f64::from(index) / steps;
            let x = from.x + (to.x - from.x) * part;
            let y = from.y + (to.y - from.y) * part;
            self.erase_ink_at(Point::new(x, y), width);
        }
    }

    /// How long something is on the screen, from thousandths of a centimeter.
    fn on_screen(&self, units: u32) -> f64 {
        f64::from(units) * self.zoom.get() * 96.0 / 2_540.0
    }

    fn erase_ink_at(&self, at: Point, width: Option<u32>) {
        let (Some(page), Some(session)) = (self.page_at(at), self.session()) else {
            return;
        };
        let point = self.to_page(page, at);
        let radius = match width {
            Some(width) => f64::from(width) / 2.0,
            None => to_units(Point::new(REACH / self.zoom.get(), 0.0)).0,
        };
        let mut touched =
            session.locate(|_, locator| locator.inks_at(page, (point.x, point.y), radius));
        if touched.is_empty() {
            return;
        }
        // From the end, so that the places of the others stay when a drawing goes.
        touched.sort_by(|one, other| other.0.cmp(&one.0));
        session.edit(|editor| {
            for (place, middle) in &touched {
                editor.erase_ink(place, *middle, radius, width.is_none());
            }
        });
    }

    /// The pen goes up: its stroke goes into the document.
    pub(super) fn release_ink(&self, drawn: Stroke) {
        let Stroke { page, stroke } = drawn;
        let ink = Ink {
            strokes: vec![stroke],
        };
        if !self.join_ink(page, &ink) {
            self.add_ink(page, &ink);
        }
    }

    fn add_ink(&self, page: usize, ink: &Ink) {
        let (Some(session), Some([left, top, ..])) = (self.session(), ink.bounds()) else {
            return;
        };
        let story = self.edge_story().unwrap_or(StoryId::BODY);
        let pixels = |units: i32| f64::from(units) * 96.0 / 2_540.0;
        let corner = (pixels(left), pixels(top));
        let near = session.locate(|_, locator| locator.anchor_near(page, story, corner));
        let Some((position, origin)) = near else {
            return;
        };
        let corner = (-pixels_to_emu(origin.x), -pixels_to_emu(origin.y));
        let at = session.edit(|editor| editor.insert_ink(&position, corner, ink));
        self.remember_ink(at);
    }

    /// Puts strokes into the drawing with those before, when they are near and nothing else was
    /// done since.
    fn join_ink(&self, page: usize, ink: &Ink) -> bool {
        let Some((at, known)) = self.last_ink.take() else {
            return false;
        };
        let (Some(session), Some(bounds)) = (self.session(), ink.bounds()) else {
            return false;
        };
        let place = session.locate(|_, locator| locator.object(&at, page));
        let Some(place) = place.filter(|it| it.page == page && Arc::ptr_eq(&it.object, &known))
        else {
            return false;
        };
        let pixels = |units: i32| f64::from(units) * 96.0 / 2_540.0;
        let [left, top, right, bottom] = bounds.map(pixels);
        let area = Rect::from_points(Point::new(left, top), Point::new(right, bottom));
        let (frame, matrix) = (place.place.rect, place.place.matrix);
        if matrix != Matrix::IDENTITY || !frame.inflate(NEAR).intersects(area) {
            return false;
        }
        let (x, y) = to_units(frame.position());
        let (x, y) = (x.round() as i32, y.round() as i32);
        let is_joined = session.edit(|editor| {
            let drawing = editor.document().drawing_at(&at);
            let all = drawing.and_then(|drawing| editor.document().ink_in(drawing));
            let Some(mut all) = all.filter(|all| all.strokes.len() < MOST_STROKES) else {
                return false;
            };
            for stroke in &ink.strokes {
                let moved = |point: &InkPoint| InkPoint {
                    x: point.x - x,
                    y: point.y - y,
                    ..*point
                };
                all.strokes.push(InkStroke {
                    brush: stroke.brush.clone(),
                    points: stroke.points.iter().map(moved).collect(),
                });
            }
            editor.set_ink(&at, &all)
        });
        if is_joined {
            self.remember_ink(Some(at));
        }
        is_joined
    }

    /// Keeps the drawing that the next stroke can go into.
    fn remember_ink(&self, at: Option<Position>) {
        let drawing = at.and_then(|at| {
            let object = self.read(|editor| {
                let paragraph = editor.document().paragraph(&at)?;
                paragraph.object_at(at.offset as usize).cloned()
            });
            Some((at, object.flatten()?))
        });
        *self.last_ink.borrow_mut() = drawing;
    }

    /// The stroke that is drawn now, over the pages.
    pub(super) fn draw_wet_ink(&self, context: &mut DrawingContext, drawn: &Stroke) {
        let (Some(session), zoom) = (self.session(), self.zoom.get()) else {
            return;
        };
        let mut scene = Scene::new();
        let render = session.painter().render_interface().clone();
        draw_stroke(&mut scene, &drawn.stroke, &*render, false);
        let corner = self.to_canvas(drawn.page, Point::default());
        let matrix =
            Matrix::create_scale(zoom, zoom) * Matrix::create_translation(corner.x, corner.y);
        let state = context.push_transform(matrix);
        scene.draw(&mut SceneTarget::new(context));
        context.pop(state);
    }

    /// The circle of an eraser on the screen.
    pub(super) fn eraser_radius(&self, width: Option<u32>) -> f64 {
        width.map_or(REACH, |width| self.on_screen(width) / 2.0)
    }
}

/// How hard a pen is pressed. Others cannot say it.
pub(super) fn force_of(point: &PointerPoint) -> Option<f64> {
    let is_pen = point.pointer.type_() == PointerType::Pen;
    is_pen.then(|| f64::from(point.properties.pressure))
}

/// The ink that strokes were put into last.
pub(super) type LastInk = Option<(Position, Arc<Object>)>;

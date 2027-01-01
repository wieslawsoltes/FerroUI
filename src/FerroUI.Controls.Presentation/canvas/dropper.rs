//! Taking a color from the slide for a palette.

use super::{brush, pen, SlideCanvas};
use crate::session::PresentationSession;
use ferroui_base::media::{Color, DrawingContext};
use ferroui_base::{Point, Rect, Size};
use ferroui_presentation::model::SheetRef;
use std::rc::Rc;

/// The pixels of a sheet, one for each pixel of its size.
pub(super) struct Pixels {
    view: SheetRef,
    width: usize,
    height: usize,
    /// Blue, green, red and alpha.
    data: Vec<u8>,
}

impl Pixels {
    fn at(&self, point: Point) -> Option<Color> {
        let (x, y) = (point.x.floor(), point.y.floor());
        if x < 0.0 || y < 0.0 || x >= self.width as f64 || y >= self.height as f64 {
            return None;
        }
        let at = (y as usize * self.width + x as usize) * 4;
        let pixel = self.data.get(at..at + 4)?;
        Some(Color::from_rgb(pixel[2], pixel[1], pixel[0]))
    }
}

/// What gets the color, or nothing when there is none.
pub(crate) type TakeColor = Rc<dyn Fn(Option<Color>)>;

impl PresentationSession {
    /// Lets the user take a color from the slide with the next click. `take` gets it.
    pub(crate) fn pick_color(&self, take: TakeColor) {
        let before = self.color_picker().replace(Some(take));
        if let Some(before) = before {
            before(None);
        }
        self.raise_options();
    }

    /// Whether the next click takes a color.
    pub fn is_picking_color(&self) -> bool {
        self.color_picker().borrow().is_some()
    }

    /// Ends taking a color, with the one that was found.
    pub(crate) fn finish_color(&self, color: Option<Color>) -> bool {
        let Some(take) = self.color_picker().take() else { return false };
        self.raise_options();
        take(color);
        true
    }
}

impl SlideCanvas {
    pub(super) fn is_picking_color(&self) -> bool {
        self.session().is_some_and(|session| session.is_picking_color())
    }

    /// The color of the slide at a point of it.
    pub(super) fn color_at(&self, point: Point) -> Option<Color> {
        let session = self.session()?;
        let view = session.read(|editor| editor.view());
        let is_known = self.pixels.borrow().as_ref().is_some_and(|pixels| pixels.view == view);
        if !is_known {
            let pixels =
                crate::export::pixels_of(&session).map(|(width, height, data)| Pixels { view, width, height, data });
            *self.pixels.borrow_mut() = pixels;
        }
        self.pixels.borrow().as_ref()?.at(point)
    }

    /// Takes the color at a point.
    pub(super) fn take_color(&self, point: Point) {
        let color = self.color_at(point);
        *self.pixels.borrow_mut() = None;
        if let Some(session) = self.session() {
            session.finish_color(color);
        }
    }

    /// Leaves everything as it is.
    pub(super) fn stop_picking_color(&self) {
        if let Some(session) = self.session() {
            session.finish_color(None);
        }
    }

    /// Forgets the pixels when no color is taken any more, and when the slide changed.
    pub(super) fn forget_pixels(&self) {
        *self.pixels.borrow_mut() = None;
    }

    /// Draws the color under the pointer beside it.
    pub(super) fn draw_dropper(&self, context: &mut DrawingContext) {
        const SIDE: f64 = 36.0;
        let Some(point) = self.pointer.get().filter(|_| self.is_picking_color()) else { return };
        let Some(color) = self.color_at(point) else { return };
        let at = self.to_canvas(point);
        // On the other side of the pointer where the canvas ends.
        let size = self.bounds().size();
        let left = if at.x + 16.0 + SIDE > size.width { at.x - 16.0 - SIDE } else { at.x + 16.0 };
        let top = if at.y - 16.0 - SIDE < 0.0 { at.y + 16.0 } else { at.y - 16.0 - SIDE };
        let place = Rect::from_position_size(Point::new(left, top), Size::new(SIDE, SIDE));
        let white = brush(0xFFFF_FFFF);
        let edge = pen(0xFF60_6060, 1.0);
        context.draw_rectangle(Some(&white), Some(&edge), place.inflate(3.0), 3.0, 3.0, &Default::default());
        let fill = brush(color.to_uint32());
        context.draw_rectangle(Some(&fill), None, place, 2.0, 2.0, &Default::default());
    }
}

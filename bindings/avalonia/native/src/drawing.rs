//! What .NET draws, as records of the command ring: a drawing call is no call of the library.

use crate::custom_draw::{pop_drawing, with_context, with_context_push};
use crate::managed_media::{brush_of, geometry_of, pen_of, render_options, rounded, text_options, value_of, FerroPaint, FerroStroke};
use ferroui_base::media::{BoxShadows, IEffect, IImage};
use ferroui_base::{Matrix, Point, Rect};
use ferroui_capi::{FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_OK};
use ferroui_capi_base::opaque;
use std::rc::Rc;

/// The start of every record of a drawing; the numbers of the call follow it.
#[repr(C)]
pub struct FerroDrawRecord {
    /// The command, what is drawn and the size, as every record of the ring has them.
    pub header: u64,
    /// The drawing.
    pub token: i64,
    /// The geometry, the image, the effect or the shadows; `0` for none.
    pub object: FerroHandle,
    pub fill: FerroPaint,
    pub stroke: FerroStroke,
}

/// Draws a record. What there is to draw are the numbers of `FerroDraw` in C#.
pub(crate) fn draw(what: u16, record: &FerroDrawRecord, numbers: &[f64]) -> FerroStatus {
    let token = record.token;
    let rect = |at: usize| numbers.get(at..at + 4).map(|n| Rect::new(n[0], n[1], n[2], n[3]));
    let shape = || numbers.first_chunk::<12>().map(rounded);
    // SAFETY: the record has the paint and the pen.
    let (fill, stroke) = unsafe { (brush_of(&record.fill), pen_of(&record.stroke)) };
    let drawn = (|| match what {
        0 => {
            let shadows = if record.object == 0 { BoxShadows::default() } else { opaque::clone_value(record.object).ok()? };
            let shape = shape()?;
            Some(with_context(token, |context| context.draw_rounded_rectangle(fill.as_ref(), stroke.as_ref(), shape, &shadows)))
        }
        1 => {
            let rect = rect(0)?;
            Some(with_context(token, |context| context.draw_ellipse(fill.as_ref(), stroke.as_ref(), rect)))
        }
        2 => {
            let (stroke, line) = (stroke.as_ref()?, rect(0)?);
            Some(with_context(token, |context| context.draw_line(stroke, Point::new(line.x, line.y), Point::new(line.width, line.height))))
        }
        3 => {
            let geometry = geometry_of(record.object)?;
            Some(with_context(token, |context| context.draw_geometry(fill.as_ref(), stroke.as_ref(), &geometry)))
        }
        4 => {
            let (image, from, to) = (value_of::<Rc<dyn IImage>>(record.object)?, rect(0)?, rect(4)?);
            Some(with_context(token, |context| context.draw_image_with_rects(&*image, from, to)))
        }
        5 => {
            let rect = rect(0)?;
            Some(with_context_push(token, |context| context.push_clip(rect)))
        }
        6 => {
            let shape = shape()?;
            Some(with_context_push(token, |context| context.push_rounded_clip(shape)))
        }
        7 => {
            let geometry = geometry_of(record.object)?;
            Some(with_context_push(token, |context| context.push_geometry_clip(&geometry)))
        }
        8 => {
            let opacity = *numbers.first()?;
            Some(with_context_push(token, |context| context.push_opacity(opacity)))
        }
        9 => {
            let (mask, rect) = (fill.as_ref()?, rect(0)?);
            Some(with_context_push(token, |context| context.push_opacity_mask(mask, rect)))
        }
        10 => {
            let m = numbers.first_chunk::<6>()?;
            Some(with_context_push(token, |context| context.push_transform(Matrix::new(m[0], m[1], m[2], m[3], m[4], m[5]))))
        }
        11 => {
            let (effect, rect) = (value_of::<Rc<dyn IEffect>>(record.object)?, rect(0)?);
            Some(with_context_push(token, |context| context.push_effect(&effect, rect)))
        }
        12 => {
            let n = numbers.first_chunk::<5>()?.map(|n| n as i32);
            Some(with_context_push(token, |context| context.push_render_options(render_options(n[0], n[1], n[2], n[3], n[4]))))
        }
        13 => {
            let n = numbers.first_chunk::<3>()?.map(|n| n as i32);
            Some(with_context_push(token, |context| context.push_text_options(text_options(n[0], n[1], n[2]))))
        }
        14 => Some(pop_drawing(token)),
        _ => Some(FERRO_INVALID_ARGUMENT),
    })();
    // A line without a pen is nothing to draw; a state has to be there for its end.
    drawn.unwrap_or(if what == 2 { FERRO_OK } else { FERRO_BAD_HANDLE })
}

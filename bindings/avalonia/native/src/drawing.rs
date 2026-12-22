//! What .NET draws, as records of the command ring: a drawing call is no call of the library.

use crate::custom_draw::{pop_drawing, with_context, with_context_push};
use crate::managed_media::{geometry_of, render_options, rounded, text_options, value_of, FerroPaint, FerroStroke, Paints};
use crate::managed_text::draw_text;
use ferroui_base::media::{BoxShadows, FormattedText, GlyphRun, IEffect, IImage};
use ferroui_base::platform::IGeometryImpl;
use ferroui_base::{Matrix, Point, Rect};
use crate::members_bitmaps::bitmap_of;
use ferroui_capi::images::bitmap_of_handle;
use ferroui_capi::{FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_OK};
use ferroui_capi_base::opaque;
use std::rc::Rc;

/// The calls of a drawing context, as the numbers of their records. C# has them as `FerroDraw`
/// (`scripts/generate_avalonia_bridge.py`), and the generator writes a record for each call of `DrawingContext` by its name.
pub(crate) mod call {
    pub const DRAW_RECTANGLE: u16 = 0;
    pub const DRAW_ELLIPSE: u16 = 1;
    pub const DRAW_LINE: u16 = 2;
    pub const DRAW_GEOMETRY: u16 = 3;
    pub const DRAW_IMAGE: u16 = 4;
    pub const DRAW_TEXT: u16 = 5;
    pub const DRAW_GLYPH_RUN: u16 = 6;
    pub const PUSH_CLIP: u16 = 7;
    pub const PUSH_GEOMETRY_CLIP: u16 = 8;
    pub const PUSH_OPACITY: u16 = 9;
    pub const PUSH_OPACITY_MASK: u16 = 10;
    pub const PUSH_TRANSFORM: u16 = 11;
    pub const PUSH_EFFECT: u16 = 12;
    pub const PUSH_RENDER_OPTIONS: u16 = 13;
    pub const PUSH_TEXT_OPTIONS: u16 = 14;
    pub const POP: u16 = 15;
    // Those of `ImmediateDrawingContext` alone (`immediate_drawing.rs`).
    pub const DRAW_BITMAP: u16 = 16;
    pub const FILL_RECTANGLE: u16 = 17;
    pub const PUSH_SET_TRANSFORM: u16 = 18;
    pub const PUSH_PRE_TRANSFORM: u16 = 19;
    pub const PUSH_POST_TRANSFORM: u16 = 20;
    pub const PUSH_TRANSFORM_CONTAINER: u16 = 21;
}

/// The start of every record of a drawing; the numbers of the call follow it, as they lie in the memory of .NET.
#[repr(C)]
pub struct FerroDrawRecord {
    /// The command, what is drawn and the size, as every record of the ring has them.
    pub header: u64,
    /// The drawing.
    pub token: i64,
    /// The geometry, the image, the text, the effect or the shadows; `0` for none.
    pub object: FerroHandle,
    pub fill: FerroPaint,
    pub stroke: FerroStroke,
}

/// The matrix a record begins with, row by row.
pub(crate) fn matrix_of(numbers: &[f64]) -> Option<Matrix> {
    let m = numbers.first_chunk::<9>()?;
    Some(Matrix::new_3x3(m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], m[8]))
}

/// Draws the record of a [`call`]. `paints` has the brush and the pen of the one before it.
pub(crate) fn draw(paints: &mut Paints, what: u16, record: &FerroDrawRecord, numbers: &[f64]) -> FerroStatus {
    let token = record.token;
    let rect = |at: usize| numbers.get(at..at + 4).map(|n| Rect::new(n[0], n[1], n[2], n[3]));
    let point = |at: usize| numbers.get(at..at + 2).map(|n| Point::new(n[0], n[1]));
    let shape = || numbers.first_chunk::<12>().map(rounded);
    let (fill, stroke) = paints.of(&record.fill, &record.stroke);
    let drawn = (|| match what {
        call::DRAW_RECTANGLE => {
            let shadows = if record.object == 0 { BoxShadows::default() } else { opaque::clone_value(record.object).ok()? };
            let shape = shape()?;
            Some(with_context(token, |context| context.draw_rounded_rectangle(fill, stroke, shape, &shadows)))
        }
        call::DRAW_ELLIPSE => {
            let rect = rect(0)?;
            Some(with_context(token, |context| context.draw_ellipse(fill, stroke, rect)))
        }
        call::DRAW_LINE => {
            let (from, to) = (point(0)?, point(2)?);
            // Without a pen there is nothing to draw.
            Some(stroke.map_or(FERRO_OK, |stroke| with_context(token, |context| context.draw_line(stroke, from, to))))
        }
        call::DRAW_GEOMETRY => {
            if opaque::is_opaque(record.object) {
                // One of the renderer, which no property system has: the outline of a glyph.
                let geometry = opaque::get_arc_dyn::<dyn IGeometryImpl>(record.object).ok()?;
                return Some(with_context(token, |context| context.draw_geometry_impl(fill, stroke, &geometry)));
            }
            let geometry = geometry_of(record.object)?;
            Some(with_context(token, |context| context.draw_geometry(fill, stroke, &geometry)))
        }
        call::DRAW_IMAGE => {
            let (mut from, to) = (rect(0)?, rect(4)?);
            let bitmap = if opaque::is_opaque(record.object) { Some(bitmap_of(record.object)?) } else { bitmap_of_handle(record.object) };
            // A part of a bitmap is in its pixels, where its size is in units.
            if let Some(scale) = bitmap.as_ref().map(|bitmap| bitmap.dpi().x / 96.0).filter(|scale| *scale > 0.0) {
                from = Rect::new(from.x * scale, from.y * scale, from.width * scale, from.height * scale);
            }
            let drawn = |image: &dyn IImage| with_context(token, |context| context.draw_image_with_rects(image, from, to));
            Some(match bitmap {
                Some(bitmap) => drawn(&bitmap),
                None => drawn(&*value_of::<Rc<dyn IImage>>(record.object)?),
            })
        }
        call::DRAW_TEXT => {
            let (origin, mut is_known) = (point(0)?, false);
            let status = with_context(token, |context| {
                is_known = opaque::with::<FormattedText, _>(record.object, |text| Ok(context.draw_text(text, origin))).is_ok()
                    || draw_text(record.object, context, origin);
            });
            is_known.then_some(status)
        }
        call::DRAW_GLYPH_RUN => {
            let run = opaque::get_rc::<GlyphRun>(record.object).ok()?;
            Some(with_context(token, |context| context.draw_glyph_run(fill, &run)))
        }
        // The corners of a rounded one follow the rectangle.
        call::PUSH_CLIP => match shape() {
            Some(shape) => Some(with_context_push(token, |context| context.push_rounded_clip(shape))),
            None => {
                let rect = rect(0)?;
                Some(with_context_push(token, |context| context.push_clip(rect)))
            }
        },
        call::PUSH_GEOMETRY_CLIP => {
            let geometry = geometry_of(record.object)?;
            Some(with_context_push(token, |context| context.push_geometry_clip(&geometry)))
        }
        call::PUSH_OPACITY => {
            let opacity = *numbers.first()?;
            Some(with_context_push(token, |context| context.push_opacity(opacity)))
        }
        call::PUSH_OPACITY_MASK => {
            let (mask, rect) = (fill?, rect(0)?);
            Some(with_context_push(token, |context| context.push_opacity_mask(mask, rect)))
        }
        call::PUSH_TRANSFORM => {
            let matrix = matrix_of(numbers)?;
            Some(with_context_push(token, |context| context.push_transform(matrix)))
        }
        call::PUSH_EFFECT => {
            let (effect, rect) = (value_of::<Rc<dyn IEffect>>(record.object)?, rect(0)?);
            Some(with_context_push(token, |context| context.push_effect(&effect, rect)))
        }
        call::PUSH_RENDER_OPTIONS => {
            let n = numbers.first_chunk::<5>()?.map(|n| n as i32);
            Some(with_context_push(token, |context| context.push_render_options(render_options(n[0], n[1], n[2], n[3], n[4]))))
        }
        call::PUSH_TEXT_OPTIONS => {
            let n = numbers.first_chunk::<3>()?.map(|n| n as i32);
            Some(with_context_push(token, |context| context.push_text_options(text_options(n[0], n[1], n[2]))))
        }
        call::POP => Some(pop_drawing(token)),
        _ => Some(FERRO_INVALID_ARGUMENT),
    })();
    // A state has to be there for its end.
    drawn.unwrap_or(FERRO_BAD_HANDLE)
}

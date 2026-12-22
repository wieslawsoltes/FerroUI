//! What an operation of an application draws with FerroUI on the thread that draws the frame (`ImmediateDrawingContext` of .NET), as records
//! in shared memory ([`FerroDrawRecord`] and the numbers of the call, as in `ring`).
//!
//! FerroUI calls an operation once and gives it the memory with that call. What the operation drew lies there when the call returns, so a
//! drawing or a pushed state is no call of the library. .NET has the records drawn before that only where it needs what they did: for the canvas of the
//! renderer, for the transform, and when there is no room for the next one.
//!
//! A record has colors and numbers, or handles that belong to no thread: a bitmap, shadows, the picture of a glyph run, and a brush or a pen that is
//! more than a color ([`ferro_avalonia_shared_paint`]). None of them changes, and .NET keeps them until they are drawn.

use crate::backend::cached_solid_brush;
use crate::custom_draw::solid_pen;
use crate::drawing::{call, matrix_of, FerroDrawRecord};
use crate::managed_media::{guarded, rounded, slice, FerroPaint, FerroStroke};
use crate::ring::run_records;
use ferroui_base::media::{BoxShadows, GlyphRun, IBrush, IPen, ImmediateDrawingContext, ImmediatePushedState, SharedBrush, SharedPen};
use ferroui_base::platform::IGlyphRunImpl;
use ferroui_base::utilities::MathUtilities;
use ferroui_base::{Matrix, Point, Rect, RoundedRect};
use ferroui_capi::{FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_INVALID_VALUE, FERRO_OK};
use ferroui_capi_base::opaque;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::ptr::null_mut;
use std::rc::Rc;
use std::sync::Arc;

/// The bytes there are for records: some three hundred of a shape.
const CAPACITY: usize = 64 * 1024;

/// What .NET has of a drawing while an operation draws.
#[repr(C)]
pub struct FerroImmediateDrawing {
    /// The nine numbers of the transform the operation has, as it is when no record waits.
    pub transform: *const f64,
    /// The memory of the records.
    pub buffer: *mut u8,
    /// Its size in bytes.
    pub capacity: u32,
    /// Where the next record goes: 0 when none waits.
    pub write_pos: u32,
    /// Whether the canvas of the renderer is lent, when nothing else can draw.
    pub is_lent: i32,
}

/// A drawing with what FerroUI has of it, which lies behind what .NET sees.
#[repr(C)]
struct Drawing {
    shared: FerroImmediateDrawing,
    transform: [f64; 9],
    context: *mut ImmediateDrawingContext<'static>,
    pushed: Vec<ImmediatePushedState>,
    #[cfg(feature = "skia")]
    lease: Option<Rc<dyn ferroui_skia::ISkiaApiLease>>,
    /// The records, in words so that each lies at a multiple of 8.
    words: Box<[u64]>,
}

ferroui_base::ferro_thread_local! {
    /// The memory of the drawings that ended: one is enough where no operation draws inside another.
    static FREE: RefCell<Vec<Box<Drawing>>> = const { RefCell::new(Vec::new()) };
    /// The drawing of the operation that draws, null for none.
    static CURRENT: Cell<*mut Drawing> = const { Cell::new(null_mut()) };
}

impl Drawing {
    fn new() -> Box<Self> {
        let mut words = vec![0u64; CAPACITY / 8].into_boxed_slice();
        let shared = FerroImmediateDrawing {
            transform: std::ptr::null(),
            buffer: words.as_mut_ptr().cast(),
            capacity: CAPACITY as u32,
            write_pos: 0,
            is_lent: 0,
        };
        let mut drawing = Box::new(Self {
            shared,
            transform: numbers_of(Matrix::IDENTITY),
            context: null_mut(),
            pushed: Vec::new(),
            #[cfg(feature = "skia")]
            lease: None,
            words,
        });
        drawing.shared.transform = drawing.transform.as_ptr();
        drawing
    }

    /// The context of the operation.
    ///
    /// # Safety
    /// The operation draws.
    unsafe fn context<'a>(&self) -> &'a mut ImmediateDrawingContext<'static> {
        // SAFETY: the caller's; `render` has the only other reference, and does not use it while the operation draws.
        unsafe { &mut *self.context }
    }

    /// Draws the records that wait. The last failure, for the caller that can say it.
    ///
    /// # Safety
    /// The operation draws, or has returned a moment ago.
    unsafe fn flush(&mut self) -> FerroStatus {
        let end = std::mem::take(&mut self.shared.write_pos) as usize;
        if end == 0 {
            return FERRO_OK;
        }
        // SAFETY: the caller's.
        let context = unsafe { self.context() };
        let pushed = &mut self.pushed;
        // SAFETY: .NET wrote the records up to there. Nothing that draws them calls .NET, so they stay as they are.
        let records = unsafe { std::slice::from_raw_parts(self.words.as_ptr().cast::<u8>(), end.min(CAPACITY)) };
        let ran = run_records(records, |what, record, numbers| draw(context, pushed, what, record, numbers).unwrap_or(FERRO_BAD_HANDLE));
        self.transform = numbers_of(context.current_transform());
        ran.last
    }

    #[cfg(feature = "skia")]
    fn end_lease(&mut self) {
        if let Some(lease) = self.lease.take() {
            lease.dispose();
        }
        self.shared.is_lent = 0;
    }

    #[cfg(not(feature = "skia"))]
    fn end_lease(&mut self) {}
}

/// Has an operation of .NET draw with a context, and draws what it left in the memory it was given.
pub(crate) fn render(context: &mut ImmediateDrawingContext<'_>, operation: impl FnOnce(*mut FerroImmediateDrawing)) {
    let mut drawing = FREE.with(|free| free.borrow_mut().pop()).unwrap_or_else(Drawing::new);
    drawing.shared.write_pos = 0;
    drawing.transform = numbers_of(context.current_transform());
    drawing.context = (context as *mut ImmediateDrawingContext<'_>).cast();
    let drawing = Box::into_raw(drawing);
    // One operation draws inside another where that has a visual drawn.
    let outer = CURRENT.replace(drawing);
    operation(drawing.cast());
    CURRENT.set(outer);
    // SAFETY: the box from above; .NET does not use the memory after the call.
    let mut drawing = unsafe { Box::from_raw(drawing) };
    drawing.end_lease();
    // SAFETY: the context is the caller's of this function.
    guarded(FERRO_OK, || unsafe { drawing.flush() });
    // A state that is still pushed ends with the context.
    drawing.pushed.clear();
    drawing.context = null_mut();
    FREE.with(|free| free.borrow_mut().push(drawing));
}

/// Draws what waits on this thread, before a handle that a record may name goes.
pub(crate) fn settle() {
    // At the end of the thread none draws.
    let drawing = CURRENT.try_with(Cell::get).unwrap_or(null_mut());
    if !drawing.is_null() {
        // SAFETY: the operation of this drawing runs on this thread, and calls the library now, which has no reference to the drawing: what
        // draws a record releases no handle of .NET.
        unsafe { (*drawing).flush() };
    }
}

fn numbers_of(m: Matrix) -> [f64; 9] {
    [m.m11, m.m12, m.m13, m.m21, m.m22, m.m23, m.m31, m.m32, m.m33]
}

/// A brush of a record, `None` for no brush, and an error for a handle of nothing.
fn brush_of(paint: &FerroPaint) -> Option<Option<Rc<dyn IBrush>>> {
    if paint.object != 0 {
        return Some(Some(Rc::new(opaque::clone_value::<SharedBrush>(paint.object).ok()?)));
    }
    Some((paint.is_set != 0).then(|| cached_solid_brush(paint.argb)))
}

/// A pen of a record, `None` for one that draws nothing.
fn pen_of(stroke: &FerroStroke) -> Option<Option<Rc<dyn IPen>>> {
    if stroke.object != 0 {
        let pen = opaque::clone_value::<SharedPen>(stroke.object).ok()?;
        return Some((pen.brush().is_some() && pen.thickness() > 0.0).then(|| Rc::new(pen) as Rc<dyn IPen>));
    }
    Some(solid_pen(stroke.paint.argb, stroke.thickness))
}

/// Draws the record of a [`call`] as `ImmediateDrawingContext` does; `None` for a handle of nothing or too few numbers.
fn draw(
    context: &mut ImmediateDrawingContext<'_>,
    pushed: &mut Vec<ImmediatePushedState>,
    what: u16,
    record: &FerroDrawRecord,
    numbers: &[f64],
) -> Option<FerroStatus> {
    let number = |at: usize| numbers.get(at).copied();
    let rect = |at: usize| numbers.get(at..at + 4).map(|n| Rect::new(n[0], n[1], n[2], n[3]));
    let point = |at: usize| numbers.get(at..at + 2).map(|n| Point::new(n[0], n[1]));
    match what {
        call::DRAW_RECTANGLE | call::FILL_RECTANGLE => {
            let (fill, pen, rect) = (brush_of(&record.fill)?, pen_of(&record.stroke)?, rect(0)?);
            if fill.is_none() && pen.is_none() {
                return Some(FERRO_OK);
            }
            let shadows = if record.object == 0 { BoxShadows::default() } else { opaque::clone_value(record.object).ok()? };
            // One number after the rectangle is the radius both ways.
            let radius = |at: usize, most: f64| {
                let radius = number(at).or_else(|| number(4)).unwrap_or_default();
                if MathUtilities::is_zero(radius) { radius } else { radius.min(most) }
            };
            let shape = RoundedRect::from_radius_xy(rect, radius(4, rect.width / 2.0), radius(5, rect.height / 2.0));
            context.platform_impl().draw_rectangle(fill.as_deref(), pen.as_deref(), shape, &shadows);
        }
        call::DRAW_ELLIPSE => {
            let (fill, pen) = (brush_of(&record.fill)?, pen_of(&record.stroke)?);
            let (center, x, y) = (point(0)?, number(2)?, number(3)?);
            if fill.is_some() || pen.is_some() {
                let rect = Rect::new(center.x - x, center.y - y, x * 2.0, y * 2.0);
                context.platform_impl().draw_ellipse(fill.as_deref(), pen.as_deref(), rect);
            }
        }
        call::DRAW_LINE => {
            let (from, to) = (point(0)?, point(2)?);
            if let Some(pen) = pen_of(&record.stroke)? {
                context.platform_impl().draw_line(Some(&*pen), from, to);
            }
        }
        call::DRAW_BITMAP => {
            let bitmap = crate::members_bitmaps::bitmap_of(record.object)?;
            // The part of the bitmap comes before the place it is drawn to.
            match rect(4) {
                Some(to) => context.draw_bitmap_rects(&bitmap, rect(0)?, to),
                None => context.draw_bitmap(&bitmap, rect(0)?),
            }
        }
        call::DRAW_GLYPH_RUN => {
            // A reference that was disposed has no glyphs.
            if record.object != 0 {
                let (glyphs, fill) = (opaque::clone_value::<Arc<dyn IGlyphRunImpl>>(record.object).ok()?, brush_of(&record.fill)?);
                context.platform_impl().draw_glyph_run(fill.as_deref(), &*glyphs);
            }
        }
        // The corners of a rounded one follow the rectangle.
        call::PUSH_CLIP => pushed.push(match numbers.first_chunk::<12>() {
            Some(shape) => context.push_rounded_clip(rounded(shape)),
            None => context.push_clip(rect(0)?),
        }),
        call::PUSH_OPACITY => pushed.push(context.push_opacity(number(0)?, rect(1)?)),
        call::PUSH_OPACITY_MASK => {
            let (mask, rect) = (brush_of(&record.fill), rect(0)?);
            // Its end comes in any case.
            pushed.push(match mask.as_ref().and_then(|mask| mask.as_deref()?.as_immutable_brush()) {
                Some(mask) => context.push_opacity_mask(mask, rect),
                None => ImmediatePushedState::NONE,
            });
            mask?;
        }
        call::PUSH_SET_TRANSFORM => pushed.push(context.push_set_transform(matrix_of(numbers)?)),
        call::PUSH_PRE_TRANSFORM => pushed.push(context.push_pre_transform(matrix_of(numbers)?)),
        call::PUSH_POST_TRANSFORM => pushed.push(context.push_post_transform(matrix_of(numbers)?)),
        call::PUSH_TRANSFORM_CONTAINER => pushed.push(context.push_transform_container()),
        call::POP => match pushed.pop() {
            Some(state) => context.pop(state),
            None => return Some(FERRO_INVALID_STATE),
        },
        _ => return Some(FERRO_INVALID_ARGUMENT),
    }
    Some(FERRO_OK)
}

/// Draws what waits, after which the transform is the one the operation set. The status of the last record that failed.
///
/// # Safety
/// `drawing` is the one an operation was called with, which draws now.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_immediate_flush(drawing: *mut FerroImmediateDrawing) -> FerroStatus {
    // SAFETY: the caller's.
    guarded(FERRO_INVALID_VALUE, || unsafe { (*drawing.cast::<Drawing>()).flush() })
}

#[cfg(feature = "skia")]
fn lease_feature(context: &mut ImmediateDrawingContext<'_>) -> Option<Rc<dyn ferroui_skia::ISkiaApiLeaseFeature>> {
    let feature = context.try_get_feature(std::any::TypeId::of::<dyn ferroui_skia::ISkiaApiLeaseFeature>())?;
    feature.downcast_ref::<Rc<dyn ferroui_skia::ISkiaApiLeaseFeature>>().cloned()
}

/// Whether the renderer has a canvas of Skia it can lend (`ferro_avalonia_immediate_lease`).
///
/// # Safety
/// As `ferro_avalonia_immediate_flush`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_immediate_lends(drawing: *mut FerroImmediateDrawing) -> bool {
    #[cfg(feature = "skia")]
    {
        // SAFETY: the caller's.
        let drawing = unsafe { &mut *drawing.cast::<Drawing>() };
        // SAFETY: the caller's.
        let context = unsafe { drawing.context() };
        // The renderer is asked for the feature only where it is wrapped: it gives its canvas everything it kept back when it is.
        drawing.shared.is_lent != 0
            || context.platform_impl().as_any_mut().is::<ferroui_skia::DrawingContextImpl>()
            || lease_feature(context).is_some()
    }
    #[cfg(not(feature = "skia"))]
    {
        let _ = drawing;
        false
    }
}

/// Lends the canvas of Skia the operation draws on, after what waits is drawn: null where the renderer has none, or has lent it. The canvas has the transform of
/// the operation, and is the caller's until `ferro_avalonia_immediate_lease_end`; nothing else can draw as long.
///
/// # Safety
/// As `ferro_avalonia_immediate_flush`; `opacity` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_immediate_lease(drawing: *mut FerroImmediateDrawing, opacity: *mut f64) -> *mut c_void {
    #[cfg(feature = "skia")]
    {
        guarded(null_mut(), || {
            // SAFETY: the caller's.
            let drawing = unsafe { &mut *drawing.cast::<Drawing>() };
            if drawing.shared.is_lent != 0 {
                return null_mut();
            }
            // SAFETY: the caller's.
            unsafe { drawing.flush() };
            // SAFETY: the caller's.
            let Some(feature) = lease_feature(unsafe { drawing.context() }) else {
                return null_mut();
            };
            let lease = feature.lease();
            // SAFETY: the caller's.
            unsafe { opacity.write(lease.current_opacity()) };
            let canvas = lease.lent_canvas().as_ptr().cast();
            (drawing.lease, drawing.shared.is_lent) = (Some(lease), 1);
            canvas
        })
    }
    #[cfg(not(feature = "skia"))]
    {
        let _ = (drawing, opacity);
        null_mut()
    }
}

/// Takes the canvas back.
///
/// # Safety
/// As `ferro_avalonia_immediate_flush`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_immediate_lease_end(drawing: *mut FerroImmediateDrawing) {
    // SAFETY: the caller's.
    guarded((), || unsafe { (*drawing.cast::<Drawing>()).end_lease() });
}

/// The handle of a brush or a pen that does not change, for any thread, from its numbers (`described`): a pen has its brush beside them, and a
/// brush with a picture its bitmap. 0 for numbers that describe neither. Any thread.
///
/// # Safety
/// `numbers` has `count` numbers.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_shared_paint(numbers: *const f64, count: i64, object: FerroHandle) -> FerroHandle {
    // SAFETY: the caller's.
    guarded(0, || crate::described::shared_paint(unsafe { slice(numbers, count) }, object).unwrap_or(0))
}

/// The handle of the glyphs of a run as they are now, for any thread; 0 for a run that is gone. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_glyph_run_picture(run: FerroHandle) -> FerroHandle {
    guarded(0, || {
        let glyphs = opaque::get_rc::<GlyphRun>(run).ok().and_then(|run| run.try_create_immutable_glyph_run_reference()?.glyph_run());
        opaque::optional_insert_value::<Arc<dyn IGlyphRunImpl>>(glyphs)
    })
}

#[cfg(all(test, feature = "skia"))]
mod tests {
    use super::*;
    use crate::described::shared_paint;
    use ferroui_base::media::immutable::{ImmutableDashStyle, ImmutableGradientStop, ImmutableLinearGradientBrush, ImmutablePen, ImmutableSolidColorBrush};
    use ferroui_base::media::{Colors, GradientSpreadMethod, IImmutableBrush, PenLineCap, PenLineJoin};
    use ferroui_base::platform::{IReadableBitmapImpl, IRenderTargetBitmapImpl};
    use ferroui_base::{PixelSize, RelativePoint, RelativeUnit, Vector};

    const NONE: FerroPaint = FerroPaint { object: 0, argb: 0, is_set: 0 };
    const NO_PEN: FerroStroke = FerroStroke { paint: NONE, object: 0, thickness: 0.0 };

    /// The pixels of what is drawn.
    fn drawn(draw: impl FnOnce(&mut ImmediateDrawingContext<'_>)) -> Vec<u8> {
        let bitmap = ferroui_skia::RenderTargetBitmapImpl::new(PixelSize::new(96, 96), Vector::new(96.0, 96.0));
        let mut platform = bitmap.create_drawing_context();
        let mut context = ImmediateDrawingContext::borrowed(&mut *platform);
        draw(&mut context);
        context.dispose();
        platform.dispose();
        let pixels = bitmap.lock();
        // SAFETY: the bytes of the locked rows.
        let bytes = unsafe { std::slice::from_raw_parts(pixels.address().cast::<u8>(), (pixels.row_bytes() * pixels.size().height) as usize) }.to_vec();
        pixels.dispose();
        bytes
    }

    /// Writes a record as .NET does, and has those that wait drawn where there is no room for it.
    fn record(drawing: *mut FerroImmediateDrawing, what: u16, object: FerroHandle, fill: FerroPaint, stroke: FerroStroke, numbers: &[f64]) {
        let size = std::mem::size_of::<FerroDrawRecord>() + numbers.len() * 8;
        // SAFETY: the operation of the drawing runs, and the memory has room for the record.
        unsafe {
            if size > ((*drawing).capacity - (*drawing).write_pos) as usize {
                ferro_avalonia_immediate_flush(drawing);
            }
            let at = (*drawing).buffer.add((*drawing).write_pos as usize);
            let header = u64::from(crate::ring::FERRO_RING_OP_DRAW) | u64::from(what) << 16 | (size as u64) << 32;
            at.cast::<FerroDrawRecord>().write(FerroDrawRecord { header, token: 0, object, fill, stroke });
            std::ptr::copy_nonoverlapping(numbers.as_ptr(), at.add(std::mem::size_of::<FerroDrawRecord>()).cast(), numbers.len());
            (*drawing).write_pos += size as u32;
        }
    }

    fn color(argb: u32) -> FerroPaint {
        FerroPaint { object: 0, argb, is_set: 1 }
    }

    fn gradient() -> ImmutableLinearGradientBrush {
        let stops = [ImmutableGradientStop::new(0.0, Colors::RED), ImmutableGradientStop::new(1.0, Colors::BLUE)];
        let (start, end) = (RelativePoint::new(0.0, 0.0, RelativeUnit::Relative), RelativePoint::new(1.0, 1.0, RelativeUnit::Relative));
        ImmutableLinearGradientBrush::new(&stops, 0.5, None, None, GradientSpreadMethod::Reflect, Some(start), Some(end), None)
    }

    #[test]
    fn records_draw_what_the_calls_draw() {
        let brush = shared_paint(&crate::described::describe_brush(&gradient()).unwrap(), 0).unwrap();
        let blue = shared_paint(&crate::described::describe_brush(&ImmutableSolidColorBrush::new(Colors::BLUE)).unwrap(), 0).unwrap();
        // Dashes of 2 and 1 from 0.5 on, round caps, joins that are bevelled.
        let pen = shared_paint(&[6.0, 3.0, 1.0, 0.0, 10.0, 1.0, 2.0, 2.0, 1.0, 0.5], blue).unwrap();
        let shared = |object| FerroPaint { object, argb: 0, is_set: 1 };
        let turned = Matrix::create_rotation(0.3) * Matrix::create_translation(20.0, 4.0);
        let numbers = numbers_of(turned);

        let by_records = drawn(|context| {
            render(context, |drawing| {
                record(drawing, call::FILL_RECTANGLE, 0, color(0xFFFF_FFFF), NO_PEN, &[0.0, 0.0, 96.0, 96.0, 0.0]);
                record(drawing, call::DRAW_RECTANGLE, 0, shared(brush), FerroStroke { paint: color(0xFF00_8000), object: 0, thickness: 2.0 }, &[4.0, 4.0, 40.0, 20.0, 50.0, 3.0]);
                record(drawing, call::PUSH_PRE_TRANSFORM, 0, NONE, NO_PEN, &numbers);
                record(drawing, call::PUSH_CLIP, 0, NONE, NO_PEN, &[0.0, 0.0, 50.0, 60.0]);
                record(drawing, call::PUSH_OPACITY, 0, NONE, NO_PEN, &[0.5, 0.0, 0.0, 96.0, 96.0]);
                record(drawing, call::DRAW_ELLIPSE, 0, color(0xFFFF_0000), NO_PEN, &[30.0, 30.0, 25.0, 12.0]);
                for _ in 0..3 {
                    record(drawing, call::POP, 0, NONE, NO_PEN, &[]);
                }
                record(drawing, call::PUSH_OPACITY_MASK, 0, shared(brush), NO_PEN, &[0.0, 50.0, 96.0, 46.0]);
                record(drawing, call::DRAW_LINE, 0, NONE, FerroStroke { paint: NONE, object: pen, thickness: 3.0 }, &[5.0, 60.0, 90.0, 80.0]);
                record(drawing, call::POP, 0, NONE, NO_PEN, &[]);
                // More than the memory has room for.
                for at in 0..2000 {
                    record(drawing, call::FILL_RECTANGLE, 0, color(0xFF80_8080), NO_PEN, &[f64::from(at % 96), 90.0, 1.0, 1.0, 0.0]);
                }
            });
        });

        let by_calls = drawn(|context| {
            let (white, green) = (ImmutableSolidColorBrush::new(Colors::WHITE), ImmutablePen::from_uint32(0xFF00_8000, 2.0));
            context.fill_rectangle(&white, Rect::new(0.0, 0.0, 96.0, 96.0), 0.0);
            context.draw_rectangle(Some(&gradient()), Some(&green), Rect::new(4.0, 4.0, 40.0, 20.0), 50.0, 3.0, &BoxShadows::default());
            let pushed = [
                context.push_pre_transform(turned),
                context.push_clip(Rect::new(0.0, 0.0, 50.0, 60.0)),
                context.push_opacity(0.5, Rect::new(0.0, 0.0, 96.0, 96.0)),
            ];
            context.draw_ellipse(Some(&ImmutableSolidColorBrush::new(Colors::RED)), None, Point::new(30.0, 30.0), 25.0, 12.0);
            for state in pushed.into_iter().rev() {
                context.pop(state);
            }
            let mask = context.push_opacity_mask(&gradient(), Rect::new(0.0, 50.0, 96.0, 46.0));
            let blue: Rc<dyn IImmutableBrush> = Rc::new(ImmutableSolidColorBrush::new(Colors::BLUE));
            let dashes = Rc::new(ImmutableDashStyle::new(Some(&[2.0, 1.0]), 0.5));
            let pen = ImmutablePen::new(Some(blue), 3.0, Some(dashes), PenLineCap::Round, PenLineJoin::Bevel, 10.0);
            context.draw_line(&pen, Point::new(5.0, 60.0), Point::new(90.0, 80.0));
            context.pop(mask);
            context.fill_rectangle(&ImmutableSolidColorBrush::from_uint32(0xFF80_8080), Rect::new(0.0, 90.0, 96.0, 1.0), 0.0);
        });
        assert!(by_records == by_calls, "the records draw another picture");
        assert!(by_records.iter().any(|byte| *byte != 0));

        for handle in [pen, blue, brush] {
            assert_eq!(ferroui_capi_base::ferro_opaque_release(handle), FERRO_OK);
        }
    }

    #[test]
    fn what_a_drawing_names_is_drawn_before_it_goes() {
        let brush = shared_paint(&crate::described::describe_brush(&gradient()).unwrap(), 0).unwrap();
        let fill = FerroPaint { object: brush, argb: 0, is_set: 1 };
        let released = drawn(|context| {
            render(context, |drawing| {
                record(drawing, call::FILL_RECTANGLE, 0, fill, NO_PEN, &[0.0, 0.0, 96.0, 96.0, 0.0]);
                crate::managed_released::ferro_avalonia_release_later(brush, 0);
                // It is gone now: nothing is drawn, and a mask of it still has its end.
                record(drawing, call::PUSH_OPACITY_MASK, 0, fill, NO_PEN, &[0.0, 0.0, 96.0, 96.0]);
                record(drawing, call::POP, 0, NONE, NO_PEN, &[]);
                record(drawing, call::POP, 0, NONE, NO_PEN, &[]);
                // SAFETY: the operation of the drawing runs.
                assert_eq!(unsafe { ferro_avalonia_immediate_flush(drawing) }, FERRO_INVALID_STATE, "no state is left");
            });
        });
        assert!(released == drawn(|context| context.fill_rectangle(&gradient(), Rect::new(0.0, 0.0, 96.0, 96.0), 0.0)));
    }

    #[test]
    fn a_lease_draws_between_the_records() {
        let red = |context: &mut ImmediateDrawingContext<'_>, x: f64| {
            context.fill_rectangle(&ImmutableSolidColorBrush::new(Colors::RED), Rect::new(x, 0.0, 10.0, 10.0), 0.0);
        };
        let leased = drawn(|context| {
            render(context, |drawing| {
                record(drawing, call::PUSH_SET_TRANSFORM, 0, NONE, NO_PEN, &numbers_of(Matrix::create_translation(8.0, 0.0)));
                record(drawing, call::FILL_RECTANGLE, 0, color(0xFFFF_0000), NO_PEN, &[0.0, 0.0, 10.0, 10.0, 0.0]);
                // SAFETY: the operation of the drawing runs, and the canvas is used as long as it is lent.
                unsafe {
                    assert!(ferro_avalonia_immediate_lends(drawing));
                    let mut opacity = 0.0;
                    let canvas = ferro_avalonia_immediate_lease(drawing, &mut opacity).cast::<skia_safe::Canvas>();
                    assert!(!canvas.is_null() && opacity == 1.0 && (*drawing).is_lent != 0);
                    assert!(ferro_avalonia_immediate_lease(drawing, &mut opacity).is_null(), "it is lent once");
                    let paint = skia_safe::Paint::new(skia_safe::Color4f::new(1.0, 0.0, 0.0, 1.0), None);
                    (*canvas).translate((20.0, 0.0));
                    (*canvas).draw_rect(skia_safe::Rect::from_xywh(0.0, 0.0, 10.0, 10.0), &paint);
                    ferro_avalonia_immediate_lease_end(drawing);
                    assert_eq!((*drawing).is_lent, 0);
                }
                record(drawing, call::FILL_RECTANGLE, 0, color(0xFFFF_0000), NO_PEN, &[40.0, 0.0, 10.0, 10.0, 0.0]);
                record(drawing, call::POP, 0, NONE, NO_PEN, &[]);
            });
        });
        assert!(leased == drawn(|context| [8.0, 28.0, 48.0].into_iter().for_each(|x| red(context, x))));
    }
}

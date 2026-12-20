//! What .NET draws with and shows: bitmaps, geometries, brushes, pens, effects and the collections
//! they are made of. FerroUI has them; .NET holds their handles.

use crate::backend::cached_solid_brush;
use crate::custom_draw::{begin_drawing, end_drawing, solid_pen, with_context, with_context_push};
use crate::managed_input::with_press;
use crate::managed_pages::ManagedTransition;
use ferroui_base::data::core::{ValueType, ValueTypes};
use ferroui_base::animation::easings::{Easing, SpringEasing};
use ferroui_base::animation::{CompositePageTransition, CrossFade, IPageTransition, PageSlide, SignedDuration, SlideAxis};
use ferroui_base::data::BindingPriority;
use ferroui_base::input::{Cursor, InputElement};
use ferroui_base::media::imaging::{
    Bitmap, BitmapBlendingMode, BitmapEncoderOptions, BitmapInterpolationMode, JpegBitmapEncoderOptions, PngBitmapEncoderOptions,
    RenderTargetBitmap, WriteableBitmap,
};
use ferroui_base::media::{
    BaselinePixelAlignment, BoxShadow, BoxShadows, Color, DashStyle, Drawing, DrawingGroup, EdgeMode, FillRule, FontFamily, FontManager, Geometry, GeometryGroup,
    GradientBrush, IBrush, IEffect, IImage, IPen, ITransform, MediaCollection, PathFigure, PathFigures, PathGeometry, PathMarkupParser, PathSegments,
    RenderOptions, StreamGeometry, SweepDirection, TextHintingMode, TextOptions, TextRenderingMode, TransformGroup,
};
use ferroui_base::media::transformation::TransformOperations;
use ferroui_base::platform::{AlphaFormat, IGeometryContext, PixelFormat, PixelFormats};
use ferroui_base::{BoxedValue, ObjectType, PixelPoint, PixelRect, PixelSize, Point, PropertyValue, Rect, Ref, RoundedRect, Size, Vector, Visual};
use ferroui_capi::images::{bitmap_of_handle as bitmap_of, invalidate_bitmap, issue_bitmap, issue_writeable};
use ferroui_capi::{
    ferro_set_handle, handle_of, object_of, property_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_INVALID_VALUE, FERRO_OK, FERRO_TYPE_MISMATCH,
};
use ferroui_capi_base::opaque;
use ferroui_controls::shapes::Shape;
use ferroui_controls::{Window, WindowEdge, WindowIcon};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;

/// Runs `body`; a failure inside is `failed`.
pub(crate) fn guarded<T>(failed: T, body: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(body)).unwrap_or(failed)
}

/// The values of a caller's array.
///
/// # Safety
/// `values` has `count` values, or the count is not positive.
pub(crate) unsafe fn slice<'a, T>(values: *const T, count: i64) -> &'a [T] {
    // SAFETY: as the caller says.
    if values.is_null() || count <= 0 { &[] } else { unsafe { std::slice::from_raw_parts(values, count as usize) } }
}

/// An object as a value of another kind: a brush object as a brush, a bitmap as an image.
fn value_of<T: PropertyValue + Clone>(handle: FerroHandle) -> Option<T> {
    let boxed: BoxedValue = Rc::new(object_of(handle)?);
    ValueTypes::try_convert(Some(&boxed), ValueType::of::<T>()).flatten()?.downcast_ref::<T>().cloned()
}

// ---- collections --------------------------------------------------------------------------------

/// Puts parts into the collection of an object in the place of `removed` others from `index`, of all for a negative
/// number: the stops of a gradient, the parts of a group, the figures of a path.
///
/// # Safety
/// `parts` has `count` handles.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_set_parts(
    owner: FerroHandle,
    index: i64,
    removed: i64,
    parts: *const FerroHandle,
    count: i64,
) -> FerroStatus {
    let Some(owner) = object_of(owner) else {
        return FERRO_BAD_HANDLE;
    };
    // SAFETY: as the caller says.
    let parts = unsafe { slice(parts, count) };
    fn splice<T: ObjectType>(list: &MediaCollection<Ref<T>>, index: i64, removed: i64, parts: &[FerroHandle]) {
        let at = if removed < 0 { 0 } else { usize::try_from(index).unwrap_or(0).min(list.len()) };
        if removed < 0 {
            list.clear();
        } else {
            for _ in 0..removed.min((list.len() - at) as i64) {
                list.remove_at(at);
            }
        }
        let parts = parts.iter().filter_map(|part| object_of(*part)?.cast::<T>());
        if at == list.len() {
            list.add_range(parts);
        } else {
            for (offset, part) in parts.enumerate() {
                list.insert(at + offset, part);
            }
        }
    }
    guarded(FERRO_INVALID_VALUE, || {
        if let Some(brush) = owner.cast::<GradientBrush>() {
            splice(&brush.gradient_stops(), index, removed, parts);
        } else if let Some(group) = owner.cast::<DrawingGroup>() {
            splice(&group.children(), index, removed, parts);
        } else if let Some(group) = owner.cast::<TransformGroup>() {
            splice(&group.children(), index, removed, parts);
        } else if let Some(group) = owner.cast::<GeometryGroup>() {
            splice(&group.children(), index, removed, parts);
        } else if let Some(path) = owner.cast::<PathGeometry>() {
            if path.figures().is_none() {
                path.set_figures(Some(PathFigures::new()));
            }
            splice(&path.figures().expect("it was set"), index, removed, parts);
        } else if let Some(figure) = owner.cast::<PathFigure>() {
            if figure.segments().is_none() {
                figure.set_segments(Some(PathSegments::new()));
            }
            splice(&figure.segments().expect("it was set"), index, removed, parts);
        } else {
            return FERRO_TYPE_MISMATCH;
        }
        FERRO_OK
    })
}

/// Gives the dashes of a dash style or a shape; a negative count is none.
///
/// # Safety
/// `dashes` has `count` lengths.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_set_dashes(owner: FerroHandle, dashes: *const f64, count: i64) -> FerroStatus {
    let Some(owner) = object_of(owner) else {
        return FERRO_BAD_HANDLE;
    };
    // SAFETY: as the caller says.
    let dashes = (count >= 0).then(|| MediaCollection::from_items(unsafe { slice(dashes, count) }.iter().copied()));
    guarded(FERRO_INVALID_VALUE, || {
        if let Some(style) = owner.cast::<DashStyle>() {
            style.set_dashes(dashes);
        } else if let Some(shape) = owner.cast::<Shape>() {
            shape.set_stroke_dash_array(dashes);
        } else {
            return FERRO_TYPE_MISMATCH;
        }
        FERRO_OK
    })
}

// ---- bitmaps ------------------------------------------------------------------------------------

/// What .NET keeps of a bitmap.
#[repr(C)]
pub struct FerroBitmapInfo {
    pub width: i32,
    pub height: i32,
    pub dpi_x: f64,
    pub dpi_y: f64,
    /// The format by its number in .NET, `0` when the pixels can not be read.
    pub format: i32,
    pub alpha: i32,
}

/// The formats in the order of `PixelFormatEnum`; `0` is none, so their numbers begin with one.
const FORMATS: [PixelFormat; 16] = [
    PixelFormats::RGB565,
    PixelFormats::RGBA8888,
    PixelFormats::BGRA8888,
    PixelFormats::BLACK_WHITE,
    PixelFormats::GRAY2,
    PixelFormats::GRAY4,
    PixelFormats::GRAY8,
    PixelFormats::GRAY16,
    PixelFormats::GRAY32_FLOAT,
    PixelFormats::RGBA64,
    PixelFormats::RGB24,
    PixelFormats::RGB32,
    PixelFormats::BGR24,
    PixelFormats::BGR32,
    PixelFormats::BGR555,
    PixelFormats::BGR565,
];

fn format_of(number: i32) -> Option<PixelFormat> {
    FORMATS.get(usize::try_from(number - 1).ok()?).copied()
}

fn alpha_of(number: i32) -> AlphaFormat {
    match number {
        0 => AlphaFormat::Premul,
        1 => AlphaFormat::Unpremul,
        _ => AlphaFormat::Opaque,
    }
}

fn interpolation_of(number: i32) -> BitmapInterpolationMode {
    match number {
        1 => BitmapInterpolationMode::None,
        2 => BitmapInterpolationMode::LowQuality,
        3 => BitmapInterpolationMode::MediumQuality,
        4 => BitmapInterpolationMode::HighQuality,
        _ => BitmapInterpolationMode::Unspecified,
    }
}

/// Decodes an image, to a width or a height when one is given. The handle, or `0`.
///
/// # Safety
/// `data` has `length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bitmap_decode(
    data: *const u8,
    length: i64,
    width: i32,
    height: i32,
    interpolation: i32,
    writeable: bool,
) -> FerroHandle {
    // SAFETY: as the caller says.
    let mut data = unsafe { slice(data, length) };
    let mode = interpolation_of(interpolation);
    guarded(0, || {
        if writeable {
            let made = match (width, height) {
                (1.., _) => WriteableBitmap::decode_to_width(&mut data, width, mode),
                (_, 1..) => WriteableBitmap::decode_to_height(&mut data, height, mode),
                _ => WriteableBitmap::decode(&mut data),
            };
            made.map_or(0, issue_writeable)
        } else {
            let made = match (width, height) {
                (1.., _) => Bitmap::decode_to_width(&mut data, width, mode),
                (_, 1..) => Bitmap::decode_to_height(&mut data, height, mode),
                _ => Bitmap::from_stream(&mut data),
            };
            made.map_or(0, issue_bitmap)
        }
    })
}

/// A bitmap of pixels, which are copied; without pixels an empty one, in the format of the renderer for the format `0`.
/// The handle, or `0`.
///
/// # Safety
/// `data` has `height` rows of `stride` bytes, or is null.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bitmap_create(
    format: i32,
    alpha: i32,
    data: *const u8,
    width: i32,
    height: i32,
    dpi_x: f64,
    dpi_y: f64,
    stride: i32,
    writeable: bool,
) -> FerroHandle {
    if width <= 0 || height <= 0 {
        return 0;
    }
    let (size, dpi) = (PixelSize::new(width, height), Vector::new(dpi_x, dpi_y));
    let Some(format) = format_of(format) else {
        return guarded(0, || if writeable { issue_writeable(WriteableBitmap::new(size, dpi, None, None)) } else { 0 });
    };
    let alpha = if format.has_alpha() { alpha_of(alpha) } else { AlphaFormat::Opaque };
    // SAFETY: as the caller says.
    let data = unsafe { slice(data, i64::from(stride) * i64::from(height)) };
    guarded(0, || match (writeable, data.is_empty()) {
        (true, true) => issue_writeable(WriteableBitmap::new(size, dpi, Some(format), Some(alpha))),
        (true, false) => issue_writeable(WriteableBitmap::from_pixels(format, alpha, data, size, dpi, stride)),
        (false, false) => issue_bitmap(Bitmap::from_pixels(format, alpha, data, size, dpi, stride)),
        (false, true) => 0,
    })
}

/// A bitmap in another size. The handle, or `0`.
#[no_mangle]
pub extern "C" fn ferro_avalonia_bitmap_scale(bitmap: FerroHandle, width: i32, height: i32, interpolation: i32) -> FerroHandle {
    guarded(0, || {
        bitmap_of(bitmap).map_or(0, |bitmap| issue_bitmap(bitmap.create_scaled_bitmap(PixelSize::new(width, height), interpolation_of(interpolation))))
    })
}

/// Writes what a bitmap is like into `info`.
///
/// # Safety
/// `info` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bitmap_info(bitmap: FerroHandle, info: *mut FerroBitmapInfo) -> FerroStatus {
    let Some(bitmap) = bitmap_of(bitmap).filter(|_| !info.is_null()) else {
        return FERRO_BAD_HANDLE;
    };
    let (size, dpi) = (bitmap.pixel_size(), bitmap.dpi());
    let format = bitmap.format().and_then(|format| FORMATS.iter().position(|known| *known == format)).map_or(0, |index| index as i32 + 1);
    let alpha = bitmap.alpha_format().map_or(0, |alpha| match alpha {
        AlphaFormat::Premul => 0,
        AlphaFormat::Unpremul => 1,
        AlphaFormat::Opaque => 2,
    });
    // SAFETY: as the caller says.
    unsafe { *info = FerroBitmapInfo { width: size.width, height: size.height, dpi_x: dpi.x, dpi_y: dpi.y, format, alpha } };
    FERRO_OK
}

/// Encodes a bitmap: as JPEG with a quality, as PNG with a negative one, and gives the bytes to `write`.
///
/// # Safety
/// `write` takes `state`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bitmap_save(
    bitmap: FerroHandle,
    quality: i32,
    write: unsafe extern "C" fn(*mut c_void, *const u8, i64),
    state: *mut c_void,
) -> FerroStatus {
    let Some(bitmap) = bitmap_of(bitmap) else {
        return FERRO_BAD_HANDLE;
    };
    let options: BitmapEncoderOptions =
        if quality < 0 { PngBitmapEncoderOptions::DEFAULT.into() } else { JpegBitmapEncoderOptions { quality }.into() };
    let mut bytes = Vec::new();
    let saved = guarded(false, || bitmap.save(&mut bytes, &options).is_ok());
    if !saved {
        return FERRO_INVALID_VALUE;
    }
    // SAFETY: as the caller says; the bytes live through the call.
    unsafe { write(state, bytes.as_ptr(), bytes.len() as i64) };
    FERRO_OK
}

/// Copies the pixels of a part of a bitmap into rows `stride` bytes apart.
///
/// # Safety
/// `buffer` has `length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bitmap_copy(
    bitmap: FerroHandle,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    buffer: *mut u8,
    length: i64,
    stride: i32,
) -> FerroStatus {
    let Some(bitmap) = bitmap_of(bitmap).filter(|_| !buffer.is_null() && length > 0) else {
        return FERRO_BAD_HANDLE;
    };
    // SAFETY: as the caller says.
    let buffer = unsafe { std::slice::from_raw_parts_mut(buffer, length as usize) };
    guarded(FERRO_INVALID_ARGUMENT, || {
        bitmap.copy_pixels(PixelRect::new(x, y, width, height), buffer, stride);
        FERRO_OK
    })
}

ferroui_base::ferro_thread_local! {
    /// The bitmaps that are drawn into, by their handles, until .NET lets them go.
    static TARGETS: RefCell<HashMap<FerroHandle, Rc<RenderTargetBitmap>>> = RefCell::new(HashMap::new());
}

fn target_of(bitmap: FerroHandle) -> Option<Rc<RenderTargetBitmap>> {
    TARGETS.with(|targets| targets.borrow().get(&bitmap).cloned())
}

/// A bitmap to draw into. The handle, or `0`.
#[no_mangle]
pub extern "C" fn ferro_avalonia_target_create(width: i32, height: i32, dpi_x: f64, dpi_y: f64) -> FerroHandle {
    guarded(0, || {
        let target = Rc::new(RenderTargetBitmap::with_dpi(PixelSize::new(width, height), Vector::new(dpi_x, dpi_y)));
        let handle = issue_bitmap(Bitmap::from_ref(Bitmap::platform_impl(&target)));
        if handle != 0 {
            TARGETS.with(|targets| targets.borrow_mut().insert(handle, target));
        }
        handle
    })
}

/// Forgets a bitmap to draw into.
#[no_mangle]
pub extern "C" fn ferro_avalonia_target_release(bitmap: FerroHandle) {
    drop(TARGETS.with(|targets| targets.borrow_mut().remove(&bitmap)));
}

/// Draws a visual into a bitmap.
#[no_mangle]
pub extern "C" fn ferro_avalonia_target_render(bitmap: FerroHandle, visual: FerroHandle) -> FerroStatus {
    let (Some(target), Some(visual)) = (target_of(bitmap), object_of(visual).and_then(|object| object.cast::<Visual>())) else {
        return FERRO_BAD_HANDLE;
    };
    guarded(FERRO_INVALID_VALUE, || {
        target.render(&visual);
        invalidate_bitmap(bitmap);
        FERRO_OK
    })
}

/// Begins to draw into a bitmap: the token of the drawing, until `ferro_avalonia_drawing_end`.
#[no_mangle]
pub extern "C" fn ferro_avalonia_target_draw(bitmap: FerroHandle, clear: bool) -> i64 {
    target_of(bitmap).map_or(0, |target| guarded(0, || begin_drawing(target.create_drawing_context_with_clear(clear), move || invalidate_bitmap(bitmap))))
}

/// Begins to draw the children of a drawing group: the token of the drawing, until `ferro_avalonia_drawing_end`.
#[no_mangle]
pub extern "C" fn ferro_avalonia_group_draw(group: FerroHandle) -> i64 {
    object_of(group).and_then(|object| object.cast::<DrawingGroup>()).map_or(0, |group| guarded(0, || begin_drawing(group.open(), || ())))
}

/// Ends a drawing that a caller began.
#[no_mangle]
pub extern "C" fn ferro_avalonia_drawing_end(token: i64) -> FerroStatus {
    guarded(FERRO_INVALID_VALUE, || end_drawing(token))
}

/// Gives a property of the type of a window icon (of a window, a tray icon) a bitmap, `0` none.
#[no_mangle]
pub extern "C" fn ferro_avalonia_set_icon(owner: FerroHandle, property: i64, bitmap: FerroHandle) -> FerroStatus {
    let Some(owner) = object_of(owner) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(property) = property_of(&owner, property) else {
        return FERRO_INVALID_ARGUMENT;
    };
    guarded(FERRO_INVALID_VALUE, || {
        let icon: Option<Rc<WindowIcon>> = bitmap_of(bitmap).map(|bitmap| WindowIcon::from_bitmap(&bitmap));
        owner.set_value_untyped(property, &icon, BindingPriority::LocalValue);
        FERRO_OK
    })
}

/// Gives an element a cursor with the picture of a bitmap, whose point `x, y` points.
#[no_mangle]
pub extern "C" fn ferro_avalonia_set_cursor(element: FerroHandle, bitmap: FerroHandle, x: i32, y: i32) -> FerroStatus {
    let (Some(element), Some(bitmap)) = (object_of(element).and_then(|object| object.cast::<InputElement>()), bitmap_of(bitmap)) else {
        return FERRO_BAD_HANDLE;
    };
    guarded(FERRO_INVALID_VALUE, || {
        element.set_cursor(Some(Cursor::from_bitmap(&bitmap, PixelPoint::new(x, y))));
        FERRO_OK
    })
}

ferroui_base::ferro_thread_local! {
    /// The curves that were asked for, by their names.
    static EASINGS: RefCell<HashMap<String, Easing>> = RefCell::new(HashMap::new());
}

/// The value of a curve at a progress from `0` to `1`: one by its name, by the four numbers of a spline or by those of a
/// spring (`spring:mass,stiffness,damping,velocity`). The progress itself for a curve that is not known.
///
/// # Safety
/// `name` has `length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_ease(name: *const u8, length: i64, progress: f64) -> f64 {
    // SAFETY: as the caller says.
    let Ok(name) = std::str::from_utf8(unsafe { slice(name, length) }) else {
        return progress;
    };
    easing_of(name).map_or(progress, |easing| easing.ease(progress))
}

/// A curve by its name, as [`ferro_avalonia_ease`] has it.
fn easing_of(name: &str) -> Option<Easing> {
    EASINGS.with(|easings| {
        let mut easings = easings.borrow_mut();
        if let Some(easing) = easings.get(name) {
            return Some(easing.clone());
        }
        let easing = match name.strip_prefix("spring:") {
            Some(values) => {
                let mut values = values.split(',').map(|value| value.parse::<f64>().unwrap_or_default());
                let mut next = || values.next().unwrap_or_default();
                Easing::new(SpringEasing::with_values(next(), next(), next(), next()))
            }
            None => Easing::parse(name).ok()?,
        };
        // A spline that moves has another name in every frame.
        if easings.len() >= 256 {
            easings.clear();
        }
        easings.insert(name.to_owned(), easing.clone());
        Some(easing)
    })
}

/// A transition between pages from one line of [`ferro_avalonia_set_transition`]. `own` and a number is one an
/// application wrote, `progress` and a number one that follows a drag too.
fn transition_of(line: &str) -> Option<Rc<dyn IPageTransition>> {
    let mut values = line.split(' ');
    let kind = values.next()?;
    if kind == "own" || kind == "progress" {
        return Some(Rc::new(ManagedTransition { transition: values.next()?.parse().ok()?, has_progress: kind == "progress" }));
    }
    let duration = SignedDuration::from_milliseconds(values.next()?.parse().ok()?);
    let is_vertical = values.next()? == "1";
    let mut curve = || values.next().and_then(easing_of);
    let (first, second) = (curve(), curve());
    match kind {
        "fade" => {
            let fade = CrossFade::with_duration(duration);
            first.into_iter().for_each(|easing| fade.set_fade_in_easing(easing));
            second.into_iter().for_each(|easing| fade.set_fade_out_easing(easing));
            Some(Rc::new(fade))
        }
        "slide" => {
            let slide = PageSlide::with_duration(duration, if is_vertical { SlideAxis::Vertical } else { SlideAxis::Horizontal });
            first.into_iter().for_each(|easing| slide.set_slide_in_easing(easing));
            second.into_iter().for_each(|easing| slide.set_slide_out_easing(easing));
            Some(Rc::new(slide))
        }
        _ => None,
    }
}

fn transition_of_lines(text: &str) -> Option<Rc<dyn IPageTransition>> {
    let mut transitions: Vec<_> = text.lines().filter_map(transition_of).collect();
    if transitions.len() > 1 {
        let all = CompositePageTransition::new();
        all.set_page_transitions(transitions);
        Some(Rc::new(all))
    } else {
        transitions.pop()
    }
}

/// The transition of the lines of [`ferro_avalonia_set_transition`].
///
/// # Safety
/// `text` has `length` bytes.
pub(crate) unsafe fn transition_from(text: *const u8, length: i64) -> Option<Rc<dyn IPageTransition>> {
    // SAFETY: the caller's.
    std::str::from_utf8(unsafe { slice(text, length) }).ok().and_then(transition_of_lines)
}

/// Gives a property its transition between pages: one on each line of `text` (UTF-8), several run together, none clear it. A
/// line is the kind (`fade`, `slide`), the milliseconds, `1` for a vertical one, and the curves that come in and go out, with
/// spaces between.
///
/// # Safety
/// `text` has `length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_set_transition(owner: FerroHandle, property: i64, text: *const u8, length: i64) -> FerroStatus {
    let Some(owner) = object_of(owner) else {
        return FERRO_BAD_HANDLE;
    };
    // SAFETY: the caller's.
    let (Some(property), Ok(text)) = (property_of(&owner, property), std::str::from_utf8(unsafe { slice(text, length) })) else {
        return FERRO_INVALID_ARGUMENT;
    };
    guarded(FERRO_INVALID_VALUE, || {
        let transition = transition_of_lines(text);
        owner.set_value_untyped(property, &transition, BindingPriority::LocalValue);
        FERRO_OK
    })
}

// ---- geometries ---------------------------------------------------------------------------------

fn geometry_of(handle: FerroHandle) -> Option<Ref<Geometry>> {
    object_of(handle)?.cast::<Geometry>()
}

/// Gives a geometry of a stream the figures of `path`, the text of markup (UTF-8).
///
/// # Safety
/// `path` has `length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_geometry_set_path(geometry: FerroHandle, path: *const u8, length: i64) -> FerroStatus {
    let Some(geometry) = object_of(geometry).and_then(|object| object.cast::<StreamGeometry>()) else {
        return FERRO_BAD_HANDLE;
    };
    // SAFETY: as the caller says.
    let Ok(path) = std::str::from_utf8(unsafe { slice(path, length) }) else {
        return FERRO_INVALID_ARGUMENT;
    };
    guarded(FERRO_INVALID_VALUE, || {
        let mut context = geometry.reopen();
        let parsed = PathMarkupParser::new(&mut context).parse(path);
        drop(context);
        if parsed.is_ok() { FERRO_OK } else { FERRO_INVALID_VALUE }
    })
}

/// Gives a geometry of a stream its figures as numbers: a command and what it takes, with flags as `0` and `1`.
/// `0` begins a figure (`x, y, filled`), `1` is a line (`x, y, stroked`), `2` a cubic curve (three points, stroked),
/// `3` a quadratic one (two points, stroked), `4` an arc (`x, y, width, height, angle, large, clockwise, stroked`), `5`
/// the same one drawn precisely, `6` ends a figure (`closed`) and `7` sets the fill rule.
///
/// # Safety
/// `values` has `count` values.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_geometry_set_figures(geometry: FerroHandle, values: *const f64, count: i64) -> FerroStatus {
    let Some(geometry) = object_of(geometry).and_then(|object| object.cast::<StreamGeometry>()) else {
        return FERRO_BAD_HANDLE;
    };
    // SAFETY: as the caller says.
    let mut values = unsafe { slice(values, count) };
    guarded(FERRO_INVALID_VALUE, || {
        let mut context = geometry.open();
        while let Some((command, rest)) = values.split_first() {
            let Some(taken) = [3, 3, 7, 5, 8, 8, 1, 1].get(*command as usize).copied().filter(|taken| *taken <= rest.len()) else {
                return FERRO_INVALID_ARGUMENT;
            };
            let (v, next) = rest.split_at(taken);
            let point = |at: usize| Point::new(v[at], v[at + 1]);
            let direction = || if v[6] != 0.0 { SweepDirection::Clockwise } else { SweepDirection::CounterClockwise };
            match *command as u8 {
                0 => context.begin_figure(point(0), v[2] != 0.0),
                1 => context.line_to(point(0), v[2] != 0.0),
                2 => context.cubic_bezier_to(point(0), point(2), point(4), v[6] != 0.0),
                3 => context.quadratic_bezier_to(point(0), point(2), v[4] != 0.0),
                4 => context.arc_to(point(0), Size::new(v[2], v[3]), v[4], v[5] != 0.0, direction(), v[7] != 0.0),
                5 => context.precise_arc_to(point(0), Size::new(v[2], v[3]), v[4], v[5] != 0.0, direction()),
                6 => context.end_figure(v[0] != 0.0),
                _ => context.set_fill_rule(if v[0] != 0.0 { FillRule::NonZero } else { FillRule::EvenOdd }),
            }
            values = next;
        }
        drop(context);
        FERRO_OK
    })
}

/// Gives the outline of a geometry as the text of a path to `write`, for a canvas of .NET.
///
/// # Safety
/// `write` takes `state`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_geometry_path(
    geometry: FerroHandle,
    write: unsafe extern "C" fn(*mut c_void, *const u8, i64),
    state: *mut c_void,
) -> FerroStatus {
    let Some(geometry) = geometry_of(geometry) else {
        return FERRO_BAD_HANDLE;
    };
    #[cfg(feature = "skia")]
    let text = guarded(None, || {
        use ferroui_skia::try_get_geometry_impl;
        let geometry = geometry.platform_impl()?;
        let geometry = try_get_geometry_impl(&*geometry)?;
        geometry.fill_path().or_else(|| geometry.stroke_path()).map(|path| skia_safe::utils::parse_path::to_svg(&path))
    });
    #[cfg(not(feature = "skia"))]
    let text: Option<String> = {
        let _ = geometry;
        None
    };
    let Some(text) = text else {
        return FERRO_INVALID_VALUE;
    };
    // SAFETY: as the caller says; the bytes live through the call.
    unsafe { write(state, text.as_ptr(), text.len() as i64) };
    FERRO_OK
}

/// A copy of a geometry. The handle, or `0`.
#[no_mangle]
pub extern "C" fn ferro_avalonia_geometry_clone(geometry: FerroHandle) -> FerroHandle {
    geometry_of(geometry).map_or(0, |geometry| guarded(0, || handle_of(geometry.clone_geometry().upcast()).unwrap_or(0)))
}

/// Writes the bounds (`x, y, width, height`) of a drawing.
///
/// # Safety
/// `bounds` has room for four values.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drawing_bounds(drawing: FerroHandle, bounds: *mut f64) -> FerroStatus {
    let Some(drawing) = object_of(drawing).and_then(|object| object.cast::<Drawing>()).filter(|_| !bounds.is_null()) else {
        return FERRO_BAD_HANDLE;
    };
    guarded(FERRO_INVALID_VALUE, || {
        let found = drawing.get_bounds();
        // SAFETY: as the caller says.
        unsafe { std::slice::from_raw_parts_mut(bounds, 4) }.copy_from_slice(&[found.x, found.y, found.width, found.height]);
        FERRO_OK
    })
}

/// Writes the bounds (`x, y, width, height`) of a geometry, with a pen those of its stroke.
///
/// # Safety
/// `pen` is null or a stroke; `bounds` has room for four values.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_geometry_bounds(geometry: FerroHandle, pen: *const FerroStroke, bounds: *mut f64) -> FerroStatus {
    let Some(geometry) = geometry_of(geometry).filter(|_| !bounds.is_null()) else {
        return FERRO_BAD_HANDLE;
    };
    guarded(FERRO_INVALID_VALUE, || {
        // SAFETY: as the caller says.
        let found = match unsafe { pen_of(pen) } {
            Some(pen) => geometry.get_render_bounds(&*pen),
            None => geometry.bounds(),
        };
        // SAFETY: as the caller says.
        unsafe { std::slice::from_raw_parts_mut(bounds, 4) }.copy_from_slice(&[found.x, found.y, found.width, found.height]);
        FERRO_OK
    })
}

/// Whether a point is in the fill of a geometry, with a pen on its stroke.
///
/// # Safety
/// `pen` is null or a stroke.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_geometry_contains(geometry: FerroHandle, pen: *const FerroStroke, x: f64, y: f64) -> bool {
    let Some(geometry) = geometry_of(geometry) else {
        return false;
    };
    // SAFETY: as the caller says.
    guarded(false, || match unsafe { pen_of(pen) } {
        Some(pen) => geometry.stroke_contains(&*pen, Point::new(x, y)),
        None => geometry.fill_contains(Point::new(x, y)),
    })
}

/// The outline of the stroke of a geometry. The handle, or `0`.
///
/// # Safety
/// `pen` is a stroke.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_geometry_widen(geometry: FerroHandle, pen: *const FerroStroke) -> FerroHandle {
    guarded(0, || {
        // SAFETY: as the caller says.
        let (Some(geometry), Some(pen)) = (geometry_of(geometry), unsafe { pen_of(pen) }) else {
            return 0;
        };
        handle_of(geometry.get_widened_geometry(&*pen).upcast()).unwrap_or(0)
    })
}

/// The length of the outline of a geometry.
#[no_mangle]
pub extern "C" fn ferro_avalonia_geometry_length(geometry: FerroHandle) -> f64 {
    geometry_of(geometry).map_or(0.0, |geometry| guarded(0.0, || geometry.contour_length()))
}

/// Writes the point of the outline at a distance and its tangent (`x, y, x, y`).
///
/// # Safety
/// `point` has room for four values.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_geometry_point(geometry: FerroHandle, distance: f64, point: *mut f64) -> bool {
    let Some(geometry) = geometry_of(geometry).filter(|_| !point.is_null()) else {
        return false;
    };
    let Some((at, tangent)) = guarded(None, || geometry.try_get_point_and_tangent_at_distance(distance)) else {
        return false;
    };
    // SAFETY: as the caller says.
    unsafe { std::slice::from_raw_parts_mut(point, 4) }.copy_from_slice(&[at.x, at.y, tangent.x, tangent.y]);
    true
}

/// The part of the outline between two distances. The handle, or `0`.
#[no_mangle]
pub extern "C" fn ferro_avalonia_geometry_segment(geometry: FerroHandle, start: f64, stop: f64, begin_figure: bool) -> FerroHandle {
    guarded(0, || {
        let Some(geometry) = geometry_of(geometry) else {
            return 0;
        };
        geometry.try_get_segment(start, stop, begin_figure).and_then(|segment| handle_of(segment.upcast())).unwrap_or(0)
    })
}

// ---- drawing ------------------------------------------------------------------------------------

/// A brush: an object of FerroUI, or else a color.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FerroPaint {
    pub object: FerroHandle,
    pub argb: u32,
    pub is_set: i32,
}

/// A pen: an object of FerroUI, or else a brush and a thickness.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FerroStroke {
    pub paint: FerroPaint,
    pub object: FerroHandle,
    pub thickness: f64,
}

/// A shadow of a box.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FerroShadow {
    pub offset_x: f64,
    pub offset_y: f64,
    pub blur: f64,
    pub spread: f64,
    pub argb: u32,
    pub is_inset: i32,
}

/// # Safety
/// `paint` is null or a brush.
pub(crate) unsafe fn brush_of(paint: *const FerroPaint) -> Option<Rc<dyn IBrush>> {
    // SAFETY: as the caller says.
    let paint = unsafe { paint.as_ref() }?;
    if paint.object != 0 {
        value_of::<Rc<dyn IBrush>>(paint.object)
    } else {
        (paint.is_set != 0).then(|| cached_solid_brush(paint.argb))
    }
}

/// # Safety
/// `stroke` is null or a pen.
unsafe fn pen_of(stroke: *const FerroStroke) -> Option<Rc<dyn IPen>> {
    // SAFETY: as the caller says.
    let stroke = unsafe { stroke.as_ref() }?;
    if stroke.object != 0 { value_of::<Rc<dyn IPen>>(stroke.object) } else { solid_pen(stroke.paint.argb, stroke.thickness) }
}

/// A rectangle (`x, y, width, height`) and the radii of its corners from the top left clockwise.
fn rounded(rect: &[f64; 12]) -> RoundedRect {
    let corner = |at: usize| Vector::new(rect[at], rect[at + 1]);
    RoundedRect::new(Rect::new(rect[0], rect[1], rect[2], rect[3]), corner(4), corner(6), corner(8), corner(10))
}

/// Draws a rectangle with the radii of its corners and its shadows.
///
/// # Safety
/// The pointers are what their types say or null; `shadows` has `count` shadows.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_draw_rectangle(
    token: i64,
    rect: *const [f64; 12],
    fill: *const FerroPaint,
    stroke: *const FerroStroke,
    shadows: *const FerroShadow,
    count: i32,
) -> FerroStatus {
    if rect.is_null() {
        return FERRO_INVALID_ARGUMENT;
    }
    // SAFETY: as the caller says.
    let (rect, shadows) = unsafe { (rounded(&*rect), slice(shadows, i64::from(count))) };
    let shadows: Vec<BoxShadow> = shadows
        .iter()
        .map(|shadow| BoxShadow {
            offset_x: shadow.offset_x,
            offset_y: shadow.offset_y,
            blur: shadow.blur,
            spread: shadow.spread,
            color: Color::from_uint32(shadow.argb),
            is_inset: shadow.is_inset != 0,
        })
        .collect();
    guarded(FERRO_INVALID_VALUE, || {
        let shadows = shadows.split_first().map_or_else(BoxShadows::default, |(first, rest)| BoxShadows::with_rest(*first, rest));
        // SAFETY: as the caller says.
        let (fill, stroke) = unsafe { (brush_of(fill), pen_of(stroke)) };
        with_context(token, |context| context.draw_rounded_rectangle(fill.as_ref(), stroke.as_ref(), rect, &shadows))
    })
}

/// Draws the ellipse in a rectangle.
///
/// # Safety
/// The pointers are what their types say or null.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_draw_ellipse(
    token: i64,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    fill: *const FerroPaint,
    stroke: *const FerroStroke,
) -> FerroStatus {
    guarded(FERRO_INVALID_VALUE, || {
        // SAFETY: as the caller says.
        let (fill, stroke) = unsafe { (brush_of(fill), pen_of(stroke)) };
        with_context(token, |context| context.draw_ellipse(fill.as_ref(), stroke.as_ref(), Rect::new(x, y, width, height)))
    })
}

/// Draws a line.
///
/// # Safety
/// `stroke` is a pen or null.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_draw_line(token: i64, x1: f64, y1: f64, x2: f64, y2: f64, stroke: *const FerroStroke) -> FerroStatus {
    guarded(FERRO_INVALID_VALUE, || {
        // SAFETY: as the caller says.
        let Some(stroke) = (unsafe { pen_of(stroke) }) else {
            return FERRO_OK;
        };
        with_context(token, |context| context.draw_line(&stroke, Point::new(x1, y1), Point::new(x2, y2)))
    })
}

/// Draws a geometry.
///
/// # Safety
/// The pointers are what their types say or null.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_draw_geometry(
    token: i64,
    geometry: FerroHandle,
    fill: *const FerroPaint,
    stroke: *const FerroStroke,
) -> FerroStatus {
    let Some(geometry) = geometry_of(geometry) else {
        return FERRO_BAD_HANDLE;
    };
    guarded(FERRO_INVALID_VALUE, || {
        // SAFETY: as the caller says.
        let (fill, stroke) = unsafe { (brush_of(fill), pen_of(stroke)) };
        with_context(token, |context| context.draw_geometry(fill.as_ref(), stroke.as_ref(), &geometry))
    })
}

/// Draws a part of an image into a rectangle; both are `x, y, width, height`.
///
/// # Safety
/// `rects` has eight values: the part and the rectangle.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_draw_image(token: i64, image: FerroHandle, rects: *const f64) -> FerroStatus {
    let Some(image) = value_of::<Rc<dyn IImage>>(image).filter(|_| !rects.is_null()) else {
        return FERRO_BAD_HANDLE;
    };
    // SAFETY: as the caller says.
    let rects = unsafe { std::slice::from_raw_parts(rects, 8) };
    let rect = |at: usize| Rect::new(rects[at], rects[at + 1], rects[at + 2], rects[at + 3]);
    guarded(FERRO_INVALID_VALUE, || with_context(token, |context| context.draw_image_with_rects(&*image, rect(0), rect(4))))
}

/// Clips what follows to a rectangle with round corners.
///
/// # Safety
/// `rect` is a rectangle and its radii.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_push_rounded_clip(token: i64, rect: *const [f64; 12]) -> FerroStatus {
    // SAFETY: as the caller says.
    let Some(rect) = (unsafe { rect.as_ref() }) else {
        return FERRO_INVALID_ARGUMENT;
    };
    guarded(FERRO_INVALID_VALUE, || with_context_push(token, |context| context.push_rounded_clip(rounded(rect))))
}

/// Clips what follows to a geometry.
#[no_mangle]
pub extern "C" fn ferro_avalonia_push_geometry_clip(token: i64, geometry: FerroHandle) -> FerroStatus {
    let Some(geometry) = geometry_of(geometry) else {
        return FERRO_BAD_HANDLE;
    };
    guarded(FERRO_INVALID_VALUE, || with_context_push(token, |context| context.push_geometry_clip(&geometry)))
}

/// Gives what follows the opacity of a brush over a rectangle.
///
/// # Safety
/// `mask` is a brush.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_push_opacity_mask(
    token: i64,
    mask: *const FerroPaint,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> FerroStatus {
    guarded(FERRO_INVALID_VALUE, || {
        // SAFETY: as the caller says.
        let Some(mask) = (unsafe { brush_of(mask) }) else {
            return FERRO_INVALID_ARGUMENT;
        };
        with_context_push(token, |context| context.push_opacity_mask(&mask, Rect::new(x, y, width, height)))
    })
}

/// Gives what follows in a rectangle an effect.
#[no_mangle]
pub extern "C" fn ferro_avalonia_push_effect(token: i64, effect: FerroHandle, x: f64, y: f64, width: f64, height: f64) -> FerroStatus {
    guarded(FERRO_INVALID_VALUE, || {
        let Some(effect) = value_of::<Rc<dyn IEffect>>(effect) else {
            return FERRO_BAD_HANDLE;
        };
        with_context_push(token, |context| context.push_effect(&effect, Rect::new(x, y, width, height)))
    })
}

/// The ways to blend, by their numbers.
const BLENDS: [BitmapBlendingMode; 28] = [
    BitmapBlendingMode::Unspecified,
    BitmapBlendingMode::SourceOver,
    BitmapBlendingMode::Source,
    BitmapBlendingMode::Destination,
    BitmapBlendingMode::DestinationOver,
    BitmapBlendingMode::SourceIn,
    BitmapBlendingMode::DestinationIn,
    BitmapBlendingMode::SourceOut,
    BitmapBlendingMode::DestinationOut,
    BitmapBlendingMode::SourceAtop,
    BitmapBlendingMode::DestinationAtop,
    BitmapBlendingMode::Xor,
    BitmapBlendingMode::Plus,
    BitmapBlendingMode::Screen,
    BitmapBlendingMode::Overlay,
    BitmapBlendingMode::Darken,
    BitmapBlendingMode::Lighten,
    BitmapBlendingMode::ColorDodge,
    BitmapBlendingMode::ColorBurn,
    BitmapBlendingMode::HardLight,
    BitmapBlendingMode::SoftLight,
    BitmapBlendingMode::Difference,
    BitmapBlendingMode::Exclusion,
    BitmapBlendingMode::Multiply,
    BitmapBlendingMode::Hue,
    BitmapBlendingMode::Saturation,
    BitmapBlendingMode::Color,
    BitmapBlendingMode::Luminosity,
];

fn render_options(text_rendering: i32, interpolation: i32, edges: i32, blending: i32, full_opacity: i32) -> RenderOptions {
    RenderOptions {
        text_rendering_mode: text_rendering_of(text_rendering),
        bitmap_interpolation_mode: interpolation_of(interpolation),
        edge_mode: match edges {
            1 => EdgeMode::Antialias,
            2 => EdgeMode::Aliased,
            _ => EdgeMode::Unspecified,
        },
        bitmap_blending_mode: usize::try_from(blending).ok().and_then(|at| BLENDS.get(at)).copied().unwrap_or_default(),
        requires_full_opacity_handling: (full_opacity >= 0).then_some(full_opacity != 0),
    }
}

/// Draws what follows with these options, by the numbers of their values; `full_opacity` is negative when it is not set.
#[no_mangle]
pub extern "C" fn ferro_avalonia_push_render_options(
    token: i64,
    text_rendering: i32,
    interpolation: i32,
    edges: i32,
    blending: i32,
    full_opacity: i32,
) -> FerroStatus {
    let options = render_options(text_rendering, interpolation, edges, blending, full_opacity);
    guarded(FERRO_INVALID_VALUE, || with_context_push(token, |context| context.push_render_options(options)))
}

/// The options an element and what is in it draw with, as `ferro_avalonia_push_render_options` takes them.
#[no_mangle]
pub extern "C" fn ferro_avalonia_visual_render_options(
    visual: FerroHandle,
    text_rendering: i32,
    interpolation: i32,
    edges: i32,
    blending: i32,
    full_opacity: i32,
) -> FerroStatus {
    let Some(visual) = object_of(visual).and_then(|object| object.cast::<Visual>()) else {
        return FERRO_BAD_HANDLE;
    };
    let options = render_options(text_rendering, interpolation, edges, blending, full_opacity);
    guarded(FERRO_INVALID_VALUE, || {
        RenderOptions::set_bitmap_interpolation_mode(&visual, options.bitmap_interpolation_mode);
        RenderOptions::set_edge_mode(&visual, options.edge_mode);
        RenderOptions::set_bitmap_blending_mode(&visual, options.bitmap_blending_mode);
        RenderOptions::set_requires_full_opacity_handling(&visual, options.requires_full_opacity_handling);
        FERRO_OK
    })
}

/// The options an element and what is in it draw text with, as `ferro_avalonia_push_text_options` takes them.
#[no_mangle]
pub extern "C" fn ferro_avalonia_visual_text_options(visual: FerroHandle, rendering: i32, hinting: i32, alignment: i32) -> FerroStatus {
    let Some(visual) = object_of(visual).and_then(|object| object.cast::<Visual>()) else {
        return FERRO_BAD_HANDLE;
    };
    guarded(FERRO_INVALID_VALUE, || {
        TextOptions::set_text_options(&visual, text_options(rendering, hinting, alignment));
        FERRO_OK
    })
}

fn text_options(rendering: i32, hinting: i32, alignment: i32) -> TextOptions {
    TextOptions {
        text_rendering_mode: text_rendering_of(rendering),
        text_hinting_mode: match hinting {
            1 => TextHintingMode::None,
            2 => TextHintingMode::Light,
            3 => TextHintingMode::Strong,
            _ => TextHintingMode::Unspecified,
        },
        baseline_pixel_alignment: match alignment {
            1 => BaselinePixelAlignment::Aligned,
            2 => BaselinePixelAlignment::Unaligned,
            _ => BaselinePixelAlignment::Unspecified,
        },
    }
}

/// Draws text that follows with these options, by the numbers of their values.
#[no_mangle]
pub extern "C" fn ferro_avalonia_push_text_options(token: i64, rendering: i32, hinting: i32, alignment: i32) -> FerroStatus {
    let options = text_options(rendering, hinting, alignment);
    guarded(FERRO_INVALID_VALUE, || with_context_push(token, |context| context.push_text_options(options)))
}

fn text_rendering_of(number: i32) -> TextRenderingMode {
    match number {
        1 => TextRenderingMode::SubpixelAntialias,
        2 => TextRenderingMode::Antialias,
        3 => TextRenderingMode::Alias,
        _ => TextRenderingMode::Unspecified,
    }
}

// ---- fonts --------------------------------------------------------------------------------------

/// Gives the names of the fonts of the system to `write`, one in a line.
///
/// # Safety
/// `write` takes `state`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_system_fonts(write: unsafe extern "C" fn(*mut c_void, *const u8, i64), state: *mut c_void) -> FerroStatus {
    let names = guarded(None, || {
        let fonts = FontManager::current().system_fonts();
        Some((0..fonts.count()).map(|at| fonts.get(at).name().to_owned()).collect::<Vec<_>>().join("\n"))
    });
    let Some(names) = names else {
        return FERRO_INVALID_VALUE;
    };
    // SAFETY: as the caller says; the text lives through the call.
    unsafe { write(state, names.as_ptr(), names.len() as i64) };
    FERRO_OK
}

// ---- windows ------------------------------------------------------------------------------------

fn window_of(handle: FerroHandle) -> Option<Ref<Window>> {
    object_of(handle)?.cast::<Window>()
}

/// Shows a window over its owner, which takes no input until a modal one closes.
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_show_over(window: FerroHandle, owner: FerroHandle, is_modal: bool) -> FerroStatus {
    let (Some(window), Some(owner)) = (window_of(window), window_of(owner)) else {
        return FERRO_BAD_HANDLE;
    };
    guarded(FERRO_INVALID_VALUE, || {
        if is_modal {
            drop(window.show_dialog(&owner));
        } else {
            window.show_with_owner(&owner);
        }
        FERRO_OK
    })
}

/// Lets the user move a window by the pointer that is pressed, or resize it by an edge.
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_drag(window: FerroHandle, edge: i32) -> FerroStatus {
    let Some(window) = window_of(window) else {
        return FERRO_BAD_HANDLE;
    };
    let edge = match edge {
        0 => Some(WindowEdge::NorthWest),
        1 => Some(WindowEdge::North),
        2 => Some(WindowEdge::NorthEast),
        3 => Some(WindowEdge::West),
        4 => Some(WindowEdge::East),
        5 => Some(WindowEdge::SouthWest),
        6 => Some(WindowEdge::South),
        7 => Some(WindowEdge::SouthEast),
        _ => None,
    };
    guarded(FERRO_INVALID_VALUE, || {
        let dragged = with_press(|pressed| match edge {
            Some(edge) => window.begin_resize_drag(edge, pressed),
            None => window.begin_move_drag(pressed),
        });
        if dragged.is_some() { FERRO_OK } else { FERRO_INVALID_ARGUMENT }
    })
}

// ---- values of properties -----------------------------------------------------------------------

/// The value a property takes of an opaque handle .NET owns: shadows, the families of a font, or the operations of a
/// transform. `None` for the handle of an object, which is its own value, and for one nothing has as a property.
pub(crate) fn property_value(handle: FerroHandle) -> Option<BoxedValue> {
    if !opaque::is_opaque(handle) {
        return None;
    }
    if let Ok(shadows) = opaque::clone_value::<BoxShadows>(handle) {
        return Some(Rc::new(shadows));
    }
    if let Ok(family) = opaque::clone_value::<FontFamily>(handle) {
        return Some(Rc::new(family));
    }
    let operations = opaque::get_rc_value::<TransformOperations>(handle).ok()?;
    Some(Rc::new(operations as Rc<dyn ITransform>))
}

/// [`ferro_set_handle`] that takes the opaque handle of a value too.
pub(crate) fn set_handle(object: FerroHandle, property: i64, value: FerroHandle) -> FerroStatus {
    let Some(made) = property_value(value) else {
        return ferro_set_handle(object, property, value);
    };
    let Some(owner) = object_of(object) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(property) = property_of(&owner, property) else {
        return FERRO_INVALID_ARGUMENT;
    };
    guarded(FERRO_INVALID_VALUE, || {
        owner.set_value_untyped(property, &made, BindingPriority::LocalValue);
        FERRO_OK
    })
}

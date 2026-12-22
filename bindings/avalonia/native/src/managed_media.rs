//! What .NET draws with and shows: bitmaps, geometries, brushes, pens, effects and the collections
//! they are made of. FerroUI has them; .NET holds their handles.

use crate::backend::cached_solid_brush;
use crate::custom_draw::{end_drawing, solid_pen};
use crate::managed_pages::ManagedTransition;
use ferroui_base::data::core::{ValueType, ValueTypes};
use ferroui_base::animation::easings::{Easing, SpringEasing};
use ferroui_base::animation::{CompositePageTransition, CrossFade, IPageTransition, FillMode, PageSlide, Rotate3DTransition, SignedDuration, SlideAxis};
use ferroui_base::media::imaging::{
    Bitmap, BitmapBlendingMode, BitmapEncoderOptions, BitmapInterpolationMode, JpegBitmapEncoderOptions, PngBitmapEncoderOptions,
    RenderTargetBitmap, WriteableBitmap,
};
use ferroui_base::media::{
    BaselinePixelAlignment, DrawingGroup, EdgeMode, FillRule, Geometry, GeometryGroup,
    GradientBrush, IBrush, IPen, MediaCollection, PathFigure, PathFigures, PathGeometry, PathSegments,
    Points, PolyBezierSegment, PolyLineSegment, PolylineGeometry, RenderOptions, SharedBrush, SharedPen, StreamGeometry, SweepDirection, TextHintingMode, TextOptions, TextRenderingMode, TransformGroup,
};
use ferroui_base::platform::{AlphaFormat, IGeometryContext, ILockedFramebuffer, PixelFormat, PixelFormats};
use ferroui_base::{BoxedValue, FerroObject, ObjectType, PixelRect, PixelSize, Point, PropertyValue, Rect, Ref, RoundedRect, Size, Upcast, Vector};
use ferroui_capi::images::{bitmap_of_handle as bitmap_of, issue_bitmap, issue_target, issue_writeable};
use ferroui_capi_base::{memory, opaque, FerroSlice};
use ferroui_capi::{
    shim, handle_of, object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_INVALID_VALUE, FERRO_OK, FERRO_TYPE_MISMATCH,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Runs what FerroUI may refuse; a refusal is the first argument, and the last error says what it was.
pub(crate) use ferroui_capi::guard as guarded;

/// The values of a caller's array.
///
/// # Safety
/// `values` has `count` values, or the count is not positive.
pub(crate) unsafe fn slice<'a, T>(values: *const T, count: i64) -> &'a [T] {
    // SAFETY: as the caller says.
    if values.is_null() || count <= 0 { &[] } else { unsafe { std::slice::from_raw_parts(values, count as usize) } }
}

/// Gives a caller a list, which it has until `ferro_slice_release`.
///
/// # Safety
/// `out` can be written, or is null.
pub(crate) unsafe fn give<T: 'static>(items: Vec<T>, out: *mut FerroSlice) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { shim::out(out) }.and_then(|out| memory::view(items, out)).map_or(FERRO_BAD_HANDLE, |()| FERRO_OK)
}

/// An object as a value of another kind: a brush object as a brush, a bitmap as an image.
pub(crate) fn value_of<T: PropertyValue + Clone>(handle: FerroHandle) -> Option<T> {
    let boxed: BoxedValue = Rc::new(object_of(handle)?);
    ValueTypes::try_convert(Some(&boxed), ValueType::of::<T>()).flatten()?.downcast_ref::<T>().cloned()
}

// ---- collections --------------------------------------------------------------------------------

/// Whether the collection of an object takes a part: an item of a native menu that is in one is refused with what is wrong. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_part_allowed(owner: FerroHandle, part: FerroHandle) -> FerroStatus {
    let (Some(owner), Some(part)) = (object_of(owner), object_of(part)) else {
        return FERRO_BAD_HANDLE;
    };
    crate::members_controls::allowed(&owner, &part)
}

/// Puts parts into the collection of an object in the place of `removed` others from `index`, of all for a negative
/// number: the stops of a gradient, the parts of a group, the figures of a path, the items of a native menu, the tray icons of an application.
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
    if let Some(status) = crate::members_controls::set_parts(&owner, index, removed, parts) {
        return status;
    }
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

/// Encodes a bitmap: as JPEG with a quality, as PNG with a negative one. The bytes are the caller's (`ferro_slice_release`).
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bitmap_save(bitmap: FerroHandle, quality: i32, out: *mut FerroSlice) -> FerroStatus {
    let Some(bitmap) = bitmap_of(bitmap) else {
        return FERRO_BAD_HANDLE;
    };
    let options: BitmapEncoderOptions =
        if quality < 0 { PngBitmapEncoderOptions::DEFAULT.into() } else { JpegBitmapEncoderOptions { quality }.into() };
    let mut bytes = Vec::new();
    if !guarded(false, || bitmap.save(&mut bytes, &options).is_ok()) {
        return FERRO_INVALID_VALUE;
    }
    // SAFETY: as the caller says.
    unsafe { give(bytes, out) }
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

/// Memory of .NET that pixels are copied into.
struct Memory {
    data: *mut u8,
    size: PixelSize,
    stride: i32,
    format: PixelFormat,
    alpha: AlphaFormat,
}

impl ILockedFramebuffer for Memory {
    fn address(&self) -> *mut u8 {
        self.data
    }

    fn with_data(&self, access: &mut dyn FnMut(&mut [u8])) {
        // SAFETY: .NET says that the memory has these rows, and nobody else uses it through the call.
        access(unsafe { std::slice::from_raw_parts_mut(self.data, self.stride as usize * self.size.height as usize) });
    }

    fn size(&self) -> PixelSize {
        self.size
    }

    fn row_bytes(&self) -> i32 {
        self.stride
    }

    fn dpi(&self) -> Vector {
        Vector::new(96.0, 96.0)
    }

    fn format(&self) -> PixelFormat {
        self.format
    }

    fn alpha_format(&self) -> AlphaFormat {
        self.alpha
    }

    fn dispose(&self) {}
}

/// Copies the pixels of a bitmap into memory of another format, which has room for all of them.
///
/// # Safety
/// `buffer` has `height` rows of `stride` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bitmap_copy_into(
    bitmap: FerroHandle,
    buffer: *mut u8,
    width: i32,
    height: i32,
    stride: i32,
    format: i32,
    alpha: i32,
) -> FerroStatus {
    let Some(bitmap) = bitmap_of(bitmap) else {
        return FERRO_BAD_HANDLE;
    };
    let (size, Some(format)) = (bitmap.pixel_size(), format_of(format)) else {
        return FERRO_INVALID_ARGUMENT;
    };
    let row = (i64::from(size.width) * i64::from(format.bits_per_pixel()) + 7) / 8;
    if buffer.is_null() || width < size.width || height < size.height || i64::from(stride) < row {
        return FERRO_INVALID_ARGUMENT;
    }
    let memory = Memory { data: buffer, size: PixelSize::new(width, height), stride, format, alpha: alpha_of(alpha) };
    guarded(FERRO_INVALID_ARGUMENT, || {
        bitmap.copy_pixels_to_framebuffer(&memory);
        FERRO_OK
    })
}

/// A bitmap to draw into. The handle, or `0`.
#[no_mangle]
pub extern "C" fn ferro_avalonia_target_create(width: i32, height: i32, dpi_x: f64, dpi_y: f64) -> FerroHandle {
    guarded(0, || issue_target(RenderTargetBitmap::with_dpi(PixelSize::new(width, height), Vector::new(dpi_x, dpi_y))))
}

/// Ends a drawing that a caller began.
#[no_mangle]
pub extern "C" fn ferro_avalonia_drawing_end(token: i64) -> FerroStatus {
    guarded(FERRO_INVALID_VALUE, || end_drawing(token))
}

ferroui_base::ferro_thread_local! {
    /// The curves that were asked for, by their names.
    static EASINGS: RefCell<HashMap<String, Easing>> = RefCell::new(HashMap::new());
}

/// A curve: one by its name, by the four numbers of a spline or by those of a spring (`spring:mass,stiffness,damping,velocity`), or one an
/// application writes by `own:` and its weak handle.
pub(crate) fn easing_of(name: &str) -> Option<Easing> {
    if let Some(handle) = name.strip_prefix("own:") {
        return crate::managed_animations::own_easing(handle);
    }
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

/// The transition between pages of a text: one on each line, several run together, none is no transition.
pub(crate) fn transitions_of(text: &str) -> Option<Rc<dyn IPageTransition>> {
    let mut transitions: Vec<_> = text.lines().filter_map(transition_of).collect();
    if transitions.len() < 2 {
        return transitions.pop();
    }
    let all = CompositePageTransition::new();
    all.set_page_transitions(transitions);
    Some(Rc::new(all))
}

/// A transition from a line: the kind (`fade`, `slide`, `rotate`), the milliseconds, `1` for a vertical one, the curves that come in
/// and go out, what it leaves (a `FillMode`) and how deep a rotation is, with spaces between. `own` and a number is one an application wrote,
/// `progress` and a number one that follows a drag too.
fn transition_of(line: &str) -> Option<Rc<dyn IPageTransition>> {
    let mut values = line.split(' ');
    let kind = values.next()?;
    if kind == "own" || kind == "progress" {
        return Some(Rc::new(ManagedTransition { transition: values.next()?.parse().ok()?, has_progress: kind == "progress" }));
    }
    let duration = SignedDuration::from_milliseconds(values.next()?.parse().ok()?);
    let axis = if values.next()? == "1" { SlideAxis::Vertical } else { SlideAxis::Horizontal };
    let mut curve = || values.next().and_then(easing_of);
    let (first, second) = (curve(), curve());
    let fill = match values.next() {
        Some("0") => FillMode::None,
        Some("2") => FillMode::Backward,
        Some("3") => FillMode::Both,
        _ => FillMode::Forward,
    };
    match kind {
        "fade" => {
            let fade = CrossFade::with_duration(duration);
            first.into_iter().for_each(|easing| fade.set_fade_in_easing(easing));
            second.into_iter().for_each(|easing| fade.set_fade_out_easing(easing));
            fade.set_fill_mode(fill);
            Some(Rc::new(fade))
        }
        "slide" => {
            let slide = PageSlide::with_duration(duration, axis);
            slide.set_fill_mode(fill);
            first.into_iter().for_each(|easing| slide.set_slide_in_easing(easing));
            second.into_iter().for_each(|easing| slide.set_slide_out_easing(easing));
            Some(Rc::new(slide))
        }
        "rotate" => {
            let rotation = Rotate3DTransition::with_duration(duration, axis, values.next().and_then(|depth| depth.parse().ok()));
            rotation.set_fill_mode(fill);
            first.into_iter().for_each(|easing| rotation.set_slide_in_easing(easing));
            second.into_iter().for_each(|easing| rotation.set_slide_out_easing(easing));
            Some(Rc::new(rotation))
        }
        _ => None,
    }
}

/// The transition of the lines of [`transitions_of`].
///
/// # Safety
/// `text` has `length` bytes.
pub(crate) unsafe fn transition_from(text: *const u8, length: i64) -> Option<Rc<dyn IPageTransition>> {
    // SAFETY: the caller's.
    std::str::from_utf8(unsafe { slice(text, length) }).ok().and_then(transitions_of)
}

// ---- geometries ---------------------------------------------------------------------------------

pub(crate) fn geometry_of(handle: FerroHandle) -> Option<Ref<Geometry>> {
    object_of(handle)?.cast::<Geometry>()
}

/// What makes a figure, as .NET numbers it: the bridge generates the names of .NET from these. Each takes the numbers of its parameters
/// in their order, a point as two and a flag as `0` or `1`.
pub mod figure {
    pub const BEGIN_FIGURE: u8 = 0;
    pub const LINE_TO: u8 = 1;
    pub const CUBIC_BEZIER_TO: u8 = 2;
    pub const QUADRATIC_BEZIER_TO: u8 = 3;
    pub const ARC_TO: u8 = 4;
    pub const END_FIGURE: u8 = 5;
    pub const SET_FILL_RULE: u8 = 6;
}

/// Writes figures as the numbers [`ferro_avalonia_geometry_set_figures`] reads.
#[derive(Clone, Default)]
pub(crate) struct Figures(Rc<RefCell<Vec<f64>>>);

impl Figures {
    /// What was drawn since the last time.
    pub(crate) fn take(&self) -> Vec<f64> {
        self.0.take()
    }

    fn add(&self, command: u8, numbers: &[f64]) {
        let mut values = self.0.borrow_mut();
        values.push(f64::from(command));
        values.extend_from_slice(numbers);
    }
}

fn number(flag: bool) -> f64 {
    f64::from(u8::from(flag))
}

impl IGeometryContext for Figures {
    fn arc_to(&mut self, point: Point, size: Size, rotation_angle: f64, is_large_arc: bool, sweep_direction: SweepDirection, is_stroked: bool) {
        let direction = number(sweep_direction == SweepDirection::Clockwise);
        self.add(figure::ARC_TO, &[point.x, point.y, size.width, size.height, rotation_angle, number(is_large_arc), direction, number(is_stroked)]);
    }

    fn begin_figure(&mut self, start_point: Point, is_filled: bool) {
        self.add(figure::BEGIN_FIGURE, &[start_point.x, start_point.y, number(is_filled)]);
    }

    fn cubic_bezier_to(&mut self, control_point1: Point, control_point2: Point, end_point: Point, is_stroked: bool) {
        let points = [control_point1, control_point2, end_point].map(|point| [point.x, point.y]);
        self.add(figure::CUBIC_BEZIER_TO, &[points.as_flattened(), &[number(is_stroked)]].concat());
    }

    fn quadratic_bezier_to(&mut self, control_point: Point, end_point: Point, is_stroked: bool) {
        self.add(figure::QUADRATIC_BEZIER_TO, &[control_point.x, control_point.y, end_point.x, end_point.y, number(is_stroked)]);
    }

    fn line_to(&mut self, point: Point, is_stroked: bool) {
        self.add(figure::LINE_TO, &[point.x, point.y, number(is_stroked)]);
    }

    fn end_figure(&mut self, is_closed: bool) {
        self.add(figure::END_FIGURE, &[number(is_closed)]);
    }

    fn set_fill_rule(&mut self, fill_rule: FillRule) {
        self.add(figure::SET_FILL_RULE, &[number(fill_rule == FillRule::NonZero)]);
    }

    fn dispose(&mut self) {}
}

#[allow(deprecated)]
impl ferroui_base::platform::IStreamGeometryContextImpl for Figures {}

/// Gives a geometry of a stream its figures as numbers: a [`figure`] and what it takes.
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
            let Some(taken) = [3, 3, 7, 5, 8, 1, 1].get(*command as usize).copied().filter(|taken| *taken <= rest.len()) else {
                return FERRO_INVALID_ARGUMENT;
            };
            let (v, next) = rest.split_at(taken);
            let point = |at: usize| Point::new(v[at], v[at + 1]);
            let direction = || if v[6] != 0.0 { SweepDirection::Clockwise } else { SweepDirection::CounterClockwise };
            match *command as u8 {
                figure::BEGIN_FIGURE => context.begin_figure(point(0), v[2] != 0.0),
                figure::LINE_TO => context.line_to(point(0), v[2] != 0.0),
                figure::CUBIC_BEZIER_TO => context.cubic_bezier_to(point(0), point(2), point(4), v[6] != 0.0),
                figure::QUADRATIC_BEZIER_TO => context.quadratic_bezier_to(point(0), point(2), v[4] != 0.0),
                figure::ARC_TO => context.arc_to(point(0), Size::new(v[2], v[3]), v[4], v[5] != 0.0, direction(), v[7] != 0.0),
                figure::END_FIGURE => context.end_figure(v[0] != 0.0),
                _ => context.set_fill_rule(if v[0] != 0.0 { FillRule::NonZero } else { FillRule::EvenOdd }),
            }
            values = next;
        }
        drop(context);
        FERRO_OK
    })
}

/// The parts of an object that has some (`ferro_avalonia_set_parts`), as handles that are the caller's, or its points. The list is the
/// caller's too (`ferro_slice_release`). UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_parts(owner: FerroHandle, out: *mut FerroSlice) -> FerroStatus {
    let Some(owner) = object_of(owner) else {
        return FERRO_BAD_HANDLE;
    };
    fn handles<T: ObjectType + Upcast<FerroObject>>(list: &MediaCollection<Ref<T>>) -> Vec<FerroHandle> {
        list.iter().filter_map(|part| handle_of(part.upcast())).collect()
    }
    let points = |points: Points| points.iter().flat_map(|point| [point.x.to_bits(), point.y.to_bits()]).collect::<Vec<u64>>();
    let parts = guarded(None, || {
        Some(if let Some(brush) = owner.cast::<GradientBrush>() {
            handles(&brush.gradient_stops())
        } else if let Some(group) = owner.cast::<DrawingGroup>() {
            handles(&group.children())
        } else if let Some(group) = owner.cast::<TransformGroup>() {
            handles(&group.children())
        } else if let Some(group) = owner.cast::<GeometryGroup>() {
            handles(&group.children())
        } else if let Some(path) = owner.cast::<PathGeometry>() {
            path.figures().map_or_else(Vec::new, |figures| handles(&figures))
        } else if let Some(figure) = owner.cast::<PathFigure>() {
            figure.segments().map_or_else(Vec::new, |segments| handles(&segments))
        } else if let Some(lines) = owner.cast::<PolylineGeometry>() {
            points(lines.points())
        } else if let Some(lines) = owner.cast::<PolyLineSegment>() {
            points(lines.points())
        } else if let Some(items) = crate::members_controls::parts(&owner) {
            items
        } else {
            points(owner.cast::<PolyBezierSegment>()?.points()?)
        })
    });
    let Some(parts) = parts else {
        return FERRO_TYPE_MISMATCH;
    };
    // SAFETY: as the caller says.
    unsafe { give(parts, out) }
}

// ---- drawing ------------------------------------------------------------------------------------

/// A brush: an object of FerroUI, or else a color.
#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq)]
pub struct FerroPaint {
    pub object: FerroHandle,
    pub argb: u32,
    pub is_set: i32,
}

/// A pen: an object of FerroUI, or else a brush and a thickness.
#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq)]
pub struct FerroStroke {
    pub paint: FerroPaint,
    pub object: FerroHandle,
    pub thickness: f64,
}

/// # Safety
/// `paint` is null or a brush.
pub(crate) unsafe fn brush_of(paint: *const FerroPaint) -> Option<Rc<dyn IBrush>> {
    // SAFETY: as the caller says.
    let paint = unsafe { paint.as_ref() }?;
    if opaque::is_opaque(paint.object) {
        // One that does not change (`ferro_avalonia_shared_paint`).
        Some(Rc::new(opaque::clone_value::<SharedBrush>(paint.object).ok()?))
    } else if paint.object != 0 {
        object_of(paint.object)?.cast::<ferroui_base::media::Brush>().map(Into::into).or_else(|| value_of(paint.object))
    } else {
        (paint.is_set != 0).then(|| cached_solid_brush(paint.argb))
    }
}

/// # Safety
/// `stroke` is null or a pen.
pub(crate) unsafe fn pen_of(stroke: *const FerroStroke) -> Option<Rc<dyn IPen>> {
    // SAFETY: as the caller says.
    let stroke = unsafe { stroke.as_ref() }?;
    if opaque::is_opaque(stroke.object) {
        Some(Rc::new(opaque::clone_value::<SharedPen>(stroke.object).ok()?))
    } else if stroke.object != 0 {
        object_of(stroke.object)?.cast::<ferroui_base::media::Pen>().map(Into::into).or_else(|| value_of(stroke.object))
    } else {
        solid_pen(stroke.paint.argb, stroke.thickness)
    }
}

/// The brush and the pen of the last record. Most calls of a drawing have the same again, and to find one by its color or its object takes longer than to
/// draw a line with it. What they are found by stays what it is while records are drawn: a handle is given once, and what it names is followed.
#[derive(Default)]
pub(crate) struct Paints {
    fill: (FerroPaint, Option<Rc<dyn IBrush>>),
    stroke: (FerroStroke, Option<Rc<dyn IPen>>),
}

impl Paints {
    pub(crate) fn brush(&mut self, fill: &FerroPaint) -> Option<&Rc<dyn IBrush>> {
        if self.fill.0 != *fill {
            // SAFETY: a paint of the caller's.
            self.fill = (*fill, unsafe { brush_of(fill) });
        }
        self.fill.1.as_ref()
    }

    pub(crate) fn pen(&mut self, stroke: &FerroStroke) -> Option<&Rc<dyn IPen>> {
        if self.stroke.0 != *stroke {
            // SAFETY: a pen of the caller's.
            self.stroke = (*stroke, unsafe { pen_of(stroke) });
        }
        self.stroke.1.as_ref()
    }

    /// Both, for a record that may have both.
    pub(crate) fn of(&mut self, fill: &FerroPaint, stroke: &FerroStroke) -> (Option<&Rc<dyn IBrush>>, Option<&Rc<dyn IPen>>) {
        self.brush(fill);
        self.pen(stroke);
        (self.fill.1.as_ref(), self.stroke.1.as_ref())
    }
}

/// A rectangle (`x, y, width, height`) and the radii of its corners: the two above, then the two below, each from the left.
pub(crate) fn rounded(rect: &[f64; 12]) -> RoundedRect {
    let corner = |at: usize| Vector::new(rect[at], rect[at + 1]);
    RoundedRect::new(Rect::new(rect[0], rect[1], rect[2], rect[3]), corner(4), corner(6), corner(10), corner(8))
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

pub(crate) fn render_options(text_rendering: i32, interpolation: i32, edges: i32, blending: i32, full_opacity: i32) -> RenderOptions {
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

pub(crate) fn text_options(rendering: i32, hinting: i32, alignment: i32) -> TextOptions {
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

fn text_rendering_of(number: i32) -> TextRenderingMode {
    match number {
        1 => TextRenderingMode::SubpixelAntialias,
        2 => TextRenderingMode::Antialias,
        3 => TextRenderingMode::Alias,
        _ => TextRenderingMode::Unspecified,
    }
}

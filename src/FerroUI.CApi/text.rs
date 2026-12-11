//! Text for custom drawing (docs/c-abi.md, section 21; #2074): text measured and laid out with a
//! font, a size, a weight, wrapping, trimming and alignment, its lines, hit testing between points
//! and text positions, and the layout drawn in a render callback.
//!
//! A text layout is an object with a handle ([`TextLayoutObject`], a class of this crate): it
//! keeps its text and its settings, and lays the text out with the text layout of the framework
//! (the one a `TextBlock` uses) the first time it is asked after a change. Text positions across
//! the ABI are byte offsets into the UTF-8 text, the way C indexes a string; the library converts
//! them to the positions of the framework.

use crate::error::{status, status_or_value, Error, Result};
use crate::foreign;
use crate::handles;
use crate::thread;
use crate::{FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_NOT_SUPPORTED, FERRO_NULL_POINTER, FERRO_TYPE_MISMATCH};
use ferroui_base::media::text_formatting::{TextLayout, TextLayoutOptions};
use ferroui_base::media::{FontStretch, FontStyle, FontWeight, IBrush, TextAlignment, TextTrimming, TextWrapping, Typeface};
use ferroui_base::platform::IFontManagerImpl;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroLocator, FerroObject, FerroObjectImpl, LocatorExtensions, Point,
    Rect, Ref,
};
use std::cell::RefCell;
use std::ffi::c_char;
use std::rc::Rc;

/// [`ferro_text_layout_set_wrapping`]: one line, cut at the maximum width.
pub const FERRO_TEXT_WRAP_NONE: i32 = 0;
/// [`ferro_text_layout_set_wrapping`]: lines break at the maximum width, inside a word if needed.
pub const FERRO_TEXT_WRAP: i32 = 1;
/// [`ferro_text_layout_set_wrapping`]: lines break at the maximum width; a word longer than a
/// line overflows it.
pub const FERRO_TEXT_WRAP_OVERFLOW: i32 = 2;

/// [`ferro_text_layout_set_trimming`]: what does not fit is cut.
pub const FERRO_TEXT_TRIM_NONE: i32 = 0;
/// [`ferro_text_layout_set_trimming`]: an ellipsis replaces what does not fit, at a character.
pub const FERRO_TEXT_TRIM_CHARACTER: i32 = 1;
/// [`ferro_text_layout_set_trimming`]: an ellipsis replaces what does not fit, at a word.
pub const FERRO_TEXT_TRIM_WORD: i32 = 2;

/// [`ferro_text_layout_set_alignment`]: lines start at the left.
pub const FERRO_TEXT_ALIGN_LEFT: i32 = 0;
/// [`ferro_text_layout_set_alignment`]: lines are centred.
pub const FERRO_TEXT_ALIGN_CENTER: i32 = 1;
/// [`ferro_text_layout_set_alignment`]: lines end at the right.
pub const FERRO_TEXT_ALIGN_RIGHT: i32 = 2;
/// [`ferro_text_layout_set_alignment`]: lines fill the maximum width (the last one starts at the
/// left).
pub const FERRO_TEXT_ALIGN_JUSTIFY: i32 = 3;

/// [`ferro_text_layout_create`]: an upright font.
pub const FERRO_FONT_NORMAL: i32 = 0;
/// [`ferro_text_layout_create`]: an italic font.
pub const FERRO_FONT_ITALIC: i32 = 1;
/// [`ferro_text_layout_create`]: an oblique font.
pub const FERRO_FONT_OBLIQUE: i32 = 2;

/// [`ferro_text_layout_hit_test`]: the point is inside the text.
pub const FERRO_HIT_INSIDE: i32 = 1;
/// [`ferro_text_layout_hit_test`]: the point is on the trailing half of the character.
pub const FERRO_HIT_TRAILING: i32 = 2;

/// A rectangle: what the geometry and text calls give back.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FerroRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl From<Rect> for FerroRect {
    fn from(rect: Rect) -> Self {
        FerroRect { x: rect.x, y: rect.y, width: rect.width, height: rect.height }
    }
}

/// The size and the lines of a text layout ([`ferro_text_layout_metrics`]).
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FerroTextMetrics {
    /// The width of the widest line, without its trailing white space.
    pub width: f64,
    /// The height of all the lines.
    pub height: f64,
    /// The width of the widest line with its trailing white space.
    pub width_with_whitespace: f64,
    /// The distance from the top to the baseline of the first line.
    pub baseline: f64,
    /// The distance from the top of the first line to the bottom of the last one's ink.
    pub extent: f64,
    /// The number of lines.
    pub line_count: i32,
    /// `1` when lines were left out because of the maximum height.
    pub truncated: i32,
}

/// One line of a text layout ([`ferro_text_layout_line`]): where its text starts and how long it
/// is (byte offsets into the UTF-8 text), and its box.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FerroTextLine {
    pub start: i64,
    pub length: i64,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// The distance from the top of the line to its baseline.
    pub baseline: f64,
}

/// What a layout is made of, and the layout once it is made.
struct Settings {
    text: String,
    typeface: Typeface,
    options: TextLayoutOptions,
    layout: Option<Rc<TextLayout>>,
}

/// A text layout made through the ABI: an object, so that it has a handle.
#[repr(C)]
pub(crate) struct TextLayoutObject {
    base: FerroObject,
    settings: RefCell<Settings>,
}

ferro_class!(TextLayoutObject: FerroObject);
ferro_impl_classes!(TextLayoutObject: FerroObjectImpl);

impl TextLayoutObject {
    /// The layout of the settings, made now when a setting changed.
    fn layout(&self) -> Rc<TextLayout> {
        let mut settings = self.settings.borrow_mut();
        if let Some(layout) = &settings.layout {
            return layout.clone();
        }
        let layout = Rc::new(TextLayout::new(&settings.text, settings.typeface.clone(), settings.options.clone()));
        settings.layout = Some(layout.clone());
        layout
    }

    fn change(&self, change: impl FnOnce(&mut TextLayoutOptions)) {
        let mut settings = self.settings.borrow_mut();
        change(&mut settings.options);
        settings.layout = None;
    }

    fn text(&self) -> std::cell::Ref<'_, String> {
        std::cell::Ref::map(self.settings.borrow(), |settings| &settings.text)
    }
}

/// The UTF-16 position of a byte offset into `text` (the end for a negative offset).
fn to_utf16(text: &str, offset: i64) -> Result<i32> {
    let offset = if offset < 0 { text.len() } else { offset as usize };
    if offset > text.len() || !text.is_char_boundary(offset) {
        return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{offset} is not the offset of a character of the text")));
    }
    Ok(text[..offset].encode_utf16().count() as i32)
}

/// The byte offset into `text` of a UTF-16 position.
fn to_utf8(text: &str, position: i32) -> i64 {
    let mut units = 0;
    for (offset, character) in text.char_indices() {
        if units >= position {
            return offset as i64;
        }
        units += character.len_utf16() as i32;
    }
    text.len() as i64
}

/// The fonts of the platform: text needs them.
fn check_fonts() -> Result<()> {
    thread::check()?;
    FerroLocator::current()
        .get_service::<dyn IFontManagerImpl>()
        .map(|_| ())
        .ok_or_else(|| Error::new(FERRO_NOT_SUPPORTED, "no fonts: text needs the platform of an application"))
}

fn layout_of(layout: FerroHandle) -> Result<Ref<TextLayoutObject>> {
    handles::get(layout)?
        .cast::<TextLayoutObject>()
        .ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, "the object is not a text layout"))
}

fn font_style(style: i32) -> Result<FontStyle> {
    match style {
        FERRO_FONT_NORMAL => Ok(FontStyle::Normal),
        FERRO_FONT_ITALIC => Ok(FontStyle::Italic),
        FERRO_FONT_OBLIQUE => Ok(FontStyle::Oblique),
        _ => Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{style} is not a font style"))),
    }
}

fn check_size(size: f64) -> Result<f64> {
    if size > 0.0 && size < 1.0e5 {
        Ok(size)
    } else {
        Err(Error::new(FERRO_INVALID_ARGUMENT, "the font size is not a positive number"))
    }
}

/// A text layout of `text` (UTF-8, `length` bytes, negative for NUL-terminated) in the font family
/// `family` (`NULL` or empty for the default family) at `size`, with the weight `weight` (100 to
/// 900, `400` normal, `700` bold) and the style `style` (`FERRO_FONT_*`): its handle with one
/// reference counted, or `0` (the failure recorded: [`FERRO_NOT_SUPPORTED`] without the fonts of
/// a platform). It does not wrap and has no maximum size until it is given one. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_text_layout_create(
    text: *const c_char,
    length: i64,
    family: *const c_char,
    family_length: i64,
    size: f64,
    weight: i32,
    style: i32,
) -> FerroHandle {
    crate::error::guard(0, || {
        let made = (|| -> Result<FerroHandle> {
            // SAFETY: the caller passes strings as `ferro_set_str` documents.
            let text = unsafe { crate::strings::borrowed(text, length) }?.to_owned();
            // SAFETY: as above; `NULL` is the default family.
            let family = if family.is_null() { "" } else { unsafe { crate::strings::borrowed(family, family_length) }? };
            let size = check_size(size)?;
            if !(1..=1000).contains(&weight) {
                return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{weight} is not a font weight (1 to 1000)")));
            }
            let style = font_style(style)?;
            check_fonts()?;
            let typeface = Typeface::from_name_with_style(family.trim(), style, FontWeight(weight), FontStretch::Normal);
            let options = TextLayoutOptions { font_size: size, ..TextLayoutOptions::default() };
            let object = instantiate(TextLayoutObject {
                base: FerroObject::construct(),
                settings: RefCell::new(Settings { text, typeface, options, layout: None }),
            });
            handles::insert(object.upcast())
        })();
        made.unwrap_or_else(|error| {
            error.record();
            0
        })
    })
}

/// Sets the maximum width and height of a layout (`0` or infinity: none): wrapping breaks lines at
/// the width, and lines below the height are left out. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_text_layout_set_max_size(layout: FerroHandle, width: f64, height: f64) -> FerroStatus {
    status(|| {
        if width.is_nan() || height.is_nan() || width < 0.0 || height < 0.0 {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "a maximum size is not negative"));
        }
        let none = |value: f64| if value == 0.0 { f64::INFINITY } else { value };
        layout_of(layout)?.change(|options| {
            options.max_width = none(width);
            options.max_height = none(height);
        });
        Ok(())
    })
}

/// Sets how a layout wraps (`FERRO_TEXT_WRAP_NONE`, `FERRO_TEXT_WRAP`, `FERRO_TEXT_WRAP_OVERFLOW`).
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_text_layout_set_wrapping(layout: FerroHandle, wrapping: i32) -> FerroStatus {
    status(|| {
        let wrapping = match wrapping {
            FERRO_TEXT_WRAP_NONE => TextWrapping::NoWrap,
            FERRO_TEXT_WRAP => TextWrapping::Wrap,
            FERRO_TEXT_WRAP_OVERFLOW => TextWrapping::WrapWithOverflow,
            _ => return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{wrapping} is not a wrapping"))),
        };
        layout_of(layout)?.change(|options| options.text_wrapping = wrapping);
        Ok(())
    })
}

/// Sets how a layout trims what does not fit (`FERRO_TEXT_TRIM_*`). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_text_layout_set_trimming(layout: FerroHandle, trimming: i32) -> FerroStatus {
    status(|| {
        let trimming = match trimming {
            FERRO_TEXT_TRIM_NONE => None,
            FERRO_TEXT_TRIM_CHARACTER => Some(<dyn TextTrimming>::character_ellipsis()),
            FERRO_TEXT_TRIM_WORD => Some(<dyn TextTrimming>::word_ellipsis()),
            _ => return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{trimming} is not a trimming"))),
        };
        layout_of(layout)?.change(|options| options.text_trimming = trimming);
        Ok(())
    })
}

/// Sets how the lines of a layout are aligned (`FERRO_TEXT_ALIGN_*`). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_text_layout_set_alignment(layout: FerroHandle, alignment: i32) -> FerroStatus {
    status(|| {
        let alignment = match alignment {
            FERRO_TEXT_ALIGN_LEFT => TextAlignment::Left,
            FERRO_TEXT_ALIGN_CENTER => TextAlignment::Center,
            FERRO_TEXT_ALIGN_RIGHT => TextAlignment::Right,
            FERRO_TEXT_ALIGN_JUSTIFY => TextAlignment::Justify,
            _ => return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{alignment} is not an alignment"))),
        };
        layout_of(layout)?.change(|options| options.text_alignment = alignment);
        Ok(())
    })
}

/// Sets the height of every line of a layout (`0`: the height of the font), and the most lines it
/// has (`0`: no limit). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_text_layout_set_lines(layout: FerroHandle, line_height: f64, max_lines: i32) -> FerroStatus {
    status(|| {
        if line_height.is_nan() || line_height < 0.0 || max_lines < 0 {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "a line height and a line count are not negative"));
        }
        layout_of(layout)?.change(|options| {
            options.line_height = if line_height == 0.0 { f64::NAN } else { line_height };
            options.max_lines = max_lines;
        });
        Ok(())
    })
}

/// Sets the brush a layout is drawn with (a brush ID of the drawing calls: `ferro_draw_brush`, a
/// gradient). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_text_layout_set_brush(layout: FerroHandle, brush: i64) -> FerroStatus {
    status(|| {
        let layout = layout_of(layout)?;
        let (brush, _): (Rc<dyn IBrush>, _) = foreign::brush_of(brush)?;
        layout.change(|options| options.foreground = Some(brush));
        Ok(())
    })
}

fn out<T>(pointer: *mut T) -> Result<*mut T> {
    if pointer.is_null() {
        return Err(Error::new(FERRO_NULL_POINTER, "the result pointer is NULL"));
    }
    Ok(pointer)
}

/// Writes the size and the line count of a layout into `metrics`. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_text_layout_metrics(layout: FerroHandle, metrics: *mut FerroTextMetrics) -> FerroStatus {
    status(|| {
        let metrics = out(metrics)?;
        let text = layout_of(layout)?.layout();
        let measured = FerroTextMetrics {
            width: text.width(),
            height: text.height(),
            width_with_whitespace: text.width_including_trailing_whitespace(),
            baseline: text.baseline(),
            extent: text.extent(),
            line_count: text.text_lines().len() as i32,
            truncated: i32::from(text.is_truncated_by_height() || text.is_truncated_by_max_lines()),
        };
        // SAFETY: checked for NULL; the caller passes a pointer to a `FerroTextMetrics`.
        unsafe { metrics.write(measured) };
        Ok(())
    })
}

/// The width of a layout (without trailing white space), for a language that cannot pass a
/// pointer; NaN on a failure (recorded). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_text_layout_width(layout: FerroHandle) -> f64 {
    layout_of(layout).map(|layout| layout.layout().width()).unwrap_or_else(|error| {
        error.record();
        f64::NAN
    })
}

/// The height of a layout, for a language that cannot pass a pointer; NaN on a failure (recorded).
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_text_layout_height(layout: FerroHandle) -> f64 {
    layout_of(layout).map(|layout| layout.layout().height()).unwrap_or_else(|error| {
        error.record();
        f64::NAN
    })
}

/// Writes the line `index` of a layout into `line`: its text (byte offsets) and its box.
/// [`FERRO_INVALID_ARGUMENT`] for an index past the last line. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_text_layout_line(layout: FerroHandle, index: i64, line: *mut FerroTextLine) -> FerroStatus {
    status(|| {
        let line = out(line)?;
        let object = layout_of(layout)?;
        let text = object.layout();
        let lines = text.text_lines();
        let index = usize::try_from(index)
            .ok()
            .filter(|&index| index < lines.len())
            .ok_or_else(|| Error::new(FERRO_INVALID_ARGUMENT, format!("{index} is not the index of a line")))?;
        let text_line = &lines[index];
        let origin = text.line_origin(index);
        let source = object.text();
        let first = text_line.first_text_source_index();
        let start = to_utf8(&source, first);
        let end = to_utf8(&source, first + text_line.length());
        let described = FerroTextLine {
            start,
            length: end - start,
            x: origin.x + text_line.start(),
            y: origin.y,
            width: text_line.width_including_trailing_whitespace(),
            height: text_line.height(),
            baseline: text_line.baseline(),
        };
        // SAFETY: checked for NULL; the caller passes a pointer to a `FerroTextLine`.
        unsafe { line.write(described) };
        Ok(())
    })
}

/// The text position (a byte offset) of the caret nearest to the point `x`, `y` of a layout, or a
/// negative status. `flags`, when not `NULL`, gets [`FERRO_HIT_INSIDE`] when the point is on the
/// text and [`FERRO_HIT_TRAILING`] when it is on the trailing half of a character. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_text_layout_hit_test(layout: FerroHandle, x: f64, y: f64, flags: *mut i32) -> i64 {
    status_or_value(|| {
        let object = layout_of(layout)?;
        let result = object.layout().hit_test_point(Point::new(x, y));
        let hit = result.character_hit();
        let position = hit.first_character_index() + hit.trailing_length();
        if !flags.is_null() {
            let mut found = 0;
            if result.is_inside() {
                found |= FERRO_HIT_INSIDE;
            }
            // The caret after the character: the hit is on its trailing half.
            if hit.trailing_length() > 0 {
                found |= FERRO_HIT_TRAILING;
            }
            // SAFETY: checked for NULL; the caller passes a pointer to an `int32_t`.
            unsafe { flags.write(found) };
        }
        let offset = to_utf8(&object.text(), position);
        Ok(offset)
    })
}

/// Writes the box of the caret before the text position `offset` (a byte offset; negative: the end)
/// of a layout into `rect`: its left edge, the top and the height of its line, and the width of the
/// character after it. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_text_layout_caret_rect(layout: FerroHandle, offset: i64, rect: *mut FerroRect) -> FerroStatus {
    status(|| {
        let rect = out(rect)?;
        let object = layout_of(layout)?;
        let position = to_utf16(&object.text(), offset)?;
        let found = object.layout().hit_test_text_position(position);
        // SAFETY: checked for NULL; the caller passes a pointer to a `FerroRect`.
        unsafe { rect.write(found.into()) };
        Ok(())
    })
}

/// The boxes of the text from `start` for `length` bytes of a layout (one per line or bidirectional
/// run it covers): their number, of which the first `capacity` are written into `rects` (`NULL`
/// with a capacity of `0` asks for the number), or a negative status. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_text_layout_range_rects(
    layout: FerroHandle,
    start: i64,
    length: i64,
    rects: *mut FerroRect,
    capacity: i64,
) -> i64 {
    status_or_value(|| {
        if capacity < 0 || (capacity > 0 && rects.is_null()) || length < 0 {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "a range and a capacity are not negative"));
        }
        let object = layout_of(layout)?;
        let (first, last) = {
            let text = object.text();
            (to_utf16(&text, start)?, to_utf16(&text, start.saturating_add(length))?)
        };
        let found = object.layout().hit_test_text_range(first, last - first);
        for (index, rect) in found.iter().take(capacity as usize).enumerate() {
            // SAFETY: `rects` has `capacity` elements.
            unsafe { rects.add(index).write((*rect).into()) };
        }
        Ok(found.len() as i64)
    })
}

/// Measures `text` (UTF-8, `length` bytes, negative for NUL-terminated) on one line in the default
/// typeface at `size`: its width and height into `width` and `height`. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_text_measure(
    text: *const c_char,
    length: i64,
    size: f64,
    width: *mut f64,
    height: *mut f64,
) -> FerroStatus {
    status(|| {
        let (width, height) = (out(width)?, out(height)?);
        // SAFETY: the caller passes a string as `ferro_set_str` documents.
        let text = unsafe { crate::strings::borrowed(text, length) }?;
        let size = check_size(size)?;
        check_fonts()?;
        let options = TextLayoutOptions { font_size: size, ..TextLayoutOptions::default() };
        let layout = TextLayout::new(text, Typeface::default_typeface(), options);
        // SAFETY: checked for NULL; the caller passes pointers to `double`s.
        unsafe {
            width.write(layout.width_including_trailing_whitespace());
            height.write(layout.height());
        }
        Ok(())
    })
}

/// Draws a layout with its top left at `x`, `y`, with its brush ([`ferro_text_layout_set_brush`];
/// black without one). Text is drawn by the renderer of the platform as a `TextBlock` draws it, on
/// the GPU. UI thread only, in a render callback.
#[no_mangle]
pub extern "C" fn ferro_draw_text_layout(context: i64, layout: FerroHandle, x: f64, y: f64) -> FerroStatus {
    status(|| {
        let text = layout_of(layout)?.layout();
        let code = foreign::draw(context, 0, 0, |target, _, _, _| text.draw(target, Point::new(x, y)));
        if code < 0 {
            return Err(Error::new(code, crate::error::last_message()));
        }
        Ok(())
    })
}

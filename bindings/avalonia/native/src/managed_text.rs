//! The text of .NET: FerroUI formats, measures, hit tests and draws it. .NET describes runs of characters
//! with their styles, and holds the numbers of what is made of them.

use crate::custom_draw::with_context;
use ferroui_capi_base::opaque;
use crate::managed_media::{brush_of, guarded, slice, FerroPaint};
use ferroui_base::media::text_formatting::{
    DrawableTextRun, GenericTextParagraphProperties, GenericTextRunProperties, GlyphInfo, ITextDrawingSink, ITextSource,
    InterWordJustification, TextCharacters, TextEndOfLine, TextEndOfParagraph, TextFormatter, TextLayout, TextLine, TextParagraphProperties,
    TextRun, TextRunProperties,
};
use ferroui_base::media::{
    BaselineAlignment, CharacterHit, FlowDirection, FontFamily, FontFeatureCollection, FontManager, FontStretch, FontStyle, FontWeight,
    FormattedText, Geometry, GlyphInfoList, GlyphRun, GlyphTypeface, IBrush, TextAlignment, TextDecoration, TextDecorationCollection,
    TextTrimming, TextWrapping, Typeface,
};
use ferroui_base::utilities::{Locale, ReadOnlyMemory};
use ferroui_base::{Point, Rect, Ref, Size, Vector};
use ferroui_capi::{handle_of, object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_VALUE, FERRO_OK};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::rc::Rc;

/// The look of characters. Texts are UTF-16.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FerroTextStyle {
    pub family: *const u16,
    pub culture: *const u16,
    pub features: *const u16,
    pub decorations: *const FerroHandle,
    pub family_length: i32,
    pub culture_length: i32,
    pub features_length: i32,
    pub decoration_count: i32,
    pub style: i32,
    pub weight: i32,
    pub stretch: i32,
    pub alignment: i32,
    pub size: f64,
    pub foreground: FerroPaint,
    pub background: FerroPaint,
}

/// Characters with one look (`kind` 0), the end of a line (1) or of a paragraph (2), or something .NET draws among the
/// characters (3), which has a size and a baseline.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FerroTextRun {
    pub kind: i32,
    pub length: i32,
    pub style: i32,
    pub number: i32,
    pub width: f64,
    pub height: f64,
    pub baseline: f64,
}

/// A text to format.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FerroText {
    pub characters: *const u16,
    pub runs: *const FerroTextRun,
    pub styles: *const FerroTextStyle,
    pub ellipsis: *const u16,
    pub length: i32,
    pub run_count: i32,
    pub style_count: i32,
    pub ellipsis_length: i32,
    /// The index of the first character.
    pub first: i32,
    /// The style of the paragraph.
    pub style: i32,
    pub flow: i32,
    pub alignment: i32,
    pub wrapping: i32,
    pub is_first_line: i32,
    pub is_collapsible: i32,
    pub trimming: i32,
    pub trimming_prefix: i32,
    pub max_lines: i32,
    pub line_height: f64,
    pub indent: f64,
    pub letter_spacing: f64,
    pub line_spacing: f64,
    pub max_width: f64,
    pub max_height: f64,
}

/// A character and where it is.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FerroTextHit {
    pub index: i32,
    pub trailing: i32,
    pub position: i32,
    pub is_inside: i32,
    pub is_trailing: i32,
    pub flow: i32,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

ferroui_base::ferro_thread_local! {
    /// The runs .NET draws itself that the last text drawn has: the number of each and its place.
    static PLACES: RefCell<Vec<[f64; 3]>> = const { RefCell::new(Vec::new()) };
}

/// The line of a handle .NET owns.
fn line_of(line: FerroHandle) -> Option<Rc<dyn TextLine>> {
    opaque::get_rc_dyn(line).ok()
}

/// Draws what .NET owns the handle of: a line, a run of glyphs with a brush, a layout of lines or a formatted text.
fn draw_text(text: FerroHandle, context: &mut DrawingContext, origin: Point, brush: Option<&Rc<dyn IBrush>>) -> bool {
    if let Some(line) = line_of(text) {
        line.draw(context, origin);
        return true;
    }
    if let Ok(run) = opaque::get_rc::<GlyphRun>(text) {
        context.draw_glyph_run(brush, &run);
        return true;
    }
    opaque::with::<TextLayout, _>(text, |text| Ok(text.draw(context, origin))).is_ok()
        || opaque::with::<FormattedText, _>(text, |text| Ok(text.draw(context, origin))).is_ok()
}

// ---- what .NET describes ------------------------------------------------------------------------

/// # Safety
/// `text` has `length` units, or is null.
unsafe fn string_of(text: *const u16, length: i32) -> String {
    // SAFETY: as the caller says.
    String::from_utf16_lossy(unsafe { slice(text, i64::from(length)) })
}

fn stretch_of(number: i32) -> FontStretch {
    match number {
        1 => FontStretch::UltraCondensed,
        2 => FontStretch::ExtraCondensed,
        3 => FontStretch::Condensed,
        4 => FontStretch::SemiCondensed,
        6 => FontStretch::SemiExpanded,
        7 => FontStretch::Expanded,
        8 => FontStretch::ExtraExpanded,
        9 => FontStretch::UltraExpanded,
        _ => FontStretch::Normal,
    }
}

fn font_style_of(number: i32) -> FontStyle {
    match number {
        1 => FontStyle::Italic,
        2 => FontStyle::Oblique,
        _ => FontStyle::Normal,
    }
}

impl FerroTextStyle {
    /// # Safety
    /// The pointers have what their lengths say.
    unsafe fn typeface(&self) -> Typeface {
        // SAFETY: as the caller says.
        let family = unsafe { string_of(self.family, self.family_length) };
        let family = if family.is_empty() { FontFamily::default() } else { FontFamily::new(&family) };
        Typeface::with_style(family, font_style_of(self.style), FontWeight(self.weight.max(1)), stretch_of(self.stretch))
    }

    /// # Safety
    /// As [`Self::typeface`].
    unsafe fn decorations(&self) -> Option<TextDecorationCollection> {
        // SAFETY: as the caller says.
        let items = unsafe { slice(self.decorations, i64::from(self.decoration_count)) };
        (!items.is_empty()).then(|| {
            TextDecorationCollection::from_items(items.iter().filter_map(|item| object_of(*item)?.cast::<TextDecoration>()))
        })
    }

    /// # Safety
    /// As [`Self::typeface`].
    unsafe fn culture(&self) -> Option<Locale> {
        // SAFETY: as the caller says.
        unsafe { string_of(self.culture, self.culture_length) }.parse().ok()
    }

    /// # Safety
    /// As [`Self::typeface`].
    unsafe fn features(&self) -> Option<FontFeatureCollection> {
        // SAFETY: as the caller says.
        let text = unsafe { string_of(self.features, self.features_length) };
        if text.is_empty() { None } else { FontFeatureCollection::parse(&text).ok() }
    }

    /// # Safety
    /// As [`Self::typeface`].
    unsafe fn properties(&self) -> Rc<dyn TextRunProperties> {
        let alignment = match self.alignment {
            0 => BaselineAlignment::Top,
            1 => BaselineAlignment::Center,
            2 => BaselineAlignment::Bottom,
            4 => BaselineAlignment::TextTop,
            5 => BaselineAlignment::TextBottom,
            6 => BaselineAlignment::Subscript,
            7 => BaselineAlignment::Superscript,
            _ => BaselineAlignment::Baseline,
        };
        // SAFETY: as the caller says.
        unsafe {
            Rc::new(GenericTextRunProperties::with_all(
                self.typeface(),
                self.size,
                self.decorations(),
                brush_of(&self.foreground),
                brush_of(&self.background),
                alignment,
                self.culture(),
                self.features(),
            ))
        }
    }
}

/// A run .NET draws: it takes the place, and tells where it is when the line is drawn.
struct ManagedRun {
    number: i32,
    length: i32,
    size: Size,
    baseline: f64,
    properties: Rc<dyn TextRunProperties>,
}

impl TextRun for ManagedRun {
    fn length(&self) -> i32 {
        self.length
    }

    fn properties(&self) -> Option<&Rc<dyn TextRunProperties>> {
        Some(&self.properties)
    }

    fn as_drawable(&self) -> Option<&dyn DrawableTextRun> {
        Some(self)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn into_any_rc(self: Rc<Self>) -> Rc<dyn Any> {
        self
    }
}

impl DrawableTextRun for ManagedRun {
    fn size(&self) -> Size {
        self.size
    }

    fn baseline(&self) -> f64 {
        self.baseline
    }

    fn draw(&self, _: &mut dyn ITextDrawingSink, origin: Point) {
        PLACES.with(|places| places.borrow_mut().push([f64::from(self.number), origin.x, origin.y]));
    }
}

/// The runs of .NET, read by the index of a character.
struct ManagedSource {
    first: i32,
    runs: Vec<(i32, SourceRun)>,
}

enum SourceRun {
    Characters(ReadOnlyMemory<u16>, Rc<dyn TextRunProperties>),
    Whole(Rc<dyn TextRun>),
}

impl ITextSource for ManagedSource {
    fn get_text_run(&self, index: i32) -> Option<Rc<dyn TextRun>> {
        let index = index - self.first;
        let at = self.runs.partition_point(|(start, _)| *start <= index).checked_sub(1)?;
        let (start, run) = &self.runs[at];
        match run {
            SourceRun::Characters(text, properties) => {
                let skipped = (index - start) as usize;
                (skipped < text.len()).then(|| Rc::new(TextCharacters::new(text.slice(skipped, text.len() - skipped), properties.clone())) as Rc<dyn TextRun>)
            }
            SourceRun::Whole(run) => (index < start + run.length()).then(|| run.clone()),
        }
    }
}

/// What a text of .NET says.
struct Described {
    styles: Vec<Rc<dyn TextRunProperties>>,
    source: Rc<ManagedSource>,
    paragraph: Rc<dyn TextParagraphProperties>,
    trimming: Option<Rc<dyn TextTrimming>>,
}

fn alignment_of(number: i32) -> TextAlignment {
    match number {
        1 => TextAlignment::Center,
        2 => TextAlignment::Right,
        3 => TextAlignment::Start,
        4 => TextAlignment::End,
        5 => TextAlignment::DetectFromContent,
        6 => TextAlignment::Justify,
        _ => TextAlignment::Left,
    }
}

fn flow_of(number: i32) -> FlowDirection {
    if number == 1 { FlowDirection::RightToLeft } else { FlowDirection::LeftToRight }
}

pub(crate) fn trimming_of(number: i32) -> Option<Rc<dyn TextTrimming>> {
    Some(match number {
        1 => <dyn TextTrimming>::character_ellipsis(),
        2 => <dyn TextTrimming>::word_ellipsis(),
        3 => <dyn TextTrimming>::prefix_character_ellipsis(),
        4 => <dyn TextTrimming>::leading_character_ellipsis(),
        5 => <dyn TextTrimming>::path_segment_ellipsis(),
        _ => return None,
    })
}

/// # Safety
/// The pointers of the text have what their lengths say.
unsafe fn describe(text: &FerroText) -> Option<Described> {
    // SAFETY: as the caller says.
    let (characters, runs, styles) = unsafe {
        (
            slice(text.characters, i64::from(text.length)),
            slice(text.runs, i64::from(text.run_count)),
            slice(text.styles, i64::from(text.style_count)),
        )
    };
    // SAFETY: as the caller says.
    let styles: Vec<_> = styles.iter().map(|style| unsafe { style.properties() }).collect();
    let style = |at: i32| usize::try_from(at).ok().and_then(|at| styles.get(at)).or(styles.first()).cloned();
    let all = ReadOnlyMemory::from(characters.to_vec());
    let (mut start, mut taken) = (0_i32, 0_usize);
    let mut described = Vec::with_capacity(runs.len());
    for run in runs {
        let known = match run.kind {
            0 => {
                let end = (taken + run.length.max(0) as usize).min(all.len());
                let part = all.slice(taken, end - taken);
                taken = end;
                SourceRun::Characters(part, style(run.style)?)
            }
            1 => SourceRun::Whole(Rc::new(TextEndOfLine::with_length(run.length))),
            2 => SourceRun::Whole(Rc::new(TextEndOfParagraph::with_length(run.length))),
            _ => SourceRun::Whole(Rc::new(ManagedRun {
                number: run.number,
                length: run.length,
                size: Size::new(run.width, run.height),
                baseline: run.baseline,
                properties: style(run.style)?,
            })),
        };
        described.push((start, known));
        start += run.length;
    }
    let wrapping = match text.wrapping {
        1 => TextWrapping::Wrap,
        2 => TextWrapping::WrapWithOverflow,
        _ => TextWrapping::NoWrap,
    };
    let paragraph = GenericTextParagraphProperties::with_all(
        flow_of(text.flow),
        alignment_of(text.alignment),
        text.is_first_line != 0,
        text.is_collapsible != 0,
        style(text.style)?,
        wrapping,
        text.line_height,
        text.indent,
        text.letter_spacing,
    );
    paragraph.set_line_spacing(text.line_spacing);
    Some(Described {
        styles,
        source: Rc::new(ManagedSource { first: text.first, runs: described }),
        paragraph: Rc::new(paragraph),
        trimming: trimming_of(text.trimming),
    })
}

/// Makes a line (`kind` 0) or a layout of lines (1) of a description: the handle the caller owns, or `0`. UI
/// thread only.
///
/// # Safety
/// `text` is a description whose pointers have what their lengths say.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_text_create(kind: i32, text: *const FerroText) -> FerroHandle {
    // SAFETY: as the caller says.
    let Some(text) = (unsafe { text.as_ref() }) else {
        return 0;
    };
    guarded(0, || {
        // SAFETY: as the caller says.
        let Some(described) = (unsafe { describe(text) }) else {
            return 0;
        };
        if kind == 0 {
            return <dyn TextFormatter>::current()
                .format_line(&*described.source, text.first, text.max_width, &described.paragraph, None)
                .map_or(0, opaque::insert_rc_dyn::<dyn TextLine>);
        }
        opaque::insert(TextLayout::from_text_source(
            described.source,
            described.paragraph,
            described.trimming,
            text.max_width,
            text.max_height,
            text.max_lines,
            None,
        ))
    })
}

// ---- measures -----------------------------------------------------------------------------------

fn placed(rect: Rect) -> FerroTextHit {
    FerroTextHit { x: rect.x, y: rect.y, width: rect.width, height: rect.height, ..Default::default() }
}

/// Gives `write` the rectangles of a range of characters, as `FerroTextHit`s: in a line one for each direction, with those
/// of its runs after it (`is_inside` 1). UI thread only.
///
/// # Safety
/// `write` takes `state`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_text_bounds(
    text: FerroHandle,
    start: i32,
    length: i32,
    write: unsafe extern "C" fn(*mut c_void, *const u8, i64),
    state: *mut c_void,
) -> FerroStatus {
    let Some(line) = line_of(text) else {
        return FERRO_BAD_HANDLE;
    };
    let found: Option<Vec<FerroTextHit>> = guarded(None, || {
        let mut all = Vec::new();
        for bounds in line.get_text_bounds(start, length) {
            let flow = i32::from(bounds.flow_direction() == FlowDirection::RightToLeft);
            all.push(FerroTextHit { flow, ..placed(bounds.rectangle()) });
            all.extend(bounds.text_run_bounds().iter().map(|run| FerroTextHit {
                index: run.text_source_character_index(),
                trailing: run.length(),
                is_inside: 1,
                ..placed(run.rectangle())
            }));
        }
        Some(all)
    });
    let Some(found) = found else {
        return FERRO_INVALID_VALUE;
    };
    // SAFETY: as the caller says; the rectangles live through the call.
    unsafe { write(state, found.as_ptr().cast(), std::mem::size_of_val(found.as_slice()) as i64) };
    FERRO_OK
}

/// Gives `write` the runs of a line as `FerroTextRun`s: the `number` of one .NET draws, else `-1`. UI thread only.
///
/// # Safety
/// `write` takes `state`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_text_runs(text: FerroHandle, write: unsafe extern "C" fn(*mut c_void, *const u8, i64), state: *mut c_void) -> FerroStatus {
    let Some(line) = line_of(text) else {
        return FERRO_BAD_HANDLE;
    };
    let runs: Vec<FerroTextRun> = line
        .text_runs()
        .iter()
        .map(|run| {
            let (size, baseline) = run.as_drawable().map_or((Size::default(), 0.0), |run| (run.size(), run.baseline()));
            let number = run.as_any().downcast_ref::<ManagedRun>().map_or(-1, |run| run.number);
            let kind = if number >= 0 {
                3
            } else if run.as_text_end_of_line().is_some() {
                1
            } else {
                0
            };
            FerroTextRun { kind, length: run.length(), style: 0, number, width: size.width, height: size.height, baseline }
        })
        .collect();
    // SAFETY: as the caller says; the runs live through the call.
    unsafe { write(state, runs.as_ptr().cast(), std::mem::size_of_val(runs.as_slice()) as i64) };
    FERRO_OK
}

/// A line cut to a width with the trimming of a description: its number, or that of the line where it fits. UI thread
/// only.
///
/// # Safety
/// As `ferro_avalonia_text_create`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_text_collapse(text: FerroHandle, how: *const FerroText) -> FerroHandle {
    // SAFETY: as the caller says.
    let (Some(line), Some(how)) = (line_of(text), unsafe { how.as_ref() }) else {
        return 0;
    };
    guarded(0, || {
        // SAFETY: as the caller says.
        let Some(described) = (unsafe { describe(how) }) else {
            return 0;
        };
        let (Some(trimming), Some(style)) = (described.trimming, described.styles.first()) else {
            return 0;
        };
        let properties = trimming.create_collapsing_properties(
            &ferroui_base::media::TextCollapsingCreateInfo::new(how.max_width, style.clone(), flow_of(how.flow)),
        );
        opaque::insert_rc_dyn::<dyn TextLine>(line.clone().collapse(&[Some(properties)]))
    })
}

/// Widens the spaces of a line to a width. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_text_justify(text: FerroHandle, width: f64) -> FerroStatus {
    let Some(line) = line_of(text) else {
        return FERRO_BAD_HANDLE;
    };
    guarded(FERRO_INVALID_VALUE, || {
        line.justify(&InterWordJustification::new(width));
        FERRO_OK
    })
}

// ---- drawing ------------------------------------------------------------------------------------

/// Draws a text at a point; a glyph run with a brush. Returns how many runs .NET has to draw itself
/// (`ferro_avalonia_text_places`), or a negative status. UI thread only.
///
/// # Safety
/// `foreground` is a brush or null.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_text_draw(token: i64, text: FerroHandle, x: f64, y: f64, foreground: *const FerroPaint) -> i32 {
    PLACES.with(|places| places.borrow_mut().clear());
    let mut is_known = false;
    let status = guarded(FERRO_INVALID_VALUE, || {
        // SAFETY: as the caller says.
        let brush: Option<Rc<dyn IBrush>> = unsafe { brush_of(foreground) };
        with_context(token, |context| is_known = draw_text(text, context, Point::new(x, y), brush.as_ref()))
    });
    match status {
        0.. if is_known => PLACES.with(|places| places.borrow().len() as i32),
        0.. => FERRO_BAD_HANDLE,
        _ => status,
    }
}

/// Writes the runs the last text drawn has that .NET draws: the number of each, and its place. UI thread only.
///
/// # Safety
/// `places` has three values for each of `count` runs.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_text_places(places: *mut f64, count: i32) {
    if places.is_null() || count <= 0 {
        return;
    }
    // SAFETY: as the caller says.
    let out = unsafe { std::slice::from_raw_parts_mut(places, count as usize * 3) };
    PLACES.with(|known| {
        for (out, place) in out.chunks_exact_mut(3).zip(known.borrow().iter()) {
            out.copy_from_slice(place);
        }
    });
}

// ---- typefaces and glyphs -----------------------------------------------------------------------


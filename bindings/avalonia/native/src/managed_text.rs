//! The text of .NET: FerroUI formats, measures, hit tests and draws it. .NET describes runs of characters
//! with their styles, and owns the handles of what is made of them.

use crate::custom_draw::with_context;
use ferroui_capi_base::{opaque, FerroSlice};
use crate::managed_media::{brush_of, give, guarded, slice, FerroPaint};
use ferroui_base::media::text_formatting::{
    DrawableTextRun, FormattedTextSource, GenericTextParagraphProperties, GenericTextRunProperties, ITextDrawingSink, ITextSource,
    InterWordJustification, TextCharacters, TextEndOfLine, TextEndOfParagraph, TextFormatter, TextLayout, TextLine,
    TextParagraphProperties, TextRun, TextRunProperties,
};
use ferroui_base::media::{
    DrawingContext, BaselineAlignment, FlowDirection, FontFamily, FontFeatureCollection, FontStretch, FontStyle, FontWeight,
    TextAlignment, TextCollapsingCreateInfo, TextDecoration, TextDecorationCollection, TextTrimming, TextWrapping,
    Typeface,
};
use ferroui_base::utilities::{Locale, ReadOnlyMemory, ValueSpan};
use ferroui_base::{Point, Rect, Size};
use ferroui_capi::{object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_VALUE, FERRO_OK};
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

/// The look of characters. Its texts and its decorations are parts of the lists of the text ([`Lists`]): where each begins, and its length.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FerroTextStyle {
    /// The family, `0` for the one of the application.
    pub family: FerroHandle,
    pub culture: i32,
    pub culture_length: i32,
    pub features: i32,
    pub features_length: i32,
    pub decorations: i32,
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

/// A text to format, beside its [`Lists`].
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FerroText {
    /// The index of the first character.
    pub first: i32,
    /// The style of the paragraph.
    pub style: i32,
    pub flow: i32,
    pub alignment: i32,
    pub wrapping: i32,
    pub is_first_line: i32,
    pub is_collapsible: i32,
    /// The number of a trimming (`trimming_of`), of the line that is shortened where there is one.
    pub trimming: i32,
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

/// Draws what .NET owns the handle of: a line or a layout of lines.
pub(crate) fn draw_text(text: FerroHandle, context: &mut DrawingContext, origin: Point) -> bool {
    match line_of(text) {
        Some(line) => {
            line.draw(context, origin);
            true
        }
        None => opaque::with::<TextLayout, _>(text, |text| Ok(text.draw(context, origin))).is_ok(),
    }
}

// ---- what .NET describes ------------------------------------------------------------------------

/// The part of a list a style names.
fn part<T>(all: &[T], start: i32, length: i32) -> &[T] {
    all.get(start.max(0) as usize..).and_then(|rest| rest.get(..length.max(0) as usize)).unwrap_or_default()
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
    fn typeface(&self) -> Typeface {
        let family = opaque::clone_value::<FontFamily>(self.family).unwrap_or_default();
        Typeface::with_style(family, font_style_of(self.style), FontWeight(self.weight.max(1)), stretch_of(self.stretch))
    }

    fn decorations(&self, all: &[FerroHandle]) -> Option<TextDecorationCollection> {
        let items = part(all, self.decorations, self.decoration_count);
        (!items.is_empty()).then(|| {
            TextDecorationCollection::from_items(items.iter().filter_map(|item| object_of(*item)?.cast::<TextDecoration>()))
        })
    }

    fn culture(&self, texts: &[u16]) -> Option<Locale> {
        String::from_utf16_lossy(part(texts, self.culture, self.culture_length)).parse().ok()
    }

    fn features(&self, texts: &[u16]) -> Option<FontFeatureCollection> {
        let text = String::from_utf16_lossy(part(texts, self.features, self.features_length));
        if text.is_empty() { None } else { FontFeatureCollection::parse(&text).ok() }
    }

    fn properties(&self, texts: &[u16], decorations: &[FerroHandle]) -> Rc<dyn TextRunProperties> {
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
        // SAFETY: the brushes are a part of the style.
        let (foreground, background) = unsafe { (brush_of(&self.foreground), brush_of(&self.background)) };
        Rc::new(GenericTextRunProperties::with_all(
            self.typeface(),
            self.size,
            self.decorations(decorations),
            foreground,
            background,
            alignment,
            self.culture(texts),
            self.features(texts),
        ))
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

/// The lists of a text.
struct Lists<'a> {
    characters: &'a [u16],
    runs: &'a [FerroTextRun],
    styles: &'a [FerroTextStyle],
    /// The cultures and the features of the styles.
    texts: &'a [u16],
    /// The decorations of the styles.
    decorations: &'a [FerroHandle],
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

fn describe(text: &FerroText, lists: Lists) -> Option<Described> {
    let Lists { characters, runs, styles, texts, decorations } = lists;
    let styles: Vec<_> = styles.iter().map(|style| style.properties(texts, decorations)).collect();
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

/// Makes a line of a text, or a layout of lines with `is_layout`; for a line `shortened`, that line cut to the width of the text with its
/// trimming. The text is its characters, their runs and the looks of those, whose cultures and features are in `texts` and whose decorations
/// in `decorations`. The handle the caller owns, or `0`. UI thread only.
///
/// # Safety
/// Each list has the items its number says.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn ferro_avalonia_text_create(
    text: FerroText,
    is_layout: bool,
    shortened: FerroHandle,
    characters: *const u16,
    characters_count: i64,
    runs: *const FerroTextRun,
    runs_count: i64,
    styles: *const FerroTextStyle,
    styles_count: i64,
    texts: *const u16,
    texts_count: i64,
    decorations: *const FerroHandle,
    decorations_count: i64,
) -> FerroHandle {
    // SAFETY: the caller's, for each of them.
    let lists = unsafe {
        Lists {
            characters: slice(characters, characters_count),
            runs: slice(runs, runs_count),
            styles: slice(styles, styles_count),
            texts: slice(texts, texts_count),
            decorations: slice(decorations, decorations_count),
        }
    };
    guarded(0, || {
        let Some(described) = describe(&text, lists) else {
            return 0;
        };
        if shortened != 0 {
            return shorten(shortened, &text, described).unwrap_or(0);
        }
        if !is_layout {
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

/// The rectangles of a range of characters in a line, as `FerroTextHit`s: one for each direction, with those of its runs after it
/// (`is_inside` 1). The list is the caller's (`ferro_slice_release`). UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_text_bounds(text: FerroHandle, start: i32, length: i32, out: *mut FerroSlice) -> FerroStatus {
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
    // SAFETY: as the caller says.
    unsafe { give(found, out) }
}

/// A part of a text with the number of its look, `0` for that of the text.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FerroTextPart {
    pub start: i32,
    pub length: i32,
    pub look: i32,
}

/// The whole of a text in parts of one look each, for the looks an application gives ranges of it. They begin and end between characters as they
/// are read. The list is the caller's (`ferro_slice_release`). UI thread only.
///
/// # Safety
/// Each list has the items its number says, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_text_parts(
    text: *const u16,
    text_count: i64,
    looks: *const FerroTextPart,
    looks_count: i64,
    out: *mut FerroSlice,
) -> FerroStatus {
    // SAFETY: the caller's.
    let (text, looks) = unsafe { (slice(text, text_count), slice(looks, looks_count)) };
    let looks: Vec<_> = looks.iter().map(|part| ValueSpan::new(part.start, part.length, part.look)).collect();
    let parts: Vec<_> = FormattedTextSource::create_style_runs(text, &looks)
        .iter()
        .map(|run| FerroTextPart { start: run.start(), length: run.length(), look: *run.value() })
        .collect();
    // SAFETY: the caller's.
    unsafe { give(parts, out) }
}

/// The runs of a line as `FerroTextRun`s: the `number` of one .NET draws, else `-1`. The list is the caller's (`ferro_slice_release`). UI
/// thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_text_runs(text: FerroHandle, out: *mut FerroSlice) -> FerroStatus {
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
    // SAFETY: as the caller says.
    unsafe { give(runs, out) }
}

/// A line cut to the width of `how` with its trimming, and the line itself where it fits.
fn shorten(line: FerroHandle, how: &FerroText, described: Described) -> Option<FerroHandle> {
    let create = TextCollapsingCreateInfo::new(how.max_width, described.styles.first()?.clone(), flow_of(how.flow));
    let properties = described.trimming?.create_collapsing_properties(&create);
    Some(opaque::insert_rc_dyn::<dyn TextLine>(line_of(line)?.collapse(&[Some(properties)])))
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

/// Draws a line or a layout at a point. Returns how many runs .NET has to draw itself (`ferro_avalonia_text_places`), or a negative
/// status. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_text_draw(token: i64, text: FerroHandle, x: f64, y: f64) -> i32 {
    PLACES.with(|places| places.borrow_mut().clear());
    let mut is_known = false;
    let status = guarded(FERRO_INVALID_VALUE, || with_context(token, |context| is_known = draw_text(text, context, Point::new(x, y))));
    match status {
        0.. if is_known => PLACES.with(|places| places.borrow().len() as i32),
        0.. => FERRO_BAD_HANDLE,
        _ => status,
    }
}

/// The runs the last text drawn has that .NET draws: the number of each, and its place. The list is the caller's (`ferro_slice_release`).
/// UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_text_places(out: *mut FerroSlice) -> FerroStatus {
    // SAFETY: as the caller says.
    unsafe { give(PLACES.with(|places| places.take()), out) }
}

/// The texts that are formatted, with the other values .NET owns by an opaque handle.
pub(crate) fn alive() -> usize {
    opaque::live_values()
}

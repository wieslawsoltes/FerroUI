//! The text of .NET: FerroUI formats, measures, hit tests and draws it. .NET describes runs of characters
//! with their styles, and holds the numbers of what is made of them.

use crate::custom_draw::with_context;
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

/// What a text measures.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FerroTextMetrics {
    pub width: f64,
    pub width_with_whitespace: f64,
    pub height: f64,
    pub extent: f64,
    pub baseline: f64,
    pub overhang_leading: f64,
    pub overhang_trailing: f64,
    pub overhang_after: f64,
    pub start: f64,
    pub first: i32,
    pub length: i32,
    pub new_line_length: i32,
    pub trailing_whitespace_length: i32,
    pub has_collapsed: i32,
    pub has_overflowed: i32,
    pub line_count: i32,
    pub flow: i32,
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

/// A glyph of a run.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FerroGlyph {
    pub index: i32,
    pub cluster: i32,
    pub advance: f64,
    pub offset_x: f64,
    pub offset_y: f64,
}

/// The measures of a typeface, in units of its design.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FerroTypeface {
    pub em_height: i32,
    pub ascent: i32,
    pub descent: i32,
    pub line_gap: i32,
    pub underline_position: i32,
    pub underline_thickness: i32,
    pub strikethrough_position: i32,
    pub strikethrough_thickness: i32,
    pub is_fixed_pitch: i32,
    pub weight: i32,
    pub style: i32,
    pub stretch: i32,
    pub simulations: i32,
    pub glyph_count: i32,
}

#[derive(Clone)]
enum TextObject {
    Formatted(Rc<FormattedText>),
    Layout(Rc<TextLayout>),
    Line(Rc<dyn TextLine>),
    Glyphs(Rc<GlyphRun>),
    Typeface(Rc<GlyphTypeface>),
}

ferroui_base::ferro_thread_local! {
    static TEXTS: RefCell<HashMap<i64, TextObject>> = RefCell::new(HashMap::new());
    static NEXT: Cell<i64> = const { Cell::new(1) };
    /// The runs .NET draws itself that the last text drawn has: the number of each and its place.
    static PLACES: RefCell<Vec<[f64; 3]>> = const { RefCell::new(Vec::new()) };
}

fn keep(text: TextObject) -> i64 {
    let number = NEXT.with(|next| next.replace(next.get() + 1));
    TEXTS.with(|texts| texts.borrow_mut().insert(number, text));
    number
}

fn text_of(number: i64) -> Option<TextObject> {
    TEXTS.with(|texts| texts.borrow().get(&number).cloned())
}

/// Forgets what a number is of. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_text_release(text: i64) {
    let known = TEXTS.with(|texts| texts.borrow_mut().remove(&text));
    drop(known);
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

/// Makes a line (`kind` 0), a layout of lines (1) or a formatted text (2) of a description: its number, or `0`. UI
/// thread only.
///
/// # Safety
/// `text` is a description whose pointers have what their lengths say.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_text_create(kind: i32, text: *const FerroText) -> i64 {
    // SAFETY: as the caller says.
    let Some(text) = (unsafe { text.as_ref() }) else {
        return 0;
    };
    guarded(0, || {
        // SAFETY: as the caller says.
        let Some(described) = (unsafe { describe(text) }) else {
            return 0;
        };
        match kind {
            0 => <dyn TextFormatter>::current()
                .format_line(&*described.source, text.first, text.max_width, &described.paragraph, None)
                .map_or(0, |line| keep(TextObject::Line(line))),
            1 => keep(TextObject::Layout(Rc::new(TextLayout::from_text_source(
                described.source,
                described.paragraph,
                described.trimming,
                text.max_width,
                text.max_height,
                text.max_lines,
                None,
            )))),
            // SAFETY: as the caller says.
            _ => unsafe { formatted(text, &described) }.map_or(0, |text| keep(TextObject::Formatted(Rc::new(text)))),
        }
    })
}

/// # Safety
/// As [`describe`].
unsafe fn formatted(text: &FerroText, described: &Described) -> Option<FormattedText> {
    // SAFETY: as the caller says.
    let (characters, runs) = unsafe { (string_of(text.characters, text.length), slice(text.runs, i64::from(text.run_count))) };
    let style = described.styles.get(usize::try_from(text.style).ok()?)?;
    let made = FormattedText::new(
        &characters,
        style.culture_info().cloned().unwrap_or(Locale::UNKNOWN),
        flow_of(text.flow),
        style.typeface().clone(),
        style.font_rendering_em_size(),
        style.foreground_brush().cloned(),
    );
    let mut start = 0;
    for run in runs {
        let Some(own) = usize::try_from(run.style).ok().and_then(|at| described.styles.get(at)) else {
            continue;
        };
        let length = run.length;
        if length > 0 && !Rc::ptr_eq(own, style) {
            made.set_font_typeface_range(own.typeface().clone(), start, length);
            made.set_font_size_range(own.font_rendering_em_size(), start, length);
            made.set_foreground_brush_range(own.foreground_brush().cloned(), start, length);
            if let Some(culture) = own.culture_info() {
                made.set_culture_range(culture.clone(), start, length);
            }
        }
        if length > 0 {
            if let Some(decorations) = own.text_decorations() {
                made.set_text_decorations_range(decorations.clone(), start, length);
            }
            if own.font_features().is_some() {
                made.set_font_features_range(own.font_features().cloned(), start, length);
            }
        }
        start += length;
    }
    if text.alignment != 0 {
        made.set_text_alignment(alignment_of(text.alignment));
    }
    if text.line_height > 0.0 {
        made.set_line_height(text.line_height);
    }
    if text.max_width.is_finite() {
        made.set_max_text_width(text.max_width);
    }
    if text.max_height.is_finite() {
        made.set_max_text_height(text.max_height);
    }
    if text.max_lines > 0 {
        made.set_max_line_count(text.max_lines);
    }
    made.set_trimming(described.trimming.clone().unwrap_or_else(<dyn TextTrimming>::none));
    Some(made)
}

// ---- measures -----------------------------------------------------------------------------------

/// Writes what a text measures. UI thread only.
///
/// # Safety
/// `metrics` is writable.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_text_metrics(text: i64, metrics: *mut FerroTextMetrics) -> FerroStatus {
    let Some(known) = text_of(text) else {
        return FERRO_BAD_HANDLE;
    };
    let measured = guarded(None, || {
        Some(match known {
            TextObject::Formatted(text) => FerroTextMetrics {
                width: text.width(),
                width_with_whitespace: text.width_including_trailing_whitespace(),
                height: text.height(),
                extent: text.extent(),
                baseline: text.baseline(),
                overhang_leading: text.overhang_leading(),
                overhang_trailing: text.overhang_trailing(),
                overhang_after: text.overhang_after(),
                ..Default::default()
            },
            TextObject::Layout(text) => FerroTextMetrics {
                width: text.width(),
                width_with_whitespace: text.width_including_trailing_whitespace(),
                height: text.height(),
                extent: text.extent(),
                baseline: text.baseline(),
                overhang_leading: text.overhang_leading(),
                overhang_trailing: text.overhang_trailing(),
                overhang_after: text.overhang_after(),
                line_count: text.text_lines().len() as i32,
                ..Default::default()
            },
            TextObject::Line(line) => FerroTextMetrics {
                width: line.width(),
                width_with_whitespace: line.width_including_trailing_whitespace(),
                height: line.height(),
                extent: line.extent(),
                baseline: line.baseline(),
                overhang_leading: line.overhang_leading(),
                overhang_trailing: line.overhang_trailing(),
                overhang_after: line.overhang_after(),
                start: line.start(),
                first: line.first_text_source_index(),
                length: line.length(),
                new_line_length: line.new_line_length(),
                trailing_whitespace_length: line.trailing_whitespace_length(),
                has_collapsed: i32::from(line.has_collapsed()),
                has_overflowed: i32::from(line.has_overflowed()),
                line_count: 1,
                flow: line.text_line_break().map_or(0, |at| i32::from(at.flow_direction() == FlowDirection::RightToLeft)),
            },
            TextObject::Glyphs(run) => {
                let (metrics, bounds, ink) = (run.metrics(), run.bounds(), run.ink_bounds());
                FerroTextMetrics {
                    width: metrics.width,
                    width_with_whitespace: metrics.width_including_trailing_whitespace,
                    height: metrics.height,
                    baseline: metrics.baseline,
                    extent: ink.height,
                    start: bounds.x,
                    overhang_leading: ink.x,
                    overhang_after: ink.y,
                    overhang_trailing: ink.width,
                    trailing_whitespace_length: metrics.trailing_whitespace_length,
                    new_line_length: metrics.new_line_length,
                    first: metrics.first_cluster,
                    length: metrics.last_cluster,
                    ..Default::default()
                }
            }
            TextObject::Typeface(_) => return None,
        })
    });
    let Some(measured) = measured.filter(|_| !metrics.is_null()) else {
        return FERRO_INVALID_VALUE;
    };
    // SAFETY: as the caller says.
    unsafe { metrics.write(measured) };
    FERRO_OK
}

/// The number of a line of a layout, or `0`. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_text_line(text: i64, index: i32) -> i64 {
    match text_of(text) {
        Some(TextObject::Layout(text)) => {
            usize::try_from(index).ok().and_then(|at| text.text_lines().get(at)).map_or(0, |line| keep(TextObject::Line(line.clone())))
        }
        _ => 0,
    }
}

/// Finds a character and its place, what is asked by `what`: in a line or a glyph run the character at a distance (0), the
/// distance of a character (1), the next place of a caret (2), the one before (3), the one a backspace goes to (4); in a
/// layout the character at a point (5), the rectangle of a position (6) and the line of a character (7). UI thread only.
///
/// # Safety
/// `hit` is writable.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_text_hit(text: i64, what: i32, index: i32, trailing: i32, x: f64, y: f64, hit: *mut FerroTextHit) -> FerroStatus {
    let Some(known) = text_of(text).filter(|_| !hit.is_null()) else {
        return FERRO_BAD_HANDLE;
    };
    let at = CharacterHit::with_trailing_length(index, trailing);
    let found = guarded(None, || {
        let of = |hit: CharacterHit| FerroTextHit { index: hit.first_character_index(), trailing: hit.trailing_length(), ..Default::default() };
        Some(match known {
            TextObject::Line(line) => match what {
                0 => of(line.get_character_hit_from_distance(x)),
                1 => FerroTextHit { x: line.get_distance_from_character_hit(at), ..Default::default() },
                2 => of(line.get_next_caret_character_hit(at)),
                3 => of(line.get_previous_caret_character_hit(at)),
                4 => of(line.get_backspace_caret_character_hit(at)),
                _ => return None,
            },
            TextObject::Glyphs(run) => match what {
                0 => {
                    let (hit, is_inside) = run.get_character_hit_from_distance(x);
                    FerroTextHit { is_inside: i32::from(is_inside), ..of(hit) }
                }
                1 => FerroTextHit { x: run.get_distance_from_character_hit(at), ..Default::default() },
                2 => of(run.get_next_caret_character_hit(at)),
                3 => of(run.get_previous_caret_character_hit(at)),
                8 => FerroTextHit { index: run.find_glyph_index(index) as i32, ..Default::default() },
                9 => {
                    let (hit, width) = run.find_nearest_character_hit(index);
                    FerroTextHit { width, ..of(hit) }
                }
                _ => return None,
            },
            TextObject::Layout(text) => match what {
                5 => {
                    let result = text.hit_test_point(Point::new(x, y));
                    FerroTextHit {
                        position: result.text_position(),
                        is_inside: i32::from(result.is_inside()),
                        is_trailing: i32::from(result.is_trailing()),
                        ..of(result.character_hit())
                    }
                }
                6 => placed(text.hit_test_text_position(index)),
                7 => FerroTextHit { index: text.get_line_index_from_character_index(index, trailing != 0), ..Default::default() },
                _ => return None,
            },
            _ => return None,
        })
    });
    let Some(found) = found else {
        return FERRO_INVALID_VALUE;
    };
    // SAFETY: as the caller says.
    unsafe { hit.write(found) };
    FERRO_OK
}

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
    text: i64,
    start: i32,
    length: i32,
    write: unsafe extern "C" fn(*mut c_void, *const u8, i64),
    state: *mut c_void,
) -> FerroStatus {
    let Some(known) = text_of(text) else {
        return FERRO_BAD_HANDLE;
    };
    let found: Option<Vec<FerroTextHit>> = guarded(None, || match known {
        TextObject::Layout(text) => Some(text.hit_test_text_range(start, length).into_iter().map(placed).collect()),
        TextObject::Line(line) => {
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
        }
        _ => None,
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
pub unsafe extern "C" fn ferro_avalonia_text_runs(text: i64, write: unsafe extern "C" fn(*mut c_void, *const u8, i64), state: *mut c_void) -> FerroStatus {
    let Some(TextObject::Line(line)) = text_of(text) else {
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
pub unsafe extern "C" fn ferro_avalonia_text_collapse(text: i64, how: *const FerroText) -> i64 {
    // SAFETY: as the caller says.
    let (Some(TextObject::Line(line)), Some(how)) = (text_of(text), unsafe { how.as_ref() }) else {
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
        keep(TextObject::Line(line.clone().collapse(&[Some(properties)])))
    })
}

/// Widens the spaces of a line to a width. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_text_justify(text: i64, width: f64) -> FerroStatus {
    let Some(TextObject::Line(line)) = text_of(text) else {
        return FERRO_BAD_HANDLE;
    };
    guarded(FERRO_INVALID_VALUE, || {
        line.justify(&InterWordJustification::new(width));
        FERRO_OK
    })
}

// ---- drawing ------------------------------------------------------------------------------------

/// Draws a formatted text or a run of glyphs that .NET owns the handle of.
fn draw_owned(token: i64, text: FerroHandle, origin: Point, brush: Option<Rc<dyn IBrush>>) -> FerroStatus {
    if let Ok(run) = opaque::get_rc::<GlyphRun>(text) {
        return with_context(token, |context| context.draw_glyph_run(brush.as_ref(), &run));
    }
    let mut status = FERRO_BAD_HANDLE;
    let _ = opaque::with::<FormattedText, _>(text, |text| {
        status = with_context(token, |context| text.draw(context, origin));
        Ok(())
    });
    status
}

/// Draws a text at a point; a glyph run with a brush. Returns how many runs .NET has to draw itself
/// (`ferro_avalonia_text_places`), or a negative status. UI thread only.
///
/// # Safety
/// `foreground` is a brush or null.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_text_draw(token: i64, text: i64, x: f64, y: f64, foreground: *const FerroPaint) -> i32 {
    if opaque::is_opaque(text as FerroHandle) {
        PLACES.with(|places| places.borrow_mut().clear());
        return guarded(FERRO_INVALID_VALUE, || {
            // SAFETY: as the caller says.
            let brush: Option<Rc<dyn IBrush>> = unsafe { brush_of(foreground) };
            draw_owned(token, text as FerroHandle, Point::new(x, y), brush)
        });
    }
    let Some(known) = text_of(text) else {
        return FERRO_BAD_HANDLE;
    };
    PLACES.with(|places| places.borrow_mut().clear());
    let origin = Point::new(x, y);
    let status = guarded(FERRO_INVALID_VALUE, || {
        // SAFETY: as the caller says.
        let brush: Option<Rc<dyn IBrush>> = unsafe { brush_of(foreground) };
        with_context(token, |context| match &known {
            TextObject::Formatted(text) => text.draw(context, origin),
            TextObject::Layout(text) => text.draw(context, origin),
            TextObject::Line(line) => line.draw(context, origin),
            TextObject::Glyphs(run) => context.draw_glyph_run(brush.as_ref(), run),
            TextObject::Typeface(_) => {}
        })
    });
    if status < 0 { status } else { PLACES.with(|places| places.borrow().len() as i32) }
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

/// The outline of a text at a point, or of the highlight of `count` characters of a formatted text: the handle of a
/// geometry, or `0`. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_text_geometry(text: i64, x: f64, y: f64, start: i32, count: i32) -> FerroHandle {
    let origin = Point::new(x, y);
    guarded(0, || {
        let made: Option<Ref<Geometry>> = match text_of(text) {
            Some(TextObject::Formatted(text)) if count > 0 => text.build_highlight_geometry_range(origin, start, count),
            Some(TextObject::Formatted(text)) => text.build_geometry(origin),
            Some(TextObject::Layout(text)) => text.try_build_geometry(origin),
            Some(TextObject::Glyphs(run)) => run.try_build_geometry(),
            _ => None,
        };
        made.and_then(|geometry| handle_of(geometry.upcast())).unwrap_or(0)
    })
}

// ---- typefaces and glyphs -----------------------------------------------------------------------

/// The typeface FerroUI has for the family, the style, the weight and the stretch of a look: its number, or `0`. UI
/// thread only.
///
/// # Safety
/// The pointers of the look have what their lengths say.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_typeface(style: *const FerroTextStyle) -> i64 {
    // SAFETY: as the caller says.
    let Some(style) = (unsafe { style.as_ref() }) else {
        return 0;
    };
    guarded(0, || {
        // SAFETY: as the caller says.
        let typeface = unsafe { style.typeface() };
        FontManager::current().try_get_glyph_typeface(&typeface).map_or(0, |known| keep(TextObject::Typeface(known)))
    })
}

/// The typeface that has a character, for a look where its own family lacks it: its number, or `0`. UI thread only.
///
/// # Safety
/// As `ferro_avalonia_typeface`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_typeface_for(codepoint: i32, style: *const FerroTextStyle) -> i64 {
    // SAFETY: as the caller says.
    let Some(style) = (unsafe { style.as_ref() }) else {
        return 0;
    };
    guarded(0, || {
        // SAFETY: as the caller says.
        let (wanted, culture) = unsafe { (style.typeface(), style.culture()) };
        let manager = FontManager::current();
        manager
            .try_match_character(codepoint, wanted.style(), wanted.weight(), wanted.stretch(), Some(wanted.font_family()), culture.as_ref())
            .and_then(|found| manager.try_get_glyph_typeface(&found))
            .map_or(0, |known| keep(TextObject::Typeface(known)))
    })
}

/// Writes the measures of a typeface, and gives its family name to `write`. UI thread only.
///
/// # Safety
/// `info` is writable; `write` takes `state`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_typeface_info(
    typeface: i64,
    info: *mut FerroTypeface,
    write: unsafe extern "C" fn(*mut c_void, *const u8, i64),
    state: *mut c_void,
) -> FerroStatus {
    let Some(TextObject::Typeface(known)) = text_of(typeface).filter(|_| !info.is_null()) else {
        return FERRO_BAD_HANDLE;
    };
    let metrics = known.metrics();
    let name = known.family_name();
    // SAFETY: as the caller says; the name lives through the call.
    unsafe {
        info.write(FerroTypeface {
            em_height: i32::from(metrics.design_em_height),
            ascent: metrics.ascent,
            descent: metrics.descent,
            line_gap: metrics.line_gap,
            underline_position: metrics.underline_position,
            underline_thickness: metrics.underline_thickness,
            strikethrough_position: metrics.strikethrough_position,
            strikethrough_thickness: metrics.strikethrough_thickness,
            is_fixed_pitch: i32::from(metrics.is_fixed_pitch),
            weight: known.weight().value(),
            style: known.style() as i32,
            stretch: known.stretch() as i32,
            simulations: i32::from(known.font_simulations().bits()),
            glyph_count: known.glyph_count(),
        });
        write(state, name.as_ptr(), name.len() as i64);
    }
    FERRO_OK
}

/// The glyphs of characters (`glyphs`, `0` where the typeface has none) and how far each goes on (`advances`, in units of
/// the design); for null `characters` the advances of the glyphs. UI thread only.
///
/// # Safety
/// The pointers have `count` values, or are null.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_typeface_glyphs(typeface: i64, characters: *const i32, glyphs: *mut u16, advances: *mut u16, count: i32) -> FerroStatus {
    let Some(TextObject::Typeface(known)) = text_of(typeface).filter(|_| !glyphs.is_null() && count >= 0) else {
        return FERRO_BAD_HANDLE;
    };
    // SAFETY: as the caller says.
    let (characters, glyphs) = unsafe { (slice(characters, i64::from(count)), std::slice::from_raw_parts_mut(glyphs, count as usize)) };
    for (glyph, character) in glyphs.iter_mut().zip(characters) {
        *glyph = known.character_to_glyph_map().get_glyph(*character);
    }
    if !advances.is_null() {
        // SAFETY: as the caller says.
        let advances = unsafe { std::slice::from_raw_parts_mut(advances, count as usize) };
        if !known.try_get_horizontal_glyph_advances(glyphs, advances) {
            return FERRO_INVALID_VALUE;
        }
    }
    FERRO_OK
}

/// A run of glyphs: its number, or `0`. Without glyphs of its own (`advance` NaN) each goes as far as the typeface says.
/// UI thread only.
///
/// # Safety
/// `characters` has `length` units and `glyphs` `count` glyphs.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_glyph_run(
    typeface: i64,
    size: f64,
    characters: *const u16,
    length: i32,
    glyphs: *const FerroGlyph,
    count: i32,
    x: f64,
    y: f64,
    level: i32,
) -> i64 {
    let Some(TextObject::Typeface(typeface)) = text_of(typeface) else {
        return 0;
    };
    // SAFETY: as the caller says.
    let (characters, glyphs) = unsafe { (slice(characters, i64::from(length)), slice(glyphs, i64::from(count))) };
    let origin = (!x.is_nan()).then(|| Point::new(x, y));
    guarded(0, || {
        let characters = ReadOnlyMemory::from(characters.to_vec());
        let run = if glyphs.first().is_some_and(|glyph| glyph.advance.is_nan()) {
            let indices: Vec<u16> = glyphs.iter().map(|glyph| glyph.index as u16).collect();
            GlyphRun::from_glyph_indices(typeface, size, characters, &indices, origin, level)
        } else {
            let infos: Vec<GlyphInfo> = glyphs
                .iter()
                .map(|glyph| GlyphInfo::with_offset(glyph.index as u16, glyph.cluster, glyph.advance, Vector::new(glyph.offset_x, glyph.offset_y)))
                .collect();
            GlyphRun::new(typeface, size, characters, GlyphInfoList::from(infos), origin, level)
        };
        keep(TextObject::Glyphs(run))
    })
}

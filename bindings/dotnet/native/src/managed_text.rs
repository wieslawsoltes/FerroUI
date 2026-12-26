//! The text of .NET: FerroUI formats, measures, hit tests and draws it. .NET describes runs of characters
//! with their styles, and owns the handles of what is made of them.

use crate::custom_draw::with_context;
use ferroui_capi_base::{opaque, FerroSlice};
use crate::managed_fonts::FerroTypeface;
use crate::managed_resources::ValueForm;
use crate::managed_media::{brush_of, give, guarded, slice, FerroPaint};
use ferroui_base::media::text_formatting::{
    DrawableTextRun, FormattedTextSource, GenericTextParagraphProperties, GenericTextRunProperties, ITextDrawingSink, ITextSource,
    JustificationProperties, ShapedBuffer, ShapedTextRun, TextCharacters, TextCollapsingProperties, TextEndOfLine, TextEndOfParagraph,
    TextFormatter, TextLayout, TextLeadingPrefixCharacterEllipsis, TextLine, TextLineBreak, TextParagraphProperties, TextRun, TextRunCache, TextRunProperties,
    TextTrailingCharacterEllipsis, TextTrailingWordEllipsis,
};
use ferroui_base::media::{
    DrawingContext, BaselineAlignment, FlowDirection, FontFeatureCollection, IBrush, TextAlignment, TextCollapsingCreateInfo, TextDecoration,
    TextDecorationCollection, TextPathSegmentEllipsis, TextTrimming, TextWrapping,
};
use ferroui_base::utilities::{Locale, ReadOnlyMemory, ValueSpan};
use ferroui_base::{BoxedValue, Point, Rect, Size};
use ferroui_capi::{handle_of, object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_VALUE, FERRO_OK};
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

/// The look of characters. Its texts and its decorations are parts of the lists of the text ([`Lists`]): where each begins, and its length.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FerroTextStyle {
    pub typeface: FerroTypeface,
    pub font_rendering_em_size: f64,
    pub foreground_brush: FerroPaint,
    pub background_brush: FerroPaint,
    pub baseline_alignment: i32,
    /// What .NET knows the look by: the runs of a line tell it.
    pub number: i32,
    pub culture: i32,
    pub culture_length: i32,
    pub features: i32,
    pub features_length: i32,
    pub decorations: i32,
    pub decoration_count: i32,
}

/// Characters with one look (`kind` 0), the end of a line (1) or of a paragraph (2), something .NET draws among the characters (3), which has
/// a size and a baseline, or characters that are shaped (4).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FerroTextRun {
    pub kind: i32,
    pub length: i32,
    /// The index of the look of a run in the list of them, and for one that is read the `number` of its look.
    pub style: i32,
    /// The number of a run .NET draws. For shaped characters that are read 1 where their typeface is another than that of the look, which has
    /// no glyphs for them.
    pub number: i32,
    /// The glyphs of shaped characters, and for those that are read the run, which is the caller's.
    pub shaped: FerroHandle,
    pub width: f64,
    pub height: f64,
    pub baseline: f64,
}

/// What the lines of a paragraph have in common.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FerroTextParagraph {
    pub flow_direction: i32,
    pub text_alignment: i32,
    pub text_wrapping: i32,
    pub first_line_in_paragraph: i32,
    pub always_collapsible: i32,
    pub line_height: f64,
    pub indent: f64,
    pub paragraph_indent: f64,
    pub default_incremental_tab: f64,
    pub letter_spacing: f64,
    pub line_spacing: f64,
}

/// A text to format, beside its [`Lists`].
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FerroText {
    pub paragraph: FerroTextParagraph,
    /// The index of the first character.
    pub first: i32,
    /// The style of the paragraph.
    pub style: i32,
    /// How a line is shortened, 0 for not at all: at the end after a character (1) or a word (2), after a prefix (3), between the parts of a
    /// path (4). The last run is what stands where the characters are left out.
    pub trimming: i32,
    /// The characters before what is left out, for a prefix.
    pub prefix_length: i32,
    pub max_lines: i32,
    /// Whether a line comes before (1), and whether it ends its paragraph (2). For a `before` of `0`: a line of FerroUI knows it.
    pub before_ends: i32,
    pub max_width: f64,
    pub max_height: f64,
    /// The line before, `0` for none or one of an application. One that was wrapped has the rest of its characters, which the first line after it takes.
    pub before: FerroHandle,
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

/// Draws what .NET owns the handle of: a line, a layout of lines or a run.
pub(crate) fn draw_text(text: FerroHandle, context: &mut DrawingContext, origin: Point) -> bool {
    match line_of(text) {
        Some(line) => {
            line.draw(context, origin);
            true
        }
        None => {
            opaque::with::<TextLayout, _>(text, |text| Ok(text.draw(context, origin))).is_ok()
                || opaque::with::<ShapedTextRun, _>(text, |run| Ok(run.draw(context, origin))).is_ok()
        }
    }
}

// ---- what .NET describes ------------------------------------------------------------------------

/// The part of a list a style names.
fn part<T>(all: &[T], start: i32, length: i32) -> &[T] {
    all.get(start.max(0) as usize..).and_then(|rest| rest.get(..length.max(0) as usize)).unwrap_or_default()
}

impl FerroTextStyle {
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
        let alignment = match self.baseline_alignment {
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
        let (foreground, background) = unsafe { (brush_of(&self.foreground_brush), brush_of(&self.background_brush)) };
        Rc::new(GenericTextRunProperties::with_all(
            self.typeface.typeface(),
            self.font_rendering_em_size,
            self.decorations(decorations),
            foreground,
            background,
            alignment,
            self.culture(texts),
            self.features(texts),
        )
        .with_source_number(self.number))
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

impl SourceRun {
    fn whole(&self) -> Rc<dyn TextRun> {
        match self {
            SourceRun::Characters(text, properties) => Rc::new(TextCharacters::new(text.clone(), properties.clone())),
            SourceRun::Whole(run) => run.clone(),
        }
    }
}

/// How .NET shortens a line: what it leaves characters out for, and what stands there.
struct ManagedTrimming {
    kind: i32,
    prefix_length: i32,
    symbol: String,
    look: Rc<dyn TextRunProperties>,
}

impl TextTrimming for ManagedTrimming {
    fn create_collapsing_properties(&self, info: &TextCollapsingCreateInfo) -> Rc<dyn TextCollapsingProperties> {
        let (symbol, width, look, flow) = (&*self.symbol, info.width, self.look.clone(), info.flow_direction);
        match self.kind {
            2 => Rc::new(TextTrailingWordEllipsis::new(symbol, width, look, flow)),
            3 => Rc::new(TextLeadingPrefixCharacterEllipsis::new(symbol, self.prefix_length.max(0), width, look, flow)),
            4 => Rc::new(TextPathSegmentEllipsis::new(symbol, width, look, flow)),
            _ => Rc::new(TextTrailingCharacterEllipsis::new(symbol, width, look, flow)),
        }
    }
}

impl std::fmt::Display for ManagedTrimming {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.symbol)
    }
}

/// The runs a class of .NET shortens a line to.
struct ManagedRuns {
    runs: Vec<Rc<dyn TextRun>>,
    symbol: Rc<dyn TextRun>,
}

impl TextCollapsingProperties for ManagedRuns {
    fn width(&self) -> f64 {
        0.0
    }

    fn symbol(&self) -> &Rc<dyn TextRun> {
        &self.symbol
    }

    fn flow_direction(&self) -> FlowDirection {
        FlowDirection::LeftToRight
    }

    fn collapse(&self, _: &dyn TextLine) -> Option<Vec<Rc<dyn TextRun>>> {
        Some(self.runs.clone())
    }
}

/// The runs a line is shortened to, for .NET to read ([`ferro_avalonia_text_runs`]).
struct Shortened(Vec<Rc<dyn TextRun>>);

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
    source: Rc<ManagedSource>,
    paragraph: Rc<dyn TextParagraphProperties>,
    trimming: Option<Rc<dyn TextTrimming>>,
}

impl Described {
    /// All the runs, as they are described.
    fn runs(&self) -> Vec<Rc<dyn TextRun>> {
        self.source.runs.iter().map(|(_, run)| run.whole()).collect()
    }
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
            4 => SourceRun::Whole(Rc::new(ShapedTextRun::new(opaque::get_rc::<ShapedBuffer>(run.shaped).ok()?, style(run.style)?))),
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
    let look = &text.paragraph;
    let wrapping = match look.text_wrapping {
        1 => TextWrapping::Wrap,
        2 => TextWrapping::WrapWithOverflow,
        _ => TextWrapping::NoWrap,
    };
    let paragraph = GenericTextParagraphProperties::with_all(
        flow_of(look.flow_direction),
        alignment_of(look.text_alignment),
        look.first_line_in_paragraph != 0,
        look.always_collapsible != 0,
        style(text.style)?,
        wrapping,
        look.line_height,
        look.indent,
        look.letter_spacing,
    )
    .with_paragraph_indent(look.paragraph_indent)
    .with_fixed_tab_width(look.default_incremental_tab);
    paragraph.set_line_spacing(look.line_spacing);
    // The symbol is the last run. One that is no characters shortens nothing.
    let symbol = if text.trimming == 0 { None } else { described.pop() };
    let trimming = symbol.and_then(|(_, symbol)| match symbol {
        SourceRun::Characters(symbol, look) => Some(Rc::new(ManagedTrimming {
            kind: text.trimming,
            prefix_length: text.prefix_length,
            symbol: String::from_utf16_lossy(symbol.span()),
            look,
        }) as Rc<dyn TextTrimming>),
        SourceRun::Whole(_) => None,
    });
    Some(Described { source: Rc::new(ManagedSource { first: text.first, runs: described }), paragraph: Rc::new(paragraph), trimming })
}

/// Makes something of a text, by the number `what`:
/// - 0: a line, whose shaped runs the cache `of` has from before or gets, or that goes on with the rest of the line `before`, and 1: a layout of lines.
/// - 2: the line `of` cut to the width of the text with its trimming, and 3: the runs that would have, `0` where the line fits.
/// - 4: the line `of` with the runs of the text in the place of its own, which a class of .NET cut it to.
/// - 5: the runs of the first characters of the line `of`, as many as the length of the prefix, and those of the text after them.
/// - 6: the first run, shaped.
///
/// The text is its characters, their runs and the looks of those, whose cultures and features are in `texts` and whose decorations in
/// `decorations`. The handle the caller owns, or `0`. UI thread only.
///
/// # Safety
/// Each list has the items its number says.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn ferro_avalonia_text_create(
    text: FerroText,
    what: i32,
    of: FerroHandle,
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
    guarded(0, || describe(&text, lists).and_then(|described| make(&text, described, what, of)).unwrap_or(0))
}

impl FerroText {
    /// How the line before ends.
    fn line_break(&self) -> Option<Rc<TextLineBreak>> {
        line_of(self.before).and_then(|line| line.text_line_break()).or_else(|| {
            (self.before_ends != 0).then(|| {
                let end = (self.before_ends == 2).then(|| Rc::new(TextEndOfParagraph::new()) as Rc<dyn TextRun>);
                Rc::new(TextLineBreak::new(end, flow_of(self.paragraph.flow_direction), false))
            })
        })
    }
}

/// What [`ferro_avalonia_text_create`] makes.
fn make(text: &FerroText, described: Described, what: i32, of: FerroHandle) -> Option<FerroHandle> {
    let flow = flow_of(text.paragraph.flow_direction);
    let shortened = |runs| opaque::insert_rc(Rc::new(Shortened(runs)));
    let cut_to = |properties: Rc<dyn TextCollapsingProperties>| {
        let line = line_of(of)?;
        let cut = line.clone().collapse(&[Some(properties)]);
        (!Rc::ptr_eq(&line, &cut)).then(|| opaque::insert_rc_dyn::<dyn TextLine>(cut))
    };
    match what {
        0 => opaque::optional_with::<TextRunCache, _>(of, |cache| {
            let before = text.line_break();
            let line = <dyn TextFormatter>::current().format_line_with_cache(&*described.source, text.first, text.max_width, &described.paragraph, before.as_ref(), cache);
            Ok(line.map(opaque::insert_rc_dyn::<dyn TextLine>))
        })
        .ok()?,
        1 => Some(opaque::insert(TextLayout::from_text_source(
            described.source,
            described.paragraph,
            described.trimming,
            text.max_width,
            text.max_height,
            text.max_lines,
            None,
        ))),
        2 | 3 => {
            let look = described.paragraph.default_text_run_properties().clone();
            let how = described.trimming?.create_collapsing_properties(&TextCollapsingCreateInfo::new(text.max_width, look, flow));
            if what == 2 { cut_to(how) } else { how.collapse(&*line_of(of)?).map(shortened) }
        }
        4 => cut_to(Rc::new(ManagedRuns { runs: described.runs(), symbol: Rc::new(TextEndOfLine::new()) })),
        5 => {
            let symbol = described.runs().pop()?;
            Some(shortened(<dyn TextCollapsingProperties>::create_collapsed_runs(&*line_of(of)?, text.prefix_length, symbol)))
        }
        _ => {
            let run = described.runs().into_iter().next()?;
            let shaped = run.clone().downcast_rc::<ShapedTextRun>();
            Some(opaque::insert_rc(shaped.unwrap_or_else(|| <dyn TextFormatter>::create_symbol(&*run, flow))))
        }
    }
}

// ---- measures -----------------------------------------------------------------------------------

fn placed(rect: Rect) -> FerroTextHit {
    FerroTextHit { x: rect.x, y: rect.y, width: rect.width, height: rect.height, ..Default::default() }
}

/// The rectangles of a range of characters in a line, as `FerroTextHit`s: one for each direction, with those of its runs after it
/// (`is_inside` 1), which say at which `position` of the runs of the line theirs is. The list is the caller's (`ferro_slice_release`). UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_text_bounds(text: FerroHandle, start: i32, length: i32, out: *mut FerroSlice) -> FerroStatus {
    let Some(line) = line_of(text) else {
        return FERRO_BAD_HANDLE;
    };
    let found: Option<Vec<FerroTextHit>> = guarded(None, || {
        let (found, mut all) = (line.get_text_bounds(start, length), Vec::new());
        let (runs, mut at) = (line.text_runs(), 0);
        // The runs of a range follow each other in the line, most of the time.
        let mut place = |run: &Rc<dyn TextRun>| {
            at = (at..runs.len()).chain(0..at).find(|at| Rc::ptr_eq(&runs[*at], run)).unwrap_or(at);
            at as i32
        };
        for bounds in found {
            let flow = i32::from(bounds.flow_direction() == FlowDirection::RightToLeft);
            all.push(FerroTextHit { flow, ..placed(bounds.rectangle()) });
            all.extend(bounds.text_run_bounds().iter().map(|run| FerroTextHit {
                index: run.text_source_character_index(),
                trailing: run.length(),
                position: place(run.text_run()),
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

/// The runs of a line, or those it is shortened to, as `FerroTextRun`s. The list is the caller's (`ferro_slice_release`), and so are the shaped
/// characters in it. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_text_runs(text: FerroHandle, out: *mut FerroSlice) -> FerroStatus {
    let runs: Vec<FerroTextRun> = match line_of(text) {
        Some(line) => line.text_runs().iter().map(FerroTextRun::of).collect(),
        None => match opaque::with::<Shortened, _>(text, |runs| Ok(runs.0.iter().map(FerroTextRun::of).collect())) {
            Ok(runs) => runs,
            Err(_) => return FERRO_BAD_HANDLE,
        },
    };
    // SAFETY: as the caller says.
    unsafe { give(runs, out) }
}

impl FerroTextRun {
    /// A run for .NET to read.
    fn of(run: &Rc<dyn TextRun>) -> Self {
        let look = run.properties();
        let mut told = FerroTextRun {
            kind: if run.is::<TextEndOfParagraph>() { 2 } else { i32::from(run.as_text_end_of_line().is_some()) },
            length: run.length(),
            style: look.map_or(-1, |look| look.source_number()),
            number: 0,
            shaped: 0,
            width: 0.0,
            height: 0.0,
            baseline: 0.0,
        };
        if let Some(run) = run.downcast_ref::<ManagedRun>() {
            (told.kind, told.number) = (3, run.number);
        } else if let Some(shaped) = run.clone().downcast_rc::<ShapedTextRun>() {
            let is_other = look.is_some_and(|look| look.typeface().font_family() != look.requested_font_family());
            (told.kind, told.number, told.shaped) = (4, i32::from(is_other), opaque::insert_rc(shaped));
        }
        told
    }
}

/// The look of a run FerroUI made of its own, as the text of a control has them. What the addresses name lives until the next one is read.
#[repr(C)]
pub struct FerroTextLook {
    pub foreground_brush: ValueForm,
    pub background_brush: ValueForm,
    /// The typeface, whose handle is the caller's.
    pub typeface: FerroHandle,
    pub font_rendering_em_size: f64,
    pub baseline_alignment: i32,
    /// The length of the name of the culture, which the features of the font follow in `words`.
    pub culture_length: i32,
    pub words: *const u8,
    pub words_length: i64,
    pub decorations: *const FerroHandle,
    pub decoration_count: i64,
}

ferroui_base::ferro_thread_local! {
    /// The words and the decorations of the look that was read last.
    static LOOK: RefCell<(String, Vec<FerroHandle>)> = const { RefCell::new((String::new(), Vec::new())) };
}

/// Reads the look of shaped characters. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_text_look(run: FerroHandle, out: *mut FerroTextLook) -> FerroStatus {
    let look = match opaque::with::<ShapedTextRun, _>(run, |run| Ok(run.properties().cloned())) {
        Ok(Some(look)) => look,
        _ => return FERRO_BAD_HANDLE,
    };
    let culture = look.culture_info().map(ToString::to_string).unwrap_or_default();
    let features = look.font_features().map(|features| features.iter().map(|feature| feature.to_string()).collect::<Vec<_>>().join(",")).unwrap_or_default();
    let decorations = look.text_decorations().map(|all| all.iter().filter_map(|one| handle_of(one.upcast())).collect()).unwrap_or_default();
    let brush = |brush: Option<&Rc<dyn IBrush>>| {
        let mut form = ValueForm::none();
        crate::managed_resources::write(&brush.map(|brush| Rc::new(brush.clone()) as BoxedValue), &mut form);
        form
    };
    let mut told = FerroTextLook {
        foreground_brush: brush(look.foreground_brush()),
        background_brush: brush(look.background_brush()),
        typeface: opaque::insert(look.typeface().clone()),
        font_rendering_em_size: look.font_rendering_em_size(),
        baseline_alignment: look.baseline_alignment() as i32,
        culture_length: culture.len() as i32,
        words: std::ptr::null(),
        words_length: (culture.len() + features.len()) as i64,
        decorations: std::ptr::null(),
        decoration_count: 0,
    };
    LOOK.with(|kept| {
        let mut kept = kept.borrow_mut();
        *kept = (culture + &features, decorations);
        (told.words, told.decorations, told.decoration_count) = (kept.0.as_ptr(), kept.1.as_ptr(), kept.1.len() as i64);
    });
    // SAFETY: as the caller says.
    unsafe { out.write(told) };
    FERRO_OK
}

/// How a line ends: `-1` where the text does, else 1 for one that is split, plus 2 for one from the right, plus 4 where a run says the end. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_text_line_end(text: FerroHandle) -> i32 {
    line_of(text).and_then(|line| line.text_line_break()).map_or(-1, |end| {
        i32::from(end.is_split()) | i32::from(end.flow_direction() == FlowDirection::RightToLeft) << 1 | i32::from(end.text_end_of_line().is_some()) << 2
    })
}

/// What a class of .NET did to the glyphs of a line, before the line is measured again.
struct Justified;

impl JustificationProperties for Justified {
    fn width(&self) -> f64 {
        f64::NAN
    }

    fn justify(&self, _: &dyn TextLine) {}
}

/// Measures a line again whose glyphs a class of .NET has spread (`JustificationProperties`). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_text_justify(text: FerroHandle) -> FerroStatus {
    let Some(line) = line_of(text) else {
        return FERRO_BAD_HANDLE;
    };
    guarded(FERRO_INVALID_VALUE, || {
        line.justify(&Justified);
        FERRO_OK
    })
}

// ---- drawing ------------------------------------------------------------------------------------

/// Draws a line, a layout or a run at a point, and gives the runs in it .NET has to draw itself: the number of each, and its place. The list is
/// the caller's (`ferro_slice_release`). UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_text_draw(token: i64, text: FerroHandle, x: f64, y: f64, out: *mut FerroSlice) -> FerroStatus {
    crate::ring::settle();
    PLACES.with(|places| places.borrow_mut().clear());
    let mut is_known = false;
    match guarded(FERRO_INVALID_VALUE, || with_context(token, |context| is_known = draw_text(text, context, Point::new(x, y)))) {
        // SAFETY: as the caller says.
        FERRO_OK if is_known => unsafe { give(PLACES.with(|places| places.take()), out) },
        FERRO_OK => FERRO_BAD_HANDLE,
        status => status,
    }
}

/// The texts that are formatted, with the other values .NET owns by an opaque handle.
pub(crate) fn alive() -> usize {
    opaque::live_values()
}

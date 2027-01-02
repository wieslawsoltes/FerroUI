//! A paragraph as glyphs: the text as it is shown, with the numbers of notes and the values of
//! fields in it, and without what is hidden.

use crate::context::{Context, Look, Markup, Rgb};
use crate::figure;
use crate::math::{stands_alone, MathBox};
use crate::node::{is_removed, OpenField, ParagraphNode};
use crate::objects::{Inline, SmallText};
use crate::units::twips;
use ferroui_document_text::{
    InlineObject, Kinsoku, Line, LineOptions, ParagraphSource, Run, RunContent, ShapedParagraph,
    TabAlign, TabTo, TextStyle,
};
use ferroui_word_model::fields::FieldCode;
use ferroui_word_model::*;
use smallvec::SmallVec;
use std::rc::Rc;
use std::sync::Arc;

/// What a list of a form without items shows: five wide spaces.
const EMPTY_LIST: &str = "\u{2002}\u{2002}\u{2002}\u{2002}\u{2002}";

/// What fields can show that depends on the page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Live {
    /// The number of the page with its format.
    pub page: i32,
    pub page_format: Option<NumberFormat>,
    pub pages: i32,
    pub section: i32,
    pub section_pages: i32,
    /// The text of a style on the page, for running titles.
    pub styles: Rc<Vec<(String, String)>>,
}

/// Which of the values a paragraph shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Uses {
    pub page: bool,
    pub pages: bool,
    pub section: bool,
    pub section_pages: bool,
    pub styles: bool,
}

impl Uses {
    pub fn any(self) -> bool {
        self != Self::default()
    }

    pub fn join(&mut self, other: Self) {
        self.page |= other.page;
        self.pages |= other.pages;
        self.section |= other.section;
        self.section_pages |= other.section_pages;
        self.styles |= other.styles;
    }

    /// Whether the values used are the same.
    pub fn same(self, one: &Live, other: &Live) -> bool {
        !(self.page && (one.page != other.page || one.page_format != other.page_format)
            || self.pages && one.pages != other.pages
            || self.section && one.section != other.section
            || self.section_pages && one.section_pages != other.section_pages
            || self.styles && one.styles != other.styles)
    }
}

impl Live {
    fn value(&self, code: &FieldCode, uses: &mut Uses) -> Option<String> {
        let plain = NumberFormat::Decimal;
        Some(match &*code.name {
            "PAGE" => {
                uses.page = true;
                code.number(self.page, self.page_format.unwrap_or(plain))
            }
            "NUMPAGES" => {
                uses.pages = true;
                code.number(self.pages, plain)
            }
            "SECTION" => {
                uses.section = true;
                code.number(self.section, plain)
            }
            "SECTIONPAGES" => {
                uses.section_pages = true;
                code.number(self.section_pages, plain)
            }
            "STYLEREF" => {
                uses.styles = true;
                let name = code.argument(0)?;
                let found = self
                    .styles
                    .iter()
                    .find(|(known, _)| known.eq_ignore_ascii_case(name));
                found.map(|(_, text)| code.cased(text.clone()))?
            }
            _ => return None,
        })
    }
}

/// The name of the style of a `STYLEREF` field, when the code is one.
pub(crate) fn styleref(code: &str) -> Option<String> {
    let code = FieldCode::parse(code);
    (code.name == "STYLEREF")
        .then(|| code.argument(0).map(str::to_owned))
        .flatten()
}

/// How a run of the shown text is painted.
pub(crate) struct ShapeRun {
    pub look: Rc<Look>,
    /// The index of the run of the paragraph.
    pub run: u32,
    pub object: Option<(Arc<Object>, Inline)>,
    /// An insertion or a deletion to mark, with the author.
    pub revision: Option<Arc<Wrap>>,
    /// It is the text of a field of a form.
    pub in_form: bool,
}

/// A reference to a note in the shown text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NoteAt {
    pub at: u32,
    pub endnote: bool,
    pub story: StoryId,
    /// The number the text shows.
    pub number: Str,
}

/// A floating object by the offset at which it is anchored.
#[derive(Clone)]
pub(crate) struct FloatAt {
    pub at: u32,
    pub object: Arc<Object>,
}

/// A piece of the text whose shown form has another length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Change {
    text: u32,
    text_length: u32,
    shown: u32,
    shown_length: u32,
}

/// The number of a list in front of the text.
pub(crate) struct LabelShape {
    pub shape: ShapedParagraph,
    pub line: Line,
    pub look: Rc<Look>,
    pub picture: Option<u32>,
}

pub(crate) struct Shape {
    pub text: ShapedParagraph,
    pub runs: Vec<ShapeRun>,
    changes: Vec<Change>,
    pub label: Option<LabelShape>,
    pub notes: SmallVec<[NoteAt; 1]>,
    pub floats: SmallVec<[FloatAt; 1]>,
    pub uses: Uses,
    live: Live,
    pub mark: Rc<Look>,
    /// The paragraph has an exact height only where it has no objects.
    pub has_objects: bool,
    /// The height of the shapes that are as high as their text.
    pub fitted: f64,
    /// The width of the equations on lines of their own.
    pub room: Option<f64>,
}

/// Collects the shown text.
struct Builder<'c> {
    context: &'c Context,
    text: Vec<u16>,
    runs: Vec<Run>,
    looks: Vec<ShapeRun>,
    changes: Vec<Change>,
    /// Places where a line can end in an equation.
    breaks: Vec<usize>,
    /// The position in the text of the paragraph.
    at: usize,
}

impl Builder<'_> {
    fn push(&mut self, length: usize, style: Rc<TextStyle>, content: RunContent, run: ShapeRun) {
        if length == 0 {
            return;
        }
        self.runs.push(Run {
            length,
            style,
            content,
        });
        self.looks.push(run);
    }

    /// Shows `length` characters of the paragraph as they are, or hides them.
    fn plain(&mut self, units: &[u16], content: RunContent, run: ShapeRun) {
        self.text.extend(units.iter().map(|&unit| match unit {
            chars::NO_BREAK_HYPHEN => 0x2011,
            chars::SOFT_HYPHEN => 0xAD,
            // A control character of the model that is hidden must not look like a break.
            unit if content == RunContent::Hidden && unit < 0x20 => 0x2060,
            unit => unit,
        }));
        self.at += units.len();
        let style = run.look.style.clone();
        self.push(units.len(), style, content, run);
    }

    /// Shows other text in the place of `length` characters.
    fn instead(&mut self, length: usize, text: &str, run: ShapeRun) {
        let shown = self.text.len();
        self.text.extend(text.encode_utf16());
        let count = self.text.len() - shown;
        self.changes.push(Change {
            text: self.at as u32,
            text_length: length as u32,
            shown: shown as u32,
            shown_length: count as u32,
        });
        self.at += length;
        let style = run.look.style.clone();
        self.push(count, style, RunContent::Text, run);
    }
}

impl Builder<'_> {
    /// Shows one object in the place of `length` characters.
    fn object(&mut self, length: usize, size: InlineObject, run: ShapeRun) {
        let shown = self.text.len();
        self.text.push(u16::from(b'x'));
        self.changes.push(Change {
            text: self.at as u32,
            text_length: length as u32,
            shown: shown as u32,
            shown_length: 1,
        });
        self.at += length;
        let style = run.look.style.clone();
        self.push(1, style, RunContent::Object(size), run);
    }

    /// Gives text that fits in a width of its own the room between its characters.
    fn fit(&mut self) {
        let fitted = |look: &ShapeRun| look.look.props.fit_text;
        let (mut first, mut start) = (0, 0);
        while first < self.looks.len() {
            let Some(fit) = fitted(&self.looks[first]) else {
                start += self.runs[first].length;
                first += 1;
                continue;
            };
            let same = self.looks[first..]
                .iter()
                .take_while(|look| fitted(look).is_some_and(|other| other.id == fit.id));
            let last = first + same.count();
            let length: usize = self.runs[first..last].iter().map(|run| run.length).sum();
            let text = &self.text[start..start + length];
            let runs = &self.runs[first..last];
            let source = ParagraphSource::new(text, runs, runs[0].style.clone());
            let shape = self.context.text.shape(&source);
            let line = shape.break_line(&self.context.text, 0, &LineOptions::new(1e6));
            let free = twips(fit.width) - line.map_or(0.0, |line| line.width);
            let count = text.iter().filter(|unit| !is_low_half(**unit)).count();
            if free.abs() > 0.5 && count > 0 {
                let more = (free / count as f64) as f32;
                for run in &mut self.runs[first..last] {
                    let mut style = run.style.style().clone();
                    style.spacing += more;
                    run.style = self.context.text.style(&style);
                }
            }
            start += length;
            first = last;
        }
    }

    /// Shows an equation as the pieces of it. They are letters for what is beside them.
    fn equation(&mut self, equation: Rc<MathBox>, run: impl Fn(Inline) -> ShapeRun) {
        let count = equation.pieces.len();
        let shown = self.text.len();
        for piece in 0..count {
            if piece > 0 {
                self.breaks.push(self.text.len());
            }
            self.text.push(u16::from(b'x'));
            let size = equation.size(piece);
            let run = run(Inline::Equation(equation.clone(), piece));
            let style = run.look.style.clone();
            self.push(1, style, RunContent::Object(size), run);
        }
        if count != 1 {
            self.changes.push(Change {
                text: self.at as u32,
                text_length: 1,
                shown: shown as u32,
                shown_length: count as u32,
            });
        }
        self.at += 1;
    }
}

/// The second half of a character that takes two units.
fn is_low_half(unit: u16) -> bool {
    (0xDC00..0xE000).contains(&unit)
}

/// The text of the runs from one on that stand in the line like one character: two lines in one,
/// or level text in a line from top to bottom. Returns it with the number of the runs.
fn small_text(
    context: &Context,
    node: &ParagraphNode,
    first: usize,
    start: usize,
) -> Option<(SmallText, InlineObject, usize)> {
    let paragraph = node.paragraph();
    let layout = paragraph.runs[first].props.east_asian_layout.as_ref()?;
    if !layout.combine && !(layout.vertical && node.upright) {
        return None;
    }
    let mut parts = Vec::new();
    let mut end = start;
    for run in &paragraph.runs[first..] {
        let is_same = run
            .props
            .east_asian_layout
            .as_ref()
            .is_some_and(|other| other.id == layout.id && other.combine == layout.combine);
        if !is_same || !matches!(run.content, Content::Text) {
            break;
        }
        let text = &paragraph.text[end..end + run.length as usize];
        parts.push((Arc::from(String::from_utf16_lossy(text)), run.props.clone()));
        end += run.length as usize;
    }
    let (small, size) = if layout.combine {
        let brackets = layout.combine_brackets.as_deref();
        SmallText::two_lines(context, &parts, brackets, &node.format)?
    } else {
        SmallText::level(context, &parts, layout.vertical_compress, &node.format)?
    };
    Some((small, size, parts.len()))
}

/// A field while the text is collected.
struct Field {
    open: OpenField,
    /// The value shown in the place of the result.
    value: Option<String>,
    shown: bool,
    /// What the start of the field says about a form.
    form: Option<FormData>,
}

/// Whether the text is the result of a table of contents, whose links look like its text.
fn in_contents(fields: &[Field]) -> bool {
    let is_contents = |field: &Field| {
        field.open.result
            && field
                .open
                .code
                .trim_start()
                .to_ascii_uppercase()
                .starts_with("TO")
    };
    fields.iter().any(is_contents)
}

impl Shape {
    pub fn new(context: &Context, node: &Rc<ParagraphNode>, live: &Live) -> Self {
        let paragraph = node.paragraph();
        let options = &context.options;
        let codes = options.field_codes;
        let mark = context.look(&paragraph.mark, &node.format);
        let mut builder = Builder {
            context,
            text: Vec::with_capacity(paragraph.len()),
            runs: Vec::with_capacity(paragraph.runs.len()),
            looks: Vec::with_capacity(paragraph.runs.len()),
            changes: Vec::new(),
            breaks: Vec::new(),
            at: 0,
        };
        let mut uses = Uses::default();
        let mut fields: SmallVec<[Field; 2]> = node
            .fields
            .iter()
            .map(|open| Field {
                open: open.clone(),
                value: None,
                shown: false,
                form: None,
            })
            .collect();
        let own_numbers = node.notes.borrow();
        let mut numbers = own_numbers.iter();
        let mut notes = SmallVec::new();
        let mut floats = SmallVec::new();
        let mut has_objects = false;
        let mut room = None;
        let mut small_until = 0;
        for (index, run) in paragraph.runs.iter().enumerate() {
            let length = run.length as usize;
            let units = &paragraph.text[builder.at..builder.at + length];
            let look = match &run.props.style {
                Some(style) if in_contents(&fields) && context.is_hyperlink(style) => {
                    let mut plain = RunProps::clone(&run.props);
                    plain.style = None;
                    context.look(&Arc::new(plain), &node.format)
                }
                _ => context.look(&run.props, &node.format),
            };
            let removed = is_removed(options, run.wrap.as_ref());
            let revision = (options.markup == Markup::All)
                .then(|| {
                    Wrap::chain(run.wrap.as_ref())
                        .find(|wrap| matches!(wrap.kind, WrapKind::Revision(_)))
                        .cloned()
                })
                .flatten();
            let in_form = fields.iter().any(|field| field.form.is_some());
            let shape_run = |object| ShapeRun {
                look: look.clone(),
                run: index as u32,
                object,
                revision: revision.clone(),
                in_form,
            };
            // The code of a field is hidden, and with the codes shown its result.
            let in_field = fields
                .iter()
                .any(|field| field.open.result == codes || field.value.is_some());
            let hidden = removed || in_field || (look.hidden && !options.hidden_text);
            match &run.content {
                Content::Code => {
                    if let Some(field) = fields.last_mut() {
                        field.open.code.push_str(&String::from_utf16_lossy(units));
                    }
                    let content = if codes && !removed {
                        RunContent::Text
                    } else {
                        RunContent::Hidden
                    };
                    builder.plain(units, content, shape_run(None));
                }
                Content::Text if index < small_until => {
                    builder.instead(length, "", shape_run(None));
                }
                Content::Text => {
                    let small = (!hidden && fields.is_empty())
                        .then(|| small_text(context, node, index, builder.at))
                        .flatten();
                    if let Some((small, size, count)) = small {
                        small_until = index + count;
                        let object = (Arc::new(Object::Separator), Inline::Small(Rc::new(small)));
                        builder.object(length, size, shape_run(Some(object)));
                        continue;
                    }
                    // The value of a field takes the place of its result, in its formatting.
                    let value = fields
                        .last_mut()
                        .filter(|field| field.open.result && !field.shown && !removed)
                        .and_then(|field| {
                            field.shown = true;
                            field.value.clone()
                        });
                    match value {
                        Some(value) => builder.instead(length, &value, shape_run(None)),
                        None if fields.iter().any(|field| field.value.is_some()) => {
                            builder.instead(length, "", shape_run(None));
                        }
                        None => {
                            let content = if hidden {
                                RunContent::Hidden
                            } else {
                                RunContent::Text
                            };
                            builder.plain(units, content, shape_run(None));
                        }
                    }
                }
                Content::Object(object) => {
                    let hide = |builder: &mut Builder<'_>| {
                        builder.plain(units, RunContent::Hidden, shape_run(None))
                    };
                    match &**object {
                        Object::FieldBegin(mark) => {
                            if codes && !removed && !in_field {
                                builder.instead(1, "{", shape_run(None));
                            } else {
                                hide(&mut builder);
                            }
                            let form = mark.form().filter(|_| !codes);
                            fields.push(Field {
                                open: OpenField::default(),
                                // A list shows its item whatever its result is.
                                value: form.as_ref().and_then(|form| match &form.kind {
                                    FormKind::List(list) => Some(match list.shown() {
                                        "" => EMPTY_LIST.to_owned(),
                                        shown => shown.to_owned(),
                                    }),
                                    _ => None,
                                }),
                                shown: false,
                                form,
                            });
                        }
                        Object::FieldSeparator => {
                            if let Some(field) = fields.last_mut() {
                                field.open.result = true;
                                if !codes && field.form.is_none() {
                                    field.value =
                                        live.value(&FieldCode::parse(&field.open.code), &mut uses);
                                }
                            }
                            hide(&mut builder);
                        }
                        Object::FieldEnd => {
                            let field = fields.pop();
                            let check =
                                field
                                    .as_ref()
                                    .and_then(|field| match &field.form.as_ref()?.kind {
                                        FormKind::Check(check) => Some(check.clone()),
                                        _ => None,
                                    });
                            let is_figure = !codes
                                && field.as_ref().is_some_and(|field| {
                                    let name = field.open.code.trim_start().get(..2);
                                    name.is_some_and(|name| name.eq_ignore_ascii_case("EQ"))
                                });
                            let outside = !fields
                                .iter()
                                .any(|field| field.open.result == codes || field.value.is_some());
                            let value = field
                                .filter(|field| !field.shown && !codes && !removed && outside)
                                .and_then(|field| {
                                    field.value.or_else(|| {
                                        let new = !field.open.result;
                                        new.then(|| {
                                            live.value(
                                                &FieldCode::parse(&field.open.code),
                                                &mut uses,
                                            )
                                        })
                                        .flatten()
                                    })
                                });
                            let is_hidden = look.hidden && !options.hidden_text;
                            let is_shown = outside && !removed && !is_hidden;
                            let figure = match check {
                                Some(check) => is_shown.then(|| figure::check_box(&check, &look)),
                                None => (is_figure && is_shown)
                                    .then(|| paragraph.figure_of(index))
                                    .flatten()
                                    .and_then(|parts| {
                                        figure::lay_out(context, &parts, &look, &node.format)
                                    }),
                            };
                            match value {
                                Some(value) => builder.instead(1, &value, shape_run(None)),
                                _ if let Some((small, size)) = figure => {
                                    let small = Inline::Small(Rc::new(small));
                                    builder.object(
                                        1,
                                        size,
                                        shape_run(Some((object.clone(), small))),
                                    );
                                }
                                None if codes && !removed && outside => {
                                    builder.instead(1, "}", shape_run(None))
                                }
                                None => hide(&mut builder),
                            }
                        }
                        Object::Note { endnote, story, .. } => {
                            let number = numbers.next();
                            if hidden {
                                hide(&mut builder);
                                continue;
                            }
                            notes.push(NoteAt {
                                at: builder.text.len() as u32,
                                endnote: *endnote,
                                story: *story,
                                number: number.cloned().unwrap_or_default(),
                            });
                            builder.instead(1, number.map_or("", |number| number), shape_run(None));
                        }
                        Object::NoteNumber { .. } => {
                            let number = numbers.next();
                            if hidden {
                                hide(&mut builder);
                            } else {
                                builder.instead(
                                    1,
                                    number.map_or("", |number| number),
                                    shape_run(None),
                                );
                            }
                        }
                        _ if hidden => hide(&mut builder),
                        Object::Break(_) => builder.plain(
                            units,
                            RunContent::Text,
                            shape_run(Some((object.clone(), Inline::None))),
                        ),
                        Object::Tab {
                            alignment,
                            base,
                            leader,
                        } => {
                            let align = match alignment {
                                TabAlignment::Left => TabAlign::Left,
                                TabAlignment::Center => TabAlign::Center,
                                TabAlignment::Right => TabAlign::Right,
                            };
                            let indents = *base == TabBase::Indent;
                            let tab = TabTo {
                                align,
                                indents,
                                leader: *leader as u8,
                            };
                            builder.plain(units, RunContent::TabTo(tab), shape_run(None));
                        }
                        Object::Symbol { font, unit } => {
                            let style = context.with_font(&look, font);
                            builder.text.push(*unit);
                            builder.at += 1;
                            builder.push(1, style, RunContent::Text, shape_run(None));
                        }
                        Object::Value(ValueKind::PageNumber) => {
                            uses.page = true;
                            let format = live.page_format.unwrap_or(NumberFormat::Decimal);
                            builder.instead(
                                1,
                                &numbers::format(live.page, format, None, None),
                                shape_run(None),
                            );
                        }
                        Object::Drawing(drawing) if drawing.anchor.is_some() => {
                            floats.push(FloatAt {
                                at: builder.text.len() as u32,
                                object: object.clone(),
                            });
                            hide(&mut builder);
                        }
                        Object::Equation(equation) => {
                            let width = (equation.is_display() && stands_alone(paragraph, index))
                                .then(|| node.equation_width());
                            room = room.or(width);
                            let equation =
                                MathBox::new(context, equation, &look, &node.format, width);
                            builder.equation(Rc::new(equation), |part| {
                                shape_run(Some((object.clone(), part)))
                            });
                        }
                        Object::Drawing(_)
                        | Object::Ruby(_)
                        | Object::Separator
                        | Object::ContinuationSeparator => {
                            let (inline, size) =
                                Inline::new(builder.context, object, &look, &node.format);
                            has_objects |= matches!(**object, Object::Drawing(_));
                            let content = RunContent::Object(size);
                            builder.plain(
                                units,
                                content,
                                shape_run(Some((object.clone(), inline))),
                            );
                        }
                        Object::Comment { .. }
                        | Object::CommentNumber
                        | Object::Value(_)
                        | Object::Other(_) => {
                            hide(&mut builder);
                        }
                    }
                }
            }
        }

        builder.fit();
        let props = node.props();
        let rules = |at_end: bool, on: Option<bool>| -> Vec<u16> {
            let rules = (on != Some(false))
                .then(|| context.resolver.settings().line_break_rules(at_end))
                .flatten();
            rules
                .map(|text| text.encode_utf16().collect())
                .unwrap_or_default()
        };
        let (not_at_start, not_at_end) = (rules(false, props.kinsoku), rules(true, props.kinsoku));
        let mut source = ParagraphSource::new(&builder.text, &builder.runs, mark.style.clone());
        source.right_to_left = props.right_to_left.unwrap_or(false);
        source.auto_space_letters = props.auto_space_letters.unwrap_or(true);
        source.auto_space_digits = props.auto_space_digits.unwrap_or(true);
        source.breaks = &builder.breaks;
        source.kinsoku = Kinsoku {
            not_at_start: &not_at_start,
            not_at_end: &not_at_end,
        };
        let text = context.text.shape(&source);
        let label = node
            .label
            .as_ref()
            .and_then(|label| label_shape(context, node, &label.text));
        Self {
            text,
            runs: builder.looks,
            changes: builder.changes,
            label,
            notes,
            floats,
            uses,
            live: live.clone(),
            mark,
            has_objects,
            fitted: node.fitted_height(context),
            room,
        }
    }

    pub fn is_for(&self, live: &Live) -> bool {
        self.uses.same(&self.live, live)
    }

    /// The offset in the shown text of an offset in the text of the paragraph.
    pub fn shown(&self, offset: usize) -> usize {
        let index = self
            .changes
            .partition_point(|change| (change.text as usize) < offset);
        let Some(change) = index.checked_sub(1).map(|index| self.changes[index]) else {
            return offset;
        };
        let (text, length) = (change.text as usize, change.text_length as usize);
        let shown = (change.shown + change.shown_length) as usize;
        // Inside of a changed piece there is no place; its end stands for it.
        shown + offset.saturating_sub(text + length)
    }

    /// The offset in the text of the paragraph of an offset in the shown text.
    pub fn offset(&self, shown: usize) -> usize {
        let index = self
            .changes
            .partition_point(|change| (change.shown as usize) < shown);
        let Some(change) = index.checked_sub(1).map(|index| self.changes[index]) else {
            return shown;
        };
        let inside = shown - change.shown as usize;
        let (text, length) = (change.text as usize, change.text_length as usize);
        let count = change.shown_length as usize;
        if inside < count && inside * 2 < count {
            return text;
        }
        text + length + inside.saturating_sub(count)
    }

    /// The offset of the character that is shown at an offset in the shown text.
    pub fn character(&self, shown: usize) -> usize {
        let index = self
            .changes
            .partition_point(|change| change.shown as usize <= shown);
        let Some(change) = index.checked_sub(1).map(|index| self.changes[index]) else {
            return shown;
        };
        let inside = shown - change.shown as usize;
        let count = change.shown_length as usize;
        if inside < count {
            return change.text as usize;
        }
        (change.text + change.text_length) as usize + inside - count
    }

    /// The look of what is in front of an offset in the shown text, or of the paragraph mark.
    pub fn look_at(&self, run: usize) -> &Rc<Look> {
        self.runs.get(run).map_or(&self.mark, |run| &run.look)
    }
}

fn label_shape(context: &Context, node: &ParagraphNode, text: &str) -> Option<LabelShape> {
    let label = node.label.as_ref()?;
    let props = context
        .resolver
        .number(&node.paragraph().mark, &node.format)?;
    let look = context.look_of(props);
    let units: Vec<u16> = text.encode_utf16().collect();
    let runs = [Run {
        length: units.len(),
        style: look.style.clone(),
        content: RunContent::Text,
    }];
    let mut source = ParagraphSource::new(&units, &runs, look.style.clone());
    source.right_to_left = node.props().right_to_left.unwrap_or(false);
    let shape = context.text.shape(&source);
    let mut options = LineOptions::new(1e6);
    if source.right_to_left {
        // The line is as wide as the text, so its left edge is the one of the text.
        options.width = shape.advance(0, units.len());
    }
    let line = shape.break_line(&context.text, 0, &options)?;
    let level =
        context
            .resolver
            .numbering()
            .level(label.list, label.level, context.resolver.styles());
    let picture = level
        .and_then(|(level, _)| level.picture)
        .map(|picture| picture as u32);
    Some(LabelShape {
        shape,
        line,
        look,
        picture,
    })
}

/// A colour for the revisions of an author; each author has the same one everywhere.
pub fn author_color(author: &str) -> Rgb {
    const COLORS: [Rgb; 8] = [
        [0xC0, 0x39, 0x2B],
        [0x1F, 0x6F, 0xB2],
        [0x2E, 0x8B, 0x57],
        [0x8E, 0x44, 0xAD],
        [0xB7, 0x6E, 0x00],
        [0x00, 0x80, 0x80],
        [0xA0, 0x30, 0x70],
        [0x50, 0x60, 0x20],
    ];
    let hash = author.bytes().fold(0u32, |hash, byte| {
        hash.wrapping_mul(31).wrapping_add(u32::from(byte))
    });
    COLORS[hash as usize % COLORS.len()]
}

/// The room of an object that has none.
pub(crate) const NO_ROOM: InlineObject = InlineObject {
    width: 0.0,
    ascent: 0.0,
    descent: 0.0,
};

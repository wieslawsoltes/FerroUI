//! `TextFrame`, `TextRange`, `Font`, `ParagraphFormat`, `BulletFormat`, `Ruler`, `TextEffectFormat` and
//! `TextStyles`

use crate::place::SheetPlace;
use crate::powerpoint::{failed, only_for};
use crate::shapes::{to_points, Shape, ShapeOf};
use crate::{
    application, common, count, host_object, keep, links, listed, place_of, slides, state, Member, PowerPoint, LIBRARY,
    MIXED,
};
use ferroui_drawingml::color::{ColorMap, DrawingColor};
use ferroui_drawingml::effect::Effects;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::geometry::TextWarp;
use ferroui_drawingml::properties::{ShapeProperties, ShapeStyle};
use ferroui_drawingml::text::{
    Autofit, Bullet, BulletColor, BulletFont, FontAlignment, Hyperlink, ListStyle, Paragraph, ParagraphProperties, Run,
    TextBody, TextFont, TextLayout, TextPosition, TextRange as Characters, UnderlineKind, VerticalText, WarpReference,
};
use ferroui_drawingml::theme::Theme;
use ferroui_geometry::{Matrix, Rect};
use ferroui_presentation::edit::{Selection, TextSelection};
use ferroui_presentation::model::TextStyles as StylesOfMaster;
use ferroui_presentation::render::SlideTime;
use ferroui_visualbasic_host::drawing::{
    add_ruler, ColorFormat, DrawnObject, Font2, ParagraphFormat2, Ruler, RulerNames, TextFrame2, TextRange2,
};
use ferroui_visualbasic_runtime::{format_value, Call, CallKind, ClassBuilder, Fault, Library, Object, Outcome, Value};
use std::rc::Rc;
use std::sync::Arc;

/// `TextFrame`
struct TextFrame(Shape);
host_object!(TextFrame, "TextFrame");

/// `TextRange`: some of the characters of a shape.
#[derive(Clone)]
pub(crate) struct TextRange {
    pub shape: Shape,
    /// The first character, in UTF-16 units; the end of a paragraph counts as one.
    start: usize,
    /// Without a length it goes to the end, wherever that is.
    length: Option<usize>,
    /// The members of `Paragraphs`, `Runs` and the like, which are ranges too: starts and lengths.
    parts: Option<Rc<[(usize, usize)]>>,
    /// Whether it is one of `Characters`, whose members are its characters.
    is_by_character: bool,
}
host_object!(TextRange, "TextRange");

/// Some characters of a shape or of a style, for the objects that say how they look.
#[derive(Clone)]
struct Look {
    app: PowerPoint,
    parent: Object,
    text: TextRange2,
}

/// `Font`, of a text or of its bullets.
struct Font {
    of: Look,
    is_bullet: bool,
}
host_object!(Font, "Font");

/// `ParagraphFormat`
struct ParagraphFormat(Look);
host_object!(ParagraphFormat, "ParagraphFormat");

/// `BulletFormat`
struct BulletFormat(Look);
host_object!(BulletFormat, "BulletFormat");

/// The names of the classes of a ruler.
static RULER: RulerNames = RulerNames {
    library: crate::LIBRARY,
    ruler: "Ruler",
    levels: "RulerLevels",
    level: "RulerLevel",
    stops: "TabStops",
    stop: "TabStop",
    level_count: 5,
};

/// `TextEffectFormat`
struct TextEffect(Shape);
host_object!(TextEffect, "TextEffectFormat");

macro_rules! member {
    ($type:ty, |$this:ident| $app:expr, $parent:expr) => {
        impl Member for $type {
            fn app(&self) -> &PowerPoint {
                let $this = self;
                $app
            }

            fn parent(&self) -> Object {
                let $this = self;
                $parent
            }
        }
    };
}
member!(TextFrame, |this| this.0.app(), Object::new(this.0.clone()));
member!(TextRange, |this| this.shape.app(), Object::new(TextFrame(this.shape.clone())));
member!(Font, |this| &this.of.app, this.of.parent.clone());
member!(ParagraphFormat, |this| &this.0.app, this.0.parent.clone());
member!(BulletFormat, |this| &this.0.app, Object::new(ParagraphFormat(this.0.clone())));
member!(TextEffect, |this| this.0.app(), Object::new(this.0.clone()));

pub(crate) fn frame(shape: &Shape) -> Object {
    Object::new(TextFrame(shape.clone()))
}

pub(crate) fn effect(shape: &Shape) -> Object {
    Object::new(TextEffect(shape.clone()))
}

/// Members that the class of all applications has: the name here, its type, and the name there.
fn forward<T: Member>(
    class: &mut ClassBuilder<'_, T>,
    other: fn(&T) -> Object,
    list: &[(&'static str, &'static str, &'static str)],
) {
    for (name, of, there) in list {
        // Members are found by their names in small letters.
        let (read, written) = (there.to_lowercase(), there.to_lowercase());
        class.member(CallKind::Get, format!("{name} As {of}"), move |call| {
            let object = other(crate::this::<T>(call)?);
            call.machine.invoke(&object, &read, CallKind::Get, &[])
        });
        class.member(CallKind::Let, format!("{name}(Value As {of})"), move |call| {
            let (value, object) = (call.plain(0)?, other(crate::this::<T>(call)?));
            call.machine.invoke(&object, &written, CallKind::Let, &[value])
        });
    }
}

/// The place of a character, where the end of a paragraph counts as one.
fn position(body: &TextBody, mut at: usize) -> TextPosition {
    for (index, paragraph) in body.paragraphs.iter().enumerate() {
        let length = paragraph.len();
        if at <= length || index + 1 == body.paragraphs.len() {
            return TextPosition::new(index, at.min(length));
        }
        at -= length + 1;
    }
    TextPosition::default()
}

/// The number of a character from the start of the text.
fn number(body: &TextBody, at: TextPosition) -> usize {
    body.paragraphs[..at.paragraph].iter().map(|paragraph| paragraph.len() + 1).sum::<usize>() + at.offset
}

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// Cuts a text in pieces, each with what follows it up to the next one.
fn pieces(text: &str, mut is_start: impl FnMut(Option<char>, char) -> bool) -> Vec<(usize, usize)> {
    let (mut parts, mut at, mut before): (Vec<(usize, usize)>, usize, Option<char>) = (Vec::new(), 0, None);
    for sign in text.chars() {
        if is_start(before, sign) || parts.is_empty() {
            parts.push((at, 0));
        }
        at += sign.len_utf16();
        if let Some(last) = parts.last_mut() {
            last.1 = at - last.0;
        }
        before = Some(sign);
    }
    parts
}

fn is_word_start(before: Option<char>, sign: char) -> bool {
    before.is_some_and(|before| {
        !sign.is_whitespace() && (before.is_whitespace() || before.is_alphanumeric() != sign.is_alphanumeric())
    })
}

impl TextRange {
    pub fn all(shape: &Shape) -> Self {
        Self { shape: shape.clone(), start: 0, length: None, parts: None, is_by_character: false }
    }

    /// Some characters from a place on, in UTF-16 units.
    pub fn span(shape: &Shape, start: usize, length: usize) -> Self {
        Self { shape: shape.clone(), start, length: Some(length), parts: None, is_by_character: false }
    }

    /// The text of some paragraphs, from the first to the last one.
    pub fn paragraphs_text(&self, first: usize, last: usize) -> Outcome<String> {
        let (start, length) = self.paragraphs_extent(first, last)?;
        self.part(start.saturating_sub(1), length).text()
    }

    /// The first character of some paragraphs, from 1, and how many they have.
    pub fn paragraphs_extent(&self, first: usize, last: usize) -> Outcome<(usize, usize)> {
        let body = self.shape.text()?;
        let end = last.min(body.paragraphs.len() - 1);
        let first = first.min(end);
        let start = number(&body, TextPosition::new(first, 0));
        Ok((start + 1, number(&body, TextPosition::new(end, body.paragraphs[end].len())) - start))
    }

    /// The links in the text: where each one is, as a start and a length.
    pub fn links(&self) -> Outcome<Vec<(usize, usize, Hyperlink)>> {
        let body = self.shape.text()?;
        let mut links: Vec<(usize, usize, Hyperlink)> = Vec::new();
        for (index, paragraph) in body.paragraphs.iter().enumerate() {
            let mut at = number(&body, TextPosition::new(index, 0));
            for run in &paragraph.runs {
                let length = run.len();
                if let Some(link) = &run.properties.click {
                    match links.last_mut() {
                        Some(last) if last.0 + last.1 == at && last.2 == *link => last.1 += length,
                        _ => links.push((at, length, link.clone())),
                    }
                }
                at += length;
            }
        }
        Ok(links)
    }

    /// The characters that are selected in the editor.
    pub fn of_selection(shape: &Shape, selection: TextSelection) -> Outcome<Self> {
        let (body, range) = (shape.text()?, selection.to_range());
        let (start, end) = (number(&body, body.clamp(range.start)), number(&body, body.clamp(range.end)));
        Ok(Self { shape: shape.clone(), start, length: Some(end - start), parts: None, is_by_character: false })
    }

    /// A part of it, from its own start.
    fn part(&self, start: usize, length: usize) -> Self {
        Self {
            shape: self.shape.clone(),
            start: self.start + start,
            length: Some(length),
            parts: None,
            is_by_character: false,
        }
    }

    /// The same characters for the members that all applications have.
    fn shared(&self) -> TextRange2 {
        let all = TextRange2::all(Rc::new(self.shape.clone()));
        match self.length {
            Some(length) => all.part(self.start, length),
            None => all,
        }
    }

    fn look(&self) -> Look {
        Look { app: self.app().clone(), parent: Object::new(self.clone()), text: self.shared() }
    }

    pub fn text(&self) -> Outcome<String> {
        self.shared().text()
    }

    pub fn set_text(&self, text: &str) -> Outcome<()> {
        self.shared().set_text(text)
    }

    /// The members: the parts, the characters, or only the range itself.
    fn count(&self) -> Outcome<usize> {
        match &self.parts {
            Some(parts) => Ok(parts.len()),
            None if self.is_by_character => Ok(self.extent()?.1),
            None => Ok(1),
        }
    }

    /// The start and the length.
    pub fn extent(&self) -> Outcome<(usize, usize)> {
        let length = units(&self.text()?);
        let all = units(&TextRange::all(&self.shape).text()?);
        Ok((self.start.min(all), length))
    }

    fn characters(&self, body: &TextBody) -> Outcome<Characters> {
        let (start, length) = self.extent()?;
        Ok(Characters::new(position(body, start), position(body, start + length)))
    }

    /// Runs commands of the editor with the characters selected.
    pub fn with_selected<T>(&self, work: impl FnOnce(&mut ferroui_presentation::edit::Editor) -> T) -> Outcome<T> {
        let range = self.characters(&self.shape.text()?)?;
        let selection = Selection::text(self.shape.text_place()?, TextSelection::range(range));
        self.shape.place.with_selection(selection, work)
    }

    /// Reads something of the text that is laid out. There is nothing when it is empty.
    fn laid<T>(&self, read: impl FnOnce(&TextLayout, Matrix) -> T) -> Outcome<Option<T>> {
        let place = self.shape.text_place()?;
        self.shape.place.look(|editor| {
            let view = editor.text_view(place)?;
            let layout = view.layout()?;
            Some(read(layout, layout.transform * view.to_sheet()))
        })
    }

    /// The box around the characters, on the sheet.
    fn bounds(&self) -> Outcome<Rect> {
        let range = self.characters(&self.shape.text()?)?;
        let bounds = self.laid(|layout, to_sheet| {
            let lines = layout.selection(range).into_iter();
            let lines: Vec<Rect> = match range.is_empty() {
                true => layout
                    .caret(range.start, false)
                    .map(|(top, end)| Rect::new(top.x, top.y, 0.0, end.y - top.y))
                    .into_iter()
                    .collect(),
                false => lines.collect(),
            };
            lines.into_iter().reduce(|one, two| one.union(two)).map(|bounds| bounds.transform_to_aabb(to_sheet))
        })?;
        Ok(bounds.flatten().unwrap_or_default())
    }

    /// The lines as they are seen.
    fn lines(&self) -> Outcome<Vec<(usize, usize)>> {
        let body = self.shape.text()?;
        let starts = self.laid(|layout, _| {
            let lines = layout.lines.iter();
            lines
                .map(|line| number(&body, TextPosition::new(line.paragraph, line.line.start as usize)))
                .collect::<Vec<_>>()
        })?;
        let starts = starts.unwrap_or_default();
        let (text, mut at) = (self.text()?, self.extent()?.0);
        Ok(pieces(&text, |_, sign| {
            let here = at;
            at += sign.len_utf16();
            starts.contains(&here)
        }))
    }

    fn runs(&self) -> Outcome<Vec<(usize, usize)>> {
        let (body, (from, _)) = (self.shape.text()?, self.extent()?);
        let (mut last, mut at, mut runs) = (usize::MAX, 0, Vec::new());
        let range = self.characters(&body)?;
        for (paragraph, length, _) in body.characters_in(range) {
            if paragraph != last {
                let offset = if paragraph == range.start.paragraph { range.start.offset } else { 0 };
                (last, at) = (paragraph, number(&body, TextPosition::new(paragraph, offset)) - from);
            }
            runs.push((at, length));
            at += length;
        }
        runs.retain(|run| run.1 > 0);
        Ok(runs)
    }

    /// Some of the pieces, by the number of the first one and how many they are.
    fn several(&self, call: &mut Call<'_>, parts: Vec<(usize, usize)>) -> Outcome {
        let start = if parts.is_empty() { self.extent()?.1 } else { 0 };
        if !call.has(0) && !call.has(1) {
            let parts = Some(parts.into());
            return Ok(Object::new(Self { parts, ..self.clone() }).into());
        }
        let first = usize::try_from(call.long_or(0, 1)? - 1).map_err(|_| Fault::argument())?;
        let wanted = usize::try_from(call.long_or(1, 1)?).map_err(|_| Fault::argument())?;
        // What is behind the end is empty.
        let Some(begin) = parts.get(first) else {
            let end = parts.last().map_or(start, |last| last.0 + last.1);
            return Ok(Object::new(self.part(end, 0)).into());
        };
        let last = parts[(first + wanted.max(1) - 1).min(parts.len() - 1)];
        Ok(Object::new(self.part(begin.0, last.0 + last.1 - begin.0)).into())
    }

    fn insert(&self, text: &str, is_behind: bool) -> Outcome {
        let (start, length) = self.extent()?;
        let at = if is_behind { start + length } else { start };
        self.shape.change_text(&mut |body| {
            let place = position(body, at);
            let range = Characters::new(position(body, start), position(body, start + length));
            let looks = if length > 0 { body.characters_in(range) } else { Vec::new() };
            let look = if is_behind { looks.last() } else { looks.first() };
            body.insert(place, text, look.map(|look| look.2.clone()));
        })?;
        let length = units(&text.replace("\r\n", "\r"));
        Ok(Object::new(Self { start: at, length: Some(length), ..Self::all(&self.shape) }).into())
    }

    /// Looks for a text behind a character, and gives the range that it is at.
    fn find(&self, what: &str, after: usize, matches_case: bool, is_whole: bool) -> Outcome<Option<Self>> {
        let fold = |text: &str| -> String {
            // What gets longer in lower case stays, so that the places are right.
            let lower = |sign: char| {
                Some(sign.to_lowercase()).filter(|lower| lower.len() == 1).and_then(|mut lower| lower.next())
            };
            if matches_case {
                text.into()
            } else {
                text.chars().map(|sign| lower(sign).unwrap_or(sign)).collect()
            }
        };
        let (text, what) = (fold(&self.text()?), fold(what));
        let is_letter = |sign: Option<char>| sign.is_some_and(char::is_alphanumeric);
        let places = text.match_indices(&what).filter(|(at, found)| {
            let (before, behind) = (&text[..*at], &text[at + found.len()..]);
            !is_whole || (!is_letter(before.chars().next_back()) && !is_letter(behind.chars().next()))
        });
        let mut places = places.map(|(at, _)| units(&text[..at]));
        Ok(places.find(|at| *at >= after && !what.is_empty()).map(|at| self.part(at, units(&what))))
    }
}

/// The fields of dates by the numbers of `PpDateTimeFormat`.
pub(crate) fn date_field(number: i32) -> Outcome<String> {
    match number {
        1..=13 => Ok(format!("datetime{number}")),
        14 => Ok("datetimeFigureOut".into()),
        _ => Err(Fault::argument()),
    }
}

fn add_frame(library: &mut Library) {
    fn shared(this: &TextFrame) -> Object {
        Object::new(TextFrame2(Rc::new(this.0.clone())))
    }
    library.class::<TextFrame>("TextFrame", |class| {
        common(class);
        forward(
            class,
            shared,
            &[
                ("MarginLeft", "Single", "MarginLeft"),
                ("MarginRight", "Single", "MarginRight"),
                ("MarginTop", "Single", "MarginTop"),
                ("MarginBottom", "Single", "MarginBottom"),
                ("WordWrap", "MsoTriState", "WordWrap"),
                ("Orientation", "MsoTextOrientation", "Orientation"),
                ("VerticalAnchor", "MsoVerticalAnchor", "VerticalAnchor"),
                ("HorizontalAnchor", "MsoHorizontalAnchor", "HorizontalAnchor"),
            ],
        );
        class
            .get("TextRange As TextRange", |_, this| {
                this.0.text()?;
                Ok(Object::new(TextRange::all(&this.0)).into())
            })
            .get("HasText As MsoTriState", |_, this| Ok(state(!this.0.text()?.is_empty())))
            .method("DeleteText", |_, this| TextRange::all(&this.0).shared().set_text(""))
            .get("AutoSize As PpAutoSize", |_, this| {
                Ok(Value::Long(match this.0.text()?.properties.autofit {
                    None | Some(Autofit::None) => 0,
                    Some(Autofit::Shape) => 1,
                    // Text that shrinks is known only to `TextFrame2`.
                    Some(Autofit::Shrink { .. }) => MIXED,
                }))
            })
            .set("AutoSize(Value As PpAutoSize)", |call, this| {
                let fit = match call.long(0)? {
                    0 => Autofit::None,
                    1 => Autofit::Shape,
                    _ => return Err(Fault::argument()),
                };
                this.0.change_text(&mut |body| Arc::make_mut(&mut body.properties).autofit = Some(fit))
            })
            .get("Ruler As Ruler", |_, this| Ok(TextRange::all(&this.0).look().ruler().into()));
    });
}

fn add_range(library: &mut Library) {
    fn shared(this: &TextRange) -> Object {
        Object::new(ParagraphFormat2::of(this.shared()))
    }
    library.class::<TextRange>("TextRange", |class| {
        common(class);
        class
            .get("Text As String", |_, this| Ok(Value::text(this.text()?)))
            .is_default()
            .set("Text(Value As String)", |call, this| {
                let text = call.string(0)?;
                this.shared().set_text(&text)
            })
            .get("Start As Long", |_, this| Ok(count(this.extent()?.0 + 1)))
            .get("Length As Long", |_, this| Ok(count(this.extent()?.1)))
            .get("Count As Long", |_, this| Ok(count(this.count()?)))
            .function("Item(Index As Long) As TextRange", |call, this| {
                let at = place_of(call, 0, "TextRange", this.count()?, |_| String::new())?;
                let part = this.parts.as_ref().map(|parts| parts[at]);
                let part = part.or_else(|| this.is_by_character.then_some((at, 1)));
                Ok(Object::new(part.map_or_else(|| this.clone(), |(start, length)| this.part(start, length))).into())
            })
            .items(|_, this| {
                let of_part =
                    |(start, length): (usize, usize)| -> Value { Object::new(this.part(start, length)).into() };
                Ok(listed(match &this.parts {
                    Some(parts) => parts.iter().copied().map(of_part).collect(),
                    None if this.is_by_character => (0..this.count()?).map(|at| of_part((at, 1))).collect(),
                    None => vec![Object::new(this.clone()).into()],
                }))
            })
            .function("Characters([Start As Long], [Length As Long]) As TextRange", |call, this| {
                let all = this.extent()?.1;
                let start = usize::try_from(call.long_or(0, 1)? - 1).map_err(|_| Fault::argument())?;
                let usual = if call.has(0) { 1 } else { i32::try_from(all).unwrap_or(i32::MAX) };
                let length = usize::try_from(call.long_or(1, usual)?).map_err(|_| Fault::argument())?;
                let start = start.min(all);
                let range = TextRange { is_by_character: true, ..this.part(start, length.min(all - start)) };
                Ok(Object::new(range).into())
            })
            .function("Paragraphs([Start As Long], [Length As Long]) As TextRange", |call, this| {
                let text = this.text()?;
                let mut parts = pieces(&text, |before, _| before == Some('\r'));
                if text.is_empty() || text.ends_with('\r') {
                    // The last paragraph can be empty.
                    parts.push((units(&text), 0));
                }
                this.several(call, parts)
            })
            .function("Lines([Start As Long], [Length As Long]) As TextRange", |call, this| {
                let parts = this.lines()?;
                this.several(call, parts)
            })
            .function("Sentences([Start As Long], [Length As Long]) As TextRange", |call, this| {
                let mut is_over = false;
                let parts = pieces(&this.text()?, |before, sign| {
                    is_over = matches!(before, Some('.' | '!' | '?' | '\r'))
                        || is_over && before.is_some_and(char::is_whitespace);
                    is_over && !sign.is_whitespace()
                });
                this.several(call, parts)
            })
            .function("Words([Start As Long], [Length As Long]) As TextRange", |call, this| {
                let parts = pieces(&this.text()?, is_word_start);
                this.several(call, parts)
            })
            .function("Runs([Start As Long], [Length As Long]) As TextRange", |call, this| {
                let parts = this.runs()?;
                this.several(call, parts)
            })
            .get("Font As Font", |_, this| Ok(Object::new(Font { of: this.look(), is_bullet: false }).into()))
            .get("ParagraphFormat As ParagraphFormat", |_, this| Ok(Object::new(ParagraphFormat(this.look())).into()))
            .get("ActionSettings As ActionSettings", |_, this| {
                Ok(links::actions(links::LinkOf::Text(this.clone())).into())
            });
        forward(class, shared, &[("IndentLevel", "Long", "IndentLevel")]);
        add_places(class);
        add_changes(class);
    });
}

fn add_places(class: &mut ClassBuilder<'_, TextRange>) {
    fn single(value: f64) -> Value {
        Value::Single(value as f32)
    }
    class
        .get("BoundLeft As Single", |_, this| Ok(single(to_points(this.bounds()?.top_left()).0)))
        .get("BoundTop As Single", |_, this| Ok(single(to_points(this.bounds()?.top_left()).1)))
        .get("BoundWidth As Single", |_, this| Ok(single(this.bounds()?.width * 0.75)))
        .get("BoundHeight As Single", |_, this| Ok(single(this.bounds()?.height * 0.75)))
        .method(
            "RotatedBounds(ByRef X1 As Single, ByRef Y1 As Single, ByRef X2 As Single, ByRef Y2 As Single, \
             ByRef X3 As Single, ByRef Y3 As Single, ByRef x4 As Single, ByRef y4 As Single)",
            |call, this| {
                let range = this.characters(&this.shape.text()?)?;
                let corners = this.laid(|layout, to_sheet| {
                    let bounds = layout.selection(range).into_iter().reduce(|one, two| one.union(two))?;
                    let corners = [bounds.top_left(), bounds.top_right(), bounds.bottom_right(), bounds.bottom_left()];
                    Some(corners.map(|corner| to_points(corner * to_sheet)))
                })?;
                for (at, (x, y)) in corners.flatten().unwrap_or_default().into_iter().enumerate() {
                    call.set(2 * at, single(x));
                    call.set(2 * at + 1, single(y));
                }
                Ok(())
            },
        )
        .method("Select", |_, this| {
            let range = this.characters(&this.shape.text()?)?;
            let (place, sheet) = (this.shape.text_place()?, &this.shape.place);
            sheet.deck.editor(|editor| {
                if editor.view() != sheet.find(editor.document())? {
                    return Err(failed("TextRange.Select : Invalid request.  The view of the text must be active."));
                }
                editor.select(Selection::text(place, TextSelection::range(range)));
                Ok(())
            })?
        });
}

/// A date of the clock, in days since 30 December 1899.
fn now(date: f64) -> SlideTime {
    let text = format_value(&Value::Date(date), "yyyy m d h n s").unwrap_or_default().to_string();
    let mut parts = text.split(' ').map(|part| part.parse::<u16>().unwrap_or(0));
    let mut next = || parts.next().unwrap_or(0);
    let year = i32::from(next());
    let mut small = || u8::try_from(next()).unwrap_or(0);
    SlideTime { year, month: small(), day: small(), hour: small(), minute: small(), second: small() }
}

fn add_changes(class: &mut ClassBuilder<'_, TextRange>) {
    class
        .function("InsertAfter([NewText As String]) As TextRange", |call, this| {
            let text = if call.has(0) { call.string(0)? } else { String::new() };
            this.insert(&text, true)
        })
        .function("InsertBefore([NewText As String]) As TextRange", |call, this| {
            let text = if call.has(0) { call.string(0)? } else { String::new() };
            this.insert(&text, false)
        })
        .function(
            "InsertDateTime(DateTimeFormat As PpDateTimeFormat, [InsertAsField As MsoTriState]) As TextRange",
            |call, this| {
                let (kind, is_field) = (date_field(call.long(0)?)?, call.flag_or(1, false)?);
                let start = this.extent()?.0;
                let text = now(call.machine.environment().now()).format(&kind).unwrap_or_default();
                this.with_selected(|editor| editor.insert_field(&kind, &text))?;
                let length = units(&text);
                let range = TextRange { start, length: Some(length), ..TextRange::all(&this.shape) };
                if !is_field {
                    let text = range.text()?;
                    range.shared().set_text(&text)?;
                }
                Ok(Object::new(range).into())
            },
        )
        .function("InsertSlideNumber As TextRange", |_, this| {
            let (start, text) = (this.extent()?.0, "‹#›");
            this.with_selected(|editor| editor.insert_field("slidenum", text))?;
            Ok(Object::new(TextRange { start, length: Some(units(text)), ..TextRange::all(&this.shape) }).into())
        })
        .function(
            "InsertSymbol(FontName As String, CharNumber As Long, [Unicode As MsoTriState]) As TextRange",
            |call, this| {
                let (font, number) = (TextFont::new(&call.string(0)?), call.long(1)?);
                let sign = char::from_u32(number.rem_euclid(0x1_0000) as u32).ok_or_else(Fault::argument)?;
                let start = this.extent()?.0;
                this.shared().set_text(&sign.to_string())?;
                let range = TextRange { start, length: Some(sign.len_utf16()), ..TextRange::all(&this.shape) };
                range.shared().change_look(|look| (look.latin, look.symbol) = (Some(font.clone()), Some(font.clone())))?;
                Ok(Object::new(range).into())
            },
        )
        .method("Delete", |_, this| this.shared().set_text(""))
        .method("Copy", |_, this| {
            let clip = this.with_selected(|editor| editor.copy())?;
            *this.app().0.clip.borrow_mut() = clip.map(Rc::new);
            Ok(())
        })
        .method("Cut", |_, this| {
            let clip = this.with_selected(|editor| editor.cut())?;
            *this.app().0.clip.borrow_mut() = clip.map(Rc::new);
            Ok(())
        })
        .function("Paste As TextRange", |_, this| {
            let clip = this.app().0.clip.borrow().clone();
            let clip = clip.ok_or_else(|| failed("TextRange.Paste : Invalid request.  Clipboard is empty."))?;
            let (start, old) = this.extent()?;
            let all = TextRange::all(&this.shape);
            let before = all.extent()?.1;
            this.with_selected(|editor| editor.paste(&clip, ferroui_presentation::model::PasteLook::Destination))?;
            let length = (all.extent()?.1 + old).saturating_sub(before);
            Ok(Object::new(TextRange { start, length: Some(length), ..all }).into())
        })
        .function(
            "PasteSpecial([DataType As PpPasteDataType], [DisplayAsIcon As MsoTriState], [IconFileName As String], \
             [IconIndex As Long], [IconLabel As String], [Link As MsoTriState]) As TextRange",
            |_, this| {
                let clip = this.app().0.clip.borrow().clone();
                let clip = clip.ok_or_else(|| failed("TextRange.PasteSpecial : Invalid request.  Clipboard is empty."))?;
                let (start, text) = (this.extent()?.0, clip.text().replace('\n', "\r"));
                this.shared().set_text(&text)?;
                Ok(Object::new(TextRange { start, length: Some(units(&text)), ..TextRange::all(&this.shape) }).into())
            },
        )
        .function("TrimText As TextRange", |_, this| {
            let text = this.text()?;
            let start = units(&text) - units(text.trim_start());
            Ok(Object::new(this.part(start, units(text.trim()))).into())
        })
        .method("ChangeCase(Type As PpChangeCase)", |call, this| {
            let (kind, range) = (call.plain(0)?, Object::new(this.shared()));
            call.machine.invoke(&range, "changecase", CallKind::Method, &[kind]).map(drop)
        })
        .method("AddPeriods", |_, this| {
            let (from, parts) = (this.extent()?.0, pieces(&this.text()?, |before, _| before == Some('\r')));
            // From the end, so that the places before stay right.
            for (start, length) in parts.into_iter().rev() {
                let text = this.part(start, length).text()?;
                let own = text.trim_end();
                if !own.is_empty() && !own.ends_with(['.', '!', '?', ':', ';', ',', '\u{2026}', '\u{3002}']) {
                    let at = from + start + units(own) - 1;
                    TextRange { start: at, length: Some(1), ..TextRange::all(&this.shape) }.insert(".", true)?;
                }
            }
            Ok(())
        })
        .method("RemovePeriods", |_, this| {
            let parts = pieces(&this.text()?, |before, _| before == Some('\r'));
            for (start, length) in parts.into_iter().rev() {
                let text = this.part(start, length).text()?;
                let own = text.trim_end();
                if own.ends_with('.') {
                    this.part(start + units(own) - 1, 1).shared().set_text("")?;
                }
            }
            Ok(())
        })
        .function(
            "Find(FindWhat As String, [After As Long], [MatchCase As MsoTriState], [WholeWords As MsoTriState]) As TextRange",
            |call, this| {
                let (what, after) = (call.string(0)?, usize::try_from(call.long_or(1, 0)?).unwrap_or(0));
                let found = this.find(&what, after, call.flag_or(2, false)?, call.flag_or(3, false)?)?;
                Ok(found.map_or(Value::NOTHING, |found| Object::new(found).into()))
            },
        )
        .function(
            "Replace(FindWhat As String, ReplaceWhat As String, [After As Long], [MatchCase As MsoTriState], \
             [WholeWords As MsoTriState]) As TextRange",
            |call, this| {
                let (what, with) = (call.string(0)?, call.string(1)?);
                let after = usize::try_from(call.long_or(2, 0)?).unwrap_or(0);
                let found = this.find(&what, after, call.flag_or(3, false)?, call.flag_or(4, false)?)?;
                let Some(found) = found else { return Ok(Value::NOTHING) };
                found.shared().set_text(&with)?;
                Ok(Object::new(TextRange { length: Some(units(&with)), ..found }).into())
            },
        )
        .get("LanguageID As MsoLanguageID", |_, this| {
            let language = this.shared().common_look(|look| look.language.clone())?;
            Ok(Value::Long(match language {
                None => MIXED,
                Some(None) => 1_033,
                Some(Some(tag)) => crate::languages::number(&tag).unwrap_or(0),
            }))
        })
        .set("LanguageID(Value As MsoLanguageID)", |call, this| {
            let tag = crate::languages::tag(call.long(0)?).ok_or_else(Fault::argument)?;
            this.shared().change_look(|look| look.language = Some(tag.into()))
        });
}

impl Look {
    fn ruler(self) -> Object {
        Object::new(Ruler::of(self.text, self.parent, &RULER))
    }

    fn font(&self) -> Object {
        Object::new(Font2::of(self.text.clone()))
    }

    fn body(&self) -> Outcome<TextBody> {
        self.text.object().text()
    }

    fn paragraph<T>(&self, read: impl FnOnce(&ParagraphProperties) -> T) -> Outcome<T> {
        let body = self.body()?;
        let index = self.text.paragraphs_in(&body).start;
        Ok(read(&body.paragraphs[index].properties))
    }
}

fn add_font(library: &mut Library) {
    library.class::<Font>("Font", |class| {
        common(class);
        forward(
            class,
            |this| this.of.font(),
            &[
                ("Bold", "MsoTriState", "Bold"),
                ("Italic", "MsoTriState", "Italic"),
                ("Size", "Single", "Size"),
                ("Subscript", "MsoTriState", "Subscript"),
                ("Superscript", "MsoTriState", "Superscript"),
                ("BaselineOffset", "Single", "BaselineOffset"),
                ("NameAscii", "String", "NameAscii"),
                ("NameOther", "String", "NameOther"),
                ("NameFarEast", "String", "NameFarEast"),
                ("NameComplexScript", "String", "NameComplexScript"),
            ],
        );
        keep(class, &[("Emboss", "MsoTriState", 0), ("AutoRotateNumbers", "MsoTriState", 0)]);
        class
            .get("Name As String", |call, this| {
                if this.is_bullet {
                    if let Some(BulletFont::Own(font)) = this.of.paragraph(|own| own.bullet_font.clone())? {
                        return Ok(Value::text(&*font.typeface));
                    }
                }
                let font = this.of.font();
                let name = call.machine.invoke(&font, "name", CallKind::Get, &[])?;
                // A font of the theme is named as it is.
                let (theme, _) = this.of.text.object().theme()?;
                let typeface = name.to_str()?;
                Ok(theme.fonts.resolve(&typeface, None).map_or_else(|| name.clone(), Value::text))
            })
            .is_default()
            .set("Name(Value As String)", |call, this| {
                let name = call.string(0)?;
                if this.is_bullet {
                    let font = Some(BulletFont::Own(TextFont::new(&name)));
                    return this.of.text.change_paragraphs(|own| own.bullet_font.clone_from(&font));
                }
                let font = this.of.font();
                call.machine.invoke(&font, "name", CallKind::Let, &[Value::text(name)]).map(drop)
            })
            .get("Underline As MsoTriState", |call, this| {
                let font = this.of.font();
                let line = call.machine.invoke(&font, "underlinestyle", CallKind::Get, &[])?.to_i32()?;
                Ok(Value::Long(if line == MIXED { MIXED } else { -i32::from(line != 0) }))
            })
            .set("Underline(Value As MsoTriState)", |call, this| {
                let font = this.of.font();
                let is_on = crate::flag(call, 0, || {
                    Ok(this
                        .of
                        .text
                        .common_look(|look| look.underline.is_some_and(|line| line != UnderlineKind::None))?
                        == Some(true))
                })?;
                // One straight line has the number 2.
                let line = Value::Long(if is_on { 2 } else { 0 });
                call.machine.invoke(&font, "underlinestyle", CallKind::Let, &[line]).map(drop)
            })
            .get("Shadow As MsoTriState", |_, this| {
                let has =
                    |effects: &Option<Arc<Effects>>| effects.as_ref().is_some_and(|own| own.outer_shadow.is_some());
                Ok(crate::mixed(this.of.text.common_look(|look| has(&look.effects))?))
            })
            .set("Shadow(Value As MsoTriState)", |call, this| {
                let (font, is_on) = (this.of.font(), call.plain(0)?);
                let shadow = call.machine.invoke(&font, "shadow", CallKind::Get, &[])?.to_object()?;
                call.machine.invoke(&shadow, "visible", CallKind::Let, &[is_on]).map(drop)
            })
            .get("Color As ColorFormat", |_, this| {
                let (own, other) = (this.of.clone(), this.of.clone());
                let is_bullet = this.is_bullet;
                let read = move |_: &dyn DrawnObject| {
                    if is_bullet {
                        if let Some(BulletColor::Own(color)) = own.paragraph(|own| own.bullet_color.clone())? {
                            return Ok(Some(color));
                        }
                    }
                    let fill = own.text.first_look()?.fill;
                    Ok(fill.and_then(|fill| match fill {
                        Fill::Solid(color) => Some(color),
                        Fill::Gradient(gradient) => gradient.stops.first().map(|stop| stop.color.clone()),
                        _ => None,
                    }))
                };
                let write = move |_: &dyn DrawnObject, color: DrawingColor| match is_bullet {
                    true => {
                        other.text.change_paragraphs(|own| own.bullet_color = Some(BulletColor::Own(color.clone())))
                    }
                    false => other.text.change_look(|look| look.fill = Some(Fill::Solid(color.clone()))),
                };
                Ok(Object::new(ColorFormat::new(this.of.text.object(), read, write)).into())
            })
            .get("Embedded As MsoTriState", |_, _| Ok(state(false)))
            .get("Embeddable As MsoTriState", |_, _| Ok(state(false)));
    });
}

fn add_paragraph(library: &mut Library) {
    library.class::<ParagraphFormat>("ParagraphFormat", |class| {
        common(class);
        forward(
            class,
            |this| Object::new(ParagraphFormat2::of(this.0.text.clone())),
            &[
                ("Alignment", "PpParagraphAlignment", "Alignment"),
                ("SpaceBefore", "Single", "SpaceBefore"),
                ("SpaceAfter", "Single", "SpaceAfter"),
                ("SpaceWithin", "Single", "SpaceWithin"),
                ("LineRuleBefore", "MsoTriState", "LineRuleBefore"),
                ("LineRuleAfter", "MsoTriState", "LineRuleAfter"),
                ("LineRuleWithin", "MsoTriState", "LineRuleWithin"),
                ("TextDirection", "PpDirection", "TextDirection"),
            ],
        );
        class
            .get("Bullet As BulletFormat", |_, this| Ok(Object::new(BulletFormat(this.0.clone())).into()))
            .get("BaseLineAlignment As PpBaselineAlignment", |_, this| {
                Ok(Value::Long(match this.0.paragraph(|own| own.font_alignment)? {
                    None | Some(FontAlignment::Baseline) => 1,
                    Some(FontAlignment::Top) => 2,
                    Some(FontAlignment::Center) => 3,
                    Some(FontAlignment::Bottom) => 4,
                    Some(FontAlignment::Auto) => 5,
                }))
            })
            .set("BaseLineAlignment(Value As PpBaselineAlignment)", |call, this| {
                let alignment = match call.long(0)? {
                    1 => FontAlignment::Baseline,
                    2 => FontAlignment::Top,
                    3 => FontAlignment::Center,
                    4 => FontAlignment::Bottom,
                    5 => FontAlignment::Auto,
                    _ => return Err(Fault::argument()),
                };
                this.0.text.change_paragraphs(|own| own.font_alignment = Some(alignment))
            });
        type Flag = (&'static str, fn(&mut ParagraphProperties) -> &mut Option<bool>, bool);
        const FLAGS: [Flag; 3] = [
            ("FarEastLineBreakControl", |own| &mut own.east_asian_break, true),
            ("HangingPunctuation", |own| &mut own.hanging_punctuation, true),
            ("WordWrap", |own| &mut own.latin_break, false),
        ];
        for (name, field, usual) in FLAGS {
            class.member(CallKind::Get, format!("{name} As MsoTriState"), move |call| {
                let this = crate::this::<ParagraphFormat>(call)?;
                Ok(state(this.0.paragraph(|own| field(&mut own.clone()).unwrap_or(usual))?))
            });
            class.member(CallKind::Let, format!("{name}(Value As MsoTriState)"), move |call| {
                let is_on = call.flag(0)?;
                let this = crate::this::<ParagraphFormat>(call)?;
                this.0.text.change_paragraphs(|own| *field(own) = Some(is_on)).map(|()| Value::Empty)
            });
        }
    });
}

fn add_bullet(library: &mut Library) {
    library.class::<BulletFormat>("BulletFormat", |class| {
        common(class);
        forward(
            class,
            |this| ParagraphFormat2::bullet_of(this.0.text.clone()),
            &[
                ("Visible", "MsoTriState", "Visible"),
                ("Type", "PpBulletType", "Type"),
                ("Style", "PpNumberedBulletStyle", "Style"),
                ("StartValue", "Long", "StartValue"),
                ("RelativeSize", "Single", "RelativeSize"),
                ("Character", "Long", "Character"),
                ("UseTextColor", "MsoTriState", "UseTextColor"),
                ("UseTextFont", "MsoTriState", "UseTextFont"),
            ],
        );
        class
            .get("Number As Long", |_, this| {
                let body = this.0.body()?;
                let at = this.0.text.paragraphs_in(&body).start;
                Ok(Value::Long(number_of_paragraph(&body, at)))
            })
            .get("Font As Font", |_, this| Ok(Object::new(Font { of: this.0.clone(), is_bullet: true }).into()))
            .method("Picture(Picture As String)", |call, this| {
                let path = call.string(0)?;
                let data: Arc<[u8]> = crate::presentations::read_file(call.machine, &path)?.into();
                let blip = this.0.text.object().add_picture(&data)?;
                this.0.text.change_paragraphs(|own| own.bullet = Some(Bullet::Picture(Box::new(blip.clone()))))
            });
    });
}

/// The number in front of a paragraph, as numbers go on over the levels below.
fn number_of_paragraph(body: &TextBody, at: usize) -> i32 {
    let own = &body.paragraphs[at].properties;
    let Some(Bullet::Auto { scheme, start }) = &own.bullet else { return 0 };
    let mut number = start.unwrap_or(1) as i32;
    for before in body.paragraphs[..at].iter().rev() {
        let level = before.properties.level();
        if level > own.level() || before.is_empty() {
            continue;
        }
        let is_same = matches!(&before.properties.bullet, Some(Bullet::Auto { scheme: other, .. }) if other == scheme);
        if level < own.level() || !is_same {
            break;
        }
        number += 1;
    }
    number
}

/// The forms of texts by the numbers of `MsoPresetTextEffectShape`, from 1.
const WARPS: [&str; 40] = [
    "textPlain",
    "textStop",
    "textTriangle",
    "textTriangleInverted",
    "textChevron",
    "textChevronInverted",
    "textRingInside",
    "textRingOutside",
    "textArchUp",
    "textArchDown",
    "textCircle",
    "textButton",
    "textArchUpPour",
    "textArchDownPour",
    "textCirclePour",
    "textButtonPour",
    "textCurveUp",
    "textCurveDown",
    "textCanUp",
    "textCanDown",
    "textWave1",
    "textWave2",
    "textDoubleWave1",
    "textWave4",
    "textInflate",
    "textDeflate",
    "textInflateBottom",
    "textDeflateBottom",
    "textInflateTop",
    "textDeflateTop",
    "textDeflateInflate",
    "textDeflateInflateDeflate",
    "textFadeRight",
    "textFadeLeft",
    "textFadeUp",
    "textFadeDown",
    "textSlantUp",
    "textSlantDown",
    "textCascadeUp",
    "textCascadeDown",
];

fn add_effect(library: &mut Library) {
    fn font(this: &TextEffect) -> Object {
        TextRange::all(&this.0).look().font()
    }
    library.class::<TextEffect>("TextEffectFormat", |class| {
        common(class);
        forward(
            class,
            font,
            &[
                ("FontBold", "MsoTriState", "Bold"),
                ("FontItalic", "MsoTriState", "Italic"),
                ("FontName", "String", "Name"),
                ("FontSize", "Single", "Size"),
            ],
        );
        forward(
            class,
            |this| Object::new(ParagraphFormat2::of(TextRange::all(&this.0).shared())),
            &[("Alignment", "MsoTextEffectAlignment", "Alignment")],
        );
        keep(class, &[("NormalizedHeight", "MsoTriState", 0), ("PresetTextEffect", "MsoPresetTextEffect", 0)]);
        class
            .get("Text As String", |_, this| Ok(Value::text(TextRange::all(&this.0).text()?)))
            .set("Text(Value As String)", |call, this| {
                let text = call.string(0)?;
                TextRange::all(&this.0).shared().set_text(&text)
            })
            .get("PresetShape As MsoPresetTextEffectShape", |_, this| {
                let warp = this.0.text()?.properties.warp.as_ref().and_then(|own| own.warp);
                let at = warp.and_then(|warp| WARPS.iter().position(|known| *known == warp.name()));
                Ok(Value::Long(at.map_or(MIXED, |at| at as i32 + 1)))
            })
            .set("PresetShape(Value As MsoPresetTextEffectShape)", |call, this| {
                let at = usize::try_from(call.long(0)? - 1).map_err(|_| Fault::argument())?;
                let warp = WarpReference::new(TextWarp::from_name(WARPS.get(at).ok_or_else(Fault::argument)?));
                this.0.change_text(&mut |body| Arc::make_mut(&mut body.properties).warp = Some(Arc::new(warp.clone())))
            })
            .get("Tracking As Single", |_, this| {
                let look = TextRange::all(&this.0).shared().first_look()?;
                let size = f64::from(look.size.unwrap_or(1_800));
                Ok(Value::Single((1.0 + f64::from(look.spacing.unwrap_or(0)) * 2.0 / size) as f32))
            })
            .set("Tracking(Value As Single)", |call, this| {
                let share = call.number(0)?.clamp(0.0, 5.0) - 1.0;
                let text = TextRange::all(&this.0).shared();
                let size = f64::from(text.first_look()?.size.unwrap_or(1_800));
                text.change_look(|look| look.spacing = Some((share * size / 2.0).round() as i32))
            })
            .get("KernedPairs As MsoTriState", |_, this| {
                let kerning =
                    TextRange::all(&this.0).shared().common_look(|look| look.kerning.is_some_and(|size| size > 0))?;
                Ok(crate::mixed(kerning))
            })
            .set("KernedPairs(Value As MsoTriState)", |call, this| {
                let size = if call.flag(0)? { 1_200 } else { 0 };
                TextRange::all(&this.0).shared().change_look(|look| look.kerning = Some(size))
            })
            .get("RotatedChars As MsoTriState", |_, this| {
                Ok(state(this.0.text()?.properties.vertical() == VerticalText::Stacked))
            })
            .method("ToggleVerticalText", |_, this| {
                let is_stacked = this.0.text()?.properties.vertical() == VerticalText::Stacked;
                let direction = if is_stacked { VerticalText::Horizontal } else { VerticalText::Stacked };
                this.0.change_text(&mut |body| Arc::make_mut(&mut body.properties).vertical = Some(direction))
            });
    });
}

/// `TextStyles` of a master
struct TextStyles(SheetPlace);
host_object!(TextStyles, "TextStyles");

/// `TextStyle`: that of other texts, of titles or of bodies, from 0.
#[derive(Clone)]
struct TextStyle(SheetPlace, usize);
host_object!(TextStyle, "TextStyle");

/// `TextStyleLevels`
struct TextStyleLevels(TextStyle);
host_object!(TextStyleLevels, "TextStyleLevels");

/// `TextStyleLevel`, from 0.
#[derive(Clone)]
struct TextStyleLevel(TextStyle, usize);
host_object!(TextStyleLevel, "TextStyleLevel");

member!(TextStyles, |this| this.0.app(), slides::sheet_object(&this.0));
member!(TextStyle, |this| this.0.app(), Object::new(TextStyles(this.0.clone())));
member!(TextStyleLevels, |this| this.0 .0.app(), Object::new(this.0.clone()));
member!(TextStyleLevel, |this| this.0 .0.app(), Object::new(TextStyleLevels(this.0.clone())));

pub(crate) fn styles(place: &SheetPlace) -> Object {
    Object::new(TextStyles(place.clone()))
}

fn list_of(styles: &mut StylesOfMaster, which: usize) -> &mut Arc<ListStyle> {
    match which {
        0 => &mut styles.other,
        1 => &mut styles.title,
        _ => &mut styles.body,
    }
}

impl TextStyleLevel {
    fn look(&self) -> Look {
        let text = TextRange2::all(Rc::new(self.clone()));
        Look { app: self.app().clone(), parent: Object::new(self.clone()), text }
    }
}

/// A level of a style is changed like a text with one paragraph of that level.
impl DrawnObject for TextStyleLevel {
    fn library(&self) -> &'static str {
        LIBRARY
    }

    fn application(&self) -> Object {
        application::object(self.app())
    }

    fn parent(&self) -> Object {
        Object::new(self.clone())
    }

    fn theme(&self) -> Outcome<(Rc<Theme>, ColorMap)> {
        let context = self.0 .0.context()?;
        Ok((Rc::new(Theme::clone(&context.theme)), context.colors))
    }

    fn properties(&self) -> Outcome<(ShapeProperties, Option<ShapeStyle>)> {
        Ok((ShapeProperties::default(), None))
    }

    fn change(&self, _change: &mut dyn FnMut(&mut ShapeProperties)) -> Outcome<()> {
        Err(only_for("a shape"))
    }

    fn text(&self) -> Outcome<TextBody> {
        let TextStyle(place, which) = &self.0;
        let sheet = place.get()?;
        let mut styles = sheet.text_styles.as_deref().cloned().unwrap_or_default();
        let list_style = list_of(&mut styles, *which).clone();
        let own = list_style.level(self.1).map(|own| ParagraphProperties::clone(own)).unwrap_or_default();
        let properties = ParagraphProperties { level: Some(self.1 as u8), ..own };
        let runs = vec![Run::text("x", Arc::default())];
        let paragraph = Paragraph { properties: Arc::new(properties), runs, ..Paragraph::default() };
        Ok(TextBody { list_style, paragraphs: vec![Arc::new(paragraph)], ..TextBody::default() })
    }

    fn change_text(&self, change: &mut dyn FnMut(&mut TextBody)) -> Outcome<()> {
        let mut body = self.text()?;
        change(&mut body);
        let mut list = ListStyle::clone(&body.list_style);
        let (level, paragraph) = (list.level_mut(self.1), &body.paragraphs[0]);
        level.apply(&ParagraphProperties {
            level: None,
            characters: None,
            ..ParagraphProperties::clone(&paragraph.properties)
        });
        if let Some(run) = paragraph.runs.first() {
            Arc::make_mut(level.characters.get_or_insert_with(Arc::default)).apply(&run.properties);
        }
        let (TextStyle(place, which), list) = (&self.0, Arc::new(list));
        place.change(|sheet| {
            *list_of(Arc::make_mut(sheet.text_styles.get_or_insert_with(Arc::default)), *which) = list;
        })
    }
}

fn add_styles(library: &mut Library) {
    library.class::<TextStyles>("TextStyles", |class| {
        common(class);
        class
            .function("Item(Type As PpTextStyleType) As TextStyle", |call, this| {
                let at = place_of(call, 0, "TextStyles", 3, |_| String::new())?;
                Ok(Object::new(TextStyle(this.0.clone(), at)).into())
            })
            .is_default()
            .get("Count As Long", |_, _| Ok(Value::Long(3)))
            .items(|_, this| Ok(listed((0..3).map(|at| Object::new(TextStyle(this.0.clone(), at)).into()).collect())));
    });
    library.class::<TextStyle>("TextStyle", |class| {
        common(class);
        class
            .get("Levels As TextStyleLevels", |_, this| Ok(Object::new(TextStyleLevels(this.clone())).into()))
            .get("Ruler As Ruler", |_, this| Ok(TextStyleLevel(this.clone(), 0).look().ruler().into()))
            .get("TextFrame As TextFrame", |_, this| {
                let sheet = this.0.get()?;
                let of_title = |shape: &&Arc<ferroui_presentation::model::Shape>| {
                    shape.placeholder.as_ref().is_some_and(|own| {
                        if this.1 == 1 {
                            own.kind.is_title()
                        } else {
                            own.kind.is_body()
                        }
                    })
                };
                let shape =
                    sheet.shapes.iter().find(of_title).ok_or_else(|| only_for("a master with this placeholder"))?;
                Ok(frame(&Shape { place: this.0.clone(), of: ShapeOf::Shape(shape.id) }).into())
            });
    });
    library.class::<TextStyleLevels>("TextStyleLevels", |class| {
        common(class);
        class
            .function("Item(Level As Long) As TextStyleLevel", |call, this| {
                let at = place_of(call, 0, "TextStyleLevels", 5, |_| String::new())?;
                Ok(Object::new(TextStyleLevel(this.0.clone(), at)).into())
            })
            .is_default()
            .get("Count As Long", |_, _| Ok(Value::Long(5)))
            .items(|_, this| {
                Ok(listed((0..5).map(|at| Object::new(TextStyleLevel(this.0.clone(), at)).into()).collect()))
            });
    });
    library.class::<TextStyleLevel>("TextStyleLevel", |class| {
        common(class);
        class
            .get("Font As Font", |_, this| Ok(Object::new(Font { of: this.look(), is_bullet: false }).into()))
            .get("ParagraphFormat As ParagraphFormat", |_, this| Ok(Object::new(ParagraphFormat(this.look())).into()));
    });
}

pub(crate) fn add(library: &mut Library) {
    add_frame(library);
    add_range(library);
    add_font(library);
    add_paragraph(library);
    add_bullet(library);
    add_ruler(library, &RULER);
    add_effect(library);
    add_styles(library);
}

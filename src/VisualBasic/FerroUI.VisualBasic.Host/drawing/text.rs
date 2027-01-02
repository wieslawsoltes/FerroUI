//! `TextFrame2`, `TextRange2`, `Font2`, `ParagraphFormat2` and `BulletFormat2`

use super::color::{rgb_of_number, ColorFormat};
use super::tabs::{Ruler, OFFICE_RULER};
use super::{emu, points, state, DrawnObject, FillFormat, GlowFormat, LineFormat, ShadowFormat};
use ferroui_drawingml::color::{ColorMap, DrawingColor, SchemeColor};
use ferroui_drawingml::properties::{ShapeProperties, ShapeStyle};
use ferroui_drawingml::text::{
    AutoNumber, Autofit, BodyProperties, Bullet, BulletColor, BulletFont, BulletSize, CharacterProperties, ParagraphProperties,
    StrikeKind, TextAlignment, TextAnchor, TextBody, TextCaps, TextFont, TextPosition, TextRange, TextSpacing, TextWrap,
    UnderlineKind, VerticalText,
};
use ferroui_drawingml::theme::Theme;
use ferroui_visualbasic_runtime::{Call, CallKind, Fault, HostObject, Library, Object, Outcome, Value};
use std::rc::Rc;
use std::sync::Arc;

/// The text of a shape with the room that it has.
pub struct TextFrame2(pub Rc<dyn DrawnObject>);

impl HostObject for TextFrame2 {
    fn class(&self) -> (&'static str, &'static str) {
        ("Office", "TextFrame2")
    }
}

impl Font2 {
    /// The look of the characters of a range.
    pub fn of(range: TextRange2) -> Self {
        Self(range)
    }
}

impl ParagraphFormat2 {
    /// The look of the paragraphs of a range.
    pub fn of(range: TextRange2) -> Self {
        Self(range)
    }

    /// The bullets of the paragraphs of a range, the object `Bullet`.
    pub fn bullet_of(range: TextRange2) -> Object {
        Object::new(BulletFormat2(range))
    }
}

/// Some of the characters of a text, or all of them.
#[derive(Clone)]
pub struct TextRange2 {
    of: Rc<dyn DrawnObject>,
    /// The first character, in UTF-16 units; the end of a paragraph counts as one.
    start: usize,
    /// Without a length it goes to the end, wherever that is.
    length: Option<usize>,
    /// The members of `Paragraphs`, `Runs` and the like, which are ranges too.
    parts: Option<Rc<[(usize, usize)]>>,
}

impl HostObject for TextRange2 {
    fn class(&self) -> (&'static str, &'static str) {
        ("Office", "TextRange2")
    }
}

/// The look of some characters.
pub struct Font2(TextRange2);

impl HostObject for Font2 {
    fn class(&self) -> (&'static str, &'static str) {
        ("Office", "Font2")
    }
}

pub struct ParagraphFormat2(TextRange2);

impl HostObject for ParagraphFormat2 {
    fn class(&self) -> (&'static str, &'static str) {
        ("Office", "ParagraphFormat2")
    }
}

struct BulletFormat2(TextRange2);

impl HostObject for BulletFormat2 {
    fn class(&self) -> (&'static str, &'static str) {
        ("Office", "BulletFormat2")
    }
}

struct TextColumn2(Rc<dyn DrawnObject>);

impl HostObject for TextColumn2 {
    fn class(&self) -> (&'static str, &'static str) {
        ("Office", "TextColumn2")
    }
}

/// The text with a carriage return at the end of each paragraph, as macros see it.
pub(super) fn text_of(body: &TextBody) -> String {
    body.paragraphs.iter().map(|paragraph| paragraph.text()).collect::<Vec<_>>().join("\r")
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

fn length_of(body: &TextBody) -> usize {
    (body.paragraphs.iter().map(|paragraph| paragraph.len() + 1).sum::<usize>()).saturating_sub(1)
}

impl TextRange2 {
    /// All of the text of an object.
    pub fn all(of: Rc<dyn DrawnObject>) -> Self {
        Self { of, start: 0, length: None, parts: None }
    }

    /// Some characters, from 0, in UTF-16 units.
    pub fn part(&self, start: usize, length: usize) -> Self {
        Self { of: self.of.clone(), start: self.start + start, length: Some(length), parts: None }
    }

    pub fn object(&self) -> &Rc<dyn DrawnObject> {
        &self.of
    }

    /// The first character and the one behind the last.
    fn ends(&self, body: &TextBody) -> (usize, usize) {
        let all = length_of(body);
        let start = self.start.min(all);
        (start, self.length.map_or(all, |length| (start + length).min(all)))
    }

    /// Where the range is in the text that it belongs to.
    pub fn range(&self, body: &TextBody) -> TextRange {
        let (start, end) = self.ends(body);
        TextRange::new(position(body, start), position(body, end))
    }

    pub fn text(&self) -> Outcome<String> {
        let body = self.of.text()?;
        let (start, end) = self.ends(&body);
        let units: Vec<u16> = text_of(&body).encode_utf16().skip(start).take(end - start).collect();
        Ok(String::from_utf16_lossy(&units))
    }

    pub fn set_text(&self, text: &str) -> Outcome<()> {
        self.of.change_text(&mut |body| {
            let range = self.range(body);
            let look = body.characters_in(range).first().map(|first| first.2.clone());
            let at = if range.is_empty() { range.start } else { body.delete(range) };
            body.insert(at, text, look);
        })
    }

    /// The characters of the range, each look once.
    fn looks(&self) -> Outcome<Vec<CharacterProperties>> {
        let (body, usual) = (self.of.text()?, self.of.usual_characters()?);
        let mut looks: Vec<CharacterProperties> = Vec::new();
        for (paragraph, _, own) in body.characters_in(self.range(&body)) {
            let mut look = CharacterProperties::clone(&own);
            let properties = &body.paragraphs[paragraph].properties;
            if let Some(listed) = properties.characters.as_deref() {
                look.inherit(listed);
            }
            if let Some(listed) = body.list_style.level(properties.level()).and_then(|level| level.characters.as_deref()) {
                look.inherit(listed);
            }
            look.inherit(&usual);
            if !looks.contains(&look) {
                looks.push(look);
            }
        }
        Ok(looks)
    }

    /// The look of the first character, with what the text says for all.
    pub fn first_look(&self) -> Outcome<CharacterProperties> {
        match self.looks()?.into_iter().next() {
            Some(look) => Ok(look),
            None => self.of.usual_characters(),
        }
    }

    /// The paragraphs that have characters of the range.
    pub fn paragraphs_in(&self, body: &TextBody) -> std::ops::Range<usize> {
        body.paragraphs_in(self.range(body))
    }

    /// What all characters have in common; `None` where they differ.
    pub fn common_look<T: PartialEq>(&self, read: impl Fn(&CharacterProperties) -> T) -> Outcome<Option<T>> {
        let mut values = self.looks()?.into_iter().map(|look| read(&look));
        let first = values.next();
        Ok(first.filter(|first| values.all(|value| value == *first)))
    }

    pub fn change_look(&self, change: impl Fn(&mut CharacterProperties)) -> Outcome<()> {
        self.of.change_text(&mut |body| {
            let range = self.range(body);
            body.change_characters(range, &change);
        })
    }

    fn common_paragraph<T: PartialEq>(&self, read: impl Fn(&ParagraphProperties) -> T) -> Outcome<Option<T>> {
        let body = self.of.text()?;
        let mut values = body.paragraphs_in(self.range(&body)).map(|index| read(&body.paragraphs[index].properties));
        let first = values.next();
        Ok(first.filter(|first| values.all(|value| value == *first)))
    }

    pub fn change_paragraphs(&self, change: impl Fn(&mut ParagraphProperties)) -> Outcome<()> {
        self.of.change_text(&mut |body| {
            let range = self.range(body);
            body.change_paragraphs(range, &change);
        })
    }

    /// The parts of the range that begin where `cut` says: for `Paragraphs`, `Words`, `Runs`.
    fn several(&self, call: &mut Call<'_>, parts: Vec<(usize, usize)>) -> Outcome {
        if parts.is_empty() {
            return Ok(Object::new(self.part(0, 0)).into());
        }
        if !call.has(0) {
            let parts = parts.into();
            return Ok(Object::new(Self { parts: Some(parts), ..self.clone() }).into());
        }
        let first = usize::try_from(call.long(0)? - 1).map_err(|_| Fault::argument())?;
        let count = usize::try_from(call.long_or(1, 1)?).map_err(|_| Fault::argument())?;
        let first = first.min(parts.len() - 1);
        let last = (first + count.max(1) - 1).min(parts.len() - 1);
        let (start, end) = (parts[first].0, parts[last].0 + parts[last].1);
        Ok(Object::new(self.part(start, end - start)).into())
    }

    /// The pieces of the text, each with what follows it up to the next one.
    fn pieces(&self, is_start: impl Fn(Option<char>, char) -> bool) -> Outcome<Vec<(usize, usize)>> {
        let (mut parts, mut at, mut before): (Vec<(usize, usize)>, usize, Option<char>) = (Vec::new(), 0, None);
        for sign in self.text()?.chars() {
            if parts.is_empty() || is_start(before, sign) {
                parts.push((at, 0));
            }
            at += sign.len_utf16();
            if let Some(last) = parts.last_mut() {
                last.1 = at - last.0;
            }
            before = Some(sign);
        }
        Ok(parts)
    }

    fn paragraphs(&self) -> Outcome<Vec<(usize, usize)>> {
        self.pieces(|before, _| before == Some('\r'))
    }

    fn runs(&self) -> Outcome<Vec<(usize, usize)>> {
        let body = self.of.text()?;
        let (mut at, mut last, mut runs) = (0, 0, Vec::new());
        for (paragraph, length, _) in body.characters_in(self.range(&body)) {
            at += paragraph - last;
            last = paragraph;
            runs.push((at, length));
            at += length;
        }
        runs.retain(|run| run.1 > 0);
        Ok(runs)
    }

    fn insert(&self, call: &mut Call<'_>, is_behind: bool) -> Outcome {
        let text = if call.has(0) { call.string(0)? } else { String::new() };
        let (start, end) = self.ends(&self.of.text()?);
        let at = if is_behind { end } else { start };
        self.of.change_text(&mut |body| {
            let place = position(body, at);
            let look = (end > start).then(|| body.characters_in(self.range(body)));
            let look = look.and_then(|looks| if is_behind { looks.last().cloned() } else { looks.first().cloned() });
            body.insert(place, &text, look.map(|look| look.2));
        })?;
        Ok(Object::new(Self { start: at, length: Some(text.encode_utf16().count()), parts: None, of: self.of.clone() }).into())
    }

    /// Looks for a text behind a character, and gives the range that it is at.
    fn find(&self, what: &str, after: usize, matches_case: bool, is_whole: bool) -> Outcome<Option<Self>> {
        let fold = |text: &str| if matches_case { text.to_owned() } else { text.to_lowercase() };
        let (text, what) = (fold(&self.text()?), fold(what));
        let is_letter = |sign: Option<char>| sign.is_some_and(char::is_alphanumeric);
        let places = text.match_indices(&what).filter(|(at, found)| {
            let (before, behind) = (&text[..*at], &text[at + found.len()..]);
            !is_whole || (!is_letter(before.chars().next_back()) && !is_letter(behind.chars().next()))
        });
        let mut places = places.map(|(at, _)| text[..at].encode_utf16().count());
        Ok(places.find(|at| *at >= after && !what.is_empty()).map(|at| self.part(at, what.encode_utf16().count())))
    }
}

/// The characters of a range as something with a fill, a line and effects.
struct Characters(TextRange2);

impl DrawnObject for Characters {
    fn library(&self) -> &'static str {
        self.0.of.library()
    }

    fn application(&self) -> Object {
        self.0.of.application()
    }

    fn parent(&self) -> Object {
        Object::new(Font2(self.0.clone()))
    }

    fn theme(&self) -> Outcome<(Rc<Theme>, ColorMap)> {
        self.0.of.theme()
    }

    fn properties(&self) -> Outcome<(ShapeProperties, Option<ShapeStyle>)> {
        let look = self.0.looks()?.into_iter().next().unwrap_or_default();
        Ok((ShapeProperties { fill: look.fill, line: look.line, effects: look.effects, ..Default::default() }, None))
    }

    fn change(&self, change: &mut dyn FnMut(&mut ShapeProperties)) -> Outcome<()> {
        let (mut own, _) = self.properties()?;
        let old = own.clone();
        change(&mut own);
        self.0.change_look(|look| {
            if own.fill != old.fill {
                look.fill.clone_from(&own.fill);
            }
            if own.line != old.line {
                look.line.clone_from(&own.line);
            }
            if own.effects != old.effects {
                look.effects.clone_from(&own.effects);
            }
        })
    }

    fn indexed_color(&self, index: i32) -> Option<u32> {
        self.0.of.indexed_color(index)
    }

    fn numbered_color(&self, index: i32) -> Option<SchemeColor> {
        self.0.of.numbered_color(index)
    }
}

/// A number for what differs, as `msoTriStateMixed` and the like.
const MIXED: i32 = -2;

fn state_of(value: Option<bool>) -> Value {
    value.map_or(Value::Long(MIXED), state)
}

/// A tri-state argument: `msoTriStateToggle` turns the old state around.
fn flag(call: &mut Call<'_>, old: Option<bool>) -> Outcome<bool> {
    Ok(match call.plain(0)? {
        Value::Long(-3) | Value::Integer(-3) => !old.unwrap_or(false),
        value => value.to_bool()?,
    })
}

const UNDERLINES: [UnderlineKind; 18] = [
    UnderlineKind::None,
    UnderlineKind::Words,
    UnderlineKind::Single,
    UnderlineKind::Double,
    UnderlineKind::Heavy,
    UnderlineKind::Dotted,
    UnderlineKind::DottedHeavy,
    UnderlineKind::Dash,
    UnderlineKind::DashHeavy,
    UnderlineKind::DashLong,
    UnderlineKind::DashLongHeavy,
    UnderlineKind::DotDash,
    UnderlineKind::DotDashHeavy,
    UnderlineKind::DotDotDash,
    UnderlineKind::DotDotDashHeavy,
    UnderlineKind::Wavy,
    UnderlineKind::WavyHeavy,
    UnderlineKind::WavyDouble,
];

/// `MsoParagraphAlignment`, from 1.
const ALIGNMENTS: [TextAlignment; 7] = [
    TextAlignment::Left,
    TextAlignment::Center,
    TextAlignment::Right,
    TextAlignment::Justify,
    TextAlignment::Distribute,
    TextAlignment::ThaiDistribute,
    TextAlignment::JustifyLow,
];

const DIRECTIONS: [(VerticalText, i32); 7] = [
    (VerticalText::Horizontal, 1),
    (VerticalText::Rotated270, 2),
    (VerticalText::Rotated90, 3),
    (VerticalText::EastAsian, 4),
    (VerticalText::Stacked, 5),
    (VerticalText::Mongolian, 4),
    (VerticalText::StackedRightToLeft, 5),
];

/// `MsoNumberedBulletStyle`
const NUMBERS: [(AutoNumber, i32); 41] = [
    (AutoNumber::AlphaLowerPeriod, 0),
    (AutoNumber::AlphaUpperPeriod, 1),
    (AutoNumber::ArabicParenRight, 2),
    (AutoNumber::ArabicPeriod, 3),
    (AutoNumber::RomanLowerParenBoth, 4),
    (AutoNumber::RomanLowerParenRight, 5),
    (AutoNumber::RomanLowerPeriod, 6),
    (AutoNumber::RomanUpperPeriod, 7),
    (AutoNumber::AlphaLowerParenBoth, 8),
    (AutoNumber::AlphaLowerParenRight, 9),
    (AutoNumber::AlphaUpperParenBoth, 10),
    (AutoNumber::AlphaUpperParenRight, 11),
    (AutoNumber::ArabicParenBoth, 12),
    (AutoNumber::ArabicPlain, 13),
    (AutoNumber::RomanUpperParenBoth, 14),
    (AutoNumber::RomanUpperParenRight, 15),
    (AutoNumber::ChineseSimplifiedPlain, 16),
    (AutoNumber::ChineseSimplifiedPeriod, 17),
    (AutoNumber::CircleDoubleBytePlain, 18),
    (AutoNumber::CircleWhitePlain, 19),
    (AutoNumber::CircleBlackPlain, 20),
    (AutoNumber::ChineseTraditionalPlain, 21),
    (AutoNumber::ChineseTraditionalPeriod, 22),
    (AutoNumber::Arabic1Minus, 23),
    (AutoNumber::Arabic2Minus, 24),
    (AutoNumber::Hebrew2Minus, 25),
    (AutoNumber::JapaneseKoreanPlain, 26),
    (AutoNumber::JapaneseKoreanPeriod, 27),
    (AutoNumber::ArabicDoubleBytePlain, 28),
    (AutoNumber::ArabicDoubleBytePeriod, 29),
    (AutoNumber::ThaiAlphaPeriod, 30),
    (AutoNumber::ThaiAlphaParenRight, 31),
    (AutoNumber::ThaiAlphaParenBoth, 32),
    (AutoNumber::ThaiNumberPeriod, 33),
    (AutoNumber::ThaiNumberParenRight, 34),
    (AutoNumber::ThaiNumberParenBoth, 35),
    (AutoNumber::HindiAlphaPeriod, 36),
    (AutoNumber::HindiNumberPeriod, 37),
    (AutoNumber::JapaneseDoubleBytePeriod, 38),
    (AutoNumber::HindiNumberParenRight, 39),
    (AutoNumber::HindiAlpha1Period, 40),
];

/// What the edges of a text leave free when nothing is said, in EMU.
const USUAL_MARGINS: [i64; 2] = [91_440, 45_720];

/// The size of a raised and a lowered text, in thousandths of a percent of the line.
const RAISED: i32 = 30_000;
const LOWERED: i32 = -25_000;

fn body_of(this: &TextFrame2) -> Outcome<Arc<BodyProperties>> {
    Ok(this.0.text()?.properties)
}

fn change_body(object: &dyn DrawnObject, change: impl Fn(&mut BodyProperties)) -> Outcome<()> {
    object.change_text(&mut |body| change(Arc::make_mut(&mut body.properties)))
}

fn add_frame(library: &mut Library) {
    type Margin = (&'static str, fn(&mut BodyProperties) -> &mut Option<i64>, usize);
    const MARGINS: [Margin; 4] = [
        ("MarginLeft", |body| &mut body.left, 0),
        ("MarginRight", |body| &mut body.right, 0),
        ("MarginTop", |body| &mut body.top, 1),
        ("MarginBottom", |body| &mut body.bottom, 1),
    ];
    library.class::<TextFrame2>("TextFrame2", |class| {
        super::common(class, |this| &this.0);
        for (name, field, usual) in MARGINS {
            class.member(CallKind::Get, format!("{name} As Single"), move |call| {
                let mut body = BodyProperties::clone(&*body_of(super::this(call.this.as_ref())?)?);
                Ok(points(field(&mut body).unwrap_or(USUAL_MARGINS[usual])))
            });
            class.member(CallKind::Let, format!("{name}(Value As Single)"), move |call| {
                let margin = emu(call.number(0)?);
                let this = super::this::<TextFrame2>(call.this.as_ref())?;
                change_body(&*this.0, |body| *field(body) = Some(margin)).map(|()| Value::Empty)
            });
        }
        class
            .get("TextRange As TextRange2", |_, this| {
                this.0.text()?;
                Ok(Object::new(TextRange2::all(this.0.clone())).into())
            })
            .get("Ruler As Ruler2", |_, this| {
                let text = TextRange2::all(this.0.clone());
                Ok(Object::new(Ruler::of(text, Object::new(TextFrame2(this.0.clone())), &OFFICE_RULER)).into())
            })
            .get("HasText As Long", |_, this| Ok(state(this.0.text().is_ok_and(|body| !body.is_empty()))))
            .method("DeleteText", |_, this| TextRange2::all(this.0.clone()).set_text(""))
            .get("WordWrap As Long", |_, this| Ok(state(body_of(this)?.wraps())))
            .set("WordWrap(Value As Long)", |call, this| {
                let wrap = if call.flag(0)? { TextWrap::Square } else { TextWrap::None };
                change_body(&*this.0, |body| body.wrap = Some(wrap))
            })
            .get("AutoSize As Long", |_, this| {
                Ok(Value::Long(match body_of(this)?.autofit {
                    None | Some(Autofit::None) => 0,
                    Some(Autofit::Shape) => 1,
                    Some(Autofit::Shrink { .. }) => 2,
                }))
            })
            .set("AutoSize(Value As Long)", |call, this| {
                let fit = match call.long(0)? {
                    0 => Autofit::None,
                    1 | -1 => Autofit::Shape,
                    2 => Autofit::SHRINK,
                    _ => return Err(Fault::argument()),
                };
                change_body(&*this.0, |body| body.autofit = Some(fit))
            })
            .get("VerticalAnchor As Long", |_, this| {
                Ok(Value::Long(match body_of(this)?.anchor() {
                    TextAnchor::Top | TextAnchor::Justify | TextAnchor::Distribute => 1,
                    TextAnchor::Center => 3,
                    TextAnchor::Bottom => 4,
                }))
            })
            .set("VerticalAnchor(Value As Long)", |call, this| {
                let anchor = match call.long(0)? {
                    1 | 2 => TextAnchor::Top,
                    3 => TextAnchor::Center,
                    4 | 5 => TextAnchor::Bottom,
                    _ => return Err(Fault::argument()),
                };
                change_body(&*this.0, |body| body.anchor = Some(anchor))
            })
            .get("HorizontalAnchor As Long", |_, this| Ok(Value::Long(1 + i32::from(body_of(this)?.is_centered == Some(true)))))
            .set("HorizontalAnchor(Value As Long)", |call, this| {
                let is_centered = call.long(0)? == 2;
                change_body(&*this.0, |body| body.is_centered = Some(is_centered))
            })
            .get("Orientation As Long", |_, this| {
                let direction = body_of(this)?.vertical();
                Ok(Value::Long(DIRECTIONS.iter().find(|known| known.0 == direction).map_or(MIXED, |known| known.1)))
            })
            .set("Orientation(Value As Long)", |call, this| {
                let number = call.long(0)?;
                let direction = DIRECTIONS.iter().find(|known| known.1 == number).ok_or_else(Fault::argument)?.0;
                change_body(&*this.0, |body| body.vertical = Some(direction))
            })
            .get("NoTextRotation As Long", |_, this| Ok(state(body_of(this)?.upright == Some(true))))
            .set("NoTextRotation(Value As Long)", |call, this| {
                let is_upright = call.flag(0)?;
                change_body(&*this.0, |body| body.upright = Some(is_upright))
            })
            .get("Column As TextColumn2", |_, this| Ok(Object::new(TextColumn2(this.0.clone())).into()));
    });
    library.class::<TextColumn2>("TextColumn2", |class| {
        super::common(class, |this| &this.0);
        class
            .get("Number As Long", |_, this| Ok(Value::Long(this.0.text()?.properties.columns.unwrap_or(1))))
            .set("Number(Value As Long)", |call, this| {
                let count = call.long(0)?;
                if !(1..=16).contains(&count) {
                    return Err(Fault::argument());
                }
                change_body(&*this.0, |body| body.columns = Some(count))
            })
            .get("Spacing As Single", |_, this| Ok(points(this.0.text()?.properties.column_spacing.unwrap_or(0))))
            .set("Spacing(Value As Single)", |call, this| {
                let space = emu(call.number(0)?);
                change_body(&*this.0, |body| body.column_spacing = Some(space))
            });
    });
}

fn is_word_start(before: Option<char>, sign: char) -> bool {
    before.is_some_and(|before| {
        !sign.is_whitespace() && (before.is_whitespace() || before.is_alphanumeric() != sign.is_alphanumeric())
    })
}

fn add_range(library: &mut Library) {
    library.class::<TextRange2>("TextRange2", |class| {
        super::common(class, |this| &this.of);
        class
            .get("Text As String", |_, this| Ok(Value::text(this.text()?)))
            .is_default()
            .set("Text(Value As String)", |call, this| this.set_text(&call.string(0)?))
            .get("Start As Long", |_, this| Ok(Value::Long(this.ends(&this.of.text()?).0 as i32 + 1)))
            .get("Length As Long", |_, this| {
                let (start, end) = this.ends(&this.of.text()?);
                Ok(Value::Long((end - start) as i32))
            })
            .get("Count As Long", |_, this| Ok(Value::Long(this.parts.as_ref().map_or(1, |parts| parts.len()) as i32)))
            .get("Item(Index)", |call, this| {
                let at = usize::try_from(call.long(0)? - 1).map_err(|_| Fault::argument())?;
                match &this.parts {
                    Some(parts) => {
                        let (start, length) = *parts.get(at).ok_or_else(|| Fault::error(9))?;
                        Ok(Object::new(this.part(start, length)).into())
                    }
                    None if at == 0 => Ok(Object::new(this.clone()).into()),
                    None => Err(Fault::error(9)),
                }
            })
            .items(|_, this| {
                let parts: Vec<_> = this.parts.as_ref().map(|parts| parts.to_vec()).unwrap_or_default();
                let (this, mut parts) = (this.clone(), parts.into_iter());
                Ok(Box::new(move |_| Ok(parts.next().map(|(start, length)| Object::new(this.part(start, length)).into()))))
            })
            .get("Characters([Start As Long], [Length As Long]) As TextRange2", |call, this| {
                let all = {
                    let (start, end) = this.ends(&this.of.text()?);
                    end - start
                };
                let start = usize::try_from(call.long_or(0, 1)? - 1).map_err(|_| Fault::argument())?;
                let usual = if call.has(0) { 1 } else { all as i32 };
                let length = usize::try_from(call.long_or(1, usual)?).map_err(|_| Fault::argument())?;
                let start = start.min(all);
                Ok(Object::new(this.part(start, length.min(all - start))).into())
            })
            .get("Paragraphs([Start As Long], [Length As Long]) As TextRange2", |call, this| {
                let parts = this.paragraphs()?;
                this.several(call, parts)
            })
            .get("Lines([Start As Long], [Length As Long]) As TextRange2", |call, this| {
                let parts = this.pieces(|before, _| matches!(before, Some('\r' | '\u{B}')))?;
                this.several(call, parts)
            })
            .get("Sentences([Start As Long], [Length As Long]) As TextRange2", |call, this| {
                let is_end = |sign: char| matches!(sign, '.' | '!' | '?' | '\r');
                let text = this.text()?;
                let (mut starts, mut is_over) = (Vec::new(), true);
                for sign in text.chars() {
                    starts.push(is_over && !sign.is_whitespace());
                    is_over = is_end(sign) || (is_over && sign.is_whitespace());
                }
                let starts = std::cell::RefCell::new(starts.into_iter());
                let parts = this.pieces(|_, _| starts.borrow_mut().next() == Some(true));
                this.several(call, parts?)
            })
            .get("Words([Start As Long], [Length As Long]) As TextRange2", |call, this| {
                let parts = this.pieces(is_word_start)?;
                this.several(call, parts)
            })
            .get("Runs([Start As Long], [Length As Long]) As TextRange2", |call, this| {
                let parts = this.runs()?;
                this.several(call, parts)
            })
            .get("Font As Font2", |_, this| Ok(Object::new(Font2(this.clone())).into()))
            .get("ParagraphFormat As ParagraphFormat2", |_, this| Ok(Object::new(ParagraphFormat2(this.clone())).into()))
            .function("InsertAfter([NewText As String]) As TextRange2", |call, this| this.insert(call, true))
            .function("InsertBefore([NewText As String]) As TextRange2", |call, this| this.insert(call, false))
            .method("Delete", |_, this| this.set_text(""))
            .function("TrimText As TextRange2", |_, this| {
                let text = this.text()?;
                let units = |text: &str| text.encode_utf16().count();
                let start = units(&text) - units(text.trim_start());
                Ok(Object::new(this.part(start, units(text.trim()))).into())
            })
            .method("ChangeCase(Type As Long)", |call, this| {
                let kind = call.long(0)?;
                if !(1..=5).contains(&kind) {
                    return Err(Fault::argument());
                }
                let single = |mut signs: Box<dyn Iterator<Item = char>>, own: char| match (signs.next(), signs.next()) {
                    (Some(sign), None) => sign,
                    _ => own,
                };
                let upper = move |sign: char| single(Box::new(sign.to_uppercase()), sign);
                let lower = move |sign: char| single(Box::new(sign.to_lowercase()), sign);
                this.of.change_text(&mut |body| {
                    let range = this.range(body);
                    let mut is_first = true;
                    body.map_characters(range, |before, sign| match kind {
                        1 => {
                            let result = if is_first { upper(sign) } else { lower(sign) };
                            is_first = match sign {
                                '.' | '!' | '?' => true,
                                _ => is_first && !sign.is_alphanumeric(),
                            };
                            result
                        }
                        2 => lower(sign),
                        3 => upper(sign),
                        4 if before.is_none_or(|before| !before.is_alphanumeric()) => upper(sign),
                        4 => lower(sign),
                        _ if sign.is_uppercase() => lower(sign),
                        _ => upper(sign),
                    });
                })
            });
        const FIND: &str = "Find(FindWhat As String, [After As Long], [MatchCase As Long], [WholeWords As Long]) As TextRange2";
        const REPLACE: &str = "Replace(FindWhat As String, ReplaceWhat As String, [After As Long], [MatchCase As Long], \
                               [WholeWords As Long]) As TextRange2";
        class
            .function(FIND, |call, this| {
                let (what, after) = (call.string(0)?, usize::try_from(call.long_or(1, 0)?).unwrap_or(0));
                let found = this.find(&what, after, call.flag_or(2, false)?, call.flag_or(3, false)?)?;
                Ok(found.map_or(Value::NOTHING, |found| Object::new(found).into()))
            })
            .function(REPLACE, |call, this| {
                let (what, with) = (call.string(0)?, call.string(1)?);
                let after = usize::try_from(call.long_or(2, 0)?).unwrap_or(0);
                let found = this.find(&what, after, call.flag_or(3, false)?, call.flag_or(4, false)?)?;
                let Some(found) = found else { return Ok(Value::NOTHING) };
                found.set_text(&with)?;
                Ok(Object::new(TextRange2 { length: Some(with.encode_utf16().count()), ..found }).into())
            });
    });
}

fn add_font(library: &mut Library) {
    type Flag = (&'static str, fn(&CharacterProperties) -> bool, fn(&mut CharacterProperties, bool));
    const FLAGS: [Flag; 8] = [
        ("Bold", |look| look.bold == Some(true), |look, is_on| look.bold = Some(is_on)),
        ("Italic", |look| look.italic == Some(true), |look, is_on| look.italic = Some(is_on)),
        (
            "StrikeThrough",
            |look| look.strike == Some(StrikeKind::Single),
            |look, is_on| look.strike = Some(if is_on { StrikeKind::Single } else { StrikeKind::None }),
        ),
        (
            "DoubleStrikeThrough",
            |look| look.strike == Some(StrikeKind::Double),
            |look, is_on| look.strike = Some(if is_on { StrikeKind::Double } else { StrikeKind::None }),
        ),
        (
            "Superscript",
            |look| look.baseline.is_some_and(|line| line > 0),
            |look, is_on| look.baseline = Some(if is_on { RAISED } else { 0 }),
        ),
        (
            "Subscript",
            |look| look.baseline.is_some_and(|line| line < 0),
            |look, is_on| look.baseline = Some(if is_on { LOWERED } else { 0 }),
        ),
        (
            "Allcaps",
            |look| look.caps == Some(TextCaps::All),
            |look, is_on| look.caps = Some(if is_on { TextCaps::All } else { TextCaps::None }),
        ),
        (
            "Smallcaps",
            |look| look.caps == Some(TextCaps::Small),
            |look, is_on| look.caps = Some(if is_on { TextCaps::Small } else { TextCaps::None }),
        ),
    ];
    type Face = (&'static str, fn(&mut CharacterProperties) -> &mut Option<TextFont>);
    const FACES: [Face; 4] = [
        ("NameAscii", |look| &mut look.latin),
        ("NameOther", |look| &mut look.latin),
        ("NameFarEast", |look| &mut look.east_asian),
        ("NameComplexScript", |look| &mut look.complex),
    ];
    library.class::<Font2>("Font2", |class| {
        super::common(class, |this| &this.0.of);
        for (name, read, write) in FLAGS {
            class.member(CallKind::Get, format!("{name} As Long"), move |call| {
                Ok(state_of(super::this::<Font2>(call.this.as_ref())?.0.common_look(read)?))
            });
            class.member(CallKind::Let, format!("{name}(Value As Long)"), move |call| {
                let old = super::this::<Font2>(call.this.as_ref())?.0.common_look(read)?;
                let is_on = flag(call, old)?;
                let this = super::this::<Font2>(call.this.as_ref())?;
                this.0.change_look(|look| write(look, is_on)).map(|()| Value::Empty)
            });
        }
        for (name, face) in FACES {
            class.member(CallKind::Get, format!("{name} As String"), move |call| {
                let this = super::this::<Font2>(call.this.as_ref())?;
                let name = this.0.common_look(|look| face(&mut look.clone()).as_ref().map(|font| font.typeface.to_string()))?;
                Ok(Value::text(name.flatten().unwrap_or_default()))
            });
            class.member(CallKind::Let, format!("{name}(Value As String)"), move |call| {
                let font = TextFont::new(&call.string(0)?);
                let this = super::this::<Font2>(call.this.as_ref())?;
                this.0.change_look(|look| *face(look) = Some(font.clone())).map(|()| Value::Empty)
            });
        }
        class
            .get("Name As String", |_, this| {
                let name = this.0.common_look(|look| look.latin.as_ref().map(|font| font.typeface.to_string()))?;
                Ok(Value::text(name.flatten().unwrap_or_default()))
            })
            .set("Name(Value As String)", |call, this| {
                let font = TextFont::new(&call.string(0)?);
                this.0.change_look(|look| {
                    look.latin = Some(font.clone());
                    for other in [&mut look.east_asian, &mut look.complex] {
                        if other.is_some() {
                            *other = Some(font.clone());
                        }
                    }
                })
            })
            .get("Size As Single", |_, this| {
                let size = this.0.common_look(|look| look.size)?;
                Ok(Value::Single(size.map_or(MIXED as f32, |size| size.unwrap_or(1_800) as f32 / 100.0)))
            })
            .set("Size(Value As Single)", |call, this| {
                let size = call.number(0)?;
                if !(1.0..=4_000.0).contains(&size) {
                    return Err(Fault::application("The specified value is out of range."));
                }
                this.0.change_look(|look| look.size = Some((size * 100.0).round() as i32))
            })
            .get("UnderlineStyle As Long", |_, this| {
                let line = this.0.common_look(|look| look.underline.unwrap_or(UnderlineKind::None))?;
                let at = line.and_then(|line| UNDERLINES.iter().position(|known| *known == line));
                Ok(Value::Long(at.map_or(MIXED, |at| at as i32)))
            })
            .set("UnderlineStyle(Value As Long)", |call, this| {
                let at = usize::try_from(call.long(0)?).map_err(|_| Fault::argument())?;
                let line = *UNDERLINES.get(at).ok_or_else(Fault::argument)?;
                this.0.change_look(|look| look.underline = Some(line))
            })
            .get("Strike As Long", |_, this| {
                let strike = this.0.common_look(|look| look.strike.unwrap_or(StrikeKind::None))?;
                Ok(Value::Long(strike.map_or(MIXED, |strike| match strike {
                    StrikeKind::None => 0,
                    StrikeKind::Single => 1,
                    StrikeKind::Double => 2,
                })))
            })
            .set("Strike(Value As Long)", |call, this| {
                let strike = match call.long(0)? {
                    0 => StrikeKind::None,
                    1 => StrikeKind::Single,
                    2 => StrikeKind::Double,
                    _ => return Err(Fault::argument()),
                };
                this.0.change_look(|look| look.strike = Some(strike))
            })
            .get("Caps As Long", |_, this| {
                let caps = this.0.common_look(|look| look.caps.unwrap_or(TextCaps::None))?;
                Ok(Value::Long(caps.map_or(MIXED, |caps| match caps {
                    TextCaps::None => 0,
                    TextCaps::Small => 1,
                    TextCaps::All => 2,
                })))
            })
            .set("Caps(Value As Long)", |call, this| {
                let caps = match call.long(0)? {
                    0 => TextCaps::None,
                    1 => TextCaps::Small,
                    2 => TextCaps::All,
                    _ => return Err(Fault::argument()),
                };
                this.0.change_look(|look| look.caps = Some(caps))
            })
            .get("BaselineOffset As Single", |_, this| {
                let offset = this.0.common_look(|look| look.baseline.unwrap_or(0))?;
                Ok(Value::Single(offset.map_or(MIXED as f32, |offset| offset as f32 / 100_000.0)))
            })
            .set("BaselineOffset(Value As Single)", |call, this| {
                let offset = (call.number(0)?.clamp(-1.0, 1.0) * 100_000.0).round() as i32;
                this.0.change_look(|look| look.baseline = Some(offset))
            })
            .get("Spacing As Single", |_, this| {
                let space = this.0.common_look(|look| look.spacing.unwrap_or(0))?;
                Ok(Value::Single(space.map_or(MIXED as f32, |space| space as f32 / 100.0)))
            })
            .set("Spacing(Value As Single)", |call, this| {
                let space = (call.number(0)?.clamp(-4_000.0, 4_000.0) * 100.0).round() as i32;
                this.0.change_look(|look| look.spacing = Some(space))
            })
            .get("Kerning As Single", |_, this| {
                let size = this.0.common_look(|look| look.kerning.unwrap_or(0))?;
                Ok(Value::Single(size.map_or(MIXED as f32, |size| size as f32 / 100.0)))
            })
            .set("Kerning(Value As Single)", |call, this| {
                let size = (call.number(0)?.clamp(0.0, 4_000.0) * 100.0).round() as i32;
                this.0.change_look(|look| look.kerning = Some(size))
            })
            .get("Fill As Object", |_, this| Ok(Object::new(FillFormat(Rc::new(Characters(this.0.clone())))).into()))
            .get("Line As Object", |_, this| Ok(Object::new(LineFormat(Rc::new(Characters(this.0.clone())))).into()))
            .get("Shadow As Object", |_, this| Ok(Object::new(ShadowFormat(Rc::new(Characters(this.0.clone())))).into()))
            .get("Glow As GlowFormat", |_, this| Ok(Object::new(GlowFormat(Rc::new(Characters(this.0.clone())))).into()))
            .get("Highlight As Object", |_, this| {
                let (own, other) = (this.0.clone(), this.0.clone());
                let read = move |_: &dyn DrawnObject| Ok(own.looks()?.into_iter().next().and_then(|look| look.highlight));
                let write = move |_: &dyn DrawnObject, color: DrawingColor| {
                    other.change_look(|look| look.highlight = Some(color.clone()))
                };
                Ok(Object::new(ColorFormat::new(&this.0.of, read, write)).into())
            });
    });
}

fn spacing_value(spacing: Option<Option<TextSpacing>>, usual: f32) -> Value {
    Value::Single(match spacing {
        None => MIXED as f32,
        Some(None) => usual,
        Some(Some(TextSpacing::Percent(value))) => value as f32 / 100_000.0,
        Some(Some(TextSpacing::Points(value))) => value as f32 / 100.0,
    })
}

fn add_paragraph(library: &mut Library) {
    type Space = (&'static str, &'static str, fn(&mut ParagraphProperties) -> &mut Option<TextSpacing>, f32);
    const SPACES: [Space; 3] = [
        ("SpaceBefore", "LineRuleBefore", |own| &mut own.space_before, 0.0),
        ("SpaceAfter", "LineRuleAfter", |own| &mut own.space_after, 0.0),
        ("SpaceWithin", "LineRuleWithin", |own| &mut own.line_spacing, 1.0),
    ];
    type Indent = (&'static str, fn(&mut ParagraphProperties) -> &mut Option<i64>);
    const INDENTS: [Indent; 3] = [
        ("FirstLineIndent", |own| &mut own.indent),
        ("LeftIndent", |own| &mut own.margin_start),
        ("RightIndent", |own| &mut own.margin_end),
    ];
    library.class::<ParagraphFormat2>("ParagraphFormat2", |class| {
        super::common(class, |this| &this.0.of);
        for (name, rule, field, usual) in SPACES {
            class.member(CallKind::Get, format!("{name} As Single"), move |call| {
                let this = super::this::<ParagraphFormat2>(call.this.as_ref())?;
                Ok(spacing_value(this.0.common_paragraph(|own| *field(&mut own.clone()))?, usual))
            });
            class.member(CallKind::Let, format!("{name}(Value As Single)"), move |call| {
                let value = call.number(0)?.clamp(0.0, 1_584.0);
                let this = super::this::<ParagraphFormat2>(call.this.as_ref())?;
                let change = |own: &mut ParagraphProperties| {
                    let space = field(own);
                    let is_points = matches!(space, Some(TextSpacing::Points(_))) || (space.is_none() && usual == 0.0);
                    *space = Some(match is_points {
                        true => TextSpacing::Points((value * 100.0).round() as i32),
                        false => TextSpacing::Percent((value.min(132.0) * 100_000.0).round() as i32),
                    });
                };
                this.0.change_paragraphs(change).map(|()| Value::Empty)
            });
            class.member(CallKind::Get, format!("{rule} As Long"), move |call| {
                let this = super::this::<ParagraphFormat2>(call.this.as_ref())?;
                let space = this.0.common_paragraph(|own| *field(&mut own.clone()))?;
                Ok(state_of(space.map(|space| match space {
                    Some(TextSpacing::Percent(_)) => true,
                    Some(TextSpacing::Points(_)) => false,
                    None => usual > 0.0,
                })))
            });
            class.member(CallKind::Let, format!("{rule}(Value As Long)"), move |call| {
                let is_lines = call.flag(0)?;
                let this = super::this::<ParagraphFormat2>(call.this.as_ref())?;
                let change = |own: &mut ParagraphProperties| {
                    let space = field(own);
                    *space = Some(match (is_lines, *space) {
                        (true, Some(TextSpacing::Points(value))) => TextSpacing::Percent((value * 1_000 / 12).min(13_200_000)),
                        (false, Some(TextSpacing::Percent(value))) => TextSpacing::Points(value * 12 / 1_000),
                        (true, None) => TextSpacing::Percent((usual * 100_000.0) as i32),
                        (false, None) => TextSpacing::Points((usual * 1_200.0) as i32),
                        (_, Some(own)) => own,
                    });
                };
                this.0.change_paragraphs(change).map(|()| Value::Empty)
            });
        }
        for (name, field) in INDENTS {
            class.member(CallKind::Get, format!("{name} As Single"), move |call| {
                let this = super::this::<ParagraphFormat2>(call.this.as_ref())?;
                let indent = this.0.common_paragraph(|own| field(&mut own.clone()).unwrap_or(0))?;
                Ok(indent.map_or(Value::Single(MIXED as f32), points))
            });
            class.member(CallKind::Let, format!("{name}(Value As Single)"), move |call| {
                let indent = emu(call.number(0)?);
                let this = super::this::<ParagraphFormat2>(call.this.as_ref())?;
                this.0.change_paragraphs(|own| *field(own) = Some(indent)).map(|()| Value::Empty)
            });
        }
        class
            .get("Alignment As Long", |_, this| {
                let side = this.0.common_paragraph(|own| own.alignment.unwrap_or(TextAlignment::Left))?;
                let at = side.and_then(|side| ALIGNMENTS.iter().position(|known| *known == side));
                Ok(Value::Long(at.map_or(MIXED, |at| at as i32 + 1)))
            })
            .set("Alignment(Value As Long)", |call, this| {
                let at = usize::try_from(call.long(0)? - 1).map_err(|_| Fault::argument())?;
                let side = *ALIGNMENTS.get(at).ok_or_else(Fault::argument)?;
                this.0.change_paragraphs(|own| own.alignment = Some(side))
            })
            .get("IndentLevel As Long", |_, this| {
                Ok(Value::Long(this.0.common_paragraph(|own| own.level())?.map_or(MIXED, |level| level as i32 + 1)))
            })
            .set("IndentLevel(Value As Long)", |call, this| {
                let level = call.long(0)?;
                if !(1..=9).contains(&level) {
                    return Err(Fault::argument());
                }
                this.0.change_paragraphs(|own| own.level = Some(level as u8 - 1))
            })
            .get("TextDirection As Long", |_, this| {
                Ok(Value::Long(
                    this.0.common_paragraph(|own| own.right_to_left == Some(true))?.map_or(MIXED, |is| 1 + i32::from(is)),
                ))
            })
            .set("TextDirection(Value As Long)", |call, this| {
                let is_reversed = call.long(0)? == 2;
                this.0.change_paragraphs(|own| own.right_to_left = Some(is_reversed))
            })
            .get("WordWrap As Long", |_, this| Ok(state_of(this.0.common_paragraph(|own| own.latin_break != Some(true))?)))
            .get("TabStops As TabStops2", |_, this| {
                let parent = Object::new(ParagraphFormat2(this.0.clone()));
                Ok(Ruler::of(this.0.clone(), parent, &OFFICE_RULER).stops().into())
            })
            .get("Bullet As BulletFormat2", |_, this| Ok(Object::new(BulletFormat2(this.0.clone())).into()));
    });
}

fn add_bullet(library: &mut Library) {
    fn bullet(this: &BulletFormat2) -> Outcome<Option<Bullet>> {
        this.0.common_paragraph(|own| own.bullet.clone().unwrap_or(Bullet::None))
    }
    library.class::<BulletFormat2>("BulletFormat2", |class| {
        super::common(class, |this| &this.0.of);
        class
            .get("Visible As Long", |_, this| Ok(state_of(bullet(this)?.map(|bullet| bullet != Bullet::None))))
            .set("Visible(Value As Long)", |call, this| {
                let is_shown = call.flag(0)?;
                this.0.change_paragraphs(|own| match (is_shown, &own.bullet) {
                    (false, _) => own.bullet = Some(Bullet::None),
                    (true, None | Some(Bullet::None)) => own.bullet = Some(Bullet::Character("\u{2022}".into())),
                    _ => {}
                })
            })
            .get("Type As Long", |_, this| {
                Ok(Value::Long(match bullet(this)? {
                    None => MIXED,
                    Some(Bullet::None) => 0,
                    Some(Bullet::Character(_)) => 1,
                    Some(Bullet::Auto { .. }) => 2,
                    Some(Bullet::Picture(_)) => 3,
                }))
            })
            .set("Type(Value As Long)", |call, this| {
                let new = match call.long(0)? {
                    0 => Bullet::None,
                    1 => Bullet::Character("\u{2022}".into()),
                    2 => Bullet::Auto { scheme: AutoNumber::ArabicPeriod, start: None },
                    _ => return Err(Fault::argument()),
                };
                this.0.change_paragraphs(|own| own.bullet = Some(new.clone()))
            })
            .get("Character As Long", |_, this| {
                let sign = match bullet(this)? {
                    Some(Bullet::Character(text)) => text.chars().next(),
                    _ => None,
                };
                Ok(Value::Long(sign.unwrap_or('\u{2022}') as i32))
            })
            .set("Character(Value As Long)", |call, this| {
                let number = call.long(0)?;
                // Visual Basic gives the signs above 32,767 as negative numbers.
                let sign = char::from_u32(number.rem_euclid(0x1_0000) as u32).ok_or_else(Fault::argument)?;
                let text: ferroui_drawingml::text::Bullet = Bullet::Character(sign.to_string().as_str().into());
                this.0.change_paragraphs(|own| own.bullet = Some(text.clone()))
            })
            .get("Style As Long", |_, this| {
                Ok(Value::Long(match bullet(this)? {
                    Some(Bullet::Auto { scheme, .. }) => {
                        NUMBERS.iter().find(|known| known.0 == scheme).map_or(MIXED, |known| known.1)
                    }
                    _ => MIXED,
                }))
            })
            .set("Style(Value As Long)", |call, this| {
                let number = call.long(0)?;
                let scheme = NUMBERS.iter().find(|known| known.1 == number).ok_or_else(Fault::argument)?.0;
                this.0.change_paragraphs(|own| {
                    let start = match own.bullet {
                        Some(Bullet::Auto { start, .. }) => start,
                        _ => None,
                    };
                    own.bullet = Some(Bullet::Auto { scheme, start });
                })
            })
            .get("StartValue As Long", |_, this| {
                Ok(Value::Long(match bullet(this)? {
                    Some(Bullet::Auto { start, .. }) => start.unwrap_or(1) as i32,
                    _ => 1,
                }))
            })
            .set("StartValue(Value As Long)", |call, this| {
                let first = u32::try_from(call.long(0)?).ok().filter(|first| (1..=32_767).contains(first));
                let first = first.ok_or_else(Fault::argument)?;
                this.0.change_paragraphs(|own| {
                    if let Some(Bullet::Auto { start, .. }) = &mut own.bullet {
                        *start = Some(first);
                    }
                })
            })
            .get("RelativeSize As Single", |_, this| {
                let size = this.0.common_paragraph(|own| own.bullet_size.clone())?;
                Ok(Value::Single(match size.flatten() {
                    Some(BulletSize::Percent(size)) => size as f32 / 100_000.0,
                    _ => 1.0,
                }))
            })
            .set("RelativeSize(Value As Single)", |call, this| {
                let size = (call.number(0)?.clamp(0.25, 4.0) * 100_000.0).round() as i32;
                this.0.change_paragraphs(|own| own.bullet_size = Some(BulletSize::Percent(size)))
            })
            .get("UseTextColor As Long", |_, this| {
                let is_text = |own: &ParagraphProperties| matches!(own.bullet_color, None | Some(BulletColor::Text));
                Ok(state_of(this.0.common_paragraph(is_text)?))
            })
            .set("UseTextColor(Value As Long)", |call, this| {
                let is_text = call.flag(0)?;
                this.0.change_paragraphs(|own| match (is_text, &own.bullet_color) {
                    (true, _) => own.bullet_color = Some(BulletColor::Text),
                    (false, None | Some(BulletColor::Text)) => {
                        own.bullet_color = Some(BulletColor::Own(DrawingColor::rgb(rgb_of_number(0))));
                    }
                    _ => {}
                })
            })
            .get("UseTextFont As Long", |_, this| {
                let is_text = |own: &ParagraphProperties| matches!(own.bullet_font, None | Some(BulletFont::Text));
                Ok(state_of(this.0.common_paragraph(is_text)?))
            })
            .set("UseTextFont(Value As Long)", |call, this| {
                let is_text = call.flag(0)?;
                this.0.change_paragraphs(|own| {
                    if is_text {
                        own.bullet_font = Some(BulletFont::Text);
                    }
                })
            });
    });
}

pub(super) fn add(library: &mut Library) {
    add_frame(library);
    add_range(library);
    add_font(library);
    add_paragraph(library);
    add_bullet(library);
}

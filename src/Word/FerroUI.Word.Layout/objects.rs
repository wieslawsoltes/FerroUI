//! Objects in the text and beside it: how much room they take and where they stand.

use crate::context::{Context, Look};
use crate::exclusion::{Exclusion, FloatKey};
use crate::figure::Stroke;
use crate::flow::Content;
use crate::math::MathBox;
use crate::shape::NO_ROOM;
use crate::turn::Turn;
use crate::units::{emu, half_points};
use ferroui_document_text::{
    InlineObject, Line, LineOptions, ParagraphSource, Run, RunContent, ShapedParagraph,
};
use ferroui_drawingml::properties::{Geometry, ShapeProperties};
use ferroui_drawingml::text::{Autofit, BodyProperties, VerticalText};
use ferroui_geometry::{Matrix, Rect, Size};
use ferroui_openxml::Ns;
use ferroui_word_model::edit::lies_across;
use ferroui_word_model::resolve::ParagraphFormat;
use ferroui_word_model::*;
use std::rc::Rc;
use std::sync::Arc;

/// What an object in a line is made of.
pub(crate) enum Inline {
    None,
    Drawing,
    Ruby(Rc<RubyBox>),
    /// A piece of an equation.
    Equation(Rc<MathBox>, usize),
    /// Text in the place of a character: two lines in one, or level text in an upright line.
    Small(Rc<SmallText>),
}

/// Text on one line.
pub(crate) struct Piece {
    pub shape: Rc<ShapedParagraph>,
    pub line: Line,
    pub looks: Vec<Rc<Look>>,
}

/// Text that stands in a line like one character.
pub(crate) struct SmallText {
    /// Each piece with what leads from it to the start of the character on the baseline.
    pub pieces: Vec<(Piece, Matrix)>,
    pub strokes: Vec<Stroke>,
    /// The text is level where the line goes from top to bottom.
    pub is_level: bool,
}

/// How far the middle of a letter is above the baseline, for a font size of 1.
pub(crate) const MIDDLE: f64 = 0.38;

/// Whether a place is between two letters of a word, which are not those of Chinese or Japanese.
fn is_in_word(text: &[u16], at: usize) -> bool {
    let is_letter = |unit: &u16| {
        let char = char::from_u32(u32::from(*unit)).unwrap_or('a');
        char.is_alphanumeric() && !chars::is_ideograph(char)
    };
    let before = at.checked_sub(1).and_then(|index| text.get(index));
    before.is_some_and(is_letter) && text.get(at).is_some_and(is_letter)
}

impl SmallText {
    /// Text in two lines of half the size, in brackets if wanted.
    pub fn two_lines(
        context: &Context,
        parts: &[(Arc<str>, Arc<RunProps>)],
        brackets: Option<&str>,
        format: &Arc<ParagraphFormat>,
    ) -> Option<(Self, InlineObject)> {
        let whole = piece(context, parts, format)?;
        let halves: Vec<(Arc<str>, Arc<RunProps>)> = parts
            .iter()
            .zip(&whole.looks)
            .map(|((text, _), look)| {
                let mut props = RunProps::clone(&look.props);
                props.size = Some((props.size.unwrap_or(20) + 1) / 2);
                props.size_complex = props.size_complex.map(|size| (size + 1) / 2);
                (text.clone(), Arc::new(props))
            })
            .collect();
        let mut first = piece(context, &halves, format)?;
        let total = first.line.width;
        let step = (total / 40.0).max(0.5);
        let mut width = total / 2.0;
        let mut second = None;
        let text: String = parts.iter().map(|(text, _)| &**text).collect();
        let units: Vec<u16> = text.encode_utf16().collect();
        // The first line is as short as it can be with the rest in the second one. A word is only
        // broken when there is no other place.
        while width < total {
            let options = LineOptions::new(width);
            let line = first.shape.break_line(&context.text, 0, &options)?;
            let rest =
                first
                    .shape
                    .break_line(&context.text, line.end as usize, &LineOptions::new(1e6));
            if rest.as_ref().is_some_and(|rest| rest.width <= width) {
                let is_end = !is_in_word(&units, line.end as usize);
                if is_end || second.is_none() {
                    second = rest.map(|rest| (line, rest));
                }
                if is_end {
                    break;
                }
            }
            width += step;
        }
        let second = second.map(|(line, rest)| {
            first.line = line;
            rest
        });
        let (ascent, descent) = (f64::from(whole.line.ascent), f64::from(whole.line.descent));
        let (above, below) = (f64::from(first.line.ascent), f64::from(first.line.descent));
        let lower = descent - below;
        let upper = lower - above - below;
        let wide = first
            .line
            .width
            .max(second.as_ref().map_or(0.0, |line| line.width));
        let mut pieces = Vec::new();
        let mut x = 0.0;
        let marks = match brackets {
            Some("round") => Some(("(", ")")),
            Some("square") => Some(("[", "]")),
            Some("angle") => Some(("\u{2329}", "\u{232A}")),
            Some("curly") => Some(("{", "}")),
            _ => None,
        };
        let props = &parts.first()?.1;
        let bracket = |text: &str| piece(context, &[(Arc::from(text), props.clone())], format);
        if let Some(mark) = marks.and_then(|(open, _)| bracket(open)) {
            let width = mark.line.width;
            pieces.push((mark, Matrix::create_translation(x, 0.0)));
            x += width;
        }
        let middle = |line: &Line| x + (wide - line.width) / 2.0;
        let other = second.map(|line| Piece {
            shape: first.shape.clone(),
            looks: first.looks.clone(),
            line,
        });
        let at = Matrix::create_translation(middle(&first.line), upper);
        let below = other.map(|other| {
            let at = Matrix::create_translation(middle(&other.line), lower);
            (other, at)
        });
        pieces.push((first, at));
        pieces.extend(below);
        x += wide;
        if let Some(mark) = marks.and_then(|(_, close)| bracket(close)) {
            let width = mark.line.width;
            pieces.push((mark, Matrix::create_translation(x, 0.0)));
            x += width;
        }
        let size = InlineObject {
            width: x,
            ascent: ascent.max(above - upper),
            descent,
        };
        let small = Self {
            pieces,
            strokes: Vec::new(),
            is_level: false,
        };
        Some((small, size))
    }

    /// Text that is level in a line from top to bottom.
    pub fn level(
        context: &Context,
        parts: &[(Arc<str>, Arc<RunProps>)],
        fits: bool,
        format: &Arc<ParagraphFormat>,
    ) -> Option<(Self, InlineObject)> {
        let text = piece(context, parts, format)?;
        let size = text.looks.first()?.size;
        let (ascent, descent) = (f64::from(text.line.ascent), f64::from(text.line.descent));
        let height = ascent + descent;
        let scale = if fits {
            (size * 1.1 / text.line.width.max(0.1)).min(1.0)
        } else {
            1.0
        };
        let half = text.line.width * scale / 2.0;
        // The line goes down the page, so what is right there is up here.
        let middle = -size * MIDDLE;
        let place = Matrix::create_scale(scale, 1.0)
            * Matrix::new(0.0, -1.0, 1.0, 0.0, ascent, middle + half);
        let size = InlineObject {
            width: height,
            ascent: half - middle,
            descent: (half + middle).max(0.0),
        };
        let small = Self {
            pieces: vec![(text, place)],
            strokes: Vec::new(),
            is_level: true,
        };
        Some((small, size))
    }
}

/// Text with small text over it.
pub(crate) struct RubyBox {
    pub base: Piece,
    pub base_x: f64,
    pub text: Piece,
    pub text_x: f64,
    /// How far the small text stands above the baseline.
    pub raise: f64,
}

impl Inline {
    pub fn new(
        context: &Context,
        object: &Object,
        look: &Rc<Look>,
        format: &Arc<ParagraphFormat>,
    ) -> (Self, InlineObject) {
        match object {
            Object::Drawing(drawing) => {
                let [left, top, right, bottom] = drawing.effects.map(emu);
                let width = emu(drawing.width);
                let own = (width, context.drawing_height(drawing, width));
                let (width, height) = placed_size(context, drawing, own);
                let size = InlineObject {
                    width: width + left + right,
                    ascent: height + top + f64::from(look.style.style().rise),
                    descent: bottom,
                };
                (Self::Drawing, size)
            }
            Object::Ruby(ruby) => {
                let (ruby, size) = ruby_box(context, ruby, format);
                (Self::Ruby(Rc::new(ruby)), size)
            }
            Object::Separator => {
                // Two inches, as the word processor draws it.
                (
                    Self::None,
                    InlineObject {
                        width: 192.0,
                        ascent: 6.0,
                        descent: 2.0,
                    },
                )
            }
            Object::ContinuationSeparator => (
                Self::None,
                InlineObject {
                    width: 1.0,
                    ascent: 6.0,
                    descent: 2.0,
                },
            ),
            _ => (Self::None, NO_ROOM),
        }
    }
}

pub(crate) fn piece(
    context: &Context,
    parts: &[(Arc<str>, Arc<RunProps>)],
    format: &Arc<ParagraphFormat>,
) -> Option<Piece> {
    let mut text = Vec::new();
    let mut runs = Vec::new();
    let mut looks = Vec::new();
    for (part, props) in parts {
        let look = context.look(props, format);
        let start = text.len();
        text.extend(part.encode_utf16());
        let length = text.len() - start;
        runs.push(Run {
            length,
            style: look.style.clone(),
            content: RunContent::Text,
        });
        looks.push(look);
    }
    let mark = looks.first()?.style.clone();
    let shape = context
        .text
        .shape(&ParagraphSource::new(&text, &runs, mark));
    let line = shape.break_line(&context.text, 0, &LineOptions::new(1e6))?;
    Some(Piece {
        shape: Rc::new(shape),
        line,
        looks,
    })
}

fn ruby_box(
    context: &Context,
    ruby: &Ruby,
    format: &Arc<ParagraphFormat>,
) -> (RubyBox, InlineObject) {
    let empty = [(Arc::from(""), Arc::default())];
    let part = |parts: &[(Arc<str>, Arc<RunProps>)]| {
        piece(context, parts, format)
            .or_else(|| piece(context, &empty, format))
            .expect("one run gives a line")
    };
    let (base, text) = (part(&ruby.base), part(&ruby.text));
    let (base_width, text_width) = (base.line.width, text.line.width);
    let width = base_width.max(text_width);
    let place = |own: f64| match &*ruby.alignment {
        "left" => 0.0,
        "right" | "rightVertical" => width - own,
        _ => (width - own) / 2.0,
    };
    let raise = match ruby.raise {
        0 => f64::from(base.line.ascent + text.line.descent),
        raise => half_points(raise),
    };
    let size = InlineObject {
        width,
        ascent: (raise + f64::from(text.line.ascent)).max(f64::from(base.line.ascent)),
        descent: f64::from(base.line.descent),
    };
    (
        RubyBox {
            base_x: place(base_width),
            text_x: place(text_width),
            base,
            text,
            raise,
        },
        size,
    )
}

/// An object beside the text, at its place.
#[derive(Clone)]
pub(crate) struct FloatBox {
    pub key: FloatKey,
    /// The block the object is anchored in, or the first one of its content.
    pub block: usize,
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    pub behind: bool,
    pub order: u32,
    /// The text around the object is turned, and the object is not.
    pub turn: Option<Turn>,
    pub content: FloatContent,
}

impl FloatBox {
    /// Leads from the object to the text around it.
    pub fn matrix(&self) -> Matrix {
        let stands = self.turn.map_or(Matrix::IDENTITY, |turn| {
            turn.stands((self.width, self.height))
        });
        stands * Matrix::create_translation(self.left, self.top)
    }
}

#[derive(Clone)]
pub(crate) enum FloatContent {
    Drawing(Arc<Object>),
    /// Blocks of the same story: a frame or a table with text around it.
    Blocks(Rc<Content>),
}

/// A shape that is as high as its text.
pub(crate) struct Fit {
    story: StoryId,
    /// What the margins take: at the sides, and above and below.
    sides: f64,
    levels: f64,
    /// The part of the shape that is for text.
    share: (f64, f64),
}

impl Fit {
    fn new(drawing: &Drawing) -> Option<Self> {
        let &[story] = drawing.stories.as_slice() else {
            return None;
        };
        let content = docx::drawing_content(&drawing.element)?;
        let size = Size::new(emu(drawing.width).max(1.0), emu(drawing.height).max(1.0));
        let (body, text) = if &*content.local == "drawing" {
            let shape = content
                .elements()
                .next()?
                .child(Ns::A, "graphic")?
                .child(Ns::A, "graphicData")?
                .child_local("wsp")?;
            let geometry = shape
                .child_local("spPr")
                .map(ShapeProperties::read)
                .and_then(|properties| properties.geometry)
                .unwrap_or_else(Geometry::rectangle);
            (
                BodyProperties::read(shape.child_local("bodyPr")?),
                geometry.evaluate(size).text_rectangle,
            )
        } else {
            let shape = content
                .elements()
                .find(|child| child.ns == Ns::V && &*child.local != "shapetype")?;
            let text = shape.child(Ns::V, "textbox")?;
            (
                crate::vml::body_of(shape, text),
                Rect::new(0.0, 0.0, size.width, size.height),
            )
        };
        let is_level = matches!(body.vertical, None | Some(VerticalText::Horizontal));
        if body.autofit != Some(Autofit::Shape) || !is_level {
            return None;
        }
        let (side, level) = BodyProperties::INSETS;
        let inset = |value: Option<i64>, usual: i64| emu(value.unwrap_or(usual));
        Some(Self {
            story,
            sides: inset(body.left, side) + inset(body.right, side),
            levels: inset(body.top, level) + inset(body.bottom, level),
            share: (text.width / size.width, text.height / size.height),
        })
    }
}

impl Context {
    /// The height of a drawing of a width. A shape can be as high as its text.
    pub fn drawing_height(&self, drawing: &Drawing, width: f64) -> f64 {
        let height = emu(drawing.height);
        if drawing.stories.len() != 1 {
            return height;
        }
        let key = Arc::as_ptr(&drawing.element) as usize;
        let known = self.fits.borrow().get(&key).map(|(_, fit)| fit.clone());
        let fit = known.unwrap_or_else(|| {
            let fit = Fit::new(drawing).map(Rc::new);
            self.fits
                .borrow_mut()
                .insert(key, (drawing.element.clone(), fit.clone()));
            fit
        });
        let Some(fit) = fit else { return height };
        // A text that holds its own shape has no height of its own.
        if self.fitting.get() > 4 {
            return height;
        }
        self.fitting.set(self.fitting.get() + 1);
        let room = (width * fit.share.0 - fit.sides).max(1.0);
        let text = self.story(fit.story, None).content(self, room).height;
        self.fitting.set(self.fitting.get() - 1);
        ((text + fit.levels) / fit.share.1.max(0.1)).max(1.0)
    }
}

/// The rectangle of a drawing in a line. `corner` is the left edge of the line and its baseline.
pub(crate) fn inline_rect(
    context: &Context,
    object: &Object,
    size: &InlineObject,
    x: f64,
    corner: (f64, f64),
) -> Option<Rect> {
    let Object::Drawing(drawing) = object else {
        return None;
    };
    let [left, top, ..] = drawing.effects.map(emu);
    let width = emu(drawing.width);
    let (width, height) = (width, context.drawing_height(drawing, width));
    let placed = placed_size(context, drawing, (width, height));
    Some(Rect::new(
        corner.0 + x + left + (placed.0 - width) / 2.0,
        corner.1 - size.ascent + top + (placed.1 - height) / 2.0,
        width,
        height,
    ))
}

/// The size of the box that a drawing is placed by.
fn placed_size(context: &Context, drawing: &Drawing, (width, height): (f64, f64)) -> (f64, f64) {
    let rotation = (rotation(drawing) * 60_000.0) as i32;
    let is_old = matches!(&*drawing.element.local, "pict" | "object");
    if !is_old && lies_across(rotation) && context.compatibility_mode() >= 14 {
        (height, width)
    } else {
        (width, height)
    }
}

/// How far a drawing is turned, in degrees.
pub(crate) fn rotation(drawing: &Drawing) -> f64 {
    let mut turned = None;
    drawing.element.visit(&mut |element| {
        if turned.is_some() {
            return;
        }
        if element.ns == Ns::A && &*element.local == "xfrm" {
            let angle = element
                .attr("rot")
                .and_then(|angle| angle.parse::<f64>().ok());
            turned = Some(angle.unwrap_or(0.0) / 60_000.0);
        } else if element.ns == Ns::V && &*element.local != "shapetype" {
            if let Some(style) = element.attr("style") {
                let style = docx::VmlStyle::new(style);
                turned = Some(
                    style
                        .get("rotation")
                        .and_then(crate::vml::angle)
                        .unwrap_or(0.0),
                );
            }
        }
    });
    turned.unwrap_or(0.0)
}

/// A rectangle by its edges.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Area {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

/// What floating objects are placed by.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Place {
    /// An endless page has neither a top nor a bottom: what is placed by them goes to its text.
    pub page: Area,
    /// The page without its margins.
    pub margins: Area,
    /// The page lies on the right side of an open book.
    pub odd: bool,
    /// The content is a cell, whose edges stand for those of the page.
    pub cell: bool,
    /// Other text stands above the content, so an object that reaches up concerns it.
    pub above: bool,
    /// The text is turned on the page. All areas are as the text sees them.
    pub turn: Option<Turn>,
}

impl Place {
    /// The place of content in a cell or another room of its own.
    pub fn cell(width: f64) -> Self {
        let area = Area {
            left: 0.0,
            top: 0.0,
            right: width,
            bottom: f64::INFINITY,
        };
        Self {
            page: area,
            margins: area,
            odd: true,
            cell: true,
            above: false,
            turn: None,
        }
    }

    /// The corner of a frame or a floating table.
    pub fn fixed(
        &self,
        (anchor_x, x, align_x): (HorizontalAnchor, Option<f64>, Option<AnchorAlign>),
        (anchor_y, y, align_y): (VerticalAnchor, Option<f64>, Option<AnchorAlign>),
        (width, height): (f64, f64),
        column: (f64, f64),
        text_top: f64,
    ) -> (f64, f64) {
        let (from, to) = match anchor_x {
            HorizontalAnchor::Text => column,
            HorizontalAnchor::Margin => (self.margins.left, self.margins.right),
            HorizontalAnchor::Page => (self.page.left, self.page.right),
        };
        let left = match align_x {
            Some(AnchorAlign::Center) => (from + to - width) / 2.0,
            Some(AnchorAlign::Right) => to - width,
            Some(AnchorAlign::Inside) if !self.odd => to - width,
            Some(AnchorAlign::Outside) if self.odd => to - width,
            Some(_) => from,
            None => from + x.unwrap_or(0.0),
        };
        let (from, to) = match anchor_y {
            VerticalAnchor::Text => (text_top, f64::INFINITY),
            VerticalAnchor::Margin => (self.margins.top, self.margins.bottom),
            VerticalAnchor::Page => (self.page.top, self.page.bottom),
        };
        if !from.is_finite() {
            return (left, text_top);
        }
        let bounded = to.is_finite();
        let top = match align_y {
            Some(AnchorAlign::Center) if bounded => (from + to - height) / 2.0,
            Some(AnchorAlign::Bottom | AnchorAlign::Outside) if bounded => to - height,
            Some(AnchorAlign::Inline) => text_top,
            Some(_) => from,
            None => from + y.unwrap_or(0.0),
        };
        (left, self.inside(top, height))
    }

    /// Keeps an object on the page.
    fn inside(&self, top: f64, height: f64) -> f64 {
        if !self.page.bottom.is_finite() {
            return top;
        }
        top.min(self.page.bottom - height).max(self.page.top)
    }
}

/// The place and the size of a floating drawing.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Placed {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    /// Degrees.
    turned: f64,
}

/// Places a floating drawing whose paragraph is in `column`, with the top of the paragraph and of
/// the line of the anchor, and the position of the anchor on the line.
fn place(
    context: &Context,
    drawing: &Drawing,
    anchor: &Anchor,
    place: &Place,
    column: (f64, f64),
    (paragraph_top, line_top): (f64, f64),
    character: f64,
) -> Placed {
    let (page, margins) = (&place.page, &place.margins);
    let inside_is_left = place.odd;
    // The sides of the page come first, then those of the margins.
    let share =
        |relative: &Option<(Str, i32)>, page: (f64, f64), margin: (f64, f64), usual: f64| {
            let Some((base, percent)) = relative.as_ref().filter(|(_, percent)| *percent > 0)
            else {
                return usual;
            };
            let whole = match &**base {
                "page" => page.1 - page.0,
                "leftMargin" | "topMargin" => margin.0 - page.0,
                "rightMargin" | "bottomMargin" => page.1 - margin.1,
                "insideMargin" if inside_is_left => margin.0 - page.0,
                "insideMargin" => page.1 - margin.1,
                "outsideMargin" if inside_is_left => page.1 - margin.1,
                "outsideMargin" => margin.0 - page.0,
                _ => margin.1 - margin.0,
            };
            if whole.is_finite() && whole > 0.0 {
                whole * f64::from(*percent) / 100_000.0
            } else {
                usual
            }
        };
    let width = share(
        &anchor.relative_width,
        (page.left, page.right),
        (margins.left, margins.right),
        emu(drawing.width),
    );
    let height = share(
        &anchor.relative_height,
        (page.top, page.bottom),
        (margins.top, margins.bottom),
        context.drawing_height(drawing, width),
    );
    let own = (width, height);
    let (width, height) = placed_size(context, drawing, own);
    let (from, to) = match anchor.horizontal.0 {
        HorizontalBase::Page => (page.left, page.right),
        HorizontalBase::Margin => (margins.left, margins.right),
        HorizontalBase::Column => column,
        HorizontalBase::Character => (character, character),
        HorizontalBase::LeftMargin => (page.left, margins.left),
        HorizontalBase::RightMargin => (margins.right, page.right),
        HorizontalBase::InsideMargin if inside_is_left => (page.left, margins.left),
        HorizontalBase::InsideMargin => (margins.right, page.right),
        HorizontalBase::OutsideMargin if inside_is_left => (margins.right, page.right),
        HorizontalBase::OutsideMargin => (page.left, margins.left),
    };
    let left = match anchor.horizontal.1 {
        Place_::Offset(offset) => from + emu(offset),
        Place_::Percent(percent) => from + (to - from) * f64::from(percent) / 100_000.0,
        Place_::Align(align) => match align {
            AnchorAlign::Center => (from + to - width) / 2.0,
            AnchorAlign::Right => to - width,
            AnchorAlign::Inside if !inside_is_left => to - width,
            AnchorAlign::Outside if inside_is_left => to - width,
            _ => from,
        },
    };
    let (from, to) = match anchor.vertical.0 {
        VerticalBase::Page => (page.top, page.bottom),
        VerticalBase::Margin => (margins.top, margins.bottom),
        VerticalBase::Paragraph => (paragraph_top, f64::INFINITY),
        VerticalBase::Line => (line_top, f64::INFINITY),
        VerticalBase::TopMargin | VerticalBase::InsideMargin => (page.top, margins.top),
        VerticalBase::BottomMargin | VerticalBase::OutsideMargin => (margins.bottom, page.bottom),
    };
    let bounded = from.is_finite() && to.is_finite();
    let top = match anchor.vertical.1 {
        Place_::Offset(offset) if from.is_finite() => from + emu(offset),
        Place_::Percent(percent) if bounded => from + (to - from) * f64::from(percent) / 100_000.0,
        Place_::Align(align) if bounded => match align {
            AnchorAlign::Center => (from + to - height) / 2.0,
            AnchorAlign::Bottom | AnchorAlign::Outside => to - height,
            _ => from,
        },
        _ => paragraph_top,
    };
    // An object that belongs to the text stays on its page.
    let follows = matches!(
        anchor.vertical.0,
        VerticalBase::Paragraph | VerticalBase::Line
    );
    let top = if follows && anchor.wrap != TextWrap::None {
        place.inside(top, height)
    } else {
        top
    };
    Placed {
        left: left + (width - own.0) / 2.0,
        top: top + (height - own.1) / 2.0,
        width: own.0,
        height: own.1,
        turned: rotation(drawing),
    }
}

impl Placed {
    /// The corner and the size of the box around the drawing as it is turned.
    fn around(&self) -> (f64, f64, f64, f64) {
        let (sin, cos) = self.turned.to_radians().sin_cos();
        let (sin, cos) = (sin.abs(), cos.abs());
        let width = self.width * cos + self.height * sin;
        let height = self.height * cos + self.width * sin;
        let left = self.left + (self.width - width) / 2.0;
        (left, self.top + (self.height - height) / 2.0, width, height)
    }
}

use ferroui_word_model::Place as Place_;

/// The place of a floating drawing and the room that it takes from the text, as the text sees them.
#[allow(clippy::too_many_arguments)] // What a drawing can be placed by.
pub(crate) fn settle(
    context: &Context,
    drawing: &Drawing,
    anchor: &Anchor,
    place: &Place,
    column: (f64, f64),
    tops: (f64, f64),
    character: f64,
    key: FloatKey,
) -> (Placed, Option<Exclusion>) {
    let Some(turn) = &place.turn else {
        let placed = self::place(context, drawing, anchor, place, column, tops, character);
        let exclusion = exclusion(anchor, &placed, key);
        return (placed, exclusion);
    };
    // In turned text the object is placed by the upright page, where a column has its lines
    // side by side.
    let upright = turn.upright(place);
    let (start, end) = (
        turn.outward((column.0, tops.0)),
        turn.outward((column.1, tops.0)),
    );
    let at = turn.outward((character, tops.1));
    let mut placed = self::place(
        context,
        drawing,
        anchor,
        &upright,
        (upright.margins.left, upright.margins.right),
        (start.1.min(end.1), at.1),
        at.0,
    );
    let exclusion = exclusion(anchor, &placed, key).map(|room| {
        let area = turn.area_inward(Area {
            left: room.left,
            top: room.top,
            right: room.right,
            bottom: room.bottom,
        });
        let turned = |contour: Rc<Vec<(f64, f64)>>| {
            Rc::new(contour.iter().map(|point| turn.inward(*point)).collect())
        };
        Exclusion {
            left: area.left,
            top: area.top,
            right: area.right,
            bottom: area.bottom,
            contour: room.contour.map(turned),
            ..room
        }
    });
    let area = turn.area_inward(Area {
        left: placed.left,
        top: placed.top,
        right: placed.left + placed.width,
        bottom: placed.top + placed.height,
    });
    (placed.left, placed.top) = (area.left, area.top);
    (placed, exclusion)
}

/// The room a floating drawing takes from the text.
fn exclusion(anchor: &Anchor, place: &Placed, key: FloatKey) -> Option<Exclusion> {
    let [left, top, right, bottom] = anchor.distance.map(emu);
    let (around_left, around_top, width, height) = place.around();
    let (side, contour) = match &anchor.wrap {
        TextWrap::None => return None,
        TextWrap::Square(side) => (Some(*side), None),
        TextWrap::TopBottom => (None, None),
        TextWrap::Tight { side, contour, .. } => {
            let corner = |&(x, y): &(i32, i32)| {
                let x = around_left + width * f64::from(x) / 21_600.0;
                let y = around_top + height * f64::from(y) / 21_600.0;
                // The distance goes to both sides of the contour.
                let middle = around_left + width / 2.0;
                (if x < middle { x - left } else { x + right }, y)
            };
            let corners: Vec<(f64, f64)> = contour.iter().map(corner).collect();
            (Some(*side), (corners.len() > 2).then(|| Rc::new(corners)))
        }
    };
    let mut exclusion = Exclusion {
        key,
        left: around_left - left,
        top: around_top - top,
        right: around_left + width + right,
        bottom: around_top + height + bottom,
        side,
        contour,
    };
    if let Some(contour) = &exclusion.contour {
        let fold = |pick: fn(&(f64, f64)) -> f64, join: fn(f64, f64) -> f64| {
            contour.iter().map(pick).reduce(join).unwrap_or_default()
        };
        exclusion.left = fold(|corner| corner.0, f64::min);
        exclusion.right = fold(|corner| corner.0, f64::max);
        exclusion.top = fold(|corner| corner.1, f64::min);
        exclusion.bottom = fold(|corner| corner.1, f64::max);
    }
    Some(exclusion)
}

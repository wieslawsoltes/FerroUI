//! Objects in the text and beside it: how much room they take and where they stand.

use crate::context::{Context, Look};
use crate::exclusion::{Exclusion, FloatKey};
use crate::flow::Content;
use crate::shape::NO_ROOM;
use crate::units::{emu, half_points};
use ferroui_document_text::{
    InlineObject, Line, LineOptions, ParagraphSource, Run, RunContent, ShapedParagraph,
};
use ferroui_word_model::resolve::ParagraphFormat;
use ferroui_word_model::*;
use std::rc::Rc;
use std::sync::Arc;

/// What an object in a line is made of.
pub(crate) enum Inline {
    None,
    Drawing,
    Ruby(Rc<RubyBox>),
}

/// Text on one line.
pub(crate) struct Piece {
    pub shape: ShapedParagraph,
    pub line: Line,
    pub looks: Vec<Rc<Look>>,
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
                let size = InlineObject {
                    width: emu(drawing.width) + left + right,
                    ascent: emu(drawing.height) + top + f64::from(look.style.style().rise),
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

fn piece(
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
    Some(Piece { shape, line, looks })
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
    pub content: FloatContent,
}

#[derive(Clone)]
pub(crate) enum FloatContent {
    Drawing(Arc<Object>),
    /// Blocks of the same story: a frame or a table with text around it.
    Blocks(Rc<Content>),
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
    pub page: Area,
    /// The page without its margins.
    pub margins: Area,
    /// The page lies on the right side of an open book.
    pub odd: bool,
    /// The content is a cell, whose edges stand for those of the page.
    pub cell: bool,
    /// Other text stands above the content, so an object that reaches up concerns it.
    pub above: bool,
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
}

/// Places a floating drawing whose paragraph is in `column`, with the top of the paragraph and of
/// the line of the anchor, and the position of the anchor on the line.
pub(crate) fn place(
    drawing: &Drawing,
    anchor: &Anchor,
    place: &Place,
    column: (f64, f64),
    (paragraph_top, line_top): (f64, f64),
    character: f64,
) -> Placed {
    let (page, margins) = (&place.page, &place.margins);
    let share = |relative: &Option<(Str, i32)>, page: f64, margin: f64, usual: f64| match relative {
        Some((base, percent)) if *percent > 0 => {
            let whole = if &**base == "page" { page } else { margin };
            if whole.is_finite() {
                whole * f64::from(*percent) / 100_000.0
            } else {
                usual
            }
        }
        _ => usual,
    };
    let width = share(
        &anchor.relative_width,
        page.right - page.left,
        margins.right - margins.left,
        emu(drawing.width),
    );
    let height = share(
        &anchor.relative_height,
        page.bottom - page.top,
        margins.bottom - margins.top,
        emu(drawing.height),
    );
    let inside_is_left = place.odd;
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
        left,
        top,
        width,
        height,
    }
}

use ferroui_word_model::Place as Place_;

/// The room a floating drawing takes from the text.
pub(crate) fn exclusion(anchor: &Anchor, place: &Placed, key: FloatKey) -> Option<Exclusion> {
    let [left, top, right, bottom] = anchor.distance.map(emu);
    let (side, contour) = match &anchor.wrap {
        TextWrap::None => return None,
        TextWrap::Square(side) => (Some(*side), None),
        TextWrap::TopBottom => (None, None),
        TextWrap::Tight { side, contour, .. } => {
            let corner = |&(x, y): &(i32, i32)| {
                let x = place.left + place.width * f64::from(x) / 21_600.0;
                let y = place.top + place.height * f64::from(y) / 21_600.0;
                // The distance goes to both sides of the contour.
                let middle = place.left + place.width / 2.0;
                (if x < middle { x - left } else { x + right }, y)
            };
            let corners: Vec<(f64, f64)> = contour.iter().map(corner).collect();
            (Some(*side), (corners.len() > 2).then(|| Rc::new(corners)))
        }
    };
    let mut exclusion = Exclusion {
        key,
        left: place.left - left,
        top: place.top - top,
        right: place.left + place.width + right,
        bottom: place.top + place.height + bottom,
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

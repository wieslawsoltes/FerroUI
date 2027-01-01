//! Objects in the text and beside it: how much room they take and where they stand.

use crate::context::{Context, Look};
use crate::exclusion::{Exclusion, FloatKey};
use crate::flow::Content;
use crate::math::MathBox;
use crate::shape::NO_ROOM;
use crate::units::{emu, half_points};
use ferroui_document_text::{
    InlineObject, Line, LineOptions, ParagraphSource, Run, RunContent, ShapedParagraph,
};
use ferroui_drawingml::properties::{Geometry, ShapeProperties};
use ferroui_drawingml::text::{Autofit, BodyProperties, VerticalText};
use ferroui_geometry::{Rect, Size};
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
    /// Degrees.
    turned: f64,
}

/// Places a floating drawing whose paragraph is in `column`, with the top of the paragraph and of
/// the line of the anchor, and the position of the anchor on the line.
pub(crate) fn place(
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

/// The room a floating drawing takes from the text.
pub(crate) fn exclusion(anchor: &Anchor, place: &Placed, key: FloatKey) -> Option<Exclusion> {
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

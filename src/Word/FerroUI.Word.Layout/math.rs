//! Equations in the text. One in a line is laid out in pieces that the line may be broken
//! between; equations on lines of their own take the whole width of their paragraph.

use crate::context::{Context, Look, Markup, Rgb};
use ferroui_document_text::{InlineObject, TextContext};
use ferroui_drawingml::color::Rgba;
use ferroui_openxml::Element;
use ferroui_openxml_math::{
    Formats, LayoutOptions, Math, MathContext, MathDefaults, MathLayout, RunFormat,
};
use ferroui_rendering_contracts::platform::render_interface;
use ferroui_word_model::resolve::ParagraphFormat;
use ferroui_word_model::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

ferroui_system::ferro_thread_local! {
    /// The fonts for equations, which all documents with the same fonts for text share.
    static FONTS: RefCell<Option<(Rc<TextContext>, Rc<MathContext>)>> = const { RefCell::new(None) };
}

pub(crate) fn math_context(text: &Rc<TextContext>) -> Rc<MathContext> {
    FONTS.with_borrow_mut(|known| match known {
        Some((of, context)) if Rc::ptr_eq(of, text) => context.clone(),
        _ => {
            let render = render_interface();
            let context = Rc::new(MathContext::new(text.clone(), render));
            *known = Some((text.clone(), context.clone()));
            context
        }
    })
}

/// An equation with its layout.
pub(crate) struct MathBox {
    math: Math,
    look: Rc<Look>,
    format: Arc<ParagraphFormat>,
    /// The width of the paragraph, for equations on lines of their own.
    width: Option<f64>,
    /// The colour of text that has none.
    color: Rgb,
    pub pieces: Vec<Rc<MathLayout>>,
    /// The same on another ground.
    other: RefCell<Option<(Rgb, Vec<Rc<MathLayout>>)>>,
}

/// What the properties of a run in an equation mean.
struct Resolved<'a> {
    context: &'a Context,
    format: &'a Arc<ParagraphFormat>,
}

fn rgba([red, green, blue]: Rgb) -> Rgba {
    Rgba::from_rgb(u32::from_be_bytes([0, red, green, blue]))
}

impl Resolved<'_> {
    fn of(&self, look: &Look, color: Rgba) -> RunFormat {
        let props = &look.props;
        let family = props
            .font_ascii
            .as_ref()
            .map(|font| self.context.resolver.font(font))
            .unwrap_or_default();
        let on = |value: Option<bool>| value == Some(true);
        let mut format = RunFormat::new(look.size, look.color.map_or(color, rgba), &family);
        format.is_bold = on(props.bold);
        format.is_italic = on(props.italic);
        format.underline = look.underline.is_some();
        format.strike = on(props.strike) || on(props.double_strike);
        format.highlight = look.ground.map(rgba);
        format.is_hidden = look.hidden && !self.context.options.hidden_text;
        format
    }
}

impl Formats for Resolved<'_> {
    fn resolve(&self, properties: &Element, base: &RunFormat) -> RunFormat {
        let props = Arc::new(RunProps::read(properties));
        let look = self.context.look(&props, self.format);
        self.of(&look, base.color)
    }
}

impl MathBox {
    pub fn new(
        context: &Context,
        equation: &Equation,
        look: &Rc<Look>,
        format: &Arc<ParagraphFormat>,
        width: Option<f64>,
    ) -> Self {
        let mut math = Math::read(&equation.element);
        // An equation beside other text is a part of its line.
        math.is_display = width.is_some();
        let mut made = Self {
            math,
            look: look.clone(),
            format: format.clone(),
            width,
            color: [0; 3],
            pieces: Vec::new(),
            other: RefCell::default(),
        };
        made.pieces = made.lay_out(context, made.color);
        made
    }

    fn lay_out(&self, context: &Context, color: Rgb) -> Vec<Rc<MathLayout>> {
        let formats = Resolved {
            context,
            format: &self.format,
        };
        let defaults = context
            .document
            .settings
            .math()
            .map(MathDefaults::read)
            .unwrap_or_default();
        // The colour of the run that stands for the equation is that of a mark around it.
        let options = LayoutOptions {
            format: formats.of(&self.look, rgba(color)),
            font: None,
            defaults: &defaults,
            formats: &formats,
            width: self
                .width
                .filter(|width| *width > 0.0)
                .unwrap_or(f64::INFINITY),
            placeholders: context.options.placeholders,
            deletions: context.options.markup != Markup::Final,
        };
        let fonts = math_context(&context.text);
        if self.width.is_some() {
            vec![Rc::new(fonts.lay_out(&self.math, &options))]
        } else {
            let pieces = fonts.lay_out_pieces(&self.math, &options);
            pieces.into_iter().map(Rc::new).collect()
        }
    }

    /// The room of a piece in its line.
    pub fn size(&self, piece: usize) -> InlineObject {
        let layout = &self.pieces[piece];
        InlineObject {
            width: layout.width,
            ascent: layout.ascent + layout.space_before,
            descent: layout.descent + layout.space_after,
        }
    }

    /// A piece as it looks where text is of this colour.
    pub fn piece(&self, context: &Context, piece: usize, color: Rgb) -> Option<Rc<MathLayout>> {
        if color == self.color || self.look.color.is_some() {
            return self.pieces.get(piece).cloned();
        }
        let mut other = self.other.borrow_mut();
        if other.as_ref().is_none_or(|(known, _)| *known != color) {
            *other = Some((color, self.lay_out(context, color)));
        }
        other.as_ref()?.1.get(piece).cloned()
    }
}

/// Whether an equation has its lines for itself: what is beside it are breaks at most.
pub(crate) fn stands_alone(paragraph: &Paragraph, index: usize) -> bool {
    let is_text = |run: &Run| match &run.content {
        Content::Text => true,
        Content::Code => false,
        Content::Object(object) => match &**object {
            Object::Equation(_) => true,
            Object::Drawing(drawing) => drawing.anchor.is_none(),
            Object::Symbol { .. } | Object::Value(_) | Object::Note { .. } => true,
            _ => false,
        },
    };
    let is_break = |run: &Run| {
        run.content
            .object()
            .is_some_and(|object| matches!(**object, Object::Break(_)))
    };
    let runs = &paragraph.runs;
    let is_free = |mut beside: Box<dyn Iterator<Item = &Run> + '_>| {
        beside
            .find(|run| is_break(run) || is_text(run))
            .is_none_or(is_break)
    };
    is_free(Box::new(runs[..index].iter().rev())) && is_free(Box::new(runs[index + 1..].iter()))
}

/// Whether the layout of a paragraph depends on its width.
pub(crate) fn has_wide_equation(paragraph: &Paragraph) -> bool {
    paragraph.runs.iter().enumerate().any(|(index, run)| {
        let is_display = run.content.object().is_some_and(
            |object| matches!(&**object, Object::Equation(equation) if equation.is_display()),
        );
        is_display && stands_alone(paragraph, index)
    })
}

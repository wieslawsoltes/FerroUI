//! What all parts of the layout share: styles, sizes, single characters, and stretched ones.

use super::format::{LayoutOptions, RunFormat};
use super::parts::{Laid, Letter, Part};
use crate::alphabet::is_slanted;
use crate::font::{
    Constant, MathContext, MathFont, Stretched, TextGlyphs, TextKey, DOTLESS_FORMS, FLAT_ACCENTS,
    SCRIPT_FORMS,
};
use crate::model::{Argument, MathObject, MAX_DEPTH};
use crate::operators::{class_of, Class};
use crate::position::{Position, Step};
use ferroui_drawingml::color::Rgba;
use ferroui_openxml::Element;
use std::rc::Rc;

/// How large the text of an argument is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Level {
    /// An equation on a line of its own.
    Display,
    /// An equation in the text, and the parts of a displayed fraction.
    Text,
    Script,
    ScriptScript,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Style {
    pub level: Level,
    /// Something is over the text, so that superscripts are raised less.
    pub is_cramped: bool,
}

impl Style {
    pub const DISPLAY: Self = Self {
        level: Level::Display,
        is_cramped: false,
    };
    pub const TEXT: Self = Self {
        level: Level::Text,
        is_cramped: false,
    };

    pub fn cramped(self) -> Self {
        Self {
            is_cramped: true,
            ..self
        }
    }

    pub fn is_script(self) -> bool {
        self.level >= Level::Script
    }

    pub fn is_display(self) -> bool {
        self.level == Level::Display
    }

    pub fn with(self, level: Level) -> Self {
        Self { level, ..self }
    }

    /// The style of a superscript; a subscript is cramped as well.
    pub fn script(self) -> Self {
        self.with(if self.is_script() {
            Level::ScriptScript
        } else {
            Level::Script
        })
    }

    /// The style of a numerator; a denominator is cramped as well.
    pub fn fraction(self) -> Self {
        self.with(match self.level {
            Level::Display => Level::Text,
            Level::Text => Level::Script,
            _ => Level::ScriptScript,
        })
    }

    /// The style of text in an argument that is some steps larger or smaller.
    pub fn resized(self, steps: i8) -> Self {
        // The display style has the size of the text style.
        let place = match self.level {
            Level::Display | Level::Text => 0,
            Level::Script => 1,
            Level::ScriptScript => 2,
        };
        match (place - steps).clamp(0, 2) {
            _ if steps == 0 => self,
            0 => self.with(self.level.min(Level::Text)),
            1 => self.with(Level::Script),
            _ => self.with(Level::ScriptScript),
        }
    }
}

pub(crate) struct Engine<'a> {
    pub context: &'a MathContext,
    pub options: &'a LayoutOptions<'a>,
    pub font: Rc<MathFont>,
    /// Every argument that was laid out, as the position of its start.
    pub rows: Vec<Position>,
    /// The argument that is laid out at the moment.
    pub at: Position,
}

/// An object while it is laid out.
#[derive(Clone)]
pub(crate) struct Node<'m> {
    pub object: &'m MathObject,
    /// Its offset in its argument.
    pub offset: usize,
    pub style: Style,
    /// The look of what the object draws itself.
    pub color: Rgba,
    pub highlight: Option<Rgba>,
    /// The em size for its bars and distances.
    pub size: f64,
}

impl<'a> Engine<'a> {
    pub fn new(context: &'a MathContext, options: &'a LayoutOptions<'a>) -> Self {
        let family = options
            .font
            .as_deref()
            .or(options.defaults.font.as_deref())
            .unwrap_or("Cambria Math");
        Self {
            context,
            options,
            font: context.font(family),
            rows: Vec::new(),
            at: Position::default(),
        }
    }

    /// The em size of text in a style.
    pub fn scaled(&self, size: f64, style: Style) -> f64 {
        size * match style.level {
            Level::Display | Level::Text => 1.0,
            Level::Script => self.font.script_scale,
            Level::ScriptScript => self.font.script_script_scale,
        }
    }

    pub fn constant(&self, constant: Constant, size: f64) -> f64 {
        self.font.constant(constant) * size
    }

    /// The height of the line in the middle of operators and fractions.
    pub fn axis(&self, size: f64) -> f64 {
        self.constant(Constant::AxisHeight, size)
    }

    /// The look of a run, or of what an object draws, from its properties.
    pub fn format(&self, properties: Option<&Element>) -> RunFormat {
        match properties {
            Some(properties) => self
                .options
                .formats
                .resolve(properties, &self.options.format),
            None => self.options.format.clone(),
        }
    }

    pub fn node<'m>(&self, object: &'m MathObject, offset: usize, style: Style) -> Node<'m> {
        // The properties of the run are in `m:ctrlPr`.
        let properties = object
            .control
            .as_deref()
            .and_then(|control| control.child_local("rPr"));
        let format = self.format(properties);
        let size = self.scaled(format.size, style);
        Node {
            object,
            offset,
            style,
            color: format.color,
            highlight: format.highlight,
            size,
        }
    }

    /// Lays out an argument of an object.
    pub fn argument(&mut self, node: &Node<'_>, argument: usize, style: Style) -> Laid {
        let empty = Argument::default();
        // A model that was made deeper than files are read is not followed to its end.
        let is_shown = self.at.path.len() <= MAX_DEPTH;
        let content = node
            .object
            .arguments
            .get(argument)
            .filter(|_| is_shown)
            .unwrap_or(&empty);
        self.in_argument(node, argument, |engine| engine.row(content, style))
    }

    /// Does something with the place in an argument of an object.
    pub fn in_argument<T>(
        &mut self,
        node: &Node<'_>,
        argument: usize,
        work: impl FnOnce(&mut Self) -> T,
    ) -> T {
        self.at.path.push(Step {
            offset: node.offset,
            argument,
        });
        let result = work(self);
        self.at.path.pop();
        result
    }

    /// Notes that the argument at the current place is laid out, and gives its number.
    pub fn enter(&mut self) -> usize {
        self.rows.push(Position {
            offset: 0,
            ..self.at.clone()
        });
        self.rows.len() - 1
    }

    /// A glyph of the font for mathematics on the baseline.
    pub fn glyph(&self, glyph: u16, size: f64, color: Rgba) -> Laid {
        let extent = self.font.extent(glyph);
        let mut laid = Laid {
            width: self.font.advance(glyph) * size,
            ascent: extent.ascent * size,
            descent: extent.descent * size,
            italic: self.font.italics_correction(glyph).unwrap_or(0.0) * size,
            accent: self.font.accent_attachment(glyph).map(|place| place * size),
            letter: Some(Letter {
                glyph,
                size,
                dotless: None,
            }),
            ..Laid::default()
        };
        if extent != crate::font::Extent::default() {
            laid.push(
                0.0,
                0.0,
                Part::Glyph {
                    typeface: Rc::clone(self.font.typeface()),
                    glyph,
                    size,
                    color,
                },
            );
        }
        laid
    }

    /// Text that the font for mathematics is not taken for.
    pub fn text(&self, key: TextKey, size: f64, color: Rgba) -> (Laid, Rc<TextGlyphs>) {
        let text = self.context.text(key);
        let scale = size / TextGlyphs::SIZE;
        let ink = text.ink.unwrap_or_default();
        let mut laid = Laid {
            width: text.stops.iter().copied().fold(0.0, f64::max) * scale,
            ascent: -ink.y * scale,
            descent: (ink.y + ink.height) * scale,
            ..Laid::default()
        };
        for run in &text.runs {
            laid.push(
                0.0,
                0.0,
                Part::Text {
                    run: Rc::clone(run),
                    scale: (scale, scale),
                    color,
                },
            );
        }
        (laid, text)
    }

    /// A character of an equation. `plain` is the letter without its alphabet, which is drawn
    /// with a font for text when no font has the character itself.
    pub fn character(
        &self,
        character: char,
        plain: (char, bool, bool),
        style: Style,
        size: f64,
        color: Rgba,
    ) -> Laid {
        let class = class_of(character);
        if let Some(glyph) = self.font.glyph(character) {
            let is_prime = matches!(character, '′' | '″' | '‴' | '⁗' | '‵');
            if is_prime {
                return self.prime(glyph, style, size, color);
            }
            let form = match style.level {
                Level::Script => self.font.form(SCRIPT_FORMS, glyph, 0),
                Level::ScriptScript => self.font.form(SCRIPT_FORMS, glyph, 1),
                _ => None,
            };
            let mut laid = self
                .glyph(form.unwrap_or(glyph), size, color)
                .with_class(class, class);
            if laid.italic == 0.0 && is_slanted(character) {
                // The font does not say how far the letter leans out of its width.
                let extent = self.font.extent(form.unwrap_or(glyph));
                laid.italic = (extent.right * size - laid.width).max(0.0);
            }
            if let Some(letter) = &mut laid.letter {
                let spare = match character {
                    '𝑖' => self.font.glyph('𝚤'),
                    '𝑗' => self.font.glyph('𝚥'),
                    'i' => self.font.glyph('ı'),
                    'j' => self.font.glyph('ȷ'),
                    _ => None,
                };
                letter.dotless = self.font.form(DOTLESS_FORMS, glyph, 0).or(spare);
            }
            return laid;
        }
        let family = self.font.face.typeface.family_name();
        let key = |text: char, is_bold, is_italic| TextKey {
            text: String::from(text).into(),
            family: family.into(),
            is_bold,
            is_italic,
        };
        let has_glyphs = |text: &TextGlyphs| {
            let mut glyphs = text.runs.iter().flat_map(|run| run.glyph_list());
            glyphs.all(|glyph| glyph.glyph_index != 0)
        };
        let (mut laid, mut text) = self.text(key(character, false, false), size, color);
        let (letter, is_bold, is_italic) = plain;
        if letter != character && !has_glyphs(&text) {
            (laid, text) = self.text(key(letter, is_bold, is_italic), size, color);
        }
        let right = text.ink.map_or(0.0, |ink| ink.x + ink.width) * size / TextGlyphs::SIZE;
        let italic = if is_italic && letter.is_alphabetic() {
            (right - laid.width).max(0.0)
        } else {
            0.0
        };
        Laid { italic, ..laid }.with_class(class, class)
    }

    /// A prime that stands behind a letter and not in a superscript. Most fonts have it as large
    /// as it is needed there, and on the baseline.
    fn prime(&self, glyph: u16, style: Style, size: f64, color: Rgba) -> Laid {
        let form = self.font.form(
            SCRIPT_FORMS,
            glyph,
            usize::from(style.level == Level::ScriptScript),
        );
        let bottom = -self.font.extent(form.unwrap_or(glyph)).descent;
        let is_raised = bottom > 0.25;
        if style.is_script() {
            // In a superscript it is raised by that already.
            let laid = self.glyph(form.unwrap_or(glyph), size, color);
            return if is_raised {
                laid.raised(-bottom * size)
            } else {
                laid
            };
        }
        if is_raised && form.is_none() {
            return self.glyph(glyph, size, color);
        }
        let small = size * self.font.script_scale;
        let raise = self.constant(Constant::SuperscriptShiftUp, size)
            - if is_raised { bottom * small } else { 0.0 };
        let laid = self.glyph(form.unwrap_or(glyph), small, color);
        // It goes up to the top of the letters at least.
        let raise = raise.max(0.72 * size - laid.ascent);
        laid.raised(raise)
    }

    /// A stretched glyph. An upright one stands on the baseline.
    pub fn stretched(
        &self,
        stretched: Stretched,
        size: f64,
        color: Rgba,
        is_vertical: bool,
    ) -> Laid {
        match stretched {
            Stretched::Glyph(glyph) => self.glyph(glyph, size, color),
            Stretched::Assembly {
                pieces,
                length,
                italic,
            } => {
                let mut laid = Laid {
                    italic: italic * size,
                    ..Laid::default()
                };
                if !is_vertical {
                    // An accent is as high over the baseline as its pieces are.
                    let extents = || pieces.iter().map(|(glyph, _)| self.font.extent(*glyph));
                    laid.ascent = extents()
                        .map(|extent| extent.ascent * size)
                        .reduce(f64::max)
                        .unwrap_or(0.0);
                    laid.descent = extents()
                        .map(|extent| extent.descent * size)
                        .reduce(f64::max)
                        .unwrap_or(0.0);
                }
                for (glyph, at) in pieces {
                    let extent = self.font.extent(glyph);
                    let (x, y) = if is_vertical {
                        (0.0, -(at + extent.descent) * size)
                    } else {
                        ((at - extent.left) * size, 0.0)
                    };
                    if is_vertical {
                        laid.width = laid.width.max(self.font.advance(glyph) * size);
                    }
                    laid.push(
                        x,
                        y,
                        Part::Glyph {
                            typeface: Rc::clone(self.font.typeface()),
                            glyph,
                            size,
                            color,
                        },
                    );
                }
                if is_vertical {
                    laid.ascent = length * size;
                } else {
                    laid.width = length * size;
                }
                laid
            }
            Stretched::Scaled(glyph, factor) => {
                let extent = self.font.extent(glyph);
                let scale = if is_vertical {
                    (1.0, factor)
                } else {
                    (factor, 1.0)
                };
                let mut laid = Laid {
                    width: if is_vertical {
                        self.font.advance(glyph)
                    } else {
                        (extent.right - extent.left) * factor
                    } * size,
                    ascent: extent.ascent * size * scale.1,
                    descent: extent.descent * size * scale.1,
                    ..Laid::default()
                };
                let x = if is_vertical {
                    0.0
                } else {
                    -extent.left * factor * size
                };
                laid.push(
                    x,
                    0.0,
                    Part::Scaled {
                        typeface: Rc::clone(self.font.typeface()),
                        glyph,
                        size,
                        scale,
                        color,
                    },
                );
                laid
            }
        }
    }

    /// The box with its middle on the axis.
    pub fn centered(&self, laid: Laid, size: f64) -> Laid {
        let by = self.axis(size) - (laid.ascent - laid.descent) / 2.0;
        laid.raised(by)
    }

    /// A bracket, a slash or another upright character that is as high as `height`, with its
    /// middle on the axis. A character that does not reach up to `least` is as it is.
    pub fn upright(&self, character: char, height: f64, size: f64, color: Rgba) -> Laid {
        let class = class_of(character);
        let plain = (character, false, false);
        let Some(glyph) = self.font.glyph(character) else {
            if let Some(drawn) = self.drawn_bracket(character, height, size, color) {
                return drawn;
            }
            let laid = self.character(character, plain, Style::TEXT, size, color);
            return self.centered(laid, size).with_class(class, class);
        };
        let extent = self.font.extent(glyph);
        if (extent.ascent + extent.descent) * size >= height {
            return self
                .centered(self.glyph(glyph, size, color), size)
                .with_class(class, class);
        }
        let stretched = self.font.stretch(glyph, true, height / size, true);
        if matches!(stretched, Stretched::Scaled(..)) {
            if let Some(drawn) = self.drawn_bracket(character, height, size, color) {
                return drawn;
            }
        }
        self.centered(self.stretched(stretched, size, color, true), size)
            .with_class(class, class)
    }

    /// Brackets of straight lines. They are drawn where the font has no tall ones, since a glyph
    /// that is scaled has thick ends.
    fn drawn_bracket(&self, character: char, height: f64, size: f64, color: Rgba) -> Option<Laid> {
        // The upright lines, and whether there are feet on the left or right at the top and the
        // bottom.
        let (lines, foot, top, bottom) = match character {
            '|' | '∣' => (1, 0.0, false, false),
            '‖' | '∥' => (2, 0.0, false, false),
            '[' => (1, 1.0, true, true),
            ']' => (1, -1.0, true, true),
            '⌈' => (1, 1.0, true, false),
            '⌉' => (1, -1.0, true, false),
            '⌊' => (1, 1.0, false, true),
            '⌋' => (1, -1.0, false, true),
            _ => return None,
        };
        let height = height.max(size);
        let thickness = self.constant(Constant::FractionRuleThickness, size);
        let (room, length) = (0.1 * size, 0.18 * size);
        let middle = self.axis(size);
        let (high, low) = (middle + height / 2.0, height / 2.0 - middle);
        let inner = if foot == 0.0 { thickness } else { length };
        let gap = thickness * 3.0;
        let mut laid = Laid {
            width: room * 2.0 + inner + gap * f64::from(lines - 1),
            ..Laid::default()
        };
        for line in 0..lines {
            let x = room
                + if foot < 0.0 {
                    length - thickness
                } else {
                    gap * f64::from(line)
                };
            laid.bar(x, high, thickness, height, color);
        }
        for (is_there, y) in [(top, high), (bottom, thickness - low)] {
            if is_there {
                laid.bar(room, y, length, thickness, color);
            }
        }
        let class = class_of(character);
        Some(laid.with_class(class, class))
    }

    /// A brace, an arrow or an accent that is as wide as `width`, where the font can do that.
    pub fn level(&self, character: char, width: f64, size: f64, color: Rgba) -> Laid {
        let Some(glyph) = self.font.glyph(character) else {
            // The character of another font is made as wide.
            let mut laid = self.character(
                character,
                (character, false, false),
                Style::TEXT,
                size,
                color,
            );
            let factor = (width / laid.width.max(0.01 * size)).max(1.0);
            for placed in &mut laid.parts {
                if let Part::Text { scale, .. } = &mut placed.part {
                    scale.0 *= factor;
                }
            }
            laid.width *= factor;
            return laid;
        };
        let stretched = self.font.stretch(glyph, false, width / size, true);
        self.stretched(stretched, size, color, false)
    }

    /// An accent over a base of some width: the widest form that does not reach out of it. One
    /// that `can_grow` is made wider when the font has one form only.
    pub fn accent_glyph(
        &self,
        glyph: u16,
        width: f64,
        can_grow: bool,
        is_flat: bool,
        size: f64,
        color: Rgba,
    ) -> Laid {
        let variants = self.font.variants(glyph, false);
        let widest = variants
            .iter()
            .rev()
            .find(|(_, own)| *own * size <= width)
            .map_or(glyph, |(variant, _)| *variant);
        let own = variants.first().map_or(0.0, |(_, own)| *own * size);
        if can_grow && variants.len() == 1 && own > 0.0 && width > own * 1.5 {
            let stretched = Stretched::Scaled(glyph, (width * 0.8 / own).min(3.0));
            return self.stretched(stretched, size, color, false);
        }
        let flat = self.font.form(FLAT_ACCENTS, widest, 0).filter(|_| is_flat);
        self.glyph(flat.unwrap_or(widest), size, color)
    }

    /// The dotted box of an empty argument, or nothing with the height of a letter.
    pub fn placeholder(&self, size: f64, color: Rgba) -> Laid {
        let (ascent, width) = (0.68 * size, 0.5 * size);
        if !self.options.placeholders {
            return Laid {
                ascent,
                ..Laid::default()
            };
        }
        let side = 0.05 * size;
        let mut laid = Laid {
            width: width + side * 2.0,
            ..Laid::default()
        };
        let (ascent, descent) = (ascent, 0.02 * size);
        laid.cover(ascent, descent);
        let color = Rgba {
            alpha: color.alpha * 0.55,
            ..color
        };
        laid.push(
            side,
            -ascent,
            Part::Placeholder {
                width,
                height: ascent + descent,
                color,
            },
        );
        laid.with_class(Class::Ordinary, Class::Ordinary)
    }
}

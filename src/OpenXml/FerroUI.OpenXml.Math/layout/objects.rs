//! Fractions, scripts, roots, large operators, brackets and functions.

use super::engine::{Engine, Level, Node, Style};
use super::parts::{Laid, Letter, Part};
use crate::font::{Constant as C, Corner};
use crate::model::{
    BracketShape, DelimiterProperties, FractionKind, Kind, LimitPlace, NaryProperties,
};
use crate::operators::{is_integral, Class};
use ferroui_drawingml::color::Rgba;
use ferroui_openxml::Ns;

/// The height of the integrals of displayed equations in em, where the font has them.
const INTEGRAL: f64 = 2.0;
/// The room between an operator or the name of a function and its operand, in em.
const THIN: f64 = 3.0 / 18.0;

impl Engine<'_> {
    pub fn object(&mut self, node: &Node<'_>) -> Laid {
        match &node.object.kind {
            Kind::Fraction(properties) => {
                self.fraction(node, properties.kind.unwrap_or(FractionKind::Bar))
            }
            Kind::Superscript => self.scripts(node, 0, None, Some(1)),
            Kind::Subscript => self.scripts(node, 0, Some(1), None),
            Kind::SubSuperscript(_) => self.scripts(node, 0, Some(1), Some(2)),
            Kind::PreScript => self.pre_scripts(node),
            Kind::Radical(_) => self.radical(node),
            Kind::Nary(properties) => self.nary(node, properties),
            Kind::Delimiter(properties) => self.delimiter(node, properties),
            Kind::Function => self.function(node),
            Kind::LowerLimit | Kind::UpperLimit => self.limit(node),
            Kind::Accent(properties) => self.accent(node, properties),
            Kind::Bar(properties) => self.bar(node, properties),
            Kind::GroupCharacter(properties) => self.group_character(node, properties),
            Kind::Box(properties) => self.box_(node, properties),
            Kind::BorderBox(properties) => self.border_box(node, properties),
            Kind::Phantom(properties) => self.phantom(node, properties),
            Kind::Matrix(matrix) => self.matrix(node, matrix),
            Kind::EquationArray(properties) => self.equation_array(node, properties),
            Kind::Container(element) => {
                let is_deletion =
                    element.ns == Ns::W && matches!(element.local.as_str(), "del" | "moveFrom");
                if is_deletion && !self.options.deletions {
                    return Laid::default();
                }
                self.argument(node, 0, node.style)
            }
        }
    }

    fn fraction(&mut self, node: &Node<'_>, kind: FractionKind) -> Laid {
        let (size, color) = (node.size, node.color);
        if kind == FractionKind::Linear {
            return self.linear_fraction(node);
        }
        let style = match self.options.defaults.small_fractions {
            Some(true) if node.style.is_display() => node.style.with(Level::Script),
            _ => node.style.fraction(),
        };
        let numerator = self.argument(node, 0, style);
        let denominator = self.argument(node, 1, style.cramped());
        if kind == FractionKind::Skewed {
            return self.skewed_fraction(node, numerator, denominator);
        }
        let is_display = node.style.is_display();
        let pick =
            |display: C, text: C| self.constant(if is_display { display } else { text }, size);
        let axis = self.axis(size);
        let (mut up, mut down, thickness);
        if kind == FractionKind::Bar {
            thickness = self.constant(C::FractionRuleThickness, size);
            up = pick(
                C::FractionNumeratorDisplayStyleShiftUp,
                C::FractionNumeratorShiftUp,
            );
            down = pick(
                C::FractionDenominatorDisplayStyleShiftDown,
                C::FractionDenominatorShiftDown,
            );
            let over = pick(C::FractionNumDisplayStyleGapMin, C::FractionNumeratorGapMin);
            let under = pick(
                C::FractionDenomDisplayStyleGapMin,
                C::FractionDenominatorGapMin,
            );
            up = up.max(axis + thickness / 2.0 + over + numerator.descent);
            down = down.max(thickness / 2.0 - axis + under + denominator.ascent);
        } else {
            thickness = 0.0;
            up = pick(C::StackTopDisplayStyleShiftUp, C::StackTopShiftUp);
            down = pick(C::StackBottomDisplayStyleShiftDown, C::StackBottomShiftDown);
            let gap = pick(C::StackDisplayStyleGapMin, C::StackGapMin);
            let own = up + down - numerator.descent - denominator.ascent;
            let missing = (gap - own).max(0.0) / 2.0;
            up += missing;
            down += missing;
        }
        // The bar leans a little out of the wider part, and stays apart from its neighbours.
        let (overhang, room) = (0.05 * size, 0.1 * size);
        let content = numerator.full_width().max(denominator.full_width());
        let bar = content + overhang * 2.0;
        let mut laid = Laid {
            width: bar + room * 2.0,
            ..Laid::default()
        };
        let middle = |part: &Laid| room + (bar - part.full_width()) / 2.0;
        let (top, bottom) = (middle(&numerator), middle(&denominator));
        laid.add(numerator, top, -up);
        laid.add(denominator, bottom, down);
        if thickness > 0.0 {
            laid.bar(room, axis + thickness / 2.0, bar, thickness, color);
        }
        laid
    }

    fn linear_fraction(&mut self, node: &Node<'_>) -> Laid {
        let numerator = self.argument(node, 0, node.style);
        let denominator = self.argument(node, 1, node.style);
        let slash = self.upright(
            '/',
            fitted(numerator.height().max(denominator.height()), node.size),
            node.size,
            node.color,
        );
        beside([numerator, slash, denominator])
    }

    /// The numerator raised and the denominator lowered, with a slash between them.
    fn skewed_fraction(&mut self, node: &Node<'_>, numerator: Laid, denominator: Laid) -> Laid {
        let size = node.size;
        let axis = self.axis(size);
        let gap = self
            .constant(C::SkewedFractionVerticalGap, size)
            .min(0.1 * size);
        let apart = self
            .constant(C::SkewedFractionHorizontalGap, size)
            .min(0.35 * size);
        let (up, down) = (
            axis + gap / 2.0 + numerator.descent - 0.15 * size,
            denominator.ascent - axis + gap / 2.0 - 0.15 * size,
        );
        let height = (numerator.ascent + up) + (denominator.descent + down);
        let slash = self.upright('/', height, size, node.color);
        let mut laid = Laid::default();
        let start = numerator.full_width();
        let middle = start + apart / 2.0;
        let end = start + apart;
        laid.width = (end + denominator.full_width()).max(middle + slash.width / 2.0);
        laid.add(numerator, 0.0, -up);
        laid.add(denominator, end, down);
        let x = (middle - slash.width / 2.0).max(0.0);
        laid.add(slash, x, 0.0);
        laid
    }

    /// A base with a subscript, a superscript or both, by the numbers of their arguments.
    fn scripts(
        &mut self,
        node: &Node<'_>,
        base: usize,
        sub: Option<usize>,
        sup: Option<usize>,
    ) -> Laid {
        let base = self.argument(node, base, node.style);
        let small = node.style.script();
        let sub = sub.map(|argument| self.argument(node, argument, small.cramped()));
        let sup = sup.map(|argument| self.argument(node, argument, small));
        let align = matches!(&node.object.kind, Kind::SubSuperscript(properties) if properties.align_scripts == Some(true));
        self.attach_scripts(base, sub, sup, node, align)
    }

    /// Puts scripts behind a base.
    fn attach_scripts(
        &self,
        base: Laid,
        sub: Option<Laid>,
        sup: Option<Laid>,
        node: &Node<'_>,
        align: bool,
    ) -> Laid {
        let size = node.size;
        let (up, down) = self.script_shifts(&base, sub.as_ref(), sup.as_ref(), node);
        let (left, right) = (base.left, base.right);
        let (width, italic, letter) = (base.width, base.italic, base.letter);
        let accent = base.accent;
        let (height, depth) = (base.ascent, base.descent);
        let mut laid = Laid {
            accent,
            ..Laid::default()
        };
        laid.add(base, 0.0, 0.0);
        let mut end = width;
        // A script moves closer to a letter as far as both their shapes allow at these heights.
        // `shift` is how far the script is raised.
        let kern =
            |script: &Laid, (own, other): (Corner, Corner), shift: f64, heights: [f64; 2]| {
                let Some(letter) = letter else { return 0.0 };
                let at = |height: f64| {
                    let near =
                        self.font.kern(letter.glyph, own, height / letter.size) * letter.size;
                    let of_script = |script: Letter| {
                        self.font
                            .kern(script.glyph, other, (height - shift) / script.size)
                            * script.size
                    };
                    near + script.letter.map_or(0.0, of_script)
                };
                at(heights[0])
                    .max(at(heights[1]))
                    .clamp(-0.3 * size, 0.3 * size)
            };
        if let Some(sup) = sup {
            let lean = if align { 0.0 } else { italic };
            let near = kern(
                &sup,
                (Corner::TopRight, Corner::BottomLeft),
                up,
                [up - sup.descent, height],
            );
            let x = width + lean + near;
            end = end.max(x + sup.full_width());
            laid.add(sup, x, -up);
        } else {
            end = end.max(width + if sub.is_none() { italic } else { 0.0 });
        }
        if let Some(sub) = sub {
            let near = kern(
                &sub,
                (Corner::BottomRight, Corner::TopLeft),
                -down,
                [sub.ascent - down, -depth],
            );
            let x = width + near;
            end = end.max(x + sub.full_width());
            laid.add(sub, x, down);
        }
        laid.width = end + self.constant(C::SpaceAfterScript, size);
        laid.with_class(left, right)
    }

    /// How far a superscript is raised and a subscript is lowered.
    fn script_shifts(
        &self,
        base: &Laid,
        sub: Option<&Laid>,
        sup: Option<&Laid>,
        node: &Node<'_>,
    ) -> (f64, f64) {
        let constant = |constant| self.constant(constant, node.size);
        // Scripts of a letter have their usual places, unless it is a tall form of it.
        let is_tall = match base.letter {
            Some(letter) => base.is_large || self.font.is_extended_shape(letter.glyph),
            None => true,
        };
        let drop = |edge: f64, by: C, sign: f64| {
            if is_tall {
                edge + sign * constant(by)
            } else {
                0.0
            }
        };
        let mut up = drop(base.ascent, C::SuperscriptBaselineDropMax, -1.0).max(constant(
            if node.style.is_cramped {
                C::SuperscriptShiftUpCramped
            } else {
                C::SuperscriptShiftUp
            },
        ));
        let mut down = drop(base.descent, C::SubscriptBaselineDropMin, 1.0)
            .max(constant(C::SubscriptShiftDown));
        if let Some(sup) = sup {
            up = up.max(sup.descent + constant(C::SuperscriptBottomMin));
        }
        match (sub, sup) {
            (Some(sub), None) => down = down.max(sub.ascent - constant(C::SubscriptTopMax)),
            (Some(sub), Some(sup)) => {
                let gap = (up - sup.descent) - (sub.ascent - down);
                let missing = constant(C::SubSuperscriptGapMin) - gap;
                if missing > 0.0 {
                    // The superscript makes room as far as it still looks like one.
                    let room = constant(C::SuperscriptBottomMaxWithSubscript) - (up - sup.descent);
                    let raise = room.clamp(0.0, missing);
                    up += raise;
                    down += missing - raise;
                }
            }
            _ => {}
        }
        (up, down)
    }

    fn pre_scripts(&mut self, node: &Node<'_>) -> Laid {
        let small = node.style.script();
        let sub = self.argument(node, 0, small.cramped());
        let sup = self.argument(node, 1, small);
        let base = self.argument(node, 2, node.style);
        let (up, down) = self.script_shifts(&base, Some(&sub), Some(&sup), node);
        let width = sub.full_width().max(sup.full_width());
        let mut laid = Laid {
            italic: base.italic,
            ..Laid::default()
        };
        let (left, right) = (base.left, base.right);
        let start = width + self.constant(C::SpaceAfterScript, node.size);
        laid.width = start + base.width;
        let (x_sub, x_sup) = (width - sub.full_width(), width - sup.full_width());
        laid.add(sub, x_sub, down);
        laid.add(sup, x_sup, -up);
        laid.add(base, start, 0.0);
        laid.with_class(left, right)
    }

    fn radical(&mut self, node: &Node<'_>) -> Laid {
        let (size, color) = (node.size, node.color);
        let radicand = self.argument(node, 1, node.style.cramped());
        let thickness = self.constant(C::RadicalRuleThickness, size);
        let gap = self.constant(
            if node.style.is_display() {
                C::RadicalDisplayStyleVerticalGap
            } else {
                C::RadicalVerticalGap
            },
            size,
        );
        // A root of a small letter is as high as one of a figure, so that roots look alike.
        let (ascent, descent) = (radicand.ascent.max(0.55 * size), radicand.descent.max(0.0));
        let wanted = ascent + descent + gap + thickness;
        let (sign, is_drawn) = self.root_sign(wanted, size, color);
        let extra = (sign.height() - wanted).max(0.0) / 2.0;
        let top = ascent + gap + extra + thickness;
        let mut laid = Laid::default();
        let down = sign.ascent - top;
        let (sign_width, sign_bottom) = (sign.width, sign.descent + down);
        let sign_height = sign.height();
        let mut start = 0.0;
        if !node.object.kind.is_hidden(0) {
            let degree = self.argument(node, 0, node.style.with(Level::ScriptScript));
            let before = self.constant(C::RadicalKernBeforeDegree, size);
            let after = self.constant(C::RadicalKernAfterDegree, size);
            let raise = sign_height * self.font.degree_raise - sign_bottom;
            // A wide degree pushes the sign away, and a narrow one stays in front of its hook.
            start = (before + degree.full_width() + after).max(0.0);
            let x = start - after - degree.full_width();
            let y = -(raise + degree.descent);
            laid.add(degree, x, y);
        }
        laid.add(sign, start, down);
        let rule_from = start + sign_width - if is_drawn { thickness } else { 0.0 };
        let room = 0.04 * size;
        let width = radicand.full_width() + room * 2.0;
        laid.bar(
            rule_from,
            top,
            width + start + sign_width - rule_from,
            thickness,
            color,
        );
        laid.add(radicand, start + sign_width + room, 0.0);
        laid.width = start + sign_width + width + room;
        laid.cover(top + self.constant(C::RadicalExtraAscender, size), 0.0);
        laid
    }

    /// The sign of a root with its bar on the right at the top, and whether it is drawn by hand.
    fn root_sign(&self, height: f64, size: f64, color: Rgba) -> (Laid, bool) {
        if let Some(glyph) = self.font.glyph('√') {
            let stretched = self.font.stretch(glyph, true, height / size, false);
            let laid = self.stretched(stretched, size, color, true);
            if laid.height() >= height * 0.98 {
                return (laid, false);
            }
        }
        // The font has no sign of this height: a short line, the hook, and the long line.
        let thickness = self.constant(C::RadicalRuleThickness, size);
        let (width, hook) = (0.55 * size, (0.4 * size).min(height * 0.5));
        let mut laid = Laid {
            width,
            ascent: height,
            ..Laid::default()
        };
        let mut line = |from: (f64, f64), to: (f64, f64), thickness: f64| {
            laid.push(
                from.0,
                from.1,
                Part::Line {
                    to: (to.0 - from.0, to.1 - from.1),
                    thickness,
                    color,
                },
            );
        };
        line((0.06 * size, -hook * 0.85), (0.16 * size, -hook), thickness);
        line(
            (0.15 * size, -hook),
            (0.3 * size, -thickness),
            thickness * 1.8,
        );
        line(
            (0.3 * size, 0.0),
            (width - thickness / 2.0, -height + thickness / 2.0),
            thickness,
        );
        (laid, true)
    }

    fn nary(&mut self, node: &Node<'_>, properties: &NaryProperties) -> Laid {
        let size = node.size;
        let defaults = self.options.defaults;
        let small = node.style.script();
        let limit = |engine: &mut Self, argument: usize, style: Style| {
            (!node.object.kind.is_hidden(argument)).then(|| engine.argument(node, argument, style))
        };
        let lower = limit(self, 0, small.cramped());
        let upper = limit(self, 1, small);
        let operand = self.argument(node, 2, node.style);
        let Some(sign) = properties.sign() else {
            return beside([
                self.attach_scripts(Laid::default(), lower, upper, node, false),
                operand,
            ]);
        };
        let place = properties.limits.unwrap_or(if is_integral(sign) {
            defaults
                .integral_limits
                .unwrap_or(LimitPlace::SubSuperscript)
        } else {
            defaults.nary_limits.unwrap_or(LimitPlace::UnderOver)
        });
        let operator = self.large_operator(
            sign,
            node,
            (properties.grow == Some(true)).then(|| operand.height()),
        );
        // In a line of text the limits are beside the operator, to keep the line low.
        let operator = if place == LimitPlace::UnderOver && node.style.is_display() {
            self.attach_limits(operator, lower, upper, size)
        } else {
            self.attach_scripts(operator, lower, upper, node, false)
        };
        let mut laid = Laid {
            italic: operand.italic,
            ..Laid::default()
        };
        let gap = if operand.left == Class::Open || operand.width == 0.0 {
            0.06
        } else {
            THIN
        } * size;
        let start = operator.full_width() + gap;
        laid.width = start + operand.width;
        let right = operand.right;
        laid.add(operator, 0.0, 0.0);
        laid.add(operand, start, 0.0);
        laid.with_class(Class::Operator, right)
    }

    /// An operator in the size of its style, or as high as its operand.
    pub fn large_operator(&self, sign: char, node: &Node<'_>, operand: Option<f64>) -> Laid {
        let (size, color) = (node.size, node.color);
        let Some(glyph) = self.font.glyph(sign) else {
            let larger = if node.style.is_display() {
                size * 1.6
            } else {
                size
            };
            let laid = self.character(sign, (sign, false, false), Style::TEXT, larger, color);
            return Laid {
                is_large: true,
                ..self.centered(laid, size)
            };
        };
        let own = match node.style.is_display() {
            // Integrals are taller than sums, for which the height of the font is meant.
            true if is_integral(sign) => self.font.display_operator_height.max(INTEGRAL),
            true => self.font.display_operator_height,
            false => 0.0,
        };
        let wanted = own.max(operand.filter(|_| node.style.is_display()).unwrap_or(0.0) / size);
        let variants = self.font.variants(glyph, true);
        let is_alone = variants.len() == 1 && self.font.has_no_pieces(glyph);
        let mut laid = if is_alone && node.style.is_display() {
            // The font has one size only, which is that of the text.
            self.glyph(
                glyph,
                size * if is_integral(sign) { 1.7 } else { 1.4 },
                color,
            )
        } else if is_integral(sign) {
            self.stretched(
                self.font.stretch(glyph, true, wanted, false),
                size,
                color,
                true,
            )
        } else {
            let (_, largest) = variants.last().copied().unwrap_or((glyph, 0.0));
            self.stretched(
                self.font.stretch(glyph, true, wanted.min(largest), false),
                size,
                color,
                true,
            )
        };
        laid.letter = None;
        // The advance of an operator goes up to its upper end. The lower limit is at the lower
        // one, as far back as the operator leans.
        laid.width -= laid.italic;
        Laid {
            is_large: true,
            ..self.centered(laid, size)
        }
    }

    /// Puts limits under and over a base.
    pub fn attach_limits(
        &self,
        base: Laid,
        lower: Option<Laid>,
        upper: Option<Laid>,
        size: f64,
    ) -> Laid {
        let widest = |limit: &Option<Laid>| limit.as_ref().map_or(0.0, Laid::full_width);
        let width = base.full_width().max(widest(&lower)).max(widest(&upper));
        let middle = |own: f64| (width - own) / 2.0;
        let lean = base.italic / 2.0;
        let mut laid = Laid {
            width,
            ..Laid::default()
        };
        let (ascent, descent) = (base.ascent, base.descent);
        let (left, right) = (base.left, base.right);
        let x = middle(base.full_width());
        laid.add(base, x, 0.0);
        if let Some(upper) = upper {
            let gap = self.constant(C::UpperLimitGapMin, size) + upper.descent;
            let up = ascent + gap.max(self.constant(C::UpperLimitBaselineRiseMin, size));
            let x = middle(upper.full_width()) + lean;
            laid.add(upper, x, -up);
        }
        if let Some(lower) = lower {
            let gap = self.constant(C::LowerLimitGapMin, size) + lower.ascent;
            let down = descent + gap.max(self.constant(C::LowerLimitBaselineDropMin, size));
            let x = middle(lower.full_width()) - lean;
            laid.add(lower, x, down);
        }
        laid.with_class(left, right)
    }

    fn limit(&mut self, node: &Node<'_>) -> Laid {
        let base = self.argument(node, 0, node.style);
        let small = node.style.script();
        let is_lower = node.object.kind == Kind::LowerLimit;
        let limit = self.argument(node, 1, if is_lower { small.cramped() } else { small });
        let base = Laid {
            width: base.full_width(),
            italic: 0.0,
            ..base
        };
        let (lower, upper) = if is_lower {
            (Some(limit), None)
        } else {
            (None, Some(limit))
        };
        self.attach_limits(base, lower, upper, node.size)
    }

    fn function(&mut self, node: &Node<'_>) -> Laid {
        let name = self.argument(node, 0, node.style);
        let operand = self.argument(node, 1, node.style);
        let gap = match operand.left {
            Class::Open => 0.0,
            _ if operand.width == 0.0 => 0.0,
            _ => THIN * node.size,
        };
        let (italic, right) = (operand.italic, operand.right);
        let start = name.full_width() + gap;
        let mut laid = Laid {
            width: start + operand.width,
            italic,
            ..Laid::default()
        };
        laid.add(name, 0.0, 0.0);
        laid.add(operand, start, 0.0);
        laid.with_class(Class::Operator, right)
    }

    fn delimiter(&mut self, node: &Node<'_>, properties: &DelimiterProperties) -> Laid {
        let (size, color) = (node.size, node.color);
        let count = node.object.arguments.len();
        let contents: Vec<Laid> = (0..count)
            .map(|argument| self.argument(node, argument, node.style))
            .collect();
        let ascent = contents
            .iter()
            .map(|content| content.ascent)
            .fold(0.0, f64::max);
        let descent = contents
            .iter()
            .map(|content| content.descent)
            .fold(0.0, f64::max);
        let axis = self.axis(size);
        let is_matched = properties.shape == Some(BracketShape::Match);
        let height = match (properties.grow, is_matched) {
            (Some(false), _) => 0.0,
            (_, true) => fitted(ascent + descent, size),
            _ => fitted(2.0 * (ascent - axis).max(descent + axis), size),
        };
        // Matched brackets have the middle of their content, when they are taller than usual.
        let raise = if is_matched && height > size {
            (ascent - descent) / 2.0 - axis
        } else {
            0.0
        };
        let bracket = |engine: &Self, sign: Option<char>, class: Class| {
            let sign = sign?;
            let laid = engine.upright(sign, height, size, color).raised(raise);
            Some(
                Laid {
                    italic: 0.0,
                    letter: None,
                    ..laid
                }
                .with_class(class, class),
            )
        };
        let open = bracket(self, properties.open_sign(), Class::Open);
        let close = bracket(self, properties.close_sign(), Class::Close);
        let separator = bracket(self, properties.separator_sign(), Class::Ordinary);
        let (left, right) = (
            if open.is_some() {
                Class::Open
            } else {
                contents
                    .first()
                    .map_or(Class::Ordinary, |content| content.left)
            },
            if close.is_some() {
                Class::Close
            } else {
                contents
                    .last()
                    .map_or(Class::Ordinary, |content| content.right)
            },
        );
        let mut row: Vec<Laid> = Vec::with_capacity(count * 2 + 1);
        row.extend(open);
        for (index, content) in contents.into_iter().enumerate() {
            if index > 0 {
                row.extend(separator.clone());
            }
            row.push(content);
        }
        row.extend(close);
        beside(row).with_class(left, right)
    }
}

/// The height of brackets for a content: they may be a little lower than it.
pub(crate) fn fitted(height: f64, size: f64) -> f64 {
    (height * 0.901).max(height - 0.5 * size)
}

/// Boxes beside each other without room between them.
pub(crate) fn beside(all: impl IntoIterator<Item = Laid>) -> Laid {
    let mut laid = Laid::default();
    let mut x = 0.0;
    let mut classes = (None, Class::Ordinary);
    for part in all {
        let width = part.full_width();
        classes = (classes.0.or(Some(part.left)), part.right);
        laid.add(part, x, 0.0);
        x += width;
    }
    laid.width = x;
    laid.with_class(classes.0.unwrap_or_default(), classes.1)
}

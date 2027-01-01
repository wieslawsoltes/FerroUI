//! What is drawn over, under and around a base: accents, bars, stretched characters, boxes.

use super::engine::{Engine, Node};
use super::format::is_top;
use super::parts::{Laid, Part};
use super::row::class_of_argument;
use crate::font::Constant as C;
use crate::model::{
    AccentProperties, BarProperties, BorderBoxProperties, BoxProperties, GroupCharacterProperties,
    PhantomProperties, Side,
};
use crate::operators::{class_of, Class};

/// The combining character of an accent that a file has as a character of its own.
pub(crate) fn combining(character: char) -> char {
    match character {
        '^' | 'ˆ' => '\u{302}',
        '~' | '˜' | '∼' => '\u{303}',
        '¯' | 'ˉ' => '\u{304}',
        '‾' => '\u{305}',
        '˘' => '\u{306}',
        '˙' | '.' => '\u{307}',
        '¨' => '\u{308}',
        '˚' | '°' => '\u{30A}',
        'ˇ' => '\u{30C}',
        '`' | 'ˋ' => '\u{300}',
        '´' | 'ˊ' => '\u{301}',
        '→' => '\u{20D7}',
        '←' => '\u{20D6}',
        '↔' => '\u{20E1}',
        '↼' => '\u{20D0}',
        '⇀' => '\u{20D1}',
        '_' => '\u{332}',
        _ => character,
    }
}

/// The character that stands alone for a combining one, for fonts without the combining one.
fn standing(character: char) -> Option<char> {
    Some(match character {
        '\u{300}' => '`',
        '\u{301}' => '´',
        '\u{302}' => 'ˆ',
        '\u{303}' => '˜',
        '\u{304}' => '¯',
        '\u{305}' => '‾',
        '\u{306}' => '˘',
        '\u{307}' => '˙',
        '\u{308}' => '¨',
        '\u{30A}' => '˚',
        '\u{30C}' => 'ˇ',
        '\u{20D6}' => '←',
        '\u{20D7}' => '→',
        '\u{20E1}' => '↔',
        '\u{20D0}' => '↼',
        '\u{20D1}' => '⇀',
        _ => return None,
    })
}

fn is_arrow_accent(character: char) -> bool {
    matches!(
        character,
        '\u{20D0}' | '\u{20D1}' | '\u{20D6}' | '\u{20D7}' | '\u{20E1}' | '\u{20EC}'..='\u{20EF}'
    )
}

/// Whether the accent goes under its base.
fn is_below(character: char) -> bool {
    matches!(character, '\u{316}'..='\u{319}' | '\u{323}'..='\u{333}' | '\u{20E8}' | '\u{20EC}'..='\u{20EF}')
}

impl Engine<'_> {
    pub fn accent(&mut self, node: &Node<'_>, properties: &AccentProperties) -> Laid {
        let (size, color) = (node.size, node.color);
        let Some(sign) = properties.sign().map(combining) else {
            return self.argument(node, 0, node.style);
        };
        if matches!(sign, '\u{305}' | '\u{332}' | '\u{333}' | '\u{33F}') {
            return self.line(
                node,
                is_below(sign),
                if matches!(sign, '\u{333}' | '\u{33F}') {
                    2
                } else {
                    1
                },
            );
        }
        let mut base = self.argument(node, 0, node.style.cramped());
        let (left, right) = (base.left, base.right);
        let width = base.full_width();
        let below = is_below(sign);
        // A letter loses its dot under an accent.
        if let Some(letter) = base.letter.filter(|_| !below) {
            if let Some(dotless) = letter.dotless {
                replace_glyph(&mut base, letter.glyph, dotless);
            }
        }
        let flat = self.constant(C::FlattenedAccentBaseHeight, size);
        let glyph = self
            .font
            .glyph(sign)
            .or_else(|| standing(sign).and_then(|sign| self.font.glyph(sign)));
        let accent = match glyph {
            Some(glyph) if is_arrow_accent(sign) && width > 0.6 * size => {
                let stretched = self.font.stretch(glyph, false, width / size, true);
                self.stretched(stretched, size, color, false)
            }
            Some(glyph) => {
                let can_grow = matches!(sign, '\u{302}' | '\u{303}');
                self.accent_glyph(
                    glyph,
                    width,
                    can_grow,
                    !below && base.ascent > flat,
                    size,
                    color,
                )
            }
            None => self.character(sign, (sign, false, false), node.style, size, color),
        };
        // The middles of the ink are over each other, unless the font says better.
        let middle_of_accent = accent.accent.unwrap_or_else(|| ink_middle(self, &accent));
        let middle = match base.letter {
            Some(_) => base.accent.unwrap_or((base.width + base.italic) / 2.0),
            None => width / 2.0,
        };
        let mut laid = Laid {
            width,
            italic: 0.0,
            letter: base.letter,
            accent: Some(middle),
            ..Laid::default()
        };
        let (ascent, descent) = (base.ascent, base.descent);
        let y = if below {
            // The ink of the accent begins under that of the base.
            descent + accent.ascent.max(-accent.descent) + 0.08 * size
        } else {
            let usual = self.constant(C::AccentBaseHeight, size);
            // An accent that is made for the baseline is lifted over the base.
            let bottom = -accent.descent;
            let lift = if bottom < 0.2 * size {
                ascent + 0.08 * size - bottom
            } else {
                ascent - ascent.min(usual)
            };
            -lift
        };
        laid.add(base, 0.0, 0.0);
        laid.add(accent, middle - middle_of_accent, y);
        laid.with_class(left, right)
    }

    /// Bars over or under the base.
    fn line(&mut self, node: &Node<'_>, is_under: bool, count: u32) -> Laid {
        let size = node.size;
        let base = self.argument(
            node,
            0,
            if is_under {
                node.style
            } else {
                node.style.cramped()
            },
        );
        let width = base.full_width();
        let (left, right) = (base.left, base.right);
        let pick = |over: C, under: C| self.constant(if is_under { under } else { over }, size);
        let gap = pick(C::OverbarVerticalGap, C::UnderbarVerticalGap);
        let thickness = pick(C::OverbarRuleThickness, C::UnderbarRuleThickness);
        let room = pick(C::OverbarExtraAscender, C::UnderbarExtraDescender);
        let (ascent, descent) = (base.ascent, base.descent);
        let mut laid = Laid {
            width,
            ..Laid::default()
        };
        laid.add(base, 0.0, 0.0);
        let mut edge = gap;
        for _ in 0..count {
            let top = if is_under {
                -(descent + edge)
            } else {
                ascent + edge + thickness
            };
            laid.bar(0.0, top, width, thickness, node.color);
            edge += thickness * 2.5;
        }
        if is_under {
            laid.cover(0.0, laid.descent + room);
        } else {
            laid.cover(laid.ascent + room, 0.0);
        }
        laid.with_class(left, right)
    }

    pub fn bar(&mut self, node: &Node<'_>, properties: &BarProperties) -> Laid {
        self.line(node, !is_top(properties.side, Side::Bottom), 1)
    }

    pub fn group_character(
        &mut self,
        node: &Node<'_>,
        properties: &GroupCharacterProperties,
    ) -> Laid {
        let (size, color) = (node.size, node.color);
        let is_over = is_top(properties.side, Side::Bottom);
        // The lower part is on the baseline, or the upper one.
        let keeps_lower = !is_top(properties.baseline, Side::Top);
        let has_base_on_line = is_over == keeps_lower;
        let Some(sign) = properties.sign() else {
            return self.argument(node, 0, node.style);
        };
        let style = if has_base_on_line {
            node.style
        } else {
            node.style.script()
        };
        let base = self.argument(node, 0, style);
        let is_arrow = class_of(sign) == Class::Relation;
        let room = if is_arrow { 0.25 * size } else { 0.0 };
        let sign = self.level(
            sign,
            (base.full_width() + room * 2.0).max(if is_arrow { size } else { 0.0 }),
            size,
            color,
        );
        let width = sign.width.max(base.full_width());
        let gap = self
            .constant(
                if is_over {
                    C::StretchStackGapBelowMin
                } else {
                    C::StretchStackGapAboveMin
                },
                size,
            )
            .clamp(0.05 * size, 0.12 * size);
        let (x_base, x_sign) = (
            (width - base.full_width()) / 2.0,
            (width - sign.width) / 2.0,
        );
        let mut laid = Laid {
            width,
            ..Laid::default()
        };
        let class = if has_base_on_line {
            Class::Ordinary
        } else {
            Class::Relation
        };
        if has_base_on_line {
            let y = if is_over {
                -(base.ascent + gap + sign.descent)
            } else {
                base.descent + gap + sign.ascent
            };
            laid.add(base, x_base, 0.0);
            laid.add(sign, x_sign, y);
        } else {
            let y = if is_over {
                sign.descent + gap + base.ascent
            } else {
                -(sign.ascent + gap + base.descent)
            };
            laid.add(sign, x_sign, 0.0);
            laid.add(base, x_base, y);
        }
        laid.with_class(class, class)
    }

    pub fn box_(&mut self, node: &Node<'_>, properties: &BoxProperties) -> Laid {
        let content = self.argument(node, 0, node.style);
        let content = Laid {
            width: content.full_width(),
            italic: 0.0,
            letter: None,
            ..content
        };
        if properties.operator == Some(true) {
            let own = node.object.arguments.first().and_then(class_of_argument);
            let class = match own {
                Some(class @ (Class::Binary | Class::Relation | Class::Operator)) => class,
                _ => Class::Relation,
            };
            return content.with_class(class, class);
        }
        let (left, right) = (content.left, content.right);
        let left = if properties.differential == Some(true) {
            Class::Operator
        } else {
            left
        };
        content.with_class(left, right)
    }

    pub fn border_box(&mut self, node: &Node<'_>, properties: &BorderBoxProperties) -> Laid {
        let (size, color) = (node.size, node.color);
        let content = self.argument(node, 0, node.style);
        let thickness = self.constant(C::FractionRuleThickness, size);
        let gap = 0.12 * size + thickness;
        let (ascent, descent) = (
            content.ascent.max(0.6 * size) + gap,
            content.descent.max(0.05 * size) + gap,
        );
        let width = content.full_width() + gap * 2.0;
        let mut laid = Laid {
            width,
            ..Laid::default()
        };
        laid.cover(ascent, descent);
        laid.add(content, gap, 0.0);
        let is_shown = |hidden: Option<bool>| hidden != Some(true);
        let height = ascent + descent;
        if is_shown(properties.hide_top) {
            laid.bar(0.0, ascent, width, thickness, color);
        }
        if is_shown(properties.hide_bottom) {
            laid.bar(0.0, thickness - descent, width, thickness, color);
        }
        if is_shown(properties.hide_left) {
            laid.bar(0.0, ascent, thickness, height, color);
        }
        if is_shown(properties.hide_right) {
            laid.bar(width - thickness, ascent, thickness, height, color);
        }
        let middle = (descent - ascent) / 2.0;
        let strikes = [
            (properties.strike_horizontal, (0.0, middle), (width, 0.0)),
            (
                properties.strike_vertical,
                (width / 2.0, -ascent),
                (0.0, height),
            ),
            (properties.strike_up, (0.0, descent), (width, -height)),
            (properties.strike_down, (0.0, -ascent), (width, height)),
        ];
        for (is_set, (x, y), to) in strikes {
            if is_set == Some(true) {
                laid.push(
                    x,
                    y,
                    Part::Line {
                        to,
                        thickness,
                        color,
                    },
                );
            }
        }
        laid
    }

    pub fn phantom(&mut self, node: &Node<'_>, properties: &PhantomProperties) -> Laid {
        let mut content = self.argument(node, 0, node.style);
        if properties.transparent != Some(true) {
            content = content.with_class(Class::Ordinary, Class::Ordinary);
        }
        if properties.show == Some(false) && !self.options.placeholders {
            remove_ink(&mut content);
        } else if properties.show == Some(false) {
            // An editor shows what is hidden in a light colour, so that it can be reached.
            fade(&mut content, 0.25);
        }
        if properties.zero_width == Some(true) {
            (content.width, content.italic) = (0.0, 0.0);
        }
        if properties.zero_ascent == Some(true) {
            content.ascent = 0.0;
        }
        if properties.zero_descent == Some(true) {
            content.descent = 0.0;
        }
        Laid {
            letter: None,
            ..content
        }
    }
}

/// The middle of the ink of a single glyph.
fn ink_middle(engine: &Engine<'_>, laid: &Laid) -> f64 {
    match laid.letter {
        Some(letter) => {
            let extent = engine.font.extent(letter.glyph);
            (extent.left + extent.right) / 2.0 * letter.size
        }
        None => laid.width / 2.0,
    }
}

fn for_each_part(laid: &mut Laid, work: &mut dyn FnMut(&mut Part)) {
    for placed in &mut laid.parts {
        match &mut placed.part {
            Part::Laid(inner) => for_each_part(inner, work),
            part => work(part),
        }
    }
}

fn replace_glyph(laid: &mut Laid, from: u16, to: u16) {
    for_each_part(laid, &mut |part| {
        if let Part::Glyph { glyph, .. } = part {
            if *glyph == from {
                *glyph = to;
            }
        }
    });
}

fn fade(laid: &mut Laid, alpha: f64) {
    for_each_part(laid, &mut |part| match part {
        Part::Glyph { color, .. }
        | Part::Text { color, .. }
        | Part::Scaled { color, .. }
        | Part::Rule { color, .. }
        | Part::Line { color, .. }
        | Part::Placeholder { color, .. } => color.alpha *= alpha,
        Part::Laid(_) | Part::Row(_) => {}
    });
}

/// Leaves only the places of the caret.
fn remove_ink(laid: &mut Laid) {
    laid.parts.retain_mut(|placed| match &mut placed.part {
        Part::Laid(inner) => {
            remove_ink(inner);
            true
        }
        part => matches!(part, Part::Row(_)),
    });
}

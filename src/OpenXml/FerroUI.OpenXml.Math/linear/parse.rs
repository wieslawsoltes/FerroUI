//! The build-up of the linear format.
//!
//! An equation is a row of elements. An element is an operand or a fraction of operands. An
//! operand is a row of factors without an operator or a space between them, and a factor is a
//! letter, a number, a bracket or an object, with its scripts.

use super::tokens::{Bracket, Sign, Token, Tokens};
use crate::alphabet::is_combining;
use crate::model::{self, *};
use crate::operators::{class_of, is_integral, is_large, Class};
use crate::symbols::function;
use ferroui_openxml::{Element, Ns};
use std::sync::Arc;

/// The bracket has none that belongs to it.
const ALONE: usize = usize::MAX;
/// The sign is one between the parts of a bracket.
const SEPARATOR: usize = usize::MAX - 1;
/// How many fractions or accents follow each other at most. Each one is in the next one.
const MAX_CHAIN: usize = 8;
/// How many signs between the parts of a bracket are looked through for its other end.
const MAX_LINES: usize = 64;
/// The most cells that a matrix with rows of unequal length is filled up to.
const MAX_CELLS: usize = 1 << 14;

/// A part that was read.
#[derive(Default)]
struct Piece {
    items: Vec<Item>,
    /// It is more than text, so that a space behind it ends it and is no content.
    is_built: bool,
    /// It is a bracket of parentheses, which go away where they only group.
    is_parenthesis: bool,
}

impl Piece {
    fn object(kind: Kind, arguments: Vec<Argument>, control: Option<Arc<Element>>) -> Self {
        let object = MathObject {
            control,
            ..MathObject::new(kind, arguments)
        };
        Self {
            items: vec![object.into()],
            is_built: true,
            is_parenthesis: false,
        }
    }

    /// The content as an argument, without parentheses around all of it.
    fn argument(mut self) -> Argument {
        if self.is_parenthesis {
            if let Some(Item::Object(object)) = self.items.first_mut() {
                return object.arguments.swap_remove(0);
            }
        }
        self.items.into()
    }

    /// The content with its parentheses.
    fn whole(self) -> Argument {
        self.items.into()
    }

    fn append(&mut self, mut other: Piece) {
        self.is_parenthesis = self.items.is_empty() && other.is_parenthesis;
        self.is_built |= other.is_built;
        self.items.append(&mut other.items);
    }
}

pub(super) struct Parser {
    tokens: Vec<Token>,
    looks: Vec<Run>,
    /// For each bracket the number of the one that belongs to it.
    partners: Vec<usize>,
    at: usize,
    depth: usize,
    /// The sign of the script or the limit that is read. Another script of this kind ends it.
    outer: Option<char>,
    /// A space was typed, so operators without an operand are built as well.
    is_typed: bool,
}

/// A stretched character that is written before its base, with the side it is on.
fn group_side(character: char) -> Option<Side> {
    match character {
        '⏞' | '⏜' | '⎴' | '⏠' => Some(Side::Top),
        '⏟' | '⏝' | '⎵' | '⏡' => Some(Side::Bottom),
        _ => None,
    }
}

fn is_arrow(character: char) -> bool {
    matches!(character, '←'..='⇿' | '⟰'..='⟿' | '⤀'..='⥿')
}

/// Whether the character is a sign of the format that a factor does not begin with.
pub(super) fn is_sign(character: char) -> bool {
    matches!(
        character,
        '/' | '¦'
            | '∕'
            | '⁄'
            | '⊘'
            | '⒞'
            | '_'
            | '^'
            | '┬'
            | '┴'
            | '&'
            | '@'
            | '#'
            | '▒'
            | '│'
            | '\u{2061}'
    ) || character.is_whitespace()
}

/// Whether the character is an operator that is written before its operand.
pub(super) fn is_prefix(character: char) -> bool {
    matches!(
        character,
        '√' | '∛'
            | '∜'
            | '□'
            | '▭'
            | '¯'
            | '▁'
            | '⟡'
            | '⬄'
            | '⇳'
            | '⬍'
            | '⬆'
            | '⬇'
            | '⬌'
            | '■'
            | '█'
            | 'Ⓒ'
            | '⒨'
            | '⒱'
            | '⒩'
            | 'ⓢ'
            | 'Ⓢ'
    ) || group_side(character).is_some()
}

/// The character that a raised or lowered one stands for, and whether it is raised.
pub(super) fn script_form(character: char) -> Option<(char, bool)> {
    Some(match character {
        '⁰' => ('0', true),
        '¹' => ('1', true),
        '²' => ('2', true),
        '³' => ('3', true),
        '⁴'..='⁹' => (
            char::from(b'4' + (character as u32 - '⁴' as u32) as u8),
            true,
        ),
        '⁺' => ('+', true),
        '⁻' => ('−', true),
        '⁼' => ('=', true),
        'ⁿ' => ('n', true),
        'ⁱ' => ('i', true),
        '₀'..='₉' => (
            char::from(b'0' + (character as u32 - '₀' as u32) as u8),
            false,
        ),
        '₊' => ('+', false),
        '₋' => ('−', false),
        '₌' => ('=', false),
        _ => return None,
    })
}

impl Parser {
    pub fn new(tokens: Tokens, is_typed: bool) -> Self {
        let partners = partners(&tokens.all);
        Self {
            tokens: tokens.all,
            looks: tokens.looks,
            partners,
            at: 0,
            depth: 0,
            outer: None,
            is_typed,
        }
    }

    /// Whether there is a number of an equation behind a `#`.
    pub fn has_number(&self) -> bool {
        let mut at = 0;
        while at < self.tokens.len() {
            if self.tokens[at].sign == Sign::Char('#') {
                return true;
            }
            at = self.behind(at);
        }
        false
    }

    /// Reads everything.
    pub fn all(mut self) -> Vec<Item> {
        self.sequence(self.tokens.len())
    }

    /// The place behind a sign, or behind the bracket that begins with it.
    fn behind(&self, at: usize) -> usize {
        match (&self.tokens[at].sign, self.partners[at]) {
            (Sign::Open(_) | Sign::Char(_), partner) if partner < SEPARATOR && partner > at => {
                partner + 1
            }
            _ => at + 1,
        }
    }

    fn character(&self, at: usize, end: usize) -> Option<char> {
        match self.tokens.get(at).filter(|_| at < end)?.sign {
            Sign::Char(character) => Some(character),
            _ => None,
        }
    }

    /// The formatting of an object that begins with a sign.
    fn control(&self, at: usize) -> Option<Arc<Element>> {
        let look = self.looks.get(self.tokens.get(at)?.look)?;
        let format = look.format.as_deref()?;
        let mut control = Element::new(Ns::M, "ctrlPr");
        control.push(format.clone());
        Some(Arc::new(control))
    }

    /// Adds a character with the look of a sign.
    fn push(&self, at: usize, character: char, is_literal: bool, items: &mut Vec<Item>) {
        let mut run = Run {
            text: String::from(character),
            ..self.looks[self.tokens[at].look].clone()
        };
        run.properties.is_literal |= is_literal;
        match items.last_mut() {
            Some(Item::Run(last)) if last.joins(&run) => last.text.push(character),
            _ => items.push(Item::Run(run)),
        }
    }

    /// Adds a sign as text.
    fn push_text(&self, at: usize, items: &mut Vec<Item>) {
        let token = &self.tokens[at];
        let is_open = matches!(token.sign, Sign::Open(_));
        match &token.sign {
            Sign::Char(character)
            | Sign::Open(Bracket::Plain(character))
            | Sign::Close(Bracket::Plain(character)) => {
                self.push(at, *character, false, items);
            }
            Sign::Literal(character) => {
                self.push(at, *character, sign_is_special(*character), items)
            }
            Sign::Open(Bracket::Group) | Sign::Close(Bracket::Group) => {
                self.push(at, if is_open { '〖' } else { '〗' }, false, items);
            }
            Sign::Open(Bracket::Any(sign)) | Sign::Close(Bracket::Any(sign)) => {
                self.push(at, if is_open { '├' } else { '┤' }, false, items);
                if let Some(sign) = sign {
                    self.push(at, *sign, false, items);
                }
            }
            Sign::Item(item) => items.push((**item).clone()),
        }
    }

    fn sequence(&mut self, end: usize) -> Vec<Item> {
        let mut items = Vec::new();
        while self.at < end {
            let start = self.at;
            match self.element(end) {
                Some(mut element) => {
                    items.append(&mut element.items);
                    if element.is_built && self.character(self.at, end) == Some(' ') {
                        self.at += 1;
                    }
                }
                None => {
                    self.push_text(start, &mut items);
                    self.at = start + 1;
                }
            }
        }
        items
    }

    /// Does something one level deeper. `None` when that is too deep.
    fn deeper<T>(
        &mut self,
        outer: Option<char>,
        work: impl FnOnce(&mut Self) -> Option<T>,
    ) -> Option<T> {
        if self.depth + 1 >= MAX_DEPTH {
            return None;
        }
        self.depth += 1;
        let before = std::mem::replace(&mut self.outer, outer);
        let result = work(self);
        self.outer = before;
        self.depth -= 1;
        result
    }

    fn element(&mut self, end: usize) -> Option<Piece> {
        let mut left = self.operand(end)?;
        for _ in 0..MAX_CHAIN {
            let sign = self.at;
            let kind = match self.character(sign, end) {
                Some('/' | '⊘') => FractionKind::Bar,
                Some('¦' | '⒞') => FractionKind::NoBar,
                Some('⁄') => FractionKind::Skewed,
                Some('∕') => FractionKind::Linear,
                _ => break,
            };
            self.at += 1;
            let Some(right) = self.deeper(self.outer, |parser| parser.operand(end)) else {
                self.at = sign;
                break;
            };
            let is_choice = self.character(sign, end) == Some('⒞');
            let properties = FractionProperties {
                kind: (kind != FractionKind::Bar).then_some(kind),
            };
            let arguments = vec![left.argument(), right.argument()];
            left = Piece::object(Kind::Fraction(properties), arguments, self.control(sign));
            if is_choice {
                left = self.bracketed(vec![left.whole()], Some('('), Some(')'), None, sign);
            }
        }
        Some(left)
    }

    fn operand(&mut self, end: usize) -> Option<Piece> {
        let mut all: Option<Piece> = None;
        while self.at < end {
            let Some(factor) = self.factor(end, all.is_none()) else {
                break;
            };
            match &mut all {
                Some(all) => all.append(factor),
                None => all = Some(factor),
            }
        }
        all
    }

    fn factor(&mut self, end: usize, is_first: bool) -> Option<Piece> {
        let start = self.at;
        let mut base = self.atom(end, is_first)?;
        for _ in 0..MAX_CHAIN {
            let sign = self.at;
            let Some(character) = self.character(sign, end) else {
                break;
            };
            match character {
                _ if is_combining(character) => {
                    self.at += 1;
                    let properties = AccentProperties {
                        character: (character != '\u{302}').then_some(model::Sign(Some(character))),
                    };
                    base = Piece::object(
                        Kind::Accent(properties),
                        vec![base.argument()],
                        self.control(start),
                    );
                }
                '\'' | '′' | '″' | '‴' => {
                    self.at += 1;
                    self.push_text(sign, &mut base.items);
                    base.is_parenthesis = false;
                }
                '┬' | '┴' => {
                    self.at += 1;
                    let Some(limit) = self.script(end, Some(character)) else {
                        self.at = sign;
                        break;
                    };
                    base = self.limited(base, limit, character == '┴', start);
                }
                '_' | '^' | '⁰'..='ⁿ' | '₀'..='₌' | '¹' | '²' | '³' => {
                    let Some(next) = self.scripts(end) else { break };
                    base = self.scripted(base, next, start);
                }
                // Anything can be the name of a function, but in `log_2` the sign is not for the 2.
                '\u{2061}' if self.outer.is_none() => {
                    self.at += 1;
                    base = self.applied(base, end, start, true);
                }
                _ => break,
            }
        }
        Some(base)
    }

    /// The scripts at this place. `None` when there are none that are complete.
    fn scripts(&mut self, end: usize) -> Option<[Option<Argument>; 2]> {
        let mut found: [Option<Argument>; 2] = [None, None];
        loop {
            let sign = self.at;
            let Some(character) = self
                .character(sign, end)
                .filter(|character| Some(*character) != self.outer)
            else {
                break;
            };
            let is_raised = match character {
                '_' => false,
                '^' => true,
                _ => match script_form(character) {
                    Some((_, is_raised)) => is_raised,
                    None => break,
                },
            };
            if found[usize::from(is_raised)].is_some() {
                break;
            }
            let script = if matches!(character, '_' | '^') {
                self.at += 1;
                self.script(end, Some(if is_raised { '_' } else { '^' }))
            } else {
                let mut text = Vec::new();
                while let Some((form, _)) = self
                    .character(self.at, end)
                    .and_then(script_form)
                    .filter(|(_, other)| *other == is_raised)
                {
                    self.push(self.at, form, false, &mut text);
                    self.at += 1;
                }
                Some(text.into())
            };
            let Some(script) = script else {
                self.at = sign;
                break;
            };
            found[usize::from(is_raised)] = Some(script);
        }
        found.iter().any(Option::is_some).then_some(found)
    }

    /// The operand of a script or a limit.
    fn script(&mut self, end: usize, outer: Option<char>) -> Option<Argument> {
        self.deeper(outer, |parser| {
            let start = parser.at;
            if matches!(
                parser.tokens.get(start).filter(|_| start < end)?.sign,
                Sign::Open(_)
            ) {
                return parser.bracket(end).map(Piece::argument);
            }
            if let Some(character) = parser.character(start, end) {
                let class = class_of(character);
                let is_mark = matches!(character, '\'' | '′' | '″' | '‴');
                if is_mark
                    || !is_sign(character) && matches!(class, Class::Binary | Class::Relation)
                {
                    let mut items = Vec::new();
                    parser.push_text(start, &mut items);
                    parser.at += 1;
                    if matches!(character, '+' | '-' | '−' | '±' | '∓') {
                        if let Some(mut operand) = parser.operand(end) {
                            items.append(&mut operand.items);
                        }
                    }
                    return Some(items.into());
                }
            }
            parser.operand(end).map(Piece::argument)
        })
    }

    /// A base with its scripts.
    fn scripted(&self, base: Piece, [sub, sup]: [Option<Argument>; 2], start: usize) -> Piece {
        // The text at a brace is a limit of it.
        let brace = match base.items.as_slice() {
            [Item::Object(object)] => match &object.kind {
                Kind::GroupCharacter(properties) => Some(properties.side.unwrap_or(Side::Bottom)),
                _ => None,
            },
            _ => None,
        };
        let control = self.control(start);
        match (brace, sub, sup) {
            (Some(Side::Bottom), Some(limit), None) => self.limited(base, limit, false, start),
            (Some(Side::Top), None, Some(limit)) => self.limited(base, limit, true, start),
            (_, Some(sub), Some(sup)) => Piece::object(
                Kind::SubSuperscript(Default::default()),
                vec![base.whole(), sub, sup],
                control,
            ),
            (_, Some(sub), None) => {
                Piece::object(Kind::Subscript, vec![base.whole(), sub], control)
            }
            (_, None, Some(sup)) => {
                Piece::object(Kind::Superscript, vec![base.whole(), sup], control)
            }
            (_, None, None) => base,
        }
    }

    fn limited(&self, base: Piece, limit: Argument, is_over: bool, start: usize) -> Piece {
        let control = self.control(start);
        if let [Item::Run(run)] = base.items.as_slice() {
            let mut characters = run.text.chars();
            if let (Some(arrow), None) = (
                characters.next().filter(|character| is_arrow(*character)),
                characters.next(),
            ) {
                // An arrow is as long as its text.
                let side = if is_over { Side::Bottom } else { Side::Top };
                let properties = GroupCharacterProperties {
                    character: Some(model::Sign(Some(arrow))),
                    side: Some(side),
                    baseline: Some(side),
                };
                let group = Piece::object(
                    Kind::GroupCharacter(properties),
                    vec![limit],
                    control.clone(),
                );
                let properties = BoxProperties {
                    operator: Some(true),
                    ..Default::default()
                };
                return Piece::object(Kind::Box(properties), vec![group.whole()], control);
            }
        }
        let kind = if is_over {
            Kind::UpperLimit
        } else {
            Kind::LowerLimit
        };
        Piece::object(kind, vec![base.argument(), limit], control)
    }

    /// Something without the scripts behind it.
    fn atom(&mut self, end: usize, is_first: bool) -> Option<Piece> {
        let start = self.at;
        let character = match self.tokens.get(start).filter(|_| start < end)?.sign {
            Sign::Item(_) | Sign::Literal(_) => {
                let mut items = Vec::new();
                self.push_text(start, &mut items);
                self.at += 1;
                return Some(Piece {
                    items,
                    ..Piece::default()
                });
            }
            Sign::Open(_) => return self.bracketed_scripts(end).or_else(|| self.bracket(end)),
            Sign::Close(_) => return None,
            Sign::Char(character) => character,
        };
        if matches!(character, '|' | '‖') && self.partners[start] != ALONE {
            return if self.partners[start] < SEPARATOR && self.partners[start] > start {
                self.bracket(end)
            } else {
                None
            };
        }
        if is_prefix(character) {
            return self.prefixed(character, end);
        }
        if is_large(character) {
            return self.nary(character, end);
        }
        if matches!(character, '_' | '^') {
            return if is_first {
                self.pre_scripts(end)
            } else {
                None
            };
        }
        if is_arrow(character) && matches!(self.character(start + 1, end), Some('┬' | '┴')) {
            self.at += 1;
            return Some(self.text(start));
        }
        if let Some(function) = self.named(end) {
            return Some(function);
        }
        if is_sign(character)
            || script_form(character).is_some_and(|_| !is_first)
            || is_combining(character)
        {
            return None;
        }
        if !matches!(class_of(character), Class::Ordinary | Class::Close) {
            return None;
        }
        self.at += 1;
        if character.is_ascii_digit() {
            // A number is one factor.
            let is_digit = |at: usize| {
                self.character(at, end)
                    .is_some_and(|character| character.is_ascii_digit())
            };
            let mut at = self.at;
            while is_digit(at)
                || matches!(self.character(at, end), Some('.' | ',')) && is_digit(at + 1)
            {
                at += 1;
            }
            self.at = at;
        }
        Some(self.text(start))
    }

    /// The signs from a place up to this one as text.
    fn text(&self, start: usize) -> Piece {
        let mut items = Vec::new();
        for at in start..self.at {
            self.push_text(at, &mut items);
        }
        Piece {
            items,
            ..Piece::default()
        }
    }

    fn bracketed(
        &self,
        arguments: Vec<Argument>,
        open: Option<char>,
        close: Option<char>,
        separator: Option<char>,
        at: usize,
    ) -> Piece {
        let separator = separator
            .filter(|sign| *sign != '|')
            .map(|sign| model::Sign(Some(sign)));
        // Brackets around a matrix or a binomial coefficient belong to it.
        let belongs = |argument: &Argument| match argument.items.as_slice() {
            [Item::Object(object)] => match &object.kind {
                Kind::Matrix(_) | Kind::EquationArray(_) => true,
                Kind::Fraction(properties) => properties.kind == Some(FractionKind::NoBar),
                _ => false,
            },
            _ => false,
        };
        let is_parenthesis = open == Some('(')
            && close == Some(')')
            && arguments.len() == 1
            && !arguments.iter().any(belongs);
        let properties = DelimiterProperties {
            separator,
            ..DelimiterProperties::new(open, close)
        };
        Piece {
            is_parenthesis,
            ..Piece::object(Kind::Delimiter(properties), arguments, self.control(at))
        }
    }

    /// A bracket with its content, when it is complete.
    fn bracket(&mut self, end: usize) -> Option<Piece> {
        let start = self.at;
        let partner = self.partners[start];
        if partner >= end || partner <= start {
            return None;
        }
        let sign = |parser: &Self, at: usize| match parser.tokens[at].sign {
            Sign::Open(bracket) | Sign::Close(bracket) => bracket,
            Sign::Char(character) => Bracket::Plain(character),
            _ => Bracket::Group,
        };
        let (open, close) = (sign(self, start), sign(self, partner));
        let is_group = open == Bracket::Group && close == Bracket::Group;
        let parts = self.deeper(None, |parser| {
            let mut separator = None;
            let mut parts = Vec::new();
            let mut first = start + 1;
            let mut at = first;
            while at <= partner {
                let is_separator = at < partner && parser.partners[at] == SEPARATOR;
                if at == partner || is_separator && !is_group {
                    if is_separator && separator.is_none() {
                        separator = parser.character(at, partner).map(|sign| {
                            if sign == '│' {
                                '|'
                            } else {
                                sign
                            }
                        });
                    }
                    parser.at = first;
                    parts.push(Argument::from(parser.sequence(at)));
                    first = at + 1;
                    at = first;
                } else {
                    at = parser.behind(at);
                }
            }
            Some((parts, separator))
        });
        let Some((mut parts, separator)) = parts else {
            self.at = start;
            return None;
        };
        self.at = partner + 1;
        if is_group {
            return Some(Piece {
                items: parts.swap_remove(0).items,
                is_built: true,
                is_parenthesis: false,
            });
        }
        Some(self.bracketed(parts, open.sign(), close.sign(), separator, start))
    }

    /// The parts of a bracket behind an operator, cut at a sign.
    fn parts(&mut self, end: usize, cells: char, rows: Option<char>) -> Option<Vec<Vec<Argument>>> {
        let start = self.at;
        if self.tokens.get(start).filter(|_| start < end)?.sign != Sign::Open(Bracket::Plain('(')) {
            return None;
        }
        let partner =
            Some(self.partners[start]).filter(|partner| *partner < end && *partner > start)?;
        let all = self.deeper(None, |parser| {
            let mut all = vec![Vec::new()];
            let mut first = start + 1;
            let mut at = first;
            loop {
                let sign = parser.character(at, partner);
                let is_row = sign.is_some() && sign == rows;
                if at >= partner || is_row || sign == Some(cells) {
                    parser.at = first;
                    let cell = Argument::from(parser.sequence(at));
                    if let Some(row) = all.last_mut() {
                        row.push(cell);
                    }
                    if at >= partner {
                        return Some(all);
                    }
                    if is_row {
                        all.push(Vec::new());
                    }
                    first = at + 1;
                    at = first;
                } else {
                    at = parser.behind(at);
                }
            }
        });
        self.at = if all.is_some() { partner + 1 } else { start };
        all
    }

    /// The operand of an operator that is written before it.
    fn after_prefix(&mut self, end: usize) -> Option<Argument> {
        self.deeper(self.outer, |parser| {
            let is_bracket = matches!(
                parser
                    .tokens
                    .get(parser.at)
                    .filter(|_| parser.at < end)?
                    .sign,
                Sign::Open(_)
            );
            // A bracket is all of the operand.
            if is_bracket {
                parser.bracket(end).map(Piece::argument)
            } else {
                parser.operand(end).map(Piece::argument)
            }
        })
    }

    fn prefixed(&mut self, sign: char, end: usize) -> Option<Piece> {
        let start = self.at;
        self.at += 1;
        let found = self.prefixed_by(sign, end, start);
        if found.is_none() {
            self.at = start;
        }
        found
    }

    fn prefixed_by(&mut self, sign: char, end: usize, start: usize) -> Option<Piece> {
        let control = self.control(start);
        let brackets = match sign {
            '■' => Some((None, None)),
            '⒨' => Some((Some('('), Some(')'))),
            'ⓢ' => Some((Some('['), Some(']'))),
            'Ⓢ' => Some((Some('{'), Some('}'))),
            '⒱' => Some((Some('|'), Some('|'))),
            '⒩' => Some((Some('‖'), Some('‖'))),
            _ => None,
        };
        if let Some((open, close)) = brackets {
            let matrix = matrix(self.parts(end, '&', Some('@'))?, control);
            return Some(match (open, close) {
                (None, None) => matrix,
                _ => Piece {
                    is_parenthesis: false,
                    ..self.bracketed(vec![matrix.whole()], open, close, None, start)
                },
            });
        }
        if matches!(sign, '█' | 'Ⓒ') {
            let rows: Vec<Argument> = self.parts(end, '@', None)?.into_iter().flatten().collect();
            let has_number = |row: &Argument| {
                row.items.iter().any(|item| matches!(item, Item::Run(run) if !run.properties.is_literal && run.text.contains('#')))
            };
            let full_width = rows.iter().any(has_number).then_some(true);
            let properties = EquationArrayProperties {
                full_width,
                ..Default::default()
            };
            let array = Piece::object(Kind::EquationArray(properties), rows, control);
            if sign == '█' {
                return Some(array);
            }
            return Some(self.bracketed(vec![array.whole()], Some('{'), None, None, start));
        }
        // Roots, boxes and phantoms can have a number before their operand.
        let parts = if matches!(sign, '√' | '▭' | '⟡') {
            self.flagged(end)?
        } else {
            None
        };
        let (flags, base) = match parts {
            Some((flags, base)) => (Some(flags), base),
            None => (None, self.after_prefix(end)?),
        };
        let number = flags
            .as_ref()
            .and_then(|flags| flags.to_linear().trim().parse::<u32>().ok());
        let object =
            |kind: Kind, base: Argument| Some(Piece::object(kind, vec![base], control.clone()));
        let phantom = |show: bool, zero: [bool; 3]| {
            let [zero_width, zero_ascent, zero_descent] = zero.map(|is_set| is_set.then_some(true));
            let show = if show { None } else { Some(false) };
            Kind::Phantom(PhantomProperties {
                show,
                zero_width,
                zero_ascent,
                zero_descent,
                transparent: None,
            })
        };
        match sign {
            '√' | '∛' | '∜' => {
                let degree = match sign {
                    '∛' => Some("3".into()),
                    '∜' => Some("4".into()),
                    _ => flags,
                };
                let hide_degree = degree.is_none().then_some(true);
                let arguments = vec![degree.unwrap_or_default(), base];
                Some(Piece::object(
                    Kind::Radical(RadicalProperties { hide_degree }),
                    arguments,
                    control,
                ))
            }
            '▭' => {
                let flag = |bit: u32| {
                    number
                        .is_some_and(|number| number & bit != 0)
                        .then_some(true)
                };
                let properties = BorderBoxProperties {
                    hide_top: flag(1),
                    hide_bottom: flag(2),
                    hide_left: flag(4),
                    hide_right: flag(8),
                    strike_horizontal: flag(16),
                    strike_vertical: flag(32),
                    strike_down: flag(64),
                    strike_up: flag(128),
                };
                object(Kind::BorderBox(properties), base)
            }
            '□' => object(Kind::Box(Default::default()), base),
            '¯' => object(
                Kind::Bar(BarProperties {
                    side: Some(Side::Top),
                }),
                base,
            ),
            '▁' => object(Kind::Bar(BarProperties { side: None }), base),
            '⟡' => {
                let flag = |bit: u32| number.is_some_and(|number| number & bit != 0);
                let Kind::Phantom(properties) = phantom(flag(1), [flag(2), flag(4), flag(8)])
                else {
                    return None;
                };
                object(
                    Kind::Phantom(PhantomProperties {
                        transparent: flag(16).then_some(true),
                        ..properties
                    }),
                    base,
                )
            }
            '⬄' => object(phantom(false, [false, true, true]), base),
            '⇳' => object(phantom(false, [true, false, false]), base),
            '⬍' => object(phantom(true, [false, true, true]), base),
            '⬆' => object(phantom(true, [false, true, false]), base),
            '⬇' => object(phantom(true, [false, false, true]), base),
            '⬌' => object(phantom(true, [true, false, false]), base),
            _ => {
                let side = group_side(sign)?;
                // A bar over the base hangs from its upper edge, one under it from the lower one.
                let baseline = (side == Side::Top).then_some(Side::Bottom);
                let character = (sign != '⏟').then_some(model::Sign(Some(sign)));
                let side = (side == Side::Top).then_some(side);
                object(
                    Kind::GroupCharacter(GroupCharacterProperties {
                        character,
                        side,
                        baseline,
                    }),
                    base,
                )
            }
        }
    }

    /// A bracket with a number or a degree before its content: `(n&x)`. The outer `None` is for
    /// an operator without an operand, the inner one for an operand of another form.
    #[allow(clippy::type_complexity)] // It is taken apart at once.
    fn flagged(&mut self, end: usize) -> Option<Option<(Argument, Argument)>> {
        let start = self.at;
        if start >= end {
            return None;
        }
        let partner = self.partners[start];
        if self.tokens[start].sign != Sign::Open(Bracket::Plain('(')) || partner >= end {
            return Some(None);
        }
        let mut at = start + 1;
        while at < partner && self.character(at, partner) != Some('&') {
            at = self.behind(at);
        }
        if at >= partner {
            return Some(None);
        }
        let parts = self.deeper(None, |parser| {
            parser.at = start + 1;
            let flags = parser.sequence(at);
            parser.at = at + 1;
            Some((flags.into(), parser.sequence(partner).into()))
        })?;
        self.at = partner + 1;
        Some(Some(parts))
    }

    fn nary(&mut self, sign: char, end: usize) -> Option<Piece> {
        let start = self.at;
        self.at += 1;
        let (mut lower, mut upper) = (None, None);
        let mut is_stacked = false;
        loop {
            match self.character(self.at, end) {
                Some(character @ ('┬' | '┴')) => {
                    let own = if character == '┬' {
                        &mut lower
                    } else {
                        &mut upper
                    };
                    if own.is_some() {
                        break;
                    }
                    self.at += 1;
                    let Some(limit) = self.script(end, Some(character)) else {
                        self.at -= 1;
                        break;
                    };
                    (*own, is_stacked) = (Some(limit), true);
                }
                _ if lower.is_none() && upper.is_none() => match self.scripts(end) {
                    Some(found) => [lower, upper] = found,
                    None => break,
                },
                _ => break,
            }
        }
        // The operand is behind its sign, or behind a space.
        let before = self.at;
        let is_marked = self.character(self.at, end) == Some('▒');
        if is_marked {
            self.at += 1;
        }
        while self.character(self.at, end) == Some(' ') {
            self.at += 1;
        }
        let operand = self.deeper(self.outer, |parser| parser.element(end));
        let has_operand = operand.is_some();
        if !has_operand {
            self.at = if is_marked { before + 1 } else { before };
            let is_complete = lower.is_some()
                || upper.is_some()
                || is_marked
                || self.is_typed && self.at == self.tokens.len();
            if !is_complete {
                self.at = start + 1;
                return Some(self.text(start));
            }
        }
        let usual = if is_integral(sign) {
            LimitPlace::SubSuperscript
        } else {
            LimitPlace::UnderOver
        };
        let properties = NaryProperties {
            character: (sign != '∫').then_some(model::Sign(Some(sign))),
            limits: Some(if is_stacked {
                LimitPlace::UnderOver
            } else {
                usual
            }),
            grow: None,
            hide_lower: lower.is_none().then_some(true),
            hide_upper: upper.is_none().then_some(true),
        };
        let arguments = vec![
            lower.unwrap_or_default(),
            upper.unwrap_or_default(),
            operand.map(Piece::whole).unwrap_or_default(),
        ];
        Some(Piece::object(
            Kind::Nary(properties),
            arguments,
            self.control(start),
        ))
    }

    /// Scripts in front of their base.
    fn pre_scripts(&mut self, end: usize) -> Option<Piece> {
        let start = self.at;
        let found = self.scripts(end)?;
        let behind = self.at;
        if self.character(self.at, end) == Some(' ') {
            self.at += 1;
        }
        let base = self.deeper(self.outer, |parser| parser.factor(end, false));
        match (base, found) {
            (Some(base), [sub, sup]) => {
                let arguments = vec![
                    sub.unwrap_or_default(),
                    sup.unwrap_or_default(),
                    base.whole(),
                ];
                Some(Piece::object(
                    Kind::PreScript,
                    arguments,
                    self.control(start),
                ))
            }
            (None, found) => {
                self.at = behind;
                Some(self.scripted(Piece::default(), found, start))
            }
        }
    }

    /// Scripts in front of their base as `(_1^2)X`.
    fn bracketed_scripts(&mut self, end: usize) -> Option<Piece> {
        let start = self.at;
        let partner = self.partners[start];
        let is_script = matches!(self.character(start + 1, end), Some('_' | '^'));
        if !is_script
            || self.tokens[start].sign != Sign::Open(Bracket::Plain('('))
            || partner <= start
            || partner >= end
        {
            return None;
        }
        let found = self.deeper(None, |parser| {
            parser.at = start + 1;
            let [sub, sup] = parser.scripts(partner).filter(|_| parser.at == partner)?;
            parser.at = partner + 1;
            let base = parser.factor(end, false)?;
            Some(vec![
                sub.unwrap_or_default(),
                sup.unwrap_or_default(),
                base.whole(),
            ])
        });
        if found.is_none() {
            self.at = start;
        }
        Some(Piece::object(Kind::PreScript, found?, self.control(start)))
    }

    /// The name of a function with its operand.
    fn named(&mut self, end: usize) -> Option<Piece> {
        let start = self.at;
        let letter = |at: usize| self.character(at, end).filter(char::is_ascii_alphabetic);
        letter(start)?;
        let is_inside = start > 0
            && matches!(self.tokens[start - 1].sign, Sign::Char(before) if before.is_ascii_alphabetic());
        if is_inside {
            return None;
        }
        let name: String = (start..).map_while(letter).take(16).collect();
        let has_limits = function(&name)?;
        // A sign that stands for itself begins no operand, so that text stays text.
        if matches!(
            self.tokens.get(start + name.len()),
            Some(Token {
                sign: Sign::Literal(_),
                ..
            })
        ) {
            return None;
        }
        self.at = start + name.len();
        let mut items = Vec::new();
        for at in start..self.at {
            self.push_text(at, &mut items);
        }
        for item in &mut items {
            if let Item::Run(run) = item {
                run.properties.style = Some(LetterStyle::Plain);
            }
        }
        let mut base = Piece {
            items,
            ..Piece::default()
        };
        loop {
            let sign = self.at;
            match self.character(sign, end) {
                Some(character @ ('┬' | '┴')) => {
                    self.at += 1;
                    let Some(limit) = self.script(end, Some(character)) else {
                        self.at = sign;
                        break;
                    };
                    base = self.limited(base, limit, character == '┴', start);
                }
                Some(_) => {
                    let Some([sub, sup]) = self.scripts(end) else {
                        break;
                    };
                    base = match (has_limits, sub, sup) {
                        (true, Some(limit), sup) => {
                            let limited = self.limited(base, limit, false, start);
                            self.scripted(limited, [None, sup], start)
                        }
                        (_, sub, sup) => self.scripted(base, [sub, sup], start),
                    };
                }
                None => break,
            }
            if self.at == sign {
                break;
            }
        }
        let is_applied = self.character(self.at, end) == Some('\u{2061}');
        if is_applied {
            self.at += 1;
        }
        Some(self.applied(base, end, start, is_applied))
    }

    /// The function that a name is, with the operand that is next.
    fn applied(&mut self, name: Piece, end: usize, start: usize, is_marked: bool) -> Piece {
        let before = self.at;
        while self.character(self.at, end) == Some(' ') {
            self.at += 1;
        }
        let is_bracket = matches!(
            self.tokens.get(self.at).filter(|_| self.at < end),
            Some(Token {
                sign: Sign::Open(_),
                ..
            })
        );
        let operand = self.deeper(self.outer, |parser| {
            // What is behind a bracket is no part of the operand: `sin(x)/2`.
            if is_bracket {
                parser.factor(end, true)
            } else {
                parser.element(end)
            }
        });
        if operand.is_none() {
            self.at = before;
            let is_complete = is_marked || self.is_typed && before == self.tokens.len();
            if !is_complete {
                return name;
            }
        }
        let arguments = vec![name.whole(), operand.map(Piece::whole).unwrap_or_default()];
        Piece::object(Kind::Function, arguments, self.control(start))
    }
}

/// Whether a character has a meaning in the format, so that one that stands for itself has to be
/// marked in the model.
pub(super) fn sign_is_special(character: char) -> bool {
    character != ' '
        && (is_sign(character)
            || is_prefix(character)
            || is_large(character)
            || script_form(character).is_some()
            || matches!(
                character,
                '|' | '‖' | '"' | '\\' | '〖' | '〗' | '├' | '┤' | '∣'
            )
            || matches!(class_of(character), Class::Open | Class::Close)
                && !matches!(character, '!' | '?'))
}

fn matrix(mut rows: Vec<Vec<Argument>>, control: Option<Arc<Element>>) -> Piece {
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    if width.saturating_mul(rows.len()) <= MAX_CELLS {
        for row in &mut rows {
            row.resize_with(width, Argument::default);
        }
    }
    let mut matrix = Matrix::new(0, width);
    matrix.rows = rows.iter().map(Vec::len).collect();
    Piece::object(
        Kind::Matrix(matrix),
        rows.into_iter().flatten().collect(),
        control,
    )
}

/// Finds the brackets that belong together. A vertical line opens, closes or separates: it
/// closes the last bracket when that is one as well, and is a sign between the parts of the
/// bracket around it when it is not closed.
fn partners(tokens: &[Token]) -> Vec<usize> {
    let mut partners = vec![ALONE; tokens.len()];
    // What is not closed yet, and where the brackets are in it.
    let mut open: Vec<usize> = Vec::new();
    let mut brackets: Vec<usize> = Vec::new();
    let is_separator = |at: usize| matches!(tokens[at].sign, Sign::Char('│' | '∣'));
    for (at, token) in tokens.iter().enumerate() {
        // The place of the partner in the list of what is open.
        let partner = match token.sign {
            Sign::Open(_) => {
                brackets.push(open.len());
                None
            }
            Sign::Char('│' | '∣') => None,
            Sign::Char(line @ ('|' | '‖')) => {
                let last = (0..open.len())
                    .rev()
                    .take(MAX_LINES)
                    .find(|last| !is_separator(open[*last]));
                last.filter(|last| tokens[open[*last]].sign == Sign::Char(line))
            }
            Sign::Close(close) => {
                let fits = |last: &usize| matches!(tokens[open[*last]].sign, Sign::Open(own) if (own == Bracket::Group) == (close == Bracket::Group));
                match brackets.last().copied().filter(fits) {
                    Some(last) => {
                        brackets.pop();
                        Some(last)
                    }
                    None => continue,
                }
            }
            _ => continue,
        };
        let Some(partner) = partner else {
            open.push(at);
            continue;
        };
        for separator in open.drain(partner + 1..) {
            partners[separator] = if tokens[separator].sign == Sign::Char('‖') {
                ALONE
            } else {
                SEPARATOR
            };
        }
        if let Some(last) = open.pop() {
            (partners[last], partners[at]) = (at, last);
        }
    }
    partners
}

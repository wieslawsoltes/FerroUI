//! Equations in the linear format.

use super::parse::{is_prefix, is_sign, script_form, sign_is_special};
use crate::alphabet::{is_combining, styled};
use crate::model::*;
use crate::operators::{class_of, closing, Class};
use crate::symbols::{function, is_upright_greek};
use ferroui_openxml::Ns;

/// What the text that is written ends with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum End {
    /// Nothing that goes on: an operator, or the start.
    #[default]
    Nothing,
    /// Text that an operand behind it would go on.
    Text,
    /// Text that ends with a figure.
    Figure,
    /// Text that ends with a letter.
    Letter,
    /// An object. A space behind it ends it.
    Object,
}

#[derive(Default)]
struct Writer {
    out: String,
    end: End,
    depth: usize,
}

pub(super) fn write(argument: &Argument) -> String {
    let mut writer = Writer::default();
    writer.argument(argument);
    writer.out
}

/// Whether the text has each bracket with the one that closes it.
fn is_balanced(text: &str) -> bool {
    let mut open = Vec::new();
    for character in text.chars() {
        match character {
            '(' | '[' | '{' => open.extend(closing(character)),
            ')' | ']' | '}' if open.pop() != Some(character) => return false,
            _ => {}
        }
    }
    open.is_empty()
}

impl Writer {
    fn argument(&mut self, argument: &Argument) {
        if self.depth > MAX_DEPTH {
            return;
        }
        self.depth += 1;
        for item in &argument.items {
            match item {
                Item::Run(run) => self.run(run),
                Item::Object(object) => self.object(object),
                Item::Other(element) => {
                    let texts = element
                        .elements()
                        .filter(|child| child.ns != Ns::M && child.local == "t");
                    let text: String = texts.map(ferroui_openxml::Element::text).collect();
                    if !text.is_empty() {
                        self.run(&Run::normal(text));
                    }
                }
            }
        }
        self.depth -= 1;
    }

    /// Ends an object before text that would go on its last operand.
    fn separate(&mut self) {
        if self.end == End::Object {
            self.out.push(' ');
            self.end = End::Nothing;
        }
    }

    fn run(&mut self, run: &Run) {
        if run.properties.is_normal {
            return self.quoted(&run.text);
        }
        let is_balanced = !run.properties.is_literal && is_balanced(&run.text);
        let (alphabet, style) = (run.properties.alphabet, run.properties.style);
        let mut upright = String::new();
        for character in run.text.chars() {
            let is_letter = character.is_alphabetic() && styled(character, None, None) != character;
            let is_plain = matches!(style, Some(LetterStyle::Plain))
                && matches!(alphabet, None | Some(Alphabet::Roman));
            if is_letter && is_plain && !is_upright_greek(character) {
                // The format has upright letters as text only.
                upright.push(character);
                continue;
            }
            if !upright.is_empty() {
                self.quoted(&std::mem::take(&mut upright));
            }
            let is_usual = matches!(style, None | Some(LetterStyle::Italic))
                && matches!(alphabet, None | Some(Alphabet::Roman));
            let character = if is_usual && !is_upright_greek(character) {
                character
            } else {
                styled(character, alphabet, style)
            };
            self.character(character, is_balanced);
        }
        if !upright.is_empty() {
            self.quoted(&upright);
        }
    }

    fn character(&mut self, character: char, has_brackets: bool) {
        if character == ' ' {
            // One space ends an object, so that it takes another one for the content.
            if self.end == End::Object {
                self.out.push(' ');
            }
            self.out.push(' ');
            self.end = End::Nothing;
            return;
        }
        let is_bracket = matches!(character, '(' | ')' | '[' | ']' | '{' | '}');
        let is_special = sign_is_special(character) && !(has_brackets && is_bracket);
        let class = class_of(character);
        let is_operator = matches!(class, Class::Binary | Class::Relation | Class::Punctuation);
        if !is_operator || is_special || is_combining(character) {
            self.separate();
        }
        if is_special {
            self.out.push('\\');
        }
        self.out.push(character);
        self.end = match character {
            _ if is_operator && !is_special => End::Nothing,
            _ if character.is_ascii_digit() => End::Figure,
            _ if character.is_ascii_alphabetic() => End::Letter,
            // A closed bracket is built up when it is read, and a space behind it ends it.
            ')' | ']' | '}' if !is_special => End::Object,
            '(' | '[' | '{' if !is_special => End::Nothing,
            _ => End::Text,
        };
    }

    fn quoted(&mut self, text: &str) {
        self.separate();
        self.out.push('"');
        for character in text.chars() {
            if matches!(character, '"' | '\\') {
                self.out.push('\\');
            }
            self.out.push(character);
        }
        self.out.push('"');
        self.end = End::Text;
    }

    /// Writes an argument in brackets that only group.
    fn grouped(&mut self, argument: &Argument, open: char, close: char) {
        self.out.push(open);
        self.end = End::Nothing;
        self.argument(argument);
        self.out.push(close);
        self.end = End::Object;
    }

    /// Writes an argument as an operand, in parentheses unless it is a word.
    fn operand(&mut self, argument: &Argument) {
        if is_word(argument) {
            self.end = End::Nothing;
            self.argument(argument);
            self.end = End::Object;
        } else {
            self.grouped(argument, '(', ')');
        }
    }

    /// Writes an argument as an operand whose parentheses are shown, if it has some.
    fn shown_operand(&mut self, argument: &Argument) {
        match argument.items.as_slice() {
            _ if is_word(argument) => self.operand(argument),
            [Item::Object(object)] if is_parenthesis(object) => {
                self.end = End::Nothing;
                self.object(object);
            }
            _ => self.grouped(argument, '〖', '〗'),
        }
    }

    /// Writes an argument with something behind it that only takes the last factor.
    fn base(&mut self, argument: &Argument) {
        let is_single = match argument.items.as_slice() {
            [Item::Run(run)] if run.properties.is_normal => true,
            [Item::Run(run)] => {
                let mut characters = run.text.chars();
                let is_number = run.text.chars().all(|character| character.is_ascii_digit());
                match (characters.next(), characters.next()) {
                    (Some(character), None) if !is_number => character.is_alphabetic(),
                    (Some(_), _) if is_number => self.end != End::Figure,
                    _ => self.end != End::Letter && is_function(argument),
                }
            }
            [Item::Object(object)] => is_parenthesis(object),
            _ => false,
        };
        match argument.items.as_slice() {
            [Item::Run(run)] if is_single && is_function(argument) => {
                self.out.push_str(&run.text);
                self.end = End::Object;
            }
            _ if is_single => self.argument(argument),
            _ => self.grouped(argument, '〖', '〗'),
        }
    }

    /// Writes an operator with its operand.
    fn prefix(&mut self, sign: char, flags: Option<u32>, argument: &Argument) {
        self.out.push(sign);
        match flags {
            None => self.operand(argument),
            Some(flags) => {
                self.out.push_str(&format!("({flags}&"));
                self.end = End::Nothing;
                self.argument(argument);
                self.out.push(')');
                self.end = End::Object;
            }
        }
    }

    fn script(&mut self, sign: char, argument: &Argument) {
        self.out.push(sign);
        self.operand(argument);
    }

    /// Writes cells with a sign between them.
    fn cells<'a>(&mut self, cells: impl Iterator<Item = (&'a Argument, char)>) {
        self.out.push('(');
        for (index, (cell, sign)) in cells.enumerate() {
            if index > 0 {
                self.out.push(sign);
            }
            self.end = End::Nothing;
            self.argument(cell);
        }
        self.out.push(')');
        self.end = End::Object;
    }

    fn object(&mut self, object: &MathObject) {
        if let Kind::Container(element) = &object.kind {
            let is_deletion =
                element.ns == Ns::W && matches!(element.local.as_str(), "del" | "moveFrom");
            if !is_deletion {
                object
                    .arguments
                    .iter()
                    .for_each(|argument| self.argument(argument));
            }
            return;
        }
        self.separate();
        // What begins with an operand goes on the text before it, and a name does with letters.
        let goes_on = match &object.kind {
            Kind::Fraction(_) | Kind::PreScript | Kind::LowerLimit | Kind::UpperLimit => {
                self.end != End::Nothing
            }
            Kind::Function => matches!(self.end, End::Letter | End::Text),
            _ => false,
        };
        if goes_on {
            self.out.push('〖');
            self.end = End::Nothing;
        }
        self.write_object(object);
        if goes_on {
            self.out.push('〗');
        }
        self.end = End::Object;
    }

    fn write_object(&mut self, object: &MathObject) {
        let arguments = object.arguments.as_slice();
        let empty = Argument::default();
        let argument = |index: usize| arguments.get(index).unwrap_or(&empty);
        match &object.kind {
            Kind::Fraction(properties) => {
                let sign = match properties.kind.unwrap_or(FractionKind::Bar) {
                    FractionKind::Bar => '/',
                    FractionKind::NoBar => '¦',
                    FractionKind::Skewed => '⁄',
                    FractionKind::Linear => '∕',
                };
                self.operand(argument(0));
                self.out.push(sign);
                self.operand(argument(1));
            }
            Kind::Superscript => {
                self.base(argument(0));
                self.script('^', argument(1));
            }
            Kind::Subscript => {
                self.base(argument(0));
                self.script('_', argument(1));
            }
            Kind::SubSuperscript(_) => {
                self.base(argument(0));
                self.script('_', argument(1));
                self.script('^', argument(2));
            }
            Kind::PreScript => {
                self.script('_', argument(0));
                self.script('^', argument(1));
                self.out.push(' ');
                self.end = End::Nothing;
                self.base(argument(2));
            }
            Kind::LowerLimit => {
                self.limit_base(argument(0));
                self.script('┬', argument(1));
            }
            Kind::UpperLimit => {
                self.limit_base(argument(0));
                self.script('┴', argument(1));
            }
            Kind::Radical(properties) => {
                self.out.push('√');
                if properties.hide_degree == Some(true) {
                    self.operand(argument(1));
                } else {
                    self.cells([(argument(0), '&'), (argument(1), '&')].into_iter());
                }
            }
            Kind::Nary(properties) => self.nary(properties, argument(0), argument(1), argument(2)),
            Kind::Function => {
                self.base(argument(0));
                self.out.push('\u{2061}');
                self.shown_operand(argument(1));
            }
            Kind::Delimiter(properties) => self.delimiter(properties, arguments),
            Kind::Matrix(matrix) => {
                self.out.push('■');
                let mut ends = Vec::with_capacity(arguments.len());
                for count in &matrix.rows {
                    ends.extend((0..*count).map(|cell| if cell == 0 { '@' } else { '&' }));
                }
                self.cells(arguments.iter().zip(ends));
            }
            Kind::EquationArray(_) => {
                self.out.push('█');
                self.rows(arguments);
            }
            Kind::Accent(properties) => match properties.sign() {
                Some(sign) => {
                    match argument(0).items.as_slice() {
                        [Item::Run(run)]
                            if run.text.chars().count() == 1 && is_word(argument(0)) =>
                        {
                            self.argument(argument(0))
                        }
                        _ => self.grouped(argument(0), '(', ')'),
                    }
                    self.out.push(crate::layout::combining(sign));
                }
                None => self.grouped(argument(0), '〖', '〗'),
            },
            Kind::Bar(properties) => {
                let is_over = properties.side == Some(Side::Top);
                self.prefix(if is_over { '¯' } else { '▁' }, None, argument(0));
            }
            Kind::GroupCharacter(properties) => match properties.sign() {
                Some(sign) if is_prefix(sign) => self.prefix(sign, None, argument(0)),
                Some(sign) => {
                    self.out.push(sign);
                    self.script(
                        if properties.side == Some(Side::Top) {
                            '┬'
                        } else {
                            '┴'
                        },
                        argument(0),
                    );
                }
                None => self.grouped(argument(0), '〖', '〗'),
            },
            Kind::Box(properties) => match argument(0).items.as_slice() {
                // An arrow with text is a box with the arrow in it.
                [Item::Object(inner)]
                    if properties.operator == Some(true)
                        && matches!(inner.kind, Kind::GroupCharacter(_)) =>
                {
                    self.write_object(inner);
                }
                _ => self.prefix('□', None, argument(0)),
            },
            Kind::BorderBox(properties) => {
                let all = [
                    properties.hide_top,
                    properties.hide_bottom,
                    properties.hide_left,
                    properties.hide_right,
                    properties.strike_horizontal,
                    properties.strike_vertical,
                    properties.strike_down,
                    properties.strike_up,
                ];
                let flags = flags(all);
                self.prefix('▭', (flags != 0).then_some(flags), argument(0));
            }
            Kind::Phantom(properties) => {
                let is_shown = properties.show != Some(false);
                let zero = [
                    properties.zero_width,
                    properties.zero_ascent,
                    properties.zero_descent,
                ]
                .map(|flag| flag == Some(true));
                let sign = match (is_shown, zero, properties.transparent == Some(true)) {
                    (false, [false, false, false], false) => Some('⟡'),
                    (false, [false, true, true], false) => Some('⬄'),
                    (false, [true, false, false], false) => Some('⇳'),
                    (true, [false, true, true], false) => Some('⬍'),
                    (true, [false, true, false], false) => Some('⬆'),
                    (true, [false, false, true], false) => Some('⬇'),
                    (true, [true, false, false], false) => Some('⬌'),
                    _ => None,
                };
                let all = [
                    Some(is_shown),
                    properties.zero_width,
                    properties.zero_ascent,
                    properties.zero_descent,
                    properties.transparent,
                ];
                match sign {
                    Some(sign) => self.prefix(sign, None, argument(0)),
                    None => self.prefix('⟡', Some(flags(all)), argument(0)),
                }
            }
            Kind::Container(_) => {}
        }
    }

    fn limit_base(&mut self, argument: &Argument) {
        match argument.items.as_slice() {
            // A brace keeps the limit for itself.
            [Item::Object(object)] if matches!(object.kind, Kind::GroupCharacter(_)) => {
                self.write_object(object)
            }
            _ => self.base(argument),
        }
    }

    fn nary(
        &mut self,
        properties: &NaryProperties,
        lower: &Argument,
        upper: &Argument,
        operand: &Argument,
    ) {
        let Some(sign) = properties.sign() else {
            return self.shown_operand(operand);
        };
        self.out.push(sign);
        let is_integral = crate::operators::is_integral(sign);
        let is_stacked = is_integral && properties.limits == Some(LimitPlace::UnderOver);
        if properties.hide_lower != Some(true) {
            self.script(if is_stacked { '┬' } else { '_' }, lower);
        }
        if properties.hide_upper != Some(true) {
            self.script(if is_stacked { '┴' } else { '^' }, upper);
        }
        self.out.push('▒');
        self.shown_operand(operand);
    }

    fn rows(&mut self, rows: &[Argument]) {
        self.out.push('(');
        for (index, row) in rows.iter().enumerate() {
            if index > 0 {
                self.out.push('@');
            }
            self.end = End::Nothing;
            for item in &row.items {
                match item {
                    // The signs for alignment and for a number have a meaning here.
                    Item::Run(run) if !run.properties.is_normal && !run.properties.is_literal => {
                        for piece in run.text.split_inclusive(['&', '#']) {
                            let (text, sign) = match piece.strip_suffix(['&', '#']) {
                                Some(text) => (text, piece.chars().next_back()),
                                None => (piece, None),
                            };
                            self.run(&Run {
                                text: text.into(),
                                ..run.clone()
                            });
                            self.out.extend(sign);
                            if sign.is_some() {
                                self.end = End::Nothing;
                            }
                        }
                    }
                    Item::Run(run) => self.run(run),
                    Item::Object(object) => self.object(object),
                    Item::Other(_) => {}
                }
            }
        }
        self.out.push(')');
        self.end = End::Object;
    }

    fn delimiter(&mut self, properties: &DelimiterProperties, parts: &[Argument]) {
        let (open, close) = (properties.open_sign(), properties.close_sign());
        let plain = |sign: Option<char>, class: Class| sign.filter(|sign| class_of(*sign) == class);
        let is_plain = plain(open, Class::Open).is_some() && plain(close, Class::Close).is_some();
        let is_line = open == close && matches!(open, Some('|' | '‖'));
        let separator = match properties.separator_sign() {
            Some('|') => '│',
            Some('∣') => '∣',
            Some(other) => other,
            None => '│',
        };
        let mut content = Writer {
            depth: self.depth,
            ..Writer::default()
        };
        for (index, part) in parts.iter().enumerate() {
            if index > 0 {
                content.out.push(separator);
            }
            content.end = End::Nothing;
            content.argument(part);
        }
        // A line in the content would end a bracket of lines.
        let is_plain = is_plain || is_line && !content.out.contains(['|', '‖']);
        if !is_plain {
            self.out.push('├');
        }
        self.out.extend(open);
        self.out.push_str(&content.out);
        if !is_plain {
            self.out.push('┤');
        }
        self.out.extend(close);
    }
}

fn flags<const N: usize>(all: [Option<bool>; N]) -> u32 {
    all.iter()
        .enumerate()
        .map(|(bit, flag)| u32::from(*flag == Some(true)) << bit)
        .sum()
}

fn is_parenthesis(object: &MathObject) -> bool {
    matches!(&object.kind, Kind::Delimiter(properties)
        if properties.open_sign() == Some('(') && properties.close_sign() == Some(')'))
}

/// Whether the argument is an upright name that is known as that of a function.
fn is_function(argument: &Argument) -> bool {
    match argument.items.as_slice() {
        [Item::Run(run)] => {
            run.properties.style == Some(LetterStyle::Plain) && function(&run.text).is_some()
        }
        _ => false,
    }
}

/// Whether the argument is letters and figures only, which need no brackets.
fn is_word(argument: &Argument) -> bool {
    let is_part = |character: char| {
        character.is_alphanumeric()
            && script_form(character).is_none()
            && !is_sign(character)
            && !sign_is_special(character)
    };
    match argument.items.as_slice() {
        [Item::Run(run)] => {
            let is_upright = run.properties.style == Some(LetterStyle::Plain);
            !run.text.is_empty()
                && !run.properties.is_normal
                && run.text.chars().all(|character| {
                    is_part(character) && !(is_upright && character.is_ascii_alphabetic())
                })
        }
        _ => false,
    }
}

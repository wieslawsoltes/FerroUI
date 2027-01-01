//! LaTeX as it is read.

use super::pieces::{fold, scripted, take_bracket, Piece, Role, MAX_NESTED};
use crate::model::*;
use crate::operators::{is_large, Class};
use crate::symbols::{function, is_upright_greek, latex_character};

/// How deep braces may be in each other.
const MAX_BRACES: usize = MAX_DEPTH * 2;

/// A sign of LaTeX.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Token<'t> {
    Command(&'t str),
    Char(char),
    End,
}

/// What ends a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    /// The end of the text.
    Text,
    Brace,
    /// The end of an argument in square brackets.
    Bracket,
    /// `\right` or `\middle`.
    Right,
    /// `&`, `\\` or `\end`.
    Cell,
}

struct Parser<'t> {
    text: &'t str,
    at: usize,
    depth: usize,
    /// The braces are too deep, and the text is not read.
    is_too_deep: bool,
    alphabet: Option<Alphabet>,
    style: Option<LetterStyle>,
    /// The number of the equation.
    tag: Option<Argument>,
}

/// Reads an equation. `None` when it is too deep.
pub(super) fn read(text: &str) -> Option<Argument> {
    let mut parser = Parser {
        text,
        at: 0,
        depth: 0,
        is_too_deep: false,
        alphabet: None,
        style: None,
        tag: None,
    };
    let mut rows = parser.rows(Stop::Text);
    if parser.is_too_deep {
        return None;
    }
    let has_tag = rows.iter().any(|row| row.1.is_some());
    if rows.len() == 1 && !has_tag {
        return Some(cells(rows.swap_remove(0).0));
    }
    Some(array(rows).into())
}

type Row = (Vec<Argument>, Option<Argument>);

/// The cells of a row with the signs for alignment between them.
fn cells(row: Vec<Argument>) -> Argument {
    let mut items = Vec::new();
    for (index, cell) in row.into_iter().enumerate() {
        if index > 0 {
            items.push(Run::new("&").into());
        }
        items.extend(cell.items);
    }
    items.into()
}

/// Rows as an equation array.
fn array(rows: Vec<Row>) -> Item {
    let has_tag = rows.iter().any(|row| row.1.is_some());
    let row = |(row, tag): Row| {
        let mut row = cells(row);
        if let Some(tag) = tag {
            row.items.push(Run::new("#").into());
            let brackets = DelimiterProperties::default();
            row.items
                .push(MathObject::new(Kind::Delimiter(brackets), vec![tag]).into());
            row = row.items.into();
        }
        row
    };
    let properties = EquationArrayProperties {
        full_width: has_tag.then_some(true),
        ..Default::default()
    };
    MathObject::new(
        Kind::EquationArray(properties),
        rows.into_iter().map(row).collect(),
    )
    .into()
}

fn accent(name: &str) -> Option<char> {
    Some(match name {
        "hat" | "widehat" => '\u{302}',
        "tilde" | "widetilde" => '\u{303}',
        "bar" => '\u{304}',
        "breve" => '\u{306}',
        "dot" => '\u{307}',
        "ddot" => '\u{308}',
        "dddot" => '\u{20DB}',
        "ddddot" => '\u{20DC}',
        "check" | "widecheck" => '\u{30C}',
        "acute" => '\u{301}',
        "grave" => '\u{300}',
        "mathring" => '\u{30A}',
        "vec" | "overrightarrow" => '\u{20D7}',
        "overleftarrow" => '\u{20D6}',
        "overleftrightarrow" => '\u{20E1}',
        _ => return None,
    })
}

fn group(name: &str) -> Option<(char, Side)> {
    Some(match name {
        "overbrace" => ('⏞', Side::Top),
        "overbracket" => ('⎴', Side::Top),
        "overparen" => ('⏜', Side::Top),
        "underbrace" => ('⏟', Side::Bottom),
        "underbracket" => ('⎵', Side::Bottom),
        "underparen" => ('⏝', Side::Bottom),
        _ => return None,
    })
}

fn long_arrow(name: &str) -> Option<char> {
    Some(match name {
        "xrightarrow" => '→',
        "xleftarrow" => '←',
        "xleftrightarrow" => '↔',
        "xRightarrow" => '⇒',
        "xLeftarrow" => '⇐',
        "xLeftrightarrow" => '⇔',
        "xmapsto" => '↦',
        "xhookrightarrow" => '↪',
        "xhookleftarrow" => '↩',
        "xrightleftharpoons" => '⇌',
        _ => return None,
    })
}

fn space(name: &str) -> Option<&'static str> {
    Some(match name {
        "," | "thinspace" => "\u{2009}",
        ":" | ">" | "medspace" => "\u{205F}",
        ";" | "thickspace" => "\u{2005}",
        " " | "space" | "nobreakspace" => " ",
        "enspace" | "enskip" => "\u{2002}",
        "quad" => "\u{2003}",
        "qquad" => "\u{2003}\u{2003}",
        "!" | "negthinspace" => "",
        _ => return None,
    })
}

/// The alphabet and style of a command that changes them.
fn letters(name: &str) -> Option<(Option<Alphabet>, Option<LetterStyle>)> {
    Some(match name {
        "mathrm" | "mathup" | "rm" => (None, Some(LetterStyle::Plain)),
        "mathbf" | "bf" | "mathbfup" => (None, Some(LetterStyle::Bold)),
        "mathit" | "mathnormal" | "it" => (None, Some(LetterStyle::Italic)),
        "boldsymbol" | "bm" | "symbf" | "mathbfit" => (None, Some(LetterStyle::BoldItalic)),
        "mathbb" | "Bbb" => (Some(Alphabet::DoubleStruck), Some(LetterStyle::Plain)),
        "mathcal" | "mathscr" | "cal" => (Some(Alphabet::Script), Some(LetterStyle::Plain)),
        "mathfrak" | "frak" => (Some(Alphabet::Fraktur), Some(LetterStyle::Plain)),
        "mathsf" | "sf" => (Some(Alphabet::SansSerif), Some(LetterStyle::Plain)),
        "mathtt" | "tt" => (Some(Alphabet::Monospace), Some(LetterStyle::Plain)),
        _ => return None,
    })
}

/// The character with a stroke through it.
fn negated(character: char) -> Option<char> {
    Some(match character {
        '=' => '≠',
        '<' => '≮',
        '>' => '≯',
        '∈' => '∉',
        '∋' => '∌',
        '≡' => '≢',
        '∼' => '≁',
        '≈' => '≉',
        '≅' => '≇',
        '≃' => '≄',
        '≤' => '≰',
        '≥' => '≱',
        '⊂' => '⊄',
        '⊃' => '⊅',
        '⊆' => '⊈',
        '⊇' => '⊉',
        '∣' | '|' => '∤',
        '∥' => '∦',
        '→' => '↛',
        '←' => '↚',
        '⇒' => '⇏',
        '⇐' => '⇍',
        '⇔' => '⇎',
        '∃' => '∄',
        '⊢' => '⊬',
        '⊨' => '⊭',
        _ => return None,
    })
}

impl<'t> Parser<'t> {
    fn rest(&self) -> &'t str {
        &self.text[self.at..]
    }

    fn skip_spaces(&mut self) {
        loop {
            let rest = self.rest().trim_start();
            self.at = self.text.len() - rest.len();
            if !rest.starts_with('%') {
                return;
            }
            // A comment goes up to the end of its line.
            self.at += rest.find('\n').unwrap_or(rest.len());
        }
    }

    /// The next sign and where it ends.
    fn peek(&mut self) -> (Token<'t>, usize) {
        self.skip_spaces();
        let rest = self.rest();
        let mut characters = rest.chars();
        match characters.next() {
            None => (Token::End, self.at),
            Some('\\') => {
                let name = &rest[1..];
                let letters = name
                    .find(|letter: char| !letter.is_ascii_alphabetic())
                    .unwrap_or(name.len());
                let length = if letters > 0 {
                    letters
                } else {
                    name.chars().next().map_or(0, char::len_utf8)
                };
                (Token::Command(&name[..length]), self.at + 1 + length)
            }
            Some(character) => (Token::Char(character), self.at + character.len_utf8()),
        }
    }

    fn next(&mut self) -> Token<'t> {
        let (token, end) = self.peek();
        self.at = end;
        token
    }

    fn take(&mut self, wanted: Token<'_>) -> bool {
        let (token, end) = self.peek();
        let is_there = token == wanted;
        if is_there {
            self.at = end;
        }
        is_there
    }

    /// Does something one level deeper, unless that is too deep.
    fn deeper<T: Default>(&mut self, work: impl FnOnce(&mut Self) -> T) -> T {
        if self.depth >= MAX_BRACES || self.is_too_deep {
            self.is_too_deep = true;
            self.at = self.text.len();
            return T::default();
        }
        self.depth += 1;
        let result = work(self);
        self.depth -= 1;
        result
    }

    /// The text in braces as it is.
    fn raw(&mut self) -> &'t str {
        if !self.take(Token::Char('{')) {
            return match self.next() {
                Token::Command(name) => name,
                Token::Char(character) => &self.text[self.at - character.len_utf8()..self.at],
                Token::End => "",
            };
        }
        let start = self.at;
        let mut depth = 0;
        let mut characters = self.rest().char_indices();
        while let Some((at, character)) = characters.next() {
            match character {
                '\\' => {
                    characters.next();
                }
                '{' => depth += 1,
                '}' if depth == 0 => {
                    self.at = start + at + 1;
                    return &self.text[start..start + at];
                }
                '}' => depth -= 1,
                _ => {}
            }
        }
        self.at = self.text.len();
        &self.text[start..]
    }

    /// An argument: what is in braces, or the next sign.
    fn argument(&mut self) -> Argument {
        self.deeper(|parser| {
            if parser.take(Token::Char('{')) {
                let content = fold(parser.row(Stop::Brace));
                parser.take(Token::Char('}'));
                return content;
            }
            if matches!(
                parser.peek().0,
                Token::End | Token::Char('}' | '&' | '^' | '_')
            ) {
                return Argument::default();
            }
            let mut pieces = Vec::new();
            parser.piece(&mut pieces);
            fold(pieces)
        })
    }

    fn optional(&mut self) -> Option<Argument> {
        self.take(Token::Char('[')).then(|| {
            self.deeper(|parser| {
                let content = fold(parser.row(Stop::Bracket));
                parser.take(Token::Char(']'));
                content
            })
        })
    }

    /// An argument with other letters.
    fn with_letters<T>(
        &mut self,
        (alphabet, style): (Option<Alphabet>, Option<LetterStyle>),
        work: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let before = (self.alphabet, self.style);
        (self.alphabet, self.style) = (alphabet, style);
        let result = work(self);
        (self.alphabet, self.style) = before;
        result
    }

    /// The pieces up to what ends the row.
    fn row(&mut self, stop: Stop) -> Vec<Piece> {
        let mut pieces = Vec::new();
        // A change of the letters goes up to the end of the row.
        let before = (self.alphabet, self.style);
        loop {
            let (token, end) = self.peek();
            match token {
                Token::End => break,
                Token::Char('}') => {
                    if stop == Stop::Text {
                        // It closes nothing.
                        self.at = end;
                        continue;
                    }
                    break;
                }
                Token::Char(']') if stop == Stop::Bracket => break,
                Token::Char('&') | Token::Command("\\" | "cr" | "newline")
                    if matches!(stop, Stop::Cell | Stop::Text) =>
                {
                    break
                }
                Token::Command("end") if stop == Stop::Cell => break,
                Token::Command("end") => {
                    self.at = end;
                    self.raw();
                }
                Token::Command("right" | "middle") if stop == Stop::Right => break,
                Token::Command(sign @ ("over" | "atop" | "choose")) => {
                    self.at = end;
                    let numerator = fold(pieces);
                    let denominator = self.deeper(|parser| fold(parser.row(stop)));
                    (self.alphabet, self.style) = before;
                    let kind = (sign != "over").then_some(FractionKind::NoBar);
                    let fraction = Piece::object(
                        Kind::Fraction(FractionProperties { kind }),
                        vec![numerator, denominator],
                    );
                    return vec![if sign == "choose" {
                        bracket(Some('('), fraction.items.into(), Some(')'))
                    } else {
                        fraction
                    }];
                }
                _ => self.piece(&mut pieces),
            }
        }
        (self.alphabet, self.style) = before;
        pieces
    }

    /// Rows of cells up to the end of an environment.
    fn rows(&mut self, stop: Stop) -> Vec<Row> {
        let mut rows = Vec::new();
        let mut row = Vec::new();
        let before = self.tag.take();
        loop {
            row.push(fold(self.row(stop)));
            let (token, end) = self.peek();
            match token {
                Token::Char('&') => self.at = end,
                Token::Command("\\" | "cr" | "newline") => {
                    self.at = end;
                    // The distance to the next row, as in `\\[2pt]`.
                    if self.rest().starts_with('[') {
                        self.at += self.rest().find(']').map_or(0, |end| end + 1);
                    }
                    rows.push((std::mem::take(&mut row), self.tag.take()));
                }
                _ => break,
            }
        }
        let is_empty = row.iter().all(|cell| cell.items.is_empty());
        if !is_empty || rows.is_empty() || self.tag.is_some() {
            rows.push((row, self.tag.take()));
        }
        self.tag = before;
        rows
    }

    fn run(&self, text: impl Into<String>) -> Piece {
        let text = text.into();
        let first = text.chars().next();
        let is_greek = first.is_some_and(is_upright_greek);
        let style = match self.style {
            None if is_greek && self.alphabet.is_none() => Some(LetterStyle::Plain),
            Some(LetterStyle::Italic) if !is_greek => None,
            style => style,
        };
        let is_letter = first.is_some_and(char::is_alphanumeric);
        let (alphabet, style) = if is_letter {
            (self.alphabet, style)
        } else {
            (None, None)
        };
        Piece::run(Run {
            text,
            properties: RunProperties {
                alphabet,
                style,
                ..Default::default()
            },
            ..Default::default()
        })
    }

    /// Reads one piece with its scripts behind the other ones.
    fn piece(&mut self, pieces: &mut Vec<Piece>) {
        let (token, end) = self.peek();
        self.at = end;
        match token {
            Token::End => {}
            Token::Char('^' | '_') => {
                self.at = end - 1;
                self.scripts(pieces);
            }
            Token::Char('{') => {
                let start = self.at;
                let content = self.deeper(|parser| fold(parser.row(Stop::Brace)));
                let is_bare = self.at == start;
                self.take(Token::Char('}'));
                pieces.push(Piece::new(
                    content.items,
                    if is_bare { Role::Nothing } else { Role::Group },
                ));
            }
            Token::Char('\'') => {
                // A prime belongs to the letter before it.
                let mut text = String::from("′");
                while self.rest().starts_with('\'') {
                    self.at += 1;
                    text.push('′');
                }
                match pieces.last_mut() {
                    Some(last) if matches!(last.role, Role::Plain(_)) => {
                        last.items.push(Item::Run(Run::new(text)));
                        last.items = Argument::from(std::mem::take(&mut last.items)).items;
                    }
                    _ => pieces.push(Piece::run(Run::new(text))),
                }
            }
            Token::Char('$' | '&') => {}
            Token::Char('~') => pieces.push(Piece::run(Run::new(" "))),
            Token::Char(character) if is_large(character) => pieces.push(nary(character)),
            Token::Char(character) => pieces.push(self.run(character)),
            Token::Command(name) => self.command(name, pieces),
        }
    }

    /// Reads the scripts at this place and gives them to the piece before them.
    fn scripts(&mut self, pieces: &mut Vec<Piece>) {
        let mut scripts: [Option<Argument>; 2] = [None, None];
        loop {
            let (token, end) = self.peek();
            let index = match token {
                Token::Char('_') => 0,
                Token::Char('^') => 1,
                _ => break,
            };
            if scripts[index].is_some() {
                break;
            }
            self.at = end;
            scripts[index] = Some(self.argument());
        }
        let mut base = match take_bracket(pieces) {
            Some(base) if base.nested < MAX_NESTED => base,
            other => {
                pieces.extend(other);
                pieces.push(scripted(Argument::default(), scripts));
                return;
            }
        };
        let nested = base.nested + 1;
        let piece = match base.role {
            Role::Nothing => Piece::new(Vec::new(), Role::Scripts(scripts)),
            Role::Nary {
                scripts: ref mut own,
                ..
            } if own.iter().all(Option::is_none) => {
                *own = scripts;
                base
            }
            Role::Function { has_limits } => {
                let name = Argument::from(base.items);
                let [sub, sup] = scripts;
                let (name, sub) = match sub {
                    Some(limit) if has_limits => (
                        Item::from(MathObject::new(Kind::LowerLimit, vec![name, limit])).into(),
                        None,
                    ),
                    sub => (name, sub),
                };
                Piece {
                    role: base.role,
                    ..scripted(name, [sub, sup])
                }
            }
            _ => self.at_brace(&base, scripts.clone()).unwrap_or_else(|| {
                let role = if base.role == Role::Brackets {
                    Role::Brackets
                } else {
                    Role::Plain(Class::Ordinary)
                };
                Piece {
                    role,
                    ..scripted(base.items.into(), scripts)
                }
            }),
        };
        pieces.push(Piece { nested, ..piece });
    }

    /// A brace with the text at it.
    fn at_brace(&self, base: &Piece, scripts: [Option<Argument>; 2]) -> Option<Piece> {
        let [Item::Object(object)] = base.items.as_slice() else {
            return None;
        };
        let Kind::GroupCharacter(properties) = &object.kind else {
            return None;
        };
        let base = || Argument::from(base.items.clone());
        match (properties.side.unwrap_or(Side::Bottom), scripts) {
            (Side::Bottom, [Some(limit), None]) => {
                Some(Piece::object(Kind::LowerLimit, vec![base(), limit]))
            }
            (Side::Top, [None, Some(limit)]) => {
                Some(Piece::object(Kind::UpperLimit, vec![base(), limit]))
            }
            _ => None,
        }
    }

    /// The bracket behind `\left`, `\right` or `\middle`.
    fn bracket_sign(&mut self) -> Option<char> {
        match self.next() {
            Token::Char('.') | Token::End => None,
            Token::Char('<') => Some('⟨'),
            Token::Char('>') => Some('⟩'),
            Token::Char(character) => Some(character),
            Token::Command("{" | "lbrace") => Some('{'),
            Token::Command("}" | "rbrace") => Some('}'),
            Token::Command("|") => Some('‖'),
            Token::Command("lvert" | "rvert" | "vert") => Some('|'),
            Token::Command("lbrack") => Some('['),
            Token::Command("rbrack") => Some(']'),
            Token::Command("backslash") => Some('\\'),
            Token::Command(name) => latex_character(name),
        }
    }

    fn command(&mut self, name: &'t str, pieces: &mut Vec<Piece>) {
        if let Some(character) = latex_character(name) {
            pieces.push(if is_large(character) {
                nary(character)
            } else {
                self.run(character)
            });
            return;
        }
        if let Some(has_limits) = function(name) {
            pieces.push(Piece::new(
                vec![Run::upright(name).into()],
                Role::Function { has_limits },
            ));
            return;
        }
        if let Some(space) = space(name) {
            if !space.is_empty() {
                pieces.push(Piece::run(Run::new(space)));
            }
            return;
        }
        if let Some(letters) = letters(name) {
            if matches!(name, "rm" | "bf" | "it" | "cal" | "frak" | "sf" | "tt") {
                // The old commands change what follows.
                (self.alphabet, self.style) = letters;
                return;
            }
            let content = self.with_letters(letters, Self::argument);
            let class = match content.items.as_slice() {
                [Item::Run(_)] => Role::Plain(Class::Ordinary),
                _ => Role::Group,
            };
            pieces.push(Piece::new(content.items, class));
            return;
        }
        if let Some(sign) = accent(name) {
            let base = self.argument();
            let properties = AccentProperties {
                character: (sign != '\u{302}').then_some(Sign(Some(sign))),
            };
            pieces.push(Piece::object(Kind::Accent(properties), vec![base]));
            return;
        }
        if let Some((sign, side)) = group(name) {
            let base = self.argument();
            let is_over = side == Side::Top;
            let properties = GroupCharacterProperties {
                character: (sign != '⏟').then_some(Sign(Some(sign))),
                side: is_over.then_some(side),
                baseline: is_over.then_some(Side::Bottom),
            };
            pieces.push(Piece::object(Kind::GroupCharacter(properties), vec![base]));
            return;
        }
        if let Some(arrow) = long_arrow(name) {
            let under = self.optional();
            let over = self.argument();
            pieces.push(arrow_with(arrow, over, under));
            return;
        }
        if let Some(piece) = self.structure(name, pieces) {
            pieces.push(piece);
        }
    }

    /// The commands with arguments.
    fn structure(&mut self, name: &'t str, pieces: &mut Vec<Piece>) -> Option<Piece> {
        let fraction = |parser: &mut Self, kind: Option<FractionKind>| {
            let arguments = vec![parser.argument(), parser.argument()];
            Piece::object(Kind::Fraction(FractionProperties { kind }), arguments)
        };
        let phantom = |parser: &mut Self, show: Option<bool>, width: bool, height: bool| {
            let flag = |is_set: bool| is_set.then_some(true);
            let properties = PhantomProperties {
                show,
                zero_width: flag(width),
                zero_ascent: flag(height),
                zero_descent: flag(height),
                transparent: None,
            };
            Piece::object(Kind::Phantom(properties), vec![parser.argument()])
        };
        let struck = |parser: &mut Self, up: bool, down: bool| {
            let properties = BorderBoxProperties {
                hide_top: Some(true),
                hide_bottom: Some(true),
                hide_left: Some(true),
                hide_right: Some(true),
                strike_up: up.then_some(true),
                strike_down: down.then_some(true),
                ..Default::default()
            };
            Piece::object(Kind::BorderBox(properties), vec![parser.argument()])
        };
        Some(match name {
            "frac" | "dfrac" | "tfrac" | "cfrac" => fraction(self, None),
            "sfrac" => fraction(self, Some(FractionKind::Skewed)),
            "nicefrac" => fraction(self, Some(FractionKind::Linear)),
            "binom" | "dbinom" | "tbinom" => {
                let fraction = fraction(self, Some(FractionKind::NoBar));
                bracket(Some('('), fraction.items.into(), Some(')'))
            }
            "sqrt" => {
                let degree = self.optional();
                let hide_degree = degree.is_none().then_some(true);
                let arguments = vec![degree.unwrap_or_default(), self.argument()];
                Piece::object(Kind::Radical(RadicalProperties { hide_degree }), arguments)
            }
            "left" => self.left(),
            "begin" => {
                let name = self.raw();
                return self.environment(name);
            }
            "overline" => Piece::object(
                Kind::Bar(BarProperties {
                    side: Some(Side::Top),
                }),
                vec![self.argument()],
            ),
            "underline" => {
                Piece::object(Kind::Bar(BarProperties::default()), vec![self.argument()])
            }
            "overset" | "stackrel" => {
                let limit = self.argument();
                self.limited(Kind::UpperLimit, limit)
            }
            "underset" => {
                let limit = self.argument();
                self.limited(Kind::LowerLimit, limit)
            }
            "substack" => {
                let rows = if self.take(Token::Char('{')) {
                    self.deeper(|parser| parser.rows(Stop::Cell))
                } else {
                    Vec::new()
                };
                self.take(Token::Char('}'));
                Piece::new(vec![array(rows)], Role::Plain(Class::Ordinary))
            }
            "text" | "textrm" | "textnormal" | "mbox" | "hbox" | "textit" | "textbf" | "textsf"
            | "texttt" | "textup" => Piece::new(
                vec![Run::normal(unescaped(self.raw())).into()],
                Role::Plain(Class::Ordinary),
            ),
            "operatorname" | "DeclareMathOperator" => {
                let has_limits = self.take(Token::Char('*'));
                let name = self.raw().replace("\\,", " ");
                Piece::new(
                    vec![Run::upright(name).into()],
                    Role::Function { has_limits },
                )
            }
            "boxed" | "fbox" => {
                Piece::object(Kind::BorderBox(Default::default()), vec![self.argument()])
            }
            "cancel" => struck(self, true, false),
            "bcancel" => struck(self, false, true),
            "xcancel" => struck(self, true, true),
            "phantom" => phantom(self, Some(false), false, false),
            "hphantom" => phantom(self, Some(false), false, true),
            "vphantom" => phantom(self, Some(false), true, false),
            "smash" => {
                self.optional();
                phantom(self, None, false, true)
            }
            "mathop" | "mathbin" | "mathrel" | "mathord" | "mathopen" | "mathclose"
            | "mathpunct" | "mathinner" => Piece::new(self.argument().items, Role::Group),
            "limits" | "nolimits" => {
                if let Some(Piece {
                    role: Role::Nary { limits, .. },
                    ..
                }) = pieces.last_mut()
                {
                    *limits = Some(if name == "limits" {
                        LimitPlace::UnderOver
                    } else {
                        LimitPlace::SubSuperscript
                    });
                }
                return None;
            }
            "not" => {
                let mut piece = Vec::new();
                self.deeper(|parser| parser.piece(&mut piece));
                if let Some(Item::Run(run)) =
                    piece.last_mut().and_then(|piece| piece.items.first_mut())
                {
                    let mut characters = run.text.chars();
                    if let (Some(character), None) = (characters.next(), characters.next()) {
                        run.text = negated(character)
                            .map_or_else(|| format!("{character}\u{338}"), String::from);
                    }
                }
                pieces.append(&mut piece);
                return None;
            }
            "bmod" | "mod" => Piece::new(
                vec![Run::upright("\u{205F}mod\u{205F}").into()],
                Role::Plain(Class::Binary),
            ),
            "pmod" => {
                let mut items = vec![
                    Run::new("\u{2003}(").into(),
                    Run::upright("mod\u{2005}").into(),
                ];
                items.extend(self.argument().items);
                items.push(Run::new(")").into());
                Piece::new(Argument::from(items).items, Role::Plain(Class::Punctuation))
            }
            "tag" => {
                self.take(Token::Char('*'));
                self.tag = Some(self.argument());
                return None;
            }
            // What has no meaning for the model, with its arguments.
            "label" | "color" | "hspace" | "vspace" | "hskip" | "mspace" | "ref" => {
                self.take(Token::Char('*'));
                self.raw();
                return None;
            }
            "textcolor" | "colorbox" => {
                self.raw();
                Piece::new(self.argument().items, Role::Group)
            }
            "displaystyle" | "textstyle" | "scriptstyle" | "scriptscriptstyle" | "nonumber"
            | "notag" | "big" | "Big" | "bigg" | "Bigg" | "bigl" | "Bigl" | "biggl" | "Biggl"
            | "bigr" | "Bigr" | "biggr" | "Biggr" | "bigm" | "Bigm" | "biggm" | "Biggm"
            | "hline" | "hfill" | "allowbreak" | "nobreak" | "right" | "middle" | "[" | "]"
            | "(" | ")" | "/" | "\\" | "cr" | "newline" | "par" | "strut" | "mathstrut"
            | "protect" | "relax" | "" => return None,
            "{" | "lbrace" => self.run('{'),
            "}" | "rbrace" => self.run('}'),
            "lbrack" => self.run('['),
            "rbrack" => self.run(']'),
            "|" => self.run('‖'),
            "lvert" | "rvert" | "vert" => self.run('|'),
            "backslash" => self.run('\\'),
            "colon" => self.run(':'),
            "And" => self.run('&'),
            "%" | "#" | "$" | "_" | "&" | "-" | "*" => {
                // These stand for themselves here, and are signs in the model.
                let mut run = Run::new(name);
                run.properties.is_literal = matches!(name, "#" | "&" | "_");
                Piece::run(run)
            }
            _ => Piece::new(
                vec![Run::normal(format!("\\{name}")).into()],
                Role::Plain(Class::Ordinary),
            ),
        })
    }

    /// A base with text over or under it. The name of a function stays one.
    fn limited(&mut self, kind: Kind, limit: Argument) -> Piece {
        let base = self.argument();
        let name = match base.items.as_slice() {
            [Item::Run(run)] if run.properties.style == Some(LetterStyle::Plain) => {
                function(&run.text)
            }
            _ => None,
        };
        let piece = Piece::object(kind, vec![base, limit]);
        match name {
            Some(has_limits) => Piece {
                role: Role::Function { has_limits },
                ..piece
            },
            None => piece,
        }
    }

    /// Brackets that grow.
    fn left(&mut self) -> Piece {
        let open = self.bracket_sign();
        let mut separator = None;
        let parts = self.deeper(|parser| {
            let mut parts = Vec::new();
            loop {
                parts.push(fold(parser.row(Stop::Right)));
                if !parser.take(Token::Command("middle")) {
                    return parts;
                }
                separator = separator.or(Some(Sign(parser.bracket_sign())));
            }
        });
        let close = if self.take(Token::Command("right")) {
            self.bracket_sign()
        } else {
            None
        };
        let separator = separator.filter(|separator| separator.0 != Some('|'));
        let properties = DelimiterProperties {
            separator,
            ..DelimiterProperties::new(open, close)
        };
        Piece {
            role: Role::Brackets,
            ..Piece::object(Kind::Delimiter(properties), parts)
        }
    }

    fn environment(&mut self, name: &str) -> Option<Piece> {
        let name = name.trim_end_matches('*');
        let columns = if matches!(name, "array" | "alignedat" | "alignat" | "tabular") {
            self.optional();
            Some(self.raw())
        } else {
            if matches!(name, "aligned" | "gathered" | "split") {
                self.optional();
            }
            None
        };
        let rows = self.deeper(|parser| parser.rows(Stop::Cell));
        if self.take(Token::Command("end")) {
            self.raw();
        }
        let brackets = match name {
            "matrix" | "smallmatrix" | "array" | "tabular" => (None, None),
            "pmatrix" => (Some('('), Some(')')),
            "bmatrix" => (Some('['), Some(']')),
            "Bmatrix" => (Some('{'), Some('}')),
            "vmatrix" => (Some('|'), Some('|')),
            "Vmatrix" => (Some('‖'), Some('‖')),
            "cases" | "dcases" => (Some('{'), None),
            "rcases" => (None, Some('}')),
            "equation" | "math" | "displaymath" if rows.len() == 1 && rows[0].1.is_none() => {
                let content = rows
                    .into_iter()
                    .map(|row| cells(row.0))
                    .next()
                    .unwrap_or_default();
                return Some(Piece::new(content.items, Role::Group));
            }
            _ => return Some(Piece::new(vec![array(rows)], Role::Plain(Class::Ordinary))),
        };
        let is_cases = name.ends_with("cases");
        let alignments: Vec<ColumnAlignment> = columns
            .unwrap_or_default()
            .chars()
            .filter_map(|column| match column {
                'l' => Some(ColumnAlignment::Left),
                'c' => Some(ColumnAlignment::Center),
                'r' => Some(ColumnAlignment::Right),
                _ => None,
            })
            .collect();
        let matrix = matrix(
            rows.into_iter().map(|row| row.0).collect(),
            &alignments,
            is_cases,
        );
        Some(match brackets {
            (None, None) => Piece::new(vec![matrix], Role::Plain(Class::Ordinary)),
            (open, close) => bracket(open, matrix.into(), close),
        })
    }
}

fn nary(sign: char) -> Piece {
    Piece::new(
        Vec::new(),
        Role::Nary {
            sign,
            limits: None,
            scripts: [None, None],
        },
    )
}

fn bracket(open: Option<char>, content: Argument, close: Option<char>) -> Piece {
    Piece {
        role: Role::Brackets,
        ..Piece::object(
            Kind::Delimiter(DelimiterProperties::new(open, close)),
            vec![content],
        )
    }
}

/// An arrow as long as its text, which is over it, under it or both.
fn arrow_with(arrow: char, over: Argument, under: Option<Argument>) -> Piece {
    let is_over = under.is_none() || !over.items.is_empty();
    let side = if is_over { Side::Bottom } else { Side::Top };
    let properties = GroupCharacterProperties {
        character: Some(Sign(Some(arrow))),
        side: Some(side),
        baseline: Some(side),
    };
    let (content, limit) = if is_over {
        (over, under)
    } else {
        (under.unwrap_or_default(), None)
    };
    let mut group: Item = MathObject::new(Kind::GroupCharacter(properties), vec![content]).into();
    if let Some(limit) = limit {
        group = MathObject::new(Kind::LowerLimit, vec![group.into(), limit]).into();
    }
    let properties = BoxProperties {
        operator: Some(true),
        ..Default::default()
    };
    Piece {
        role: Role::Plain(Class::Relation),
        ..Piece::object(Kind::Box(properties), vec![group.into()])
    }
}

fn matrix(mut rows: Vec<Vec<Argument>>, alignments: &[ColumnAlignment], is_left: bool) -> Item {
    const MAX_CELLS: usize = 1 << 14;
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    if width.saturating_mul(rows.len()) <= MAX_CELLS {
        rows.iter_mut()
            .for_each(|row| row.resize_with(width, Argument::default));
    }
    let mut matrix = Matrix::new(0, width);
    matrix.rows = rows.iter().map(Vec::len).collect();
    if is_left {
        matrix.columns[0].alignment = Some(ColumnAlignment::Left);
    } else if !alignments.is_empty() {
        matrix.columns.clear();
        for alignment in alignments.iter().take(width) {
            match matrix.columns.last_mut() {
                Some(last) if last.alignment == Some(*alignment) => last.count += 1,
                _ => matrix.columns.push(ColumnGroup {
                    count: 1,
                    alignment: Some(*alignment),
                }),
            }
        }
    }
    MathObject::new(Kind::Matrix(matrix), rows.into_iter().flatten().collect()).into()
}

/// Text without the signs that stand before special characters.
fn unescaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\\' => match characters.peek().copied() {
                Some(next) if !next.is_ascii_alphabetic() => {
                    characters.next();
                    out.push(next);
                }
                _ => {
                    let mut name = String::new();
                    while let Some(letter) = characters.next_if(char::is_ascii_alphabetic) {
                        name.push(letter);
                    }
                    match name.as_str() {
                        "textbackslash" => out.push('\\'),
                        "textasciicircum" => out.push('^'),
                        "textasciitilde" => out.push('~'),
                        _ => out.push_str(&format!("\\{name}")),
                    }
                }
            },
            '{' | '}' | '$' => {}
            '~' => out.push('\u{A0}'),
            _ => out.push(character),
        }
    }
    out
}

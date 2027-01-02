//! The codes of `EQ` fields, which put text over, under and around other text. Word draws them
//! from their code: the field has no result.

use crate::{Content, Object, Paragraph, RunProps};
use std::sync::Arc;

/// Text with its formatting.
pub type FigureText = Vec<(Arc<str>, Arc<RunProps>)>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FigureAlign {
    Left,
    #[default]
    Center,
    Right,
    /// The letters are spread over the width.
    Spread,
}

/// The sign before a sum, and where its limits are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Operator {
    pub sign: char,
    /// The sign is as high as what follows it.
    pub grows: bool,
    /// The limits are beside the sign, and not under and over it.
    pub is_inline: bool,
}

/// How far parts are moved off the line, in points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shift {
    /// Up, or down when it is below zero.
    pub up: i32,
    /// The room that is added above and below.
    pub above: i32,
    pub below: i32,
}

/// A part of what an `EQ` field draws.
#[derive(Clone, Debug, PartialEq)]
pub enum Figure {
    Text(FigureText),
    /// `\a`: cells in columns. The gaps are in points.
    Array {
        align: FigureAlign,
        columns: usize,
        row_gap: i32,
        column_gap: i32,
        cells: Vec<Vec<Figure>>,
    },
    /// `\b`: signs on the sides that are as high as the content.
    Bracket {
        left: Option<char>,
        right: Option<char>,
        content: Vec<Figure>,
    },
    /// `\d`: goes forward by points, or back.
    Move {
        by: i32,
        is_underlined: bool,
    },
    /// `\f`
    Fraction(Vec<Figure>, Vec<Figure>),
    /// `\i`: a sign with its limits, and what follows.
    Sum {
        operator: Operator,
        lower: Vec<Figure>,
        upper: Vec<Figure>,
        content: Vec<Figure>,
    },
    /// `\o`: parts over each other.
    Over(FigureAlign, Vec<Vec<Figure>>),
    /// `\r`: a root with its degree.
    Root(Vec<Figure>, Vec<Figure>),
    /// `\s`: parts above or below the line, one under the other.
    Shifted(Vec<(Shift, Vec<Figure>)>),
    /// `\x`: lines around: left, top, right, bottom.
    Box([bool; 4], Vec<Figure>),
}

/// The deepest parts that are looked at.
const DEPTH: usize = 24;

/// A letter of a code with the index of its formatting.
type Letter = (char, usize);

struct Code<'a> {
    letters: Vec<Letter>,
    props: &'a [Arc<RunProps>],
    at: usize,
    /// What stands between parts: `,` or, where numbers have a comma, `;`.
    separator: char,
}

/// Reads the code of an `EQ` field; nothing when it is another one.
pub fn parse(code: &[(Arc<str>, Arc<RunProps>)]) -> Option<Vec<Figure>> {
    let props: Vec<Arc<RunProps>> = code.iter().map(|(_, props)| props.clone()).collect();
    let letters = code.iter().enumerate();
    let letters = letters.flat_map(|(index, (text, _))| text.chars().map(move |it| (it, index)));
    let letters: Vec<Letter> = letters.skip_while(|(it, _)| it.is_whitespace()).collect();
    let name = letters
        .iter()
        .take(2)
        .map(|(it, _)| it.to_ascii_uppercase());
    let ends = letters.get(2).is_none_or(|(it, _)| !it.is_alphanumeric());
    if !name.eq("EQ".chars()) || !ends {
        return None;
    }
    let mut code = Code {
        separator: separator(&letters),
        letters,
        props: &props,
        at: 2,
    };
    code.general();
    let mut parts = code.parts(0, false);
    trim(&mut parts);
    Some(parts)
}

/// Takes the spaces at the end of a code away.
fn trim(parts: &mut Vec<Figure>) {
    while let Some(Figure::Text(text)) = parts.last_mut() {
        if let Some((last, _)) = text.last_mut() {
            let kept = last.trim_end();
            if kept.len() == last.len() {
                return;
            }
            *last = Arc::from(kept);
            if !last.is_empty() {
                return;
            }
            text.pop();
        }
        if !text.is_empty() {
            continue;
        }
        parts.pop();
    }
}

/// The sign between parts: the first one of both that is inside of parentheses.
fn separator(letters: &[Letter]) -> char {
    let mut depth = 0;
    let mut has_semicolon = false;
    let mut is_escaped = false;
    for (letter, _) in letters {
        match letter {
            _ if is_escaped => {
                is_escaped = false;
                continue;
            }
            '\\' => is_escaped = true,
            '(' => depth += 1,
            ')' => depth -= 1,
            ';' if depth > 0 => has_semicolon = true,
            ',' if depth > 0 => return if has_semicolon { ';' } else { ',' },
            _ => {}
        }
    }
    if has_semicolon {
        ';'
    } else {
        ','
    }
}

/// A switch of a part, with what follows it.
struct Switch {
    name: String,
    number: Option<i32>,
    /// The character after a second backslash.
    sign: Option<char>,
}

impl Code<'_> {
    fn peek(&self) -> Option<char> {
        self.letters.get(self.at).map(|(letter, _)| *letter)
    }

    fn after(&self) -> Option<char> {
        self.letters.get(self.at + 1).map(|(letter, _)| *letter)
    }

    fn spaces(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.at += 1;
        }
    }

    /// Goes over the switches that every field can have, such as `\* MERGEFORMAT`.
    fn general(&mut self) {
        self.spaces();
        while self.peek() == Some('\\') && self.after() == Some('*') {
            self.at += 2;
            self.spaces();
            let is_quoted = self.peek() == Some('"');
            self.at += usize::from(is_quoted);
            let ends = |letter: char| match is_quoted {
                true => letter == '"',
                false => letter.is_whitespace() || letter == '\\',
            };
            while self.peek().is_some_and(|letter| !ends(letter)) {
                self.at += 1;
            }
            self.at += usize::from(is_quoted);
            self.spaces();
        }
    }

    /// Parts up to the end, or to the sign that ends one inside of parentheses.
    fn parts(&mut self, depth: usize, is_inside: bool) -> Vec<Figure> {
        let mut parts: Vec<Figure> = Vec::new();
        let mut open = 0;
        while let Some(&(letter, props)) = self.letters.get(self.at) {
            match letter {
                '(' if is_inside => open += 1,
                ')' if is_inside && open == 0 => break,
                ')' if is_inside => open -= 1,
                _ if is_inside && open == 0 && letter == self.separator => break,
                '\\' => {
                    let next = self.after();
                    if let Some(name) = next.filter(|next| next.is_ascii_alphabetic()) {
                        if depth < DEPTH {
                            self.at += 2;
                            if let Some(part) = self.part(name.to_ascii_lowercase(), depth + 1) {
                                parts.push(part);
                            }
                            continue;
                        }
                    }
                    if let Some(next) = next {
                        self.put(&mut parts, next, props);
                    }
                    self.at += 2;
                    continue;
                }
                _ => {}
            }
            self.put(&mut parts, letter, props);
            self.at += 1;
        }
        parts
    }

    fn put(&self, parts: &mut Vec<Figure>, letter: char, props: usize) {
        if !matches!(parts.last(), Some(Figure::Text(_))) {
            parts.push(Figure::Text(Vec::new()));
        }
        let Some(Figure::Text(text)) = parts.last_mut() else {
            return;
        };
        let props = &self.props[props];
        match text.last_mut() {
            Some((known, same)) if Arc::ptr_eq(same, props) => {
                let mut longer = known.to_string();
                longer.push(letter);
                *known = longer.into();
            }
            _ => text.push((letter.to_string().into(), props.clone())),
        }
    }

    /// The next switch before the parentheses of a part.
    fn switch(&mut self) -> Option<Switch> {
        self.spaces();
        if self.peek() != Some('\\') {
            return None;
        }
        self.at += 1;
        let mut name = String::new();
        while let Some(letter) = self.peek().filter(char::is_ascii_alphabetic) {
            name.push(letter.to_ascii_lowercase());
            self.at += 1;
        }
        self.spaces();
        let start = self.at;
        let mut digits = String::new();
        while let Some(letter) = self.peek() {
            let is_sign = letter == '-' && digits.is_empty();
            if !is_sign && !letter.is_ascii_digit() {
                break;
            }
            digits.push(letter);
            self.at += 1;
        }
        let number = digits.parse().ok();
        if number.is_none() {
            self.at = start;
        }
        let takes_sign = matches!(&*name, "lc" | "rc" | "bc" | "fc" | "vc");
        let mut sign = None;
        if takes_sign && self.peek() == Some('\\') {
            sign = self.after();
            self.at += 2;
        }
        Some(Switch { name, number, sign })
    }

    /// The parts in parentheses; none where there are no parentheses.
    fn arguments(&mut self, depth: usize) -> Option<Vec<Vec<Figure>>> {
        self.spaces();
        if self.peek() != Some('(') {
            return None;
        }
        self.at += 1;
        let mut all = Vec::new();
        loop {
            all.push(self.parts(depth, true));
            let end = self.peek();
            self.at += 1;
            if end != Some(self.separator) {
                return Some(all);
            }
        }
    }

    /// A part after its name.
    fn part(&mut self, name: char, depth: usize) -> Option<Figure> {
        let mut switches = Vec::new();
        if name == 's' {
            return self.shifted(depth);
        }
        let all = loop {
            if let Some(all) = self.arguments(depth) {
                break all;
            }
            match self.switch() {
                Some(switch) => switches.push(switch),
                None => break Vec::new(),
            }
        };
        let has = |name: &str| switches.iter().any(|switch| switch.name == name);
        let number = |name: &str, usual: i32| {
            let found = switches.iter().find(|switch| switch.name == name);
            found.and_then(|switch| switch.number).unwrap_or(usual)
        };
        let sign = |name: &str| {
            let found = switches.iter().find(|switch| switch.name == name);
            found.and_then(|switch| switch.sign)
        };
        let align = match () {
            () if has("al") => FigureAlign::Left,
            () if has("ar") => FigureAlign::Right,
            () if has("ad") => FigureAlign::Spread,
            () => FigureAlign::Center,
        };
        let mut given = all.clone().into_iter();
        let mut next = || given.next().unwrap_or_default();
        Some(match name {
            'a' => Figure::Array {
                align,
                columns: number("co", 1).clamp(1, 100) as usize,
                row_gap: number("vs", 0).clamp(0, 1000),
                column_gap: number("hs", 0).clamp(0, 1000),
                cells: all,
            },
            'b' => {
                let both = sign("bc");
                let (left, right) = (sign("lc"), sign("rc"));
                let (left, right) = match (both, left, right) {
                    (Some(both), ..) => (Some(both), Some(closing(both))),
                    (None, None, None) => (Some('('), Some(')')),
                    (None, left, right) => (left, right),
                };
                Figure::Bracket {
                    left,
                    right,
                    content: self.joined(all),
                }
            }
            'd' => Figure::Move {
                by: (number("fo", 0) - number("ba", 0)).clamp(-2000, 2000),
                is_underlined: has("li"),
            },
            'f' => Figure::Fraction(next(), next()),
            'i' => {
                let (fixed, grows) = (sign("fc"), sign("vc"));
                let usual = match () {
                    () if has("su") => '\u{2211}',
                    () if has("pr") => '\u{220F}',
                    () => '\u{222B}',
                };
                Figure::Sum {
                    operator: Operator {
                        sign: fixed.or(grows).unwrap_or(usual),
                        grows: grows.is_some(),
                        is_inline: has("in"),
                    },
                    lower: next(),
                    upper: next(),
                    content: next(),
                }
            }
            'o' => Figure::Over(align, all),
            'r' => match all.len() {
                0 | 1 => Figure::Root(Vec::new(), next()),
                _ => Figure::Root(next(), next()),
            },
            'x' => {
                let sides = ["le", "to", "ri", "bo"].map(has);
                let sides = match sides.contains(&true) {
                    true => sides,
                    false => [true; 4],
                };
                Figure::Box(sides, self.joined(all))
            }
            // A list is its text with the signs between its parts.
            'l' => {
                let mut list = self.joined(all);
                match list.len() {
                    1 => list.pop()?,
                    _ => Figure::Over(FigureAlign::Left, vec![list]),
                }
            }
            _ => return None,
        })
    }

    /// Parts with the signs between them.
    fn joined(&self, all: Vec<Vec<Figure>>) -> Vec<Figure> {
        let props = self.letters[self.at.clamp(1, self.letters.len()) - 1].1;
        let mut joined: Vec<Figure> = Vec::new();
        for (index, parts) in all.into_iter().enumerate() {
            if index > 0 {
                self.put(&mut joined, self.separator, props);
            }
            joined.extend(parts);
        }
        joined
    }

    /// Parts above and below the line. Each switch has its own parentheses.
    fn shifted(&mut self, depth: usize) -> Option<Figure> {
        let mut parts = Vec::new();
        if let Some(all) = self.arguments(depth) {
            let shift = Shift {
                up: if all.len() == 1 { RAISE } else { 0 },
                ..Shift::default()
            };
            return Some(Figure::Shifted(vec![(shift, stacked(all))]));
        }
        loop {
            let before = self.at;
            let Some(switch) = self.switch() else { break };
            let number = switch.number.unwrap_or(RAISE).clamp(-1000, 1000);
            let mut shift = Shift::default();
            match &*switch.name {
                "up" => shift.up = number,
                "do" => shift.up = -number,
                "ai" => shift.above = number,
                "di" => shift.below = number,
                _ => {
                    // It is the next part of the field.
                    self.at = before;
                    break;
                }
            }
            let all = self.arguments(depth).unwrap_or_default();
            parts.push((shift, stacked(all)));
        }
        Some(Figure::Shifted(parts))
    }
}

/// Parts one under the other.
fn stacked(mut all: Vec<Vec<Figure>>) -> Vec<Figure> {
    match all.len() {
        0 => Vec::new(),
        1 => all.remove(0),
        _ => vec![Figure::Array {
            align: FigureAlign::Left,
            columns: 1,
            row_gap: 0,
            column_gap: 0,
            cells: all,
        }],
    }
}

/// How far `\s` raises what has no number, in points.
const RAISE: i32 = 2;

/// The sign that closes what another one opens.
fn closing(sign: char) -> char {
    match sign {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        '<' => '>',
        sign => sign,
    }
}

impl Paragraph {
    /// What the field that ends with a run of the paragraph draws, when it is an `EQ` field
    /// without a result. All of its code is in the paragraph.
    pub fn figure_of(&self, end: usize) -> Option<Vec<Figure>> {
        let lengths = self.runs[..end].iter().map(|run| run.length as usize);
        let mut offset: usize = lengths.sum();
        let mut code: FigureText = Vec::new();
        let mut runs = self.runs[..end].iter().rev();
        loop {
            // The start of a field that began in another paragraph is not here.
            let run = runs.next()?;
            let start = offset - run.length as usize;
            match &run.content {
                Content::Code => {
                    let text = String::from_utf16_lossy(&self.text[start..offset]);
                    code.push((text.into(), run.props.clone()));
                }
                Content::Object(object) => match &**object {
                    Object::FieldBegin(_) => break,
                    // The result is empty.
                    Object::FieldSeparator if code.is_empty() => {}
                    _ => return None,
                },
                Content::Text => return None,
            }
            offset = start;
        }
        code.reverse();
        parse(&code)
    }

    /// The text of what a field shows that has no result in the document, in one line: that of an
    /// `EQ` field, of a check box or of a list of a form. It is empty for other fields.
    pub fn figure_text(&self, end: usize) -> String {
        if let Some(text) = self.form_text(end) {
            return text;
        }
        let parts = self.figure_of(end);
        parts.map_or_else(String::new, |parts| linear(&parts))
    }
}

/// The text of figures in one line, as somebody reads it.
pub fn linear(parts: &[Figure]) -> String {
    let mut text = String::new();
    write(parts, &mut text);
    text
}

fn write(parts: &[Figure], text: &mut String) {
    /// Writes parts with signs around them where there is more than a word.
    fn grouped(parts: &[Figure], text: &mut String) {
        let own = linear(parts);
        let is_word = own.chars().all(char::is_alphanumeric);
        match is_word {
            true => text.push_str(&own),
            false => {
                text.push('(');
                text.push_str(&own);
                text.push(')');
            }
        }
    }
    for part in parts {
        match part {
            Figure::Text(own) => own.iter().for_each(|(own, _)| text.push_str(own)),
            Figure::Array { columns, cells, .. } => {
                for (index, cell) in cells.iter().enumerate() {
                    if index > 0 {
                        text.push_str(if index % columns == 0 { "; " } else { ", " });
                    }
                    write(cell, text);
                }
            }
            Figure::Bracket {
                left,
                right,
                content,
            } => {
                text.extend(left);
                write(content, text);
                text.extend(right);
            }
            Figure::Move { by, .. } => {
                if *by > 0 {
                    text.push(' ');
                }
            }
            Figure::Fraction(above, below) => {
                grouped(above, text);
                text.push('/');
                grouped(below, text);
            }
            Figure::Sum {
                operator,
                lower,
                upper,
                content,
            } => {
                text.push(operator.sign);
                for (sign, limit) in [('_', lower), ('^', upper)] {
                    if !limit.is_empty() {
                        text.push(sign);
                        grouped(limit, text);
                    }
                }
                text.push(' ');
                write(content, text);
            }
            Figure::Over(_, parts) => parts.iter().for_each(|part| write(part, text)),
            Figure::Root(degree, content) => {
                if !degree.is_empty() {
                    write(degree, text);
                }
                text.push('\u{221A}');
                grouped(content, text);
            }
            Figure::Shifted(parts) => parts.iter().for_each(|(_, part)| write(part, text)),
            Figure::Box(_, content) => write(content, text),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(code: &str) -> Vec<Figure> {
        parse(&[(code.into(), Arc::default())]).expect("an EQ field")
    }

    fn text(text: &str) -> Vec<Figure> {
        vec![Figure::Text(vec![(text.into(), Arc::default())])]
    }

    #[test]
    fn parts_are_read_with_their_switches() {
        assert!(parse(&[("PAGE".into(), Arc::default())]).is_none());
        assert!(parse(&[("EQUAL 1".into(), Arc::default())]).is_none());
        assert_eq!(read(" eq x = 1 "), text("x = 1"));
        assert_eq!(
            read("EQ \\* jc2 \\* \"Font:A B\" \\* hps10 \\f(1,2)").len(),
            1
        );
        let [Figure::Text(_), Figure::Fraction(above, below)] = &read("EQ x = \\f(a\\,b,2)")[..]
        else {
            panic!("a fraction")
        };
        assert_eq!((above, below), (&text("a,b"), &text("2")));
        assert_eq!(
            read("eq \\a\\al\\co2\\vs3\\hs4(1,2,3)"),
            [Figure::Array {
                align: FigureAlign::Left,
                columns: 2,
                row_gap: 3,
                column_gap: 4,
                cells: vec![text("1"), text("2"), text("3")],
            }]
        );
        // Parentheses in a part belong to it.
        assert_eq!(
            read("eq \\x(p=(x,y))"),
            [Figure::Box([true; 4], text("p=(x,y)"))]
        );
        assert_eq!(
            read("eq \\x\\to\\bo(5)"),
            [Figure::Box([false, true, false, true], text("5"))]
        );
        let brace = |left, right| Figure::Bracket {
            left,
            right,
            content: text("r"),
        };
        assert_eq!(read("eq \\b(r)"), [brace(Some('('), Some(')'))]);
        assert_eq!(read("eq \\b\\bc\\{ (r)"), [brace(Some('{'), Some('}'))]);
        assert_eq!(read("eq \\b \\lc\\| (r)"), [brace(Some('|'), None)]);
        assert_eq!(
            read("eq \\r(3;a,5)"),
            [Figure::Root(text("3"), text("a,5"))]
        );
    }

    #[test]
    fn parts_follow_each_other_without_a_space() {
        let shifted = |up: i32, part: &str| {
            (
                Shift {
                    up,
                    ..Shift::default()
                },
                text(part),
            )
        };
        assert_eq!(
            read("eq V\\d\\ba8()\\s\\up9(re)\\d\\fo3\\li()is"),
            [
                text("V").remove(0),
                Figure::Move {
                    by: -8,
                    is_underlined: false
                },
                Figure::Shifted(vec![shifted(9, "re")]),
                Figure::Move {
                    by: 3,
                    is_underlined: true
                },
                text("is").remove(0),
            ]
        );
        assert_eq!(
            read("eq \\o\\ad(\\s\\up 5(ab),\\s\\do 2(cd))"),
            [Figure::Over(
                FigureAlign::Spread,
                vec![
                    vec![Figure::Shifted(vec![shifted(5, "ab")])],
                    vec![Figure::Shifted(vec![shifted(-2, "cd")])],
                ]
            )]
        );
        // What ends too soon is read as far as it goes.
        for code in [
            "eq \\f(1",
            "eq \\",
            "eq \\i\\su(",
            "eq \\s\\up",
            "eq \\b\\lc\\",
            "eq \\q(1)",
            "eq )(",
        ] {
            read(code);
        }
        read(&format!("eq {}", "\\f(".repeat(2000)));
    }

    #[test]
    fn figures_are_read_in_one_line() {
        let read = |code: &str| linear(&read(code));
        assert_eq!(read("eq x=\\f(1,a+b)"), "x=1/(a+b)");
        assert_eq!(
            read("eq \\i\\su(i=0,n,\\r(i))"),
            "\u{2211}_(i=0)^n \u{221A}i"
        );
        assert_eq!(read("eq \\o\\ac(\u{25CB},5)"), "\u{25CB}5");
        assert_eq!(read("eq \\b(\\a\\co2(1,2,3,4))"), "(1, 2; 3, 4)");
    }
}

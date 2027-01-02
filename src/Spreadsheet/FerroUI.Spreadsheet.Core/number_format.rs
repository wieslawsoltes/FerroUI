//! Number formats: the codes that turn the value of a cell into the text it shows.
//!
//! A code has up to four sections, for positive numbers, negative numbers, zero and text, or
//! sections with conditions of their own. It is read once into [`NumberFormat`] and applied to any
//! number of values. Names of months and days, and the separators, are those of English.

use crate::date::DateSystem;
use crate::value::CellValue;

/// A colour a section asks for, in place of the colour of the font.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatColor {
    Black,
    Blue,
    Cyan,
    Green,
    Magenta,
    Red,
    White,
    Yellow,
    /// A colour of the palette of the workbook, 1 to 56.
    Indexed(u8),
}

/// The text a cell shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FormattedText {
    pub text: String,
    pub color: Option<FormatColor>,
    /// Where (in bytes of `text`) a character is repeated to fill the width of the cell (`*`).
    pub fill: Option<(usize, char)>,
    /// The value has no text in this format, such as a negative date: the cell shows `#` over its
    /// whole width.
    pub is_overflow: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum SectionComparison {
    Less,
    LessOrEqual,
    Equal,
    NotEqual,
    GreaterOrEqual,
    Greater,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DatePart {
    Year(usize),
    Month(usize),
    Day(usize),
    Hour(usize),
    Minute(usize),
    Second(usize),
    /// Digits of the fraction of a second, with the decimal point.
    Fraction(usize),
    ElapsedHours(usize),
    ElapsedMinutes(usize),
    ElapsedSeconds(usize),
    /// `AM/PM`, or `A/P` where it is short.
    Half {
        short: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Literal(String),
    /// A place for a digit: `0`, `#` or `?`.
    Digit(char),
    Point,
    Percent,
    /// `E+` or `E-`; whether a positive exponent has a sign.
    Exponent(bool),
    Slash,
    Date(DatePart),
    /// The text of the cell.
    Text,
    Fill(char),
    General,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum SectionKind {
    #[default]
    Number,
    Date,
    Fraction,
    Scientific,
    Text,
    General,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Section {
    tokens: Vec<Token>,
    kind: SectionKind,
    color: Option<FormatColor>,
    condition: Option<(SectionComparison, f64)>,
    has_thousands: bool,
    /// Commas after the last digit: each one divides by a thousand.
    scale: u32,
    percents: u32,
}

/// A number format, read from its code.
#[derive(Clone, Debug, PartialEq)]
pub struct NumberFormat {
    code: String,
    sections: Vec<Section>,
}

/// The code of a format that files name by a number alone; `None` for a number without one.
pub fn built_in_format(id: u32) -> Option<&'static str> {
    Some(match id {
        0 => "General",
        1 => "0",
        2 => "0.00",
        3 => "#,##0",
        4 => "#,##0.00",
        5 => "\"$\"#,##0_);\\(\"$\"#,##0\\)",
        6 => "\"$\"#,##0_);[Red]\\(\"$\"#,##0\\)",
        7 => "\"$\"#,##0.00_);\\(\"$\"#,##0.00\\)",
        8 => "\"$\"#,##0.00_);[Red]\\(\"$\"#,##0.00\\)",
        9 => "0%",
        10 => "0.00%",
        11 => "0.00E+00",
        12 => "# ?/?",
        13 => "# ??/??",
        14 => "m/d/yyyy",
        15 => "d-mmm-yy",
        16 => "d-mmm",
        17 => "mmm-yy",
        18 => "h:mm AM/PM",
        19 => "h:mm:ss AM/PM",
        20 => "h:mm",
        21 => "h:mm:ss",
        22 => "m/d/yyyy h:mm",
        37 => "#,##0_);\\(#,##0\\)",
        38 => "#,##0_);[Red]\\(#,##0\\)",
        39 => "#,##0.00_);\\(#,##0.00\\)",
        40 => "#,##0.00_);[Red]\\(#,##0.00\\)",
        41 => "_(* #,##0_);_(* \\(#,##0\\);_(* \"-\"_);_(@_)",
        42 => "_(\"$\"* #,##0_);_(\"$\"* \\(#,##0\\);_(\"$\"* \"-\"_);_(@_)",
        43 => "_(* #,##0.00_);_(* \\(#,##0.00\\);_(* \"-\"??_);_(@_)",
        44 => "_(\"$\"* #,##0.00_);_(\"$\"* \\(#,##0.00\\);_(\"$\"* \"-\"??_);_(@_)",
        45 => "mm:ss",
        46 => "[h]:mm:ss",
        47 => "mm:ss.0",
        48 => "##0.0E+0",
        49 => "@",
        _ => return None,
    })
}

const MONTHS: [&str; 12] =
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const DAY_SECONDS: f64 = 86_400.0;

/// The parts of a code between the `;` that are not quoted, escaped or in brackets.
fn split_sections(code: &str) -> Vec<&str> {
    let (mut parts, mut begin, mut quoted, mut bracketed) = (Vec::new(), 0, false, false);
    let mut characters = code.char_indices();
    while let Some((at, character)) = characters.next() {
        match character {
            '"' => quoted = !quoted,
            _ if quoted => {}
            '\\' | '_' | '*' => {
                characters.next();
            }
            '[' => bracketed = true,
            ']' => bracketed = false,
            ';' if !bracketed => {
                parts.push(&code[begin..at]);
                begin = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&code[begin..]);
    parts
}

fn parse_color(text: &str) -> Option<FormatColor> {
    let named = [
        ("black", FormatColor::Black),
        ("blue", FormatColor::Blue),
        ("cyan", FormatColor::Cyan),
        ("green", FormatColor::Green),
        ("magenta", FormatColor::Magenta),
        ("red", FormatColor::Red),
        ("white", FormatColor::White),
        ("yellow", FormatColor::Yellow),
    ];
    if let Some((_, color)) = named.iter().find(|(name, _)| name.eq_ignore_ascii_case(text)) {
        return Some(*color);
    }
    let number = text.get(..5).filter(|name| name.eq_ignore_ascii_case("color")).and_then(|_| text.get(5..))?;
    number.trim().parse().ok().filter(|number| (1..=56).contains(number)).map(FormatColor::Indexed)
}

fn parse_condition(text: &str) -> Option<(SectionComparison, f64)> {
    let comparisons = [
        ("<=", SectionComparison::LessOrEqual),
        (">=", SectionComparison::GreaterOrEqual),
        ("<>", SectionComparison::NotEqual),
        ("<", SectionComparison::Less),
        (">", SectionComparison::Greater),
        ("=", SectionComparison::Equal),
    ];
    let (rest, comparison) = comparisons.iter().find_map(|(sign, comparison)| Some((text.strip_prefix(sign)?, *comparison)))?;
    Some((comparison, rest.trim().parse().ok()?))
}

fn push_literal(tokens: &mut Vec<Token>, text: &str) {
    if let Some(Token::Literal(literal)) = tokens.last_mut() {
        literal.push_str(text);
    } else {
        tokens.push(Token::Literal(text.to_owned()));
    }
}

fn parse_section(code: &str) -> Section {
    let mut section = Section::default();
    let characters: Vec<char> = code.chars().collect();
    let run = |at: usize| characters[at..].iter().take_while(|c| c.eq_ignore_ascii_case(&characters[at])).count();
    let starts_with = |at: usize, text: &str| {
        text.chars().enumerate().all(|(i, c)| characters.get(at + i).is_some_and(|other| other.eq_ignore_ascii_case(&c)))
    };
    let mut at = 0;
    while at < characters.len() {
        let character = characters[at];
        let mut length = 1;
        match character {
            '"' => {
                let text: String = characters[at + 1..].iter().take_while(|&&c| c != '"').collect();
                length = text.chars().count() + 2;
                push_literal(&mut section.tokens, &text);
            }
            '\\' => {
                length = 2;
                if let Some(next) = characters.get(at + 1) {
                    push_literal(&mut section.tokens, &next.to_string());
                }
            }
            // A space as wide as the next character: one space, for text has no widths.
            '_' => {
                length = 2;
                push_literal(&mut section.tokens, " ");
            }
            '*' => {
                length = 2;
                if let Some(&next) = characters.get(at + 1) {
                    section.tokens.push(Token::Fill(next));
                }
            }
            '[' => {
                let text: String = characters[at + 1..].iter().take_while(|&&c| c != ']').collect();
                length = text.chars().count() + 2;
                let count = text.len();
                let elapsed = |letter: char| count > 0 && text.chars().all(|c| c.eq_ignore_ascii_case(&letter));
                if elapsed('h') {
                    section.tokens.push(Token::Date(DatePart::ElapsedHours(count)));
                } else if elapsed('m') {
                    section.tokens.push(Token::Date(DatePart::ElapsedMinutes(count)));
                } else if elapsed('s') {
                    section.tokens.push(Token::Date(DatePart::ElapsedSeconds(count)));
                } else if let Some(currency) = text.strip_prefix('$') {
                    push_literal(&mut section.tokens, currency.split('-').next().unwrap_or_default());
                } else if let Some(color) = parse_color(&text) {
                    section.color = Some(color);
                } else if let Some(condition) = parse_condition(&text) {
                    section.condition = Some(condition);
                }
            }
            '0' | '#' | '?' => section.tokens.push(Token::Digit(character)),
            '.' => {
                let digits = characters[at + 1..].iter().take_while(|&&c| c == '0').count();
                let after_second = section.tokens.iter().rev().find_map(|token| match token {
                    Token::Date(part) => Some(matches!(part, DatePart::Second(_) | DatePart::ElapsedSeconds(_))),
                    _ => None,
                });
                if digits > 0 && after_second == Some(true) {
                    length = digits + 1;
                    section.tokens.push(Token::Date(DatePart::Fraction(digits)));
                } else {
                    section.tokens.push(Token::Point);
                }
            }
            ',' => {
                let has_digit = section.tokens.iter().any(|token| matches!(token, Token::Digit(_)));
                let more_digits = characters[at + 1..].iter().any(|c| matches!(c, '0' | '#' | '?'));
                match (has_digit, more_digits) {
                    (true, true) => section.has_thousands = true,
                    (true, false) => section.scale += 1,
                    _ => push_literal(&mut section.tokens, ","),
                }
            }
            '%' => {
                section.percents += 1;
                section.tokens.push(Token::Percent);
            }
            '@' => section.tokens.push(Token::Text),
            '/' => section.tokens.push(Token::Slash),
            'E' | 'e' if matches!(characters.get(at + 1), Some('+' | '-')) => {
                length = 2;
                section.tokens.push(Token::Exponent(characters[at + 1] == '+'));
            }
            'G' | 'g' if starts_with(at, "General") => {
                length = 7;
                section.tokens.push(Token::General);
            }
            'A' | 'a' if starts_with(at, "AM/PM") => {
                length = 5;
                section.tokens.push(Token::Date(DatePart::Half { short: false }));
            }
            'A' | 'a' if starts_with(at, "A/P") => {
                length = 3;
                section.tokens.push(Token::Date(DatePart::Half { short: true }));
            }
            'y' | 'Y' | 'm' | 'M' | 'd' | 'D' | 'h' | 'H' | 's' | 'S' | 'e' | 'E' => {
                length = run(at);
                section.tokens.push(Token::Date(match character.to_ascii_lowercase() {
                    'y' => DatePart::Year(length),
                    'e' => DatePart::Year(4),
                    'm' => DatePart::Month(length),
                    'd' => DatePart::Day(length),
                    'h' => DatePart::Hour(length),
                    _ => DatePart::Second(length),
                }));
            }
            _ => push_literal(&mut section.tokens, &character.to_string()),
        }
        at += length;
    }
    find_minutes(&mut section.tokens);
    section.kind = kind_of(&section.tokens);
    if section.kind != SectionKind::Fraction {
        for token in &mut section.tokens {
            if *token == Token::Slash {
                *token = Token::Literal("/".to_owned());
            }
        }
    }
    section
}

/// `m` is a minute after an hour or before a second, and a month anywhere else.
fn find_minutes(tokens: &mut [Token]) {
    let parts: Vec<usize> = (0..tokens.len())
        .filter(|&at| matches!(&tokens[at], Token::Date(part) if !matches!(part, DatePart::Half { .. } | DatePart::Fraction(_))))
        .collect();
    for (index, &at) in parts.iter().enumerate() {
        let Token::Date(DatePart::Month(length @ 1..=2)) = tokens[at] else { continue };
        let before = index.checked_sub(1).map(|index| &tokens[parts[index]]);
        let after = parts.get(index + 1).map(|&at| &tokens[at]);
        let after_hour = matches!(before, Some(Token::Date(DatePart::Hour(_) | DatePart::ElapsedHours(_))));
        let before_second = matches!(after, Some(Token::Date(DatePart::Second(_) | DatePart::ElapsedSeconds(_))));
        if after_hour || before_second {
            tokens[at] = Token::Date(DatePart::Minute(length));
        }
    }
}

fn kind_of(tokens: &[Token]) -> SectionKind {
    let has = |test: fn(&Token) -> bool| tokens.iter().any(test);
    let has_digit = has(|token| matches!(token, Token::Digit(_)));
    if has(|token| matches!(token, Token::Date(_))) {
        SectionKind::Date
    } else if has(|token| matches!(token, Token::General)) {
        SectionKind::General
    } else if has(|token| matches!(token, Token::Text)) {
        SectionKind::Text
    } else if has_digit && has(|token| matches!(token, Token::Exponent(_))) {
        SectionKind::Scientific
    } else if has_digit && has(|token| matches!(token, Token::Slash)) {
        SectionKind::Fraction
    } else {
        SectionKind::Number
    }
}

/// A number without a format, as a cell with room for `width` characters shows it.
pub fn format_general(number: f64, width: usize) -> String {
    if number == 0.0 {
        return "0".to_owned();
    }
    let sign = if number < 0.0 { "-" } else { "" };
    let magnitude = number.abs();
    let trim = |text: String| match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').to_owned(),
        false => text,
    };
    if (1e-4..1e11).contains(&magnitude) {
        let whole = magnitude.trunc().to_string().len();
        let decimals = width.saturating_sub(whole + 1);
        let text = trim(format!("{magnitude:.decimals$}"));
        if text.split('.').next().is_some_and(|whole| whole.len() <= width) {
            return format!("{sign}{text}");
        }
    }
    // The shortest text with every digit of a small number, where it fits.
    let exact = trim(format!("{magnitude}"));
    if magnitude < 1e-4 && exact.len() <= width {
        return format!("{sign}{exact}");
    }
    let scientific = format!("{magnitude:.*e}", width.saturating_sub(6));
    let (digits, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or_default();
    let exponent_sign = if exponent < 0 { '-' } else { '+' };
    format!("{sign}{}E{exponent_sign}{:02}", trim(digits.to_owned()), exponent.abs())
}

/// The number with a count of decimals, rounded half away from zero on its fifteen digits, as Excel
/// rounds: `2.675` with two decimals is `2.68`, though the nearest double is less than that.
fn round_to_text(magnitude: f64, decimals: usize) -> String {
    if magnitude == 0.0 || !magnitude.is_finite() {
        return format!("{:.decimals$}", 0.0);
    }
    let digits = format!("{magnitude:.14e}");
    let (mantissa, exponent) = digits.split_once('e').unwrap_or((&digits, "0"));
    let mut digits: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).map(|digit| digit - b'0').collect();
    let mut point = exponent.parse::<i64>().unwrap_or_default() + 1;
    let keep = point + decimals as i64;
    if keep < 0 {
        digits = vec![0];
        point = 1;
    } else if (keep as usize) < digits.len() {
        let round_up = digits[keep as usize] >= 5;
        digits.truncate(keep as usize);
        if round_up {
            match digits.iter().rposition(|&digit| digit < 9) {
                Some(at) => {
                    digits[at] += 1;
                    digits[at + 1..].fill(0);
                }
                None => {
                    digits.fill(0);
                    digits.insert(0, 1);
                    point += 1;
                }
            }
        }
    }
    let digit = |at: i64| usize::try_from(at).ok().and_then(|at| digits.get(at)).map_or('0', |&digit| char::from(b'0' + digit));
    let mut text: String = if point <= 0 { "0".to_owned() } else { (0..point).map(digit).collect() };
    if decimals > 0 {
        text.push('.');
        text.extend((point..point + decimals as i64).map(digit));
    }
    text
}

/// What a place for a digit shows when the number has no digit there.
const fn placeholder(place: char) -> Option<char> {
    match place {
        '0' => Some('0'),
        '?' => Some(' '),
        _ => None,
    }
}

impl NumberFormat {
    /// Reads a code. Every text is a format: what means nothing in one is shown as it is.
    pub fn parse(code: &str) -> Self {
        let code = if code.is_empty() { "General" } else { code };
        Self { code: code.to_owned(), sections: split_sections(code).into_iter().take(4).map(parse_section).collect() }
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    /// Whether the format shows numbers as dates or times.
    pub fn is_date(&self) -> bool {
        self.sections.iter().any(|section| section.kind == SectionKind::Date)
    }

    /// Whether what is typed into a cell of the format is text, even where it looks like a number.
    pub fn is_text(&self) -> bool {
        matches!(self.sections.as_slice(), [section] if section.kind == SectionKind::Text)
    }

    /// The text of a value in the format.
    pub fn format(&self, value: &CellValue, dates: DateSystem) -> FormattedText {
        match value {
            CellValue::Empty => FormattedText::default(),
            CellValue::Number(number) => self.format_number(*number, dates),
            CellValue::Text(text) => self.format_text(text),
            CellValue::Boolean(true) => FormattedText { text: "TRUE".to_owned(), ..Default::default() },
            CellValue::Boolean(false) => FormattedText { text: "FALSE".to_owned(), ..Default::default() },
            CellValue::Error(error) => FormattedText { text: error.text().to_owned(), ..Default::default() },
        }
    }

    /// The number that the digits of the format show. Formats without places for digits keep it.
    pub fn rounded(&self, number: f64) -> f64 {
        let Some((section, _)) = self.section_for(number) else { return number };
        let scale = 100f64.powi(section.percents as i32) / 1000f64.powi(section.scale as i32);
        let (places, decimals) = digit_places(&section.tokens);
        if section.kind != SectionKind::Number || places + decimals == 0 {
            return number;
        }
        round_to_text(number.abs() * scale, decimals).parse::<f64>().map_or(number, |shown| (shown / scale).copysign(number))
    }

    fn format_text(&self, text: &str) -> FormattedText {
        let section = match self.sections.as_slice() {
            [_, _, _, section] => Some(section),
            sections => sections.last().filter(|section| section.kind == SectionKind::Text),
        };
        let Some(section) = section else {
            return FormattedText { text: text.to_owned(), ..Default::default() };
        };
        let mut result = FormattedText { color: section.color, ..Default::default() };
        for token in &section.tokens {
            match token {
                Token::Literal(literal) => result.text.push_str(literal),
                Token::Text | Token::General => result.text.push_str(text),
                Token::Fill(character) => result.fill = Some((result.text.len(), *character)),
                _ => {}
            }
        }
        result
    }

    /// The section for a number, and whether the number still shows its minus sign in it.
    fn section_for(&self, number: f64) -> Option<(&Section, bool)> {
        let sections = &self.sections[..self.sections.len().min(3)];
        let holds = |(comparison, operand): (SectionComparison, f64)| match comparison {
            SectionComparison::Less => number < operand,
            SectionComparison::LessOrEqual => number <= operand,
            SectionComparison::Equal => number == operand,
            SectionComparison::NotEqual => number != operand,
            SectionComparison::GreaterOrEqual => number >= operand,
            SectionComparison::Greater => number > operand,
        };
        if sections.iter().any(|section| section.condition.is_some()) {
            // Without a condition the second section is for negative numbers when the first has one
            // and a third follows; the last section takes what is left.
            return sections.iter().enumerate().find_map(|(index, section)| {
                let is_last = index + 1 == sections.len();
                let applies = match section.condition {
                    Some(condition) => holds(condition),
                    None if is_last => true,
                    None => index == 1 && number < 0.0,
                };
                applies.then_some((section, number < 0.0))
            });
        }
        match sections {
            [only] => Some((only, number < 0.0)),
            [_, negative, ..] if number < 0.0 => Some((negative, false)),
            [_, _, zero] if number == 0.0 => Some((zero, false)),
            [positive, ..] => Some((positive, false)),
            [] => None,
        }
    }

    fn format_number(&self, number: f64, dates: DateSystem) -> FormattedText {
        let Some((section, has_sign)) = self.section_for(number) else {
            return FormattedText { is_overflow: true, ..Default::default() };
        };
        let mut result = FormattedText { color: section.color, ..Default::default() };
        let magnitude = number.abs();
        match section.kind {
            SectionKind::General | SectionKind::Text => {
                if has_sign {
                    result.text.push('-');
                }
                for token in &section.tokens {
                    match token {
                        Token::Literal(literal) => result.text.push_str(literal),
                        Token::General | Token::Text => result.text.push_str(&format_general(magnitude, 11)),
                        Token::Fill(character) => result.fill = Some((result.text.len(), *character)),
                        Token::Percent => result.text.push('%'),
                        _ => {}
                    }
                }
            }
            SectionKind::Date => write_date(section, number, dates, &mut result),
            SectionKind::Fraction => write_fraction(section, magnitude, has_sign, &mut result),
            SectionKind::Scientific => write_scientific(section, magnitude, has_sign, &mut result),
            SectionKind::Number => {
                let scaled = magnitude * 100f64.powi(section.percents as i32) / 1000f64.powi(section.scale as i32);
                let (places, decimals) = digit_places(&section.tokens);
                let text = round_to_text(scaled, decimals);
                // A number that is rounded to zero shows no sign, and neither does a section without digits.
                if has_sign && places + decimals > 0 && text.bytes().any(|byte| matches!(byte, b'1'..=b'9')) {
                    result.text.push('-');
                }
                write_digits(&section.tokens, &text, section.has_thousands, &mut result);
            }
        }
        result
    }
}

/// How many places for digits are before and after the decimal point.
fn digit_places(tokens: &[Token]) -> (usize, usize) {
    let point = tokens.iter().position(|token| *token == Token::Point).unwrap_or(tokens.len());
    let count = |tokens: &[Token]| tokens.iter().filter(|token| matches!(token, Token::Digit(_))).count();
    (count(&tokens[..point]), count(&tokens[point..]))
}

/// Puts the digits of `number` into the places of the tokens, and the literals between them.
fn write_digits(tokens: &[Token], number: &str, has_thousands: bool, result: &mut FormattedText) {
    let (whole, decimals) = number.split_once('.').unwrap_or((number, ""));
    let whole = whole.trim_start_matches('0').as_bytes();
    let decimals = decimals.as_bytes();
    let significant = decimals.iter().rposition(|&digit| digit != b'0').map_or(0, |at| at + 1);
    let (places, _) = digit_places(tokens);
    let (mut place, mut decimal, mut after_point) = (0, 0, false);
    for token in tokens {
        match token {
            Token::Digit(character) if after_point => {
                let digit = decimals.get(decimal).filter(|_| decimal < significant).map(|&digit| char::from(digit));
                result.text.extend(digit.or(placeholder(*character)));
                decimal += 1;
            }
            Token::Digit(character) => {
                // The first place takes every digit there is no place for.
                let right = places - place;
                let from = if place == 0 { whole.len().max(right) } else { right };
                for right in (right..=from).rev() {
                    let digit = whole.len().checked_sub(right).map(|at| char::from(whole[at]));
                    let Some(shown) = digit.or(placeholder(*character)) else { continue };
                    result.text.push(shown);
                    if has_thousands && right > 1 && right % 3 == 1 {
                        result.text.push(if shown == ' ' { ' ' } else { ',' });
                    }
                }
                place += 1;
            }
            Token::Point => {
                if places == 0 {
                    result.text.extend(whole.iter().map(|&digit| char::from(digit)));
                }
                after_point = true;
                result.text.push('.');
            }
            Token::Literal(literal) => result.text.push_str(literal),
            Token::Percent => result.text.push('%'),
            Token::Fill(character) => result.fill = Some((result.text.len(), *character)),
            _ => {}
        }
    }
}

fn write_scientific(section: &Section, magnitude: f64, has_sign: bool, result: &mut FormattedText) {
    let Some(at) = section.tokens.iter().position(|token| matches!(token, Token::Exponent(_))) else { return };
    let (mantissa, rest) = section.tokens.split_at(at);
    let (places, decimals) = digit_places(mantissa);
    let places = places.max(1) as i32;
    let scaled = magnitude * 100f64.powi(section.percents as i32);
    let mut exponent = 0;
    let mut text = round_to_text(scaled, decimals);
    if scaled > 0.0 {
        // The exponent is a multiple of the places before the point: `##0.0E+0` counts in thousands.
        let power = format!("{scaled:e}").split_once('e').and_then(|(_, power)| power.parse::<i32>().ok()).unwrap_or(0);
        exponent = if places == 1 { power } else { power.div_euclid(places) * places };
        text = round_to_text(scaled / 10f64.powi(exponent), decimals);
        if text.split('.').next().is_some_and(|whole| whole.len() > places as usize) {
            exponent += places;
            text = round_to_text(scaled / 10f64.powi(exponent), decimals);
        }
    }
    if has_sign {
        result.text.push('-');
    }
    write_digits(mantissa, &text, section.has_thousands, result);
    result.text.push('E');
    if exponent < 0 {
        result.text.push('-');
    } else if rest[0] == Token::Exponent(true) {
        result.text.push('+');
    }
    write_digits(&rest[1..], &exponent.abs().to_string(), false, result);
}

/// The fraction nearest to a number between 0 and 1 with a denominator of at most `limit`.
fn nearest_fraction(value: f64, limit: u64) -> (u64, u64) {
    let (mut before, mut last) = ((0u64, 1u64), (1u64, 0u64));
    let mut rest = value;
    loop {
        let whole = rest.floor();
        let next = (whole as u64 * last.0 + before.0, whole as u64 * last.1 + before.1);
        if next.1 > limit {
            // The best fraction may lie between the last two: try the largest step that fits.
            let step = (limit - before.1) / last.1.max(1);
            let between = (step * last.0 + before.0, step * last.1 + before.1);
            let error = |(top, bottom): (u64, u64)| (top as f64 / bottom.max(1) as f64 - value).abs();
            return if between.1 > 0 && error(between) < error(last) { between } else { last };
        }
        (before, last) = (last, next);
        let fraction = rest - whole;
        if fraction < 1e-10 {
            return last;
        }
        rest = 1.0 / fraction;
    }
}

fn write_fraction(section: &Section, magnitude: f64, has_sign: bool, result: &mut FormattedText) {
    let tokens = &section.tokens;
    let Some(slash) = tokens.iter().position(|token| *token == Token::Slash) else { return };
    let is_digit = |token: &Token| matches!(token, Token::Digit(_));
    // The numerator is the run of places before the slash; places before that are the whole number.
    let end = tokens[..slash].iter().rposition(is_digit).map_or(slash, |at| at + 1);
    let begin = tokens[..end].iter().rposition(|token| !is_digit(token)).map_or(0, |at| at + 1);
    let has_whole = tokens[..begin].iter().any(is_digit);
    // `/8` and `/16` fix the denominator; places for digits limit its length.
    let fixed = tokens[slash + 1..].iter().find_map(|token| match token {
        Token::Literal(text) => text.trim().parse::<u64>().ok().filter(|&number| number > 0),
        _ => None,
    });
    let places = tokens[slash + 1..].iter().take_while(|token| is_digit(token)).count();
    let scaled = magnitude * 100f64.powi(section.percents as i32);
    let mut whole = if has_whole { scaled.trunc() } else { 0.0 };
    let (mut top, bottom) = match fixed {
        Some(bottom) => (((scaled - whole) * bottom as f64).round() as u64, bottom),
        None => nearest_fraction(scaled - whole, 10u64.pow(places.clamp(1, 9) as u32) - 1),
    };
    if has_whole && top == bottom {
        whole += 1.0;
        top = 0;
    }
    if has_sign && (whole > 0.0 || top > 0) {
        result.text.push('-');
    }
    if has_whole {
        let shown = if whole == 0.0 && top == 0 { "0".to_owned() } else { format!("{whole:.0}") };
        let before = result.text.len();
        write_digits(&tokens[..begin], &shown, section.has_thousands, result);
        if whole == 0.0 && top == 0 && !result.text[before..].contains('0') {
            result.text.insert(before, '0');
        }
        if top == 0 {
            // A whole number leaves the width of its fraction empty.
            let width = (end - begin) + 1 + places.max(fixed.map_or(0, |bottom| bottom.to_string().len()));
            result.text.extend(std::iter::repeat_n(' ', width));
            return;
        }
    }
    let pad = |text: String, width: usize, left: bool| {
        let spaces = " ".repeat(width.saturating_sub(text.len()));
        if left {
            format!("{spaces}{text}")
        } else {
            format!("{text}{spaces}")
        }
    };
    let keeps_width = |tokens: &[Token]| tokens.contains(&Token::Digit('?'));
    let top_width = if keeps_width(&tokens[begin..end]) { end - begin } else { 0 };
    let bottom_width = if keeps_width(&tokens[slash + 1..]) { places } else { 0 };
    result.text.push_str(&pad(top.to_string(), top_width, true));
    result.text.push('/');
    result.text.push_str(&pad(bottom.to_string(), bottom_width, false));
    for token in tokens[slash + 1..].iter().skip_while(|token| is_digit(token)) {
        match token {
            Token::Literal(text) if fixed.is_none() || text.trim().parse::<u64>().is_err() => result.text.push_str(text),
            Token::Percent => result.text.push('%'),
            _ => {}
        }
    }
}

fn write_date(section: &Section, number: f64, dates: DateSystem, result: &mut FormattedText) {
    let part = |token: &Token| match token {
        Token::Date(part) => Some(*part),
        _ => None,
    };
    let parts = || section.tokens.iter().filter_map(part);
    let has_half = parts().any(|part| matches!(part, DatePart::Half { .. }));
    let decimals = parts().find_map(|part| match part {
        DatePart::Fraction(digits) => Some(digits.min(9)),
        _ => None,
    });
    // The time is rounded to what the format shows of a second, and may be that of the next day.
    let ticks = 10f64.powi(decimals.unwrap_or(0) as i32);
    let total = (number * DAY_SECONDS * ticks).round();
    let seconds = (total / ticks).floor();
    let fraction = total - seconds * ticks;
    let day = (seconds / DAY_SECONDS).floor();
    let (Some(date), true) = (dates.date(day as i64), number >= 0.0) else {
        *result = FormattedText { color: section.color, is_overflow: true, ..Default::default() };
        return;
    };
    let second_of_day = (seconds - day * DAY_SECONDS) as u32;
    let (hour, minute, second) = (second_of_day / 3600, second_of_day / 60 % 60, second_of_day % 60);
    let padded = |value: u64, length: usize| format!("{value:0length$}");
    for token in &section.tokens {
        let text = match token {
            Token::Date(part) => match *part {
                DatePart::Year(1..=2) => padded(date.year as u64 % 100, 2),
                DatePart::Year(_) => padded(date.year as u64, 4),
                DatePart::Month(length @ 1..=2) => padded(u64::from(date.month), length),
                DatePart::Month(3) => MONTHS[date.month as usize - 1][..3].to_owned(),
                DatePart::Month(5) => MONTHS[date.month as usize - 1][..1].to_owned(),
                DatePart::Month(_) => MONTHS[date.month as usize - 1].to_owned(),
                DatePart::Day(length @ 1..=2) => padded(u64::from(date.day), length),
                DatePart::Day(3) => DAYS[dates.weekday(day as i64) as usize][..3].to_owned(),
                DatePart::Day(_) => DAYS[dates.weekday(day as i64) as usize].to_owned(),
                DatePart::Hour(length) => {
                    let shown = if has_half { (hour + 11) % 12 + 1 } else { hour };
                    padded(u64::from(shown), length.min(2))
                }
                DatePart::Minute(length) => padded(u64::from(minute), length.min(2)),
                DatePart::Second(length) => padded(u64::from(second), length.min(2)),
                DatePart::Fraction(length) => format!(".{}", padded(fraction as u64, length.min(9))),
                DatePart::ElapsedHours(length) => padded((seconds / 3600.0) as u64, length),
                DatePart::ElapsedMinutes(length) => padded((seconds / 60.0) as u64, length),
                DatePart::ElapsedSeconds(length) => padded(seconds as u64, length),
                DatePart::Half { short } => match (hour < 12, short) {
                    (true, false) => "AM",
                    (false, false) => "PM",
                    (true, true) => "A",
                    (false, true) => "P",
                }
                .to_owned(),
            },
            Token::Literal(literal) => literal.clone(),
            Token::Point => ".".to_owned(),
            Token::Percent => "%".to_owned(),
            Token::Digit(place) => place.to_string(),
            Token::Fill(character) => {
                result.fill = Some((result.text.len(), *character));
                continue;
            }
            _ => continue,
        };
        result.text.push_str(&text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(code: &str, number: f64) -> String {
        let result = NumberFormat::parse(code).format(&CellValue::Number(number), DateSystem::Date1900);
        if result.is_overflow {
            "####".to_owned()
        } else {
            result.text
        }
    }

    fn check(cases: &[(&str, f64, &str)]) {
        for (code, number, expected) in cases {
            assert_eq!(show(code, *number), *expected, "{number} as {code}");
        }
    }

    #[test]
    fn general() {
        check(&[
            ("General", 0.0, "0"),
            ("General", -1.5, "-1.5"),
            ("General", 1234567.891, "1234567.891"),
            ("General", 0.1 + 0.2, "0.3"),
            ("General", 1.0 / 3.0, "0.333333333"),
            ("General", 12345678901.0, "12345678901"),
            ("General", 123456789012.0, "1.23457E+11"),
            ("General", 0.000012345, "0.000012345"),
            ("General", 0.00000012345, "1.2345E-07"),
            ("", 7.0, "7"),
        ]);
    }

    #[test]
    fn digits_and_separators() {
        check(&[
            ("0", 2.5, "3"),
            ("0.00", 2.675, "2.68"),
            ("0.00", 1.005, "1.01"),
            ("0.0", 0.05, "0.1"),
            ("0.00", -0.001, "0.00"),
            ("#,##0", 1234567.0, "1,234,567"),
            ("#,##0", 999.5, "1,000"),
            ("#,##0.00", -1234.5, "-1,234.50"),
            ("00000", 42.0, "00042"),
            ("0,000", 7.0, "0,007"),
            ("#.##", 0.5, ".5"),
            ("#", 0.0, ""),
            ("0.0#", 1.0, "1.0"),
            ("???.???", 4.5, "  4.5  "),
            ("0%", 0.255, "26%"),
            ("0.0%", 0.1234, "12.3%"),
            ("#,##0,", 1234567.0, "1,235"),
            ("0.0,,\"M\"", 12_345_678.0, "12.3M"),
            ("000-00-0000", 123456789.0, "123-45-6789"),
            ("0", 1e20, "100000000000000000000"),
        ]);
    }

    #[test]
    fn sections_literals_and_conditions() {
        check(&[
            ("0;(0);\"zero\"", 5.0, "5"),
            ("0;(0);\"zero\"", -5.0, "(5)"),
            ("0;(0);\"zero\"", 0.0, "zero"),
            ("0;;", -5.0, ""),
            ("[<100]\"low\";[>=1000]\"high\";0", 50.0, "low"),
            ("[<100]\"low\";[>=1000]\"high\";0", -50.0, "low"),
            ("[<100]\"low\";[>=1000]\"high\";0", 5000.0, "high"),
            ("[<100]\"low\";[>=1000]\"high\";0", 500.0, "500"),
            ("[$€-407] #,##0", 5.0, "€ 5"),
            ("\\x0\" ; \"", 5.0, "x5 ; "),
            ("\"$\"#,##0.00_);\\(\"$\"#,##0.00\\)", -1234.5, "($1,234.50)"),
        ]);
        let red = NumberFormat::parse("0;[Red]0").format(&CellValue::Number(-1.0), DateSystem::Date1900);
        assert_eq!((red.text.as_str(), red.color), ("1", Some(FormatColor::Red)));
        assert_eq!(parse_color("Color12"), Some(FormatColor::Indexed(12)));
        let filled = NumberFormat::parse("\"$\"* 0").format(&CellValue::Number(3.0), DateSystem::Date1900);
        assert_eq!((filled.text.as_str(), filled.fill), ("$3", Some((1, ' '))));
    }

    #[test]
    fn exponents_and_fractions() {
        check(&[
            ("0.00E+00", 12345.0, "1.23E+04"),
            ("0.00E+00", 0.00012, "1.20E-04"),
            ("0.00E-00", 12345.0, "1.23E04"),
            ("0.0E+0", 9.96, "1.0E+1"),
            ("##0.0E+0", 12345.0, "12.3E+3"),
            ("0.00E+00", 0.0, "0.00E+00"),
            ("# ?/?", 1.5, "1 1/2"),
            ("# ??/??", 3.2, "3  1/5 "),
            ("# ??/??", 0.14159, " 14/99"),
            ("# ?/?", 2.0, "2    "),
            ("?/?", 1.5, "3/2"),
            ("# ?/8", 1.25, "1 2/8"),
            ("# ?/?", 0.999, "1    "),
        ]);
    }

    #[test]
    fn dates_and_times() {
        let noon = 44_197.5;
        check(&[
            ("yyyy-mm-dd", noon, "2021-01-01"),
            ("m/d/yy", noon, "1/1/21"),
            ("dddd, mmmm d, yyyy", noon, "Friday, January 1, 2021"),
            ("ddd mmm mmmmm", noon, "Fri Jan J"),
            ("h:mm AM/PM", noon, "12:00 PM"),
            ("h:mm a/p", 0.0, "12:00 A"),
            ("hh:mm:ss", 0.75, "18:00:00"),
            ("mm:ss.00", 1.0 / 86_400.0 * 61.25, "01:01.25"),
            ("[h]:mm", 1.5, "36:00"),
            ("[mm]:ss", 0.5, "720:00"),
            ("h:mm", 0.999999, "0:00"),
            ("yyyy", 60.0, "1900"),
            ("m/d/yyyy", 60.0, "2/29/1900"),
            ("yyyy-mm-dd", -1.0, "####"),
            ("yyyy-mm-dd", 3e6, "####"),
        ]);
        assert!(NumberFormat::parse("h:mm").is_date());
        assert!(!NumberFormat::parse("0.00").is_date());
    }

    #[test]
    fn text_and_other_values() {
        let text = |code: &str, value: CellValue| NumberFormat::parse(code).format(&value, DateSystem::Date1900).text;
        assert_eq!(text("0.00", CellValue::from("abc")), "abc");
        assert_eq!(text("0;0;0;\"<\"@\">\"", CellValue::from("abc")), "<abc>");
        assert_eq!(text("@", CellValue::from("abc")), "abc");
        assert_eq!(text("@", CellValue::Number(1.5)), "1.5");
        assert_eq!(text("0.00", CellValue::Boolean(true)), "TRUE");
        assert_eq!(text("0.00", CellValue::Empty), "");
        assert!(NumberFormat::parse("@").is_text());
    }

    #[test]
    fn every_built_in_format_and_any_text_can_be_applied() {
        for id in 0..=60 {
            if let Some(code) = built_in_format(id) {
                for number in [0.0, 1.0, -1.0, 0.5, 1234.5678, -98765.4, 1e-9, 1e15] {
                    NumberFormat::parse(code).format(&CellValue::Number(number), DateSystem::Date1900);
                }
            }
        }
        for code in ["[", "\"", "\\", "*", "_", ";;;;;;", "E+", "0E+", "/", "?/", "/?", "[h", "é0ß", "0/0/0", ".", ",", "%%%"] {
            for number in [0.0, -3.7, 1e300, f64::MIN_POSITIVE] {
                NumberFormat::parse(code).format(&CellValue::Number(number), DateSystem::Date1900);
            }
        }
    }
}

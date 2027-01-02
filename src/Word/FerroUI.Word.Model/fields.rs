//! The codes of fields.

use crate::numbers;
use crate::NumberFormat;

/// A field code taken apart: `REF name \h` has the name `REF`, the argument `name` and the switch
/// `\h`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FieldCode {
    /// In capitals. `=` for a formula; its text is the first argument.
    pub name: String,
    pub arguments: Vec<String>,
    /// The letters of a switch in lower case, with the text behind it.
    pub switches: Vec<(String, Option<String>)>,
}

/// The switches that never have a text of their own, by the field: a word behind one is an
/// argument of the field.
fn is_flag(field: &str, switch: &str) -> bool {
    match field {
        "REF" | "PAGEREF" | "NOTEREF" => matches!(switch, "h" | "p" | "r" | "n" | "w" | "t" | "f"),
        "TOC" => matches!(switch, "h" | "u" | "w" | "x" | "z"),
        "HYPERLINK" => matches!(switch, "n" | "h" | "m"),
        "SEQ" => matches!(switch, "c" | "h" | "n"),
        "STYLEREF" => matches!(switch, "l" | "n" | "p" | "r" | "t" | "w"),
        "CITATION" => matches!(switch, "n" | "y" | "t"),
        "TA" => matches!(switch, "b" | "i"),
        "TOA" => matches!(switch, "h" | "p" | "f"),
        "INCLUDEPICTURE" => matches!(switch, "d" | "x" | "y"),
        "DATE" | "TIME" | "CREATEDATE" | "SAVEDATE" | "PRINTDATE" => {
            matches!(switch, "h" | "l" | "s" | "u")
        }
        _ => matches!(switch, "h" | "p"),
    }
}

enum Token {
    Word(String),
    Switch(String),
}

fn tokens(code: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut chars = code.chars().peekable();
    while let Some(&char) = chars.peek() {
        if char.is_whitespace() {
            chars.next();
        } else if matches!(char, '"' | '\u{201C}' | '\u{201D}') {
            chars.next();
            let mut text = String::new();
            while let Some(char) = chars.next() {
                match char {
                    '"' | '\u{201C}' | '\u{201D}' => break,
                    '\\' => text.extend(chars.next()),
                    char => text.push(char),
                }
            }
            tokens.push(Token::Word(text));
        } else if char == '\\' {
            chars.next();
            let mut text = String::new();
            // `\*`, `\#`, `\@` and `\!` are switches of one character.
            if let Some(mark) =
                chars.next_if(|char| !char.is_alphanumeric() && !char.is_whitespace())
            {
                text.push(mark);
            } else {
                while let Some(char) = chars.next_if(|char| char.is_alphanumeric()) {
                    text.push(char.to_ascii_lowercase());
                }
            }
            tokens.push(Token::Switch(text));
        } else {
            let mut text = String::new();
            while let Some(char) = chars.next_if(|char| !char.is_whitespace() && *char != '"') {
                text.push(char);
            }
            tokens.push(Token::Word(text));
        }
    }
    tokens
}

impl FieldCode {
    pub fn parse(code: &str) -> Self {
        let code = code.trim();
        if let Some(formula) = code.strip_prefix('=') {
            // The switches of a formula are the ones for the format of the number.
            let end = [" \\#", " \\*"]
                .iter()
                .filter_map(|mark| formula.find(mark))
                .min()
                .unwrap_or(formula.len());
            let mut field = Self::parse(&format!("X {}", &formula[end..]));
            field.name = "=".into();
            field.arguments.insert(0, formula[..end].trim().into());
            return field;
        }
        let mut field = Self::default();
        let mut tokens = tokens(code).into_iter().peekable();
        if let Some(Token::Word(name)) = tokens.next_if(|token| matches!(token, Token::Word(_))) {
            field.name = name.to_ascii_uppercase();
        }
        while let Some(token) = tokens.next() {
            match token {
                Token::Word(word) => field.arguments.push(word),
                Token::Switch(name) => {
                    let text = (!is_flag(&field.name, &name))
                        .then(|| tokens.next_if(|token| matches!(token, Token::Word(_))))
                        .flatten();
                    let text = text.map(|token| match token {
                        Token::Word(text) | Token::Switch(text) => text,
                    });
                    field.switches.push((name, text));
                }
            }
        }
        field
    }

    pub fn argument(&self, index: usize) -> Option<&str> {
        self.arguments.get(index).map(String::as_str)
    }

    pub fn has(&self, switch: &str) -> bool {
        self.switches.iter().any(|(name, _)| name == switch)
    }

    pub fn switch(&self, switch: &str) -> Option<&str> {
        self.switches
            .iter()
            .find(|(name, text)| name == switch && text.is_some())?
            .1
            .as_deref()
    }

    /// The format of `\*` for a number, where there is one.
    pub fn number_format(&self) -> Option<NumberFormat> {
        self.switches
            .iter()
            .filter(|(name, _)| name == "*")
            .find_map(|(_, text)| {
                let text = text.as_deref()?;
                let upper = text.starts_with(|char: char| char.is_ascii_uppercase());
                Some(match &*text.to_ascii_lowercase() {
                    "arabic" => NumberFormat::Decimal,
                    "roman" if upper => NumberFormat::UpperRoman,
                    "roman" => NumberFormat::LowerRoman,
                    "alphabetic" if upper => NumberFormat::UpperLetter,
                    "alphabetic" => NumberFormat::LowerLetter,
                    "ordinal" => NumberFormat::Ordinal,
                    "cardtext" => NumberFormat::CardinalText,
                    "ordtext" => NumberFormat::OrdinalText,
                    "hex" => NumberFormat::Hex,
                    "dollartext" => NumberFormat::DollarText,
                    "arabicdash" => NumberFormat::NumberInDash,
                    _ => return None,
                })
            })
    }

    /// A number as the field shows it: in the format it asks for, or in `usual`.
    pub fn number(&self, number: i32, usual: NumberFormat) -> String {
        if let Some(picture) = self.switch("#") {
            return number_picture(f64::from(number), picture);
        }
        let text = numbers::format(number, self.number_format().unwrap_or(usual), None, None);
        self.cased(text)
    }

    /// Text in the capitals that `\*` asks for.
    pub fn cased(&self, text: String) -> String {
        let mut text = text;
        for format in self
            .switches
            .iter()
            .filter(|(name, _)| name == "*")
            .filter_map(|(_, text)| text.as_deref())
        {
            text = match &*format.to_ascii_lowercase() {
                "upper" => text.to_uppercase(),
                "lower" => text.to_lowercase(),
                "firstcap" => capital(&text),
                "caps" => text.split_inclusive(' ').map(capital).collect(),
                _ => text,
            };
        }
        text
    }
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// A number in a picture such as `#,##0.00;(#,##0.00)`.
pub fn number_picture(number: f64, picture: &str) -> String {
    let mut parts = picture.split(';');
    let positive = parts.next().unwrap_or_default();
    let (negative, zero) = (parts.next(), parts.next());
    let (picture, value, sign) = match (number, negative, zero) {
        (0.0, _, Some(zero)) => (zero, number, false),
        (number, Some(negative), _) if number < 0.0 => (negative, -number, false),
        _ => (positive, number.abs(), number < 0.0),
    };
    let is_digit = |char: char| matches!(char, '0' | '#' | 'x');
    let point = picture
        .find('.')
        .filter(|at| picture[*at..].contains(is_digit));
    let whole_part = &picture[..point.unwrap_or(picture.len())];
    let decimals = point.map_or(0, |at| {
        picture[at..].chars().filter(|char| is_digit(*char)).count()
    });
    let rounded = format!("{value:.decimals$}");
    let (whole, fraction) = rounded.split_once('.').unwrap_or((&rounded, ""));
    let grouped = whole_part.contains(',');
    let least = whole_part.chars().filter(|char| *char == '0').count();
    let whole = if whole == "0" && least == 0 {
        ""
    } else {
        whole
    };
    let mut digits: Vec<char> = whole.chars().collect();
    while digits.len() < least {
        digits.insert(0, '0');
    }
    let mut number = String::new();
    for (index, digit) in digits.iter().enumerate() {
        if grouped && index > 0 && (digits.len() - index).is_multiple_of(3) {
            number.push(',');
        }
        number.push(*digit);
    }
    let mut text = String::new();
    let mut done = false;
    let mut quoted = false;
    let signed = whole_part.contains(['-', '+']);
    let mut places = fraction.chars();
    let mut behind = false;
    for (at, char) in picture.char_indices() {
        match char {
            '\'' => quoted = !quoted,
            char if quoted => text.push(char),
            '0' | '#' | 'x' | ',' if !behind => {
                if !std::mem::replace(&mut done, true) {
                    if sign && !signed {
                        text.push('-');
                    }
                    text.push_str(&number);
                }
            }
            '.' if Some(at) == point => {
                behind = true;
                text.push('.');
            }
            '0' | '#' | 'x' => text.extend(places.next()),
            '-' => text.push(if sign { '-' } else { ' ' }),
            '+' => text.push(if sign { '-' } else { '+' }),
            char => text.push(char),
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_have_arguments_and_switches() {
        let toc = FieldCode::parse(r#" TOC \o "1-3" \h \z \u "#);
        assert_eq!(
            (&*toc.name, toc.switch("o"), toc.has("h")),
            ("TOC", Some("1-3"), true)
        );
        let link = FieldCode::parse(r#"HYPERLINK "http://a b" \l "x""#);
        assert_eq!(
            (link.argument(0), link.switch("l")),
            (Some("http://a b"), Some("x"))
        );
        let reference = FieldCode::parse(r"ref _Ref1 \h name");
        assert_eq!(reference.arguments, ["_Ref1", "name"]);
        let formula = FieldCode::parse(r#"= SUM(ABOVE) * 2 \# "0.00""#);
        assert_eq!(
            (&*formula.name, formula.argument(0)),
            ("=", Some("SUM(ABOVE) * 2"))
        );
        assert_eq!(formula.switch("#"), Some("0.00"));
    }

    #[test]
    fn numbers_take_the_format_of_the_code() {
        let number = |code: &str| FieldCode::parse(code).number(14, NumberFormat::Decimal);
        assert_eq!(number("PAGE"), "14");
        assert_eq!(number(r"PAGE \* ROMAN"), "XIV");
        assert_eq!(number(r"PAGE \* roman \* MERGEFORMAT"), "xiv");
        assert_eq!(number(r"PAGE \* CardText \* FirstCap"), "Fourteen");
        assert_eq!(number(r#"PAGE \# "000""#), "014");
        assert_eq!(number_picture(1234.5, "#,##0.00"), "1,234.50");
        assert_eq!(
            number_picture(-1234.5, "$#,##0.00;($#,##0.00)"),
            "($1,234.50)"
        );
        assert_eq!(number_picture(-3.0, "0"), "-3");
        assert_eq!(number_picture(0.5, "#.##"), ".50");
    }
}

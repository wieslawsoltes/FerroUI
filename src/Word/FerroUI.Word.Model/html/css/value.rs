//! The values of CSS: lengths, strings and lists of words.

use std::borrow::Cow;

/// What relative lengths refer to, in points.
#[derive(Clone, Copy, Debug)]
pub(in crate::html) struct Units {
    /// The size of the text.
    pub em: f64,
    /// The size of the text of the page.
    pub root: f64,
    /// What a percentage is a part of.
    pub whole: f64,
}

/// The largest length in points: a few hundred metres fit into the numbers of the model.
const MAX: f64 = 1.0e6;

/// A length in points. A number without a unit is one of pixels, as in old pages.
pub(in crate::html) fn length(text: &str, units: Units) -> Option<f64> {
    let text = text.trim();
    let (value, unit) = number(text)
        .or_else(|| Some((calculated(text, units)?, "pt")))
        .filter(|(value, _)| value.is_finite())?;
    let value = match &*unit.to_ascii_lowercase() {
        "" | "px" => value * 0.75,
        "pt" => value,
        "pc" => value * 12.0,
        "in" => value * 72.0,
        "cm" => value * 72.0 / 2.54,
        "mm" => value * 7.2 / 2.54,
        "q" => value * 1.8 / 2.54,
        "em" => value * units.em,
        "rem" => value * units.root,
        "ex" | "ch" => value * units.em / 2.0,
        "lh" | "rlh" => value * units.em * 1.2,
        "%" => value * units.whole / 100.0,
        // A screen is as large as a page.
        "vw" | "vmin" | "svw" | "lvw" | "dvw" => value * 6.12,
        "vh" | "vmax" | "svh" | "lvh" | "dvh" => value * 7.92,
        _ => return None,
    };
    Some(value.clamp(-MAX, MAX))
}

/// A number and the unit behind it.
pub(in crate::html) fn number(text: &str) -> Option<(f64, &str)> {
    let bytes = text.as_bytes();
    let mut end = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    while bytes
        .get(end)
        .is_some_and(|byte| byte.is_ascii_digit() || *byte == b'.')
    {
        end += 1;
    }
    // An exponent, but not the unit `em`.
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
        let digits = bytes[end + 1 + sign..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
        if digits > 0 {
            end += 1 + sign + digits;
        }
    }
    let value = text[..end].parse().ok()?;
    let unit = text[end..].trim();
    (unit.len() <= 4).then_some((value, unit))
}

/// Whether a value is a number without a unit.
pub(in crate::html) fn plain_number(text: &str) -> Option<f64> {
    number(text.trim())
        .filter(|(value, unit)| unit.is_empty() && value.is_finite())
        .map(|(value, _)| value)
}

/// `calc()` and its kind.
fn calculated(text: &str, units: Units) -> Option<f64> {
    let open = text.find('(')?;
    if !matches!(
        &*text[..open].to_ascii_lowercase(),
        "calc" | "-webkit-calc" | "min" | "max" | "clamp"
    ) {
        return None;
    }
    let mut sum = Sum {
        text,
        at: 0,
        units,
        depth: 0,
    };
    let value = sum.factor()?;
    sum.rest().is_empty().then_some(value)
}

struct Sum<'t> {
    text: &'t str,
    at: usize,
    units: Units,
    depth: usize,
}

impl<'t> Sum<'t> {
    fn rest(&mut self) -> &'t str {
        let rest = &self.text[self.at..];
        let trimmed = rest.trim_start();
        self.at += rest.len() - trimmed.len();
        trimmed
    }

    fn sign(&mut self, signs: [char; 2]) -> Option<char> {
        let sign = self
            .rest()
            .chars()
            .next()
            .filter(|sign| signs.contains(sign))?;
        self.at += 1;
        Some(sign)
    }

    fn sum(&mut self) -> Option<f64> {
        let mut sum = self.product()?;
        while let Some(sign) = self.sign(['+', '-']) {
            let next = self.product()?;
            sum += if sign == '+' { next } else { -next };
        }
        Some(sum)
    }

    fn product(&mut self) -> Option<f64> {
        let mut product = self.factor()?;
        while let Some(sign) = self.sign(['*', '/']) {
            let next = self.factor()?;
            product = if sign == '*' {
                product * next
            } else {
                product / next
            };
        }
        Some(product)
    }

    /// A length in points, a number, or a sum in brackets.
    fn factor(&mut self) -> Option<f64> {
        let rest = self.rest();
        let end = rest
            .find(|char: char| {
                !(char.is_ascii_alphanumeric() || matches!(char, '.' | '%' | '-' | '+'))
            })
            .unwrap_or(rest.len());
        if !rest[end..].starts_with('(') {
            self.at += end;
            let word = &rest[..end];
            return match number(word)? {
                (value, "") => Some(value),
                _ => length(word, self.units),
            };
        }
        self.depth += 1;
        if self.depth > 16 {
            return None;
        }
        let name = rest[..end].to_ascii_lowercase();
        self.at += end + 1;
        let mut values = vec![self.sum()?];
        while self.rest().starts_with(',') {
            self.at += 1;
            values.push(self.sum()?);
        }
        if !self.rest().starts_with(')') {
            return None;
        }
        self.at += 1;
        self.depth -= 1;
        match (&*name, values.as_slice()) {
            ("" | "calc" | "-webkit-calc", [value]) => Some(*value),
            ("min", values) => values.iter().copied().reduce(f64::min),
            ("max", values) => values.iter().copied().reduce(f64::max),
            ("clamp", [low, value, high]) => Some(value.min(*high).max(*low)),
            _ => None,
        }
    }
}

/// The parts of a value between spaces; brackets and quotes keep theirs together.
pub(in crate::html) fn words(text: &str) -> impl Iterator<Item = &str> {
    split(text, |char| char.is_ascii_whitespace()).filter(|word| !word.is_empty())
}

/// The parts of a value between commas.
pub(in crate::html) fn items(text: &str) -> impl Iterator<Item = &str> {
    split(text, |char| char == ',').map(str::trim)
}

/// Splits where a character is that is not in brackets or quotes.
pub(in crate::html) fn split(
    text: &str,
    is_end: impl Fn(char) -> bool,
) -> impl Iterator<Item = &str> {
    let mut rest = Some(text);
    std::iter::from_fn(move || {
        let text = rest?;
        let mut depth = 0usize;
        let mut quote = None;
        let mut is_escaped = false;
        for (index, char) in text.char_indices() {
            if std::mem::take(&mut is_escaped) {
                continue;
            }
            match char {
                '\\' => is_escaped = true,
                '"' | '\'' if quote.is_none() => quote = Some(char),
                '"' | '\'' | '\n' if quote == Some(char) || quote.is_some() && char == '\n' => {
                    quote = None;
                }
                _ if quote.is_some() => {}
                '(' | '[' => depth += 1,
                ')' | ']' => depth = depth.saturating_sub(1),
                char if depth == 0 && is_end(char) => {
                    rest = Some(&text[index + char.len_utf8()..]);
                    return Some(&text[..index]);
                }
                _ => {}
            }
        }
        rest = None;
        Some(text)
    })
}

/// A string or a name without its quotes and with the characters that escapes stand for.
pub(in crate::html) fn unquoted(text: &str) -> Cow<'_, str> {
    let text = text.trim();
    let inner = ['"', '\'']
        .into_iter()
        .find_map(|quote| {
            let inner = text.strip_prefix(quote)?;
            Some(inner.strip_suffix(quote).unwrap_or(inner))
        })
        .unwrap_or(text);
    unescaped(inner)
}

pub(in crate::html) fn unescaped(text: &str) -> Cow<'_, str> {
    if !text.contains('\\') {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('\\') {
        out.push_str(&rest[..start]);
        rest = &rest[start + 1..];
        let digits = rest
            .bytes()
            .take(6)
            .take_while(u8::is_ascii_hexdigit)
            .count();
        if digits > 0 {
            let number = u32::from_str_radix(&rest[..digits], 16).unwrap_or(0);
            out.push(
                char::from_u32(number)
                    .filter(|char| *char != '\0')
                    .unwrap_or('\u{FFFD}'),
            );
            rest = &rest[digits..];
            rest = rest.strip_prefix([' ', '\n', '\t']).unwrap_or(rest);
        } else if let Some(char) = rest.chars().next() {
            if char != '\n' {
                out.push(char);
            }
            rest = &rest[char.len_utf8()..];
        }
    }
    out.push_str(rest);
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNITS: Units = Units {
        em: 10.0,
        root: 12.0,
        whole: 200.0,
    };

    #[test]
    fn lengths_have_their_units() {
        for (text, expected) in [
            ("16px", Some(12.0)),
            ("16", Some(12.0)),
            (".5in", Some(36.0)),
            ("2.54cm", Some(72.0)),
            ("1.5em", Some(15.0)),
            ("1e1pt", Some(10.0)),
            ("2REM", Some(24.0)),
            ("-25%", Some(-50.0)),
            ("calc(1em + 2 * (4px + 1pt))", Some(18.0)),
            ("max(1pt, 2pt, 50%)", Some(100.0)),
            ("clamp(1pt, 5em, 20pt)", Some(20.0)),
            ("auto", None),
            ("calc(1", None),
            ("", None),
            ("-", None),
            ("1e999pt", None),
        ] {
            let value = length(text, UNITS);
            let value = value.map(|value| (value * 1000.0).round() / 1000.0);
            assert_eq!(value, expected, "{text}");
        }
        assert_eq!(
            length(&format!("calc{}1", "(".repeat(100_000)), UNITS),
            None
        );
    }

    #[test]
    fn values_are_taken_apart() {
        let words: Vec<_> = words(r#"1px  solid rgb(1, 2, 3) "a b" 'c;'"#).collect();
        assert_eq!(words, ["1px", "solid", "rgb(1, 2, 3)", "\"a b\"", "'c;'"]);
        let items: Vec<_> = items("\"A, B\", c ,d").collect();
        assert_eq!(items, ["\"A, B\"", "c", "d"]);
        assert_eq!(unquoted(r#""\201C x\)""#), "“x)");
        assert_eq!(unquoted("'%1\\.'"), "%1.");
    }
}

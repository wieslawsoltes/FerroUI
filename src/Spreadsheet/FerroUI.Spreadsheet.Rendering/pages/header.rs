//! The texts above and below the cells of a page, with the codes that Excel has for them.

use crate::cache::Cache;
use crate::canvas::Canvas;
use crate::text::{Glyphs, Side, TextOptions};
use ferroui_spreadsheet_core::style::{Color, Font, FontPosition, Underline};
use ferroui_spreadsheet_core::worksheet::TextRun;
use ferroui_spreadsheet_core::StyleId;
use std::iter::Peekable;
use std::str::Chars;
use std::sync::Arc;

/// What the codes stand for on a page.
#[derive(Clone, Debug, Default)]
pub(super) struct Facts {
    pub page: i64,
    pub pages: i64,
    pub date: String,
    pub time: String,
    pub folder: String,
    pub file: String,
    pub sheet: String,
}

/// The left, the middle and the right text, each with the fonts of its parts.
pub(super) type Texts = [Vec<(String, Font)>; 3];

fn number(letters: &mut Peekable<Chars<'_>>) -> Option<u32> {
    let mut number = None;
    while let Some(digit) = letters.peek().and_then(|letter| letter.to_digit(10)) {
        number = Some(number.unwrap_or(0_u32).saturating_mul(10).saturating_add(digit));
        letters.next();
    }
    number
}

/// What is added to the number of a page: `&P+1`.
fn added(letters: &mut Peekable<Chars<'_>>) -> i64 {
    let mut ahead = letters.clone();
    let sign = match ahead.next() {
        Some('+') => 1,
        Some('-') => -1,
        _ => return 0,
    };
    let Some(number) = number(&mut ahead) else { return 0 };
    *letters = ahead;
    sign * i64::from(number)
}

/// `RRGGBB`, or a color of the theme with its tint: `01+020`.
fn color(letters: &mut Peekable<Chars<'_>>) -> Option<Color> {
    let code: String = letters.clone().take(6).collect();
    let color = match code.find(['+', '-']) {
        Some(2) => {
            let tint = code.get(2..)?.parse::<f64>().ok()? / 100.0;
            Color::Theme { index: code.get(..2)?.parse().ok()?, tint: tint.clamp(-1.0, 1.0).into() }
        }
        _ if code.len() == 6 => Color::rgb(u32::from_str_radix(&code, 16).ok()?),
        _ => return None,
    };
    letters.nth(5);
    Some(color)
}

/// Reads a header. `base` is the font of the texts that name none.
pub(super) fn parse(text: &str, base: &Font, facts: &Facts) -> Texts {
    let mut texts = Texts::default();
    // A text without a mark is in the middle.
    let (mut at, mut font) = (1, base.clone());
    let mut letters = text.chars().peekable();
    let mut add = |at: usize, font: &Font, text: &str| match texts[at].last_mut() {
        Some((known, last)) if last == font => known.push_str(text),
        _ if text.is_empty() => {}
        _ => texts[at].push((text.to_owned(), font.clone())),
    };
    while let Some(letter) = letters.next() {
        if letter != '&' {
            if letter != '\r' {
                add(at, &font, letter.encode_utf8(&mut [0; 4]));
            }
            continue;
        }
        if letters.peek().is_some_and(char::is_ascii_digit) {
            let size = number(&mut letters).unwrap_or(0);
            if (1..=409).contains(&size) {
                font.size = f64::from(size).into();
            }
            continue;
        }
        let Some(code) = letters.next() else { break };
        let turned = |line: Underline, now: Underline| if now == line { Underline::None } else { line };
        let moved = |position: FontPosition, now: FontPosition| if now == position { FontPosition::Baseline } else { position };
        match code.to_ascii_uppercase() {
            'L' | 'C' | 'R' => {
                at = "LCR".find(code.to_ascii_uppercase()).unwrap_or(1);
                font = base.clone();
            }
            'P' => {
                let page = facts.page + added(&mut letters);
                add(at, &font, &page.to_string());
            }
            'N' => {
                let pages = facts.pages + added(&mut letters);
                add(at, &font, &pages.to_string());
            }
            'D' => add(at, &font, &facts.date),
            'T' => add(at, &font, &facts.time),
            'Z' => add(at, &font, &facts.folder),
            'F' => add(at, &font, &facts.file),
            'A' => add(at, &font, &facts.sheet),
            'B' => font.bold = !font.bold,
            'I' => font.italic = !font.italic,
            'S' => font.strikethrough = !font.strikethrough,
            'U' => font.underline = turned(Underline::Single, font.underline),
            'E' => font.underline = turned(Underline::Double, font.underline),
            'X' => font.position = moved(FontPosition::Superscript, font.position),
            'Y' => font.position = moved(FontPosition::Subscript, font.position),
            'K' => font.color = color(&mut letters).unwrap_or(font.color),
            '"' => {
                let name: String = letters.by_ref().take_while(|letter| *letter != '"').collect();
                let (name, style) = name.split_once(',').unwrap_or((&name, ""));
                font.name = if name == "-" { base.name.clone() } else { name.into() };
                let has = |word: &str| style.split(' ').any(|known| known.eq_ignore_ascii_case(word));
                (font.bold, font.italic) = (has("Bold"), has("Italic"));
            }
            '&' => add(at, &font, "&"),
            _ => {}
        }
    }
    texts
}

/// Where a header or a footer is, in the units of the canvas.
#[derive(Clone, Copy)]
pub(super) struct Band {
    pub left: f64,
    pub width: f64,
    /// The upper edge of a header and the lower one of a footer.
    pub edge: f64,
    pub is_footer: bool,
}

pub(super) fn draw(cache: &Cache, texts: &Texts, band: Band, canvas: &mut dyn Canvas) {
    let (look, unit) = (cache.look(StyleId::default()), cache.unit());
    let mut glyphs = Glyphs::default();
    for (parts, side) in texts.iter().zip([Side::Left, Side::Center, Side::Right]) {
        let text: String = parts.iter().map(|(text, _)| &**text).collect();
        if text.is_empty() {
            continue;
        }
        let run = |(text, font): &(String, Font)| TextRun { length: text.len() as u32, font: Some(Arc::new(font.clone())) };
        let runs: Vec<TextRun> = parts.iter().map(run).collect();
        let options = TextOptions { runs: Some(&runs), width: Some(band.width.max(unit)), ..TextOptions::default() };
        let text = cache.text(&text, &look, cache.colors().ink, options);
        let top = if band.is_footer { band.edge / unit - f64::from(text.height()) } else { band.edge / unit };
        text.place(&mut glyphs, side, (band.left, band.width), top.round(), 0.0, unit);
    }
    glyphs.draw(cache, canvas);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(text: &str) -> [String; 3] {
        let facts = Facts { page: 3, pages: 12, sheet: "Data".into(), file: "a.xlsx".into(), ..Facts::default() };
        parse(text, &Font::default(), &facts).map(|parts| parts.iter().map(|(text, _)| &**text).collect())
    }

    #[test]
    fn codes_become_texts() {
        assert_eq!(shown("plain"), ["", "plain", ""]);
        assert_eq!(shown("&L&F&CPage &P of &N&R&A"), ["a.xlsx", "Page 3 of 12", "Data"]);
        assert_eq!(shown("&L&P+10 && &P-1 &P-x"), ["13 & 2 3-x", "", ""]);
        assert_eq!(shown("&C&\"Arial,Bold\"&14Big&\"-,Regular\"&10 small&"), ["", "Big small", ""]);
    }

    #[test]
    fn codes_change_the_font() {
        let [_, middle, _] = parse("&\"Arial,Bold Italic\"&14&KFF0000a&B&Ub&K01-025c&Xd", &Font::default(), &Facts::default());
        let (_, a) = &middle[0];
        assert_eq!((&*a.name, a.size.0, a.bold, a.italic, a.color), ("Arial", 14.0, true, true, Color::rgb(0xFF0000)));
        assert_eq!((middle[1].1.bold, middle[1].1.underline), (false, Underline::Single));
        assert_eq!(middle[2].1.color, Color::Theme { index: 1, tint: (-0.25).into() });
        assert_eq!((&*middle[3].0, middle[3].1.position), ("d", FontPosition::Superscript));
    }
}

//! Bullets and numbers in front of paragraphs.

use super::TextFont;
use crate::color::DrawingColor;
use crate::picture::Blip;
use crate::xml::{a, named_enum, ElementExt, Named};
use ferroui_openxml::{Element, SmallStr};

named_enum! {
    /// How the numbers of paragraphs look (`ST_TextAutonumberScheme`).
    pub enum AutoNumber {
        AlphaLowerParenBoth = "alphaLcParenBoth",
        AlphaUpperParenBoth = "alphaUcParenBoth",
        AlphaLowerParenRight = "alphaLcParenR",
        AlphaUpperParenRight = "alphaUcParenR",
        AlphaLowerPeriod = "alphaLcPeriod",
        AlphaUpperPeriod = "alphaUcPeriod",
        ArabicParenBoth = "arabicParenBoth",
        ArabicParenRight = "arabicParenR",
        ArabicPeriod = "arabicPeriod",
        ArabicPlain = "arabicPlain",
        RomanLowerParenBoth = "romanLcParenBoth",
        RomanUpperParenBoth = "romanUcParenBoth",
        RomanLowerParenRight = "romanLcParenR",
        RomanUpperParenRight = "romanUcParenR",
        RomanLowerPeriod = "romanLcPeriod",
        RomanUpperPeriod = "romanUcPeriod",
        CircleDoubleBytePlain = "circleNumDbPlain",
        CircleBlackPlain = "circleNumWdBlackPlain",
        CircleWhitePlain = "circleNumWdWhitePlain",
        ArabicDoubleBytePeriod = "arabicDbPeriod",
        ArabicDoubleBytePlain = "arabicDbPlain",
        ChineseSimplifiedPeriod = "ea1ChsPeriod",
        ChineseSimplifiedPlain = "ea1ChsPlain",
        ChineseTraditionalPeriod = "ea1ChtPeriod",
        ChineseTraditionalPlain = "ea1ChtPlain",
        JapaneseDoubleBytePeriod = "ea1JpnChsDbPeriod",
        JapaneseKoreanPlain = "ea1JpnKorPlain",
        JapaneseKoreanPeriod = "ea1JpnKorPeriod",
        Arabic1Minus = "arabic1Minus",
        Arabic2Minus = "arabic2Minus",
        Hebrew2Minus = "hebrew2Minus",
        ThaiAlphaPeriod = "thaiAlphaPeriod",
        ThaiAlphaParenRight = "thaiAlphaParenR",
        ThaiAlphaParenBoth = "thaiAlphaParenBoth",
        ThaiNumberPeriod = "thaiNumPeriod",
        ThaiNumberParenRight = "thaiNumParenR",
        ThaiNumberParenBoth = "thaiNumParenBoth",
        HindiAlphaPeriod = "hindiAlphaPeriod",
        HindiNumberPeriod = "hindiNumPeriod",
        HindiNumberParenRight = "hindiNumParenR",
        HindiAlpha1Period = "hindiAlpha1Period",
    }
}

fn letters(number: u32, first: char, count: u32) -> String {
    // After the last letter they are doubled: aa, bb.
    let index = (number.max(1) - 1) % count;
    let times = (number.max(1) - 1) / count + 1;
    let letter = char::from_u32(first as u32 + index).unwrap_or(first);
    std::iter::repeat_n(letter, times.min(30) as usize).collect()
}

fn from_list(number: u32, list: &str) -> String {
    let count = list.chars().count() as u32;
    let index = (number.max(1) - 1) % count;
    let times = (number.max(1) - 1) / count + 1;
    let letter = list.chars().nth(index as usize).unwrap_or('?');
    std::iter::repeat_n(letter, times.min(30) as usize).collect()
}

fn roman(mut number: u32) -> String {
    const VALUES: [(u32, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut text = String::new();
    for (value, digits) in VALUES {
        while number >= value {
            text.push_str(digits);
            number -= value;
        }
    }
    text
}

/// The decimal digits from a code point for zero.
fn digits(number: u32, zero: u32) -> String {
    number.to_string().bytes().filter_map(|digit| char::from_u32(zero + u32::from(digit - b'0'))).collect()
}

/// Numbers in Chinese characters, as they are counted up to 99,999.
fn chinese(number: u32, ten_thousand: char) -> String {
    const DIGITS: [char; 10] = ['〇', '一', '二', '三', '四', '五', '六', '七', '八', '九'];
    fn group(number: u32, text: &mut String) {
        let mut skipped = false;
        let mut is_first = text.is_empty();
        for (value, unit) in [(1000, '千'), (100, '百'), (10, '十'), (1, ' ')] {
            let digit = number / value % 10;
            if digit == 0 {
                skipped = true;
                continue;
            }
            if skipped && !is_first {
                text.push('〇');
            }
            // Ten is written without a one in front of it.
            if !(is_first && value == 10 && digit == 1) {
                text.push(DIGITS[digit as usize]);
            }
            if unit != ' ' {
                text.push(unit);
            }
            (skipped, is_first) = (false, false);
        }
    }
    if number == 0 {
        return DIGITS[0].into();
    }
    let mut text = String::new();
    if number >= 10_000 {
        group(number / 10_000 % 10_000, &mut text);
        text.push(ten_thousand);
    }
    group(number % 10_000, &mut text);
    text
}

/// A number in Hebrew letters.
fn hebrew(mut number: u32) -> String {
    const LETTERS: [(u32, char); 22] = [
        (400, 'ת'),
        (300, 'ש'),
        (200, 'ר'),
        (100, 'ק'),
        (90, 'צ'),
        (80, 'פ'),
        (70, 'ע'),
        (60, 'ס'),
        (50, 'נ'),
        (40, 'מ'),
        (30, 'ל'),
        (20, 'כ'),
        (10, 'י'),
        (9, 'ט'),
        (8, 'ח'),
        (7, 'ז'),
        (6, 'ו'),
        (5, 'ה'),
        (4, 'ד'),
        (3, 'ג'),
        (2, 'ב'),
        (1, 'א'),
    ];
    let mut text = String::new();
    while number > 0 {
        // 15 and 16 avoid the letters of the name of God.
        if number == 15 || number == 16 {
            text.push('ט');
            number -= 9;
            continue;
        }
        let Some((value, letter)) = LETTERS.iter().find(|(value, _)| *value <= number) else { break };
        text.push(*letter);
        number -= value;
    }
    text
}

impl AutoNumber {
    /// The text of a number, with its punctuation.
    pub fn format(self, number: u32) -> String {
        use AutoNumber as N;
        let name = self.name();
        let body = match self {
            N::AlphaLowerParenBoth | N::AlphaLowerParenRight | N::AlphaLowerPeriod => letters(number, 'a', 26),
            N::AlphaUpperParenBoth | N::AlphaUpperParenRight | N::AlphaUpperPeriod => letters(number, 'A', 26),
            N::ArabicParenBoth | N::ArabicParenRight | N::ArabicPeriod | N::ArabicPlain => number.to_string(),
            N::RomanLowerParenBoth | N::RomanLowerParenRight | N::RomanLowerPeriod => {
                roman(number).to_ascii_lowercase()
            }
            N::RomanUpperParenBoth | N::RomanUpperParenRight | N::RomanUpperPeriod => roman(number),
            N::CircleDoubleBytePlain | N::CircleWhitePlain => match number {
                1..=20 => char::from_u32(0x2460 + number - 1).into_iter().collect(),
                21..=35 => char::from_u32(0x3251 + number - 21).into_iter().collect(),
                36..=50 => char::from_u32(0x32B1 + number - 36).into_iter().collect(),
                _ => number.to_string(),
            },
            N::CircleBlackPlain => match number {
                1..=10 => char::from_u32(0x2776 + number - 1).into_iter().collect(),
                11..=20 => char::from_u32(0x24EB + number - 11).into_iter().collect(),
                _ => number.to_string(),
            },
            N::ArabicDoubleBytePeriod | N::ArabicDoubleBytePlain => digits(number, 0xFF10),
            N::ChineseSimplifiedPeriod | N::ChineseSimplifiedPlain | N::JapaneseDoubleBytePeriod => {
                chinese(number, '万')
            }
            N::ChineseTraditionalPeriod | N::ChineseTraditionalPlain => chinese(number, '萬'),
            N::JapaneseKoreanPlain | N::JapaneseKoreanPeriod => chinese(number, '万'),
            N::Arabic1Minus => from_list(number, "أبتثجحخدذرزسشصضطظعغفقكلمنهوي"),
            N::Arabic2Minus => from_list(number, "أبجدهوزحطيكلمنسعفصقرشتثخذضظغ"),
            N::Hebrew2Minus => hebrew(number),
            N::ThaiAlphaPeriod | N::ThaiAlphaParenRight | N::ThaiAlphaParenBoth => {
                from_list(number, "กขคงจฉชซฌญฎฏฐฑฒณดตถทธนบปผฝพฟภมยรลวศษสหฬอฮ")
            }
            N::ThaiNumberPeriod | N::ThaiNumberParenRight | N::ThaiNumberParenBoth => digits(number, 0x0E50),
            N::HindiAlphaPeriod => from_list(number, "अआइईउऊऋएऐओऔ"),
            N::HindiAlpha1Period => from_list(number, "कखगघङचछजझञटठडढणतथदधनपफबभमयरलवशषसह"),
            N::HindiNumberPeriod | N::HindiNumberParenRight => digits(number, 0x0966),
        };
        if name.ends_with("ParenBoth") {
            format!("({body})")
        } else if name.ends_with("ParenR") {
            format!("{body})")
        } else if self == N::JapaneseDoubleBytePeriod {
            format!("{body}．")
        } else if name.ends_with("Period") {
            format!("{body}.")
        } else if name.ends_with("Minus") {
            format!("{body}-")
        } else {
            body
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum BulletColor {
    /// The color of the text.
    Text,
    Own(DrawingColor),
}

#[derive(Clone, Debug, PartialEq)]
pub enum BulletSize {
    /// The size of the text.
    Text,
    /// In thousandths of a percent of the text.
    Percent(i32),
    /// In hundredths of a point.
    Points(i32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum BulletFont {
    /// The font of the text.
    Text,
    Own(TextFont),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Bullet {
    None,
    Auto { scheme: AutoNumber, start: Option<u32> },
    Character(SmallStr),
    Picture(Box<Blip>),
}

/// The elements of the four parts of a bullet.
pub(super) const COLORS: [&str; 2] = ["buClrTx", "buClr"];
pub(super) const SIZES: [&str; 3] = ["buSzTx", "buSzPct", "buSzPts"];
pub(super) const FONTS: [&str; 2] = ["buFontTx", "buFont"];
pub(super) const KINDS: [&str; 4] = ["buNone", "buAutoNum", "buChar", "buBlip"];

impl BulletColor {
    pub(super) fn read(element: &Element) -> Option<Self> {
        if element.local == "buClrTx" {
            return Some(BulletColor::Text);
        }
        DrawingColor::find(element).map(BulletColor::Own)
    }

    pub(super) fn write(&self) -> Element {
        match self {
            BulletColor::Text => a("buClrTx"),
            BulletColor::Own(color) => a("buClr").with_child(color.write()),
        }
    }
}

impl BulletSize {
    pub(super) fn read(element: &Element) -> Option<Self> {
        Some(match &*element.local {
            "buSzTx" => BulletSize::Text,
            "buSzPct" => BulletSize::Percent(element.percent("val")?),
            _ => BulletSize::Points(element.int("val")?),
        })
    }

    pub(super) fn write(&self) -> Element {
        match self {
            BulletSize::Text => a("buSzTx"),
            BulletSize::Percent(part) => a("buSzPct").with_attr("val", part.to_string()),
            BulletSize::Points(size) => a("buSzPts").with_attr("val", size.to_string()),
        }
    }
}

impl BulletFont {
    pub(super) fn read(element: &Element) -> Self {
        if element.local == "buFontTx" {
            BulletFont::Text
        } else {
            BulletFont::Own(TextFont::read(element))
        }
    }

    pub(super) fn write(&self) -> Element {
        match self {
            BulletFont::Text => a("buFontTx"),
            BulletFont::Own(font) => font.write("buFont"),
        }
    }
}

impl Bullet {
    pub(super) fn read(element: &Element) -> Option<Self> {
        Some(match &*element.local {
            "buNone" => Bullet::None,
            "buAutoNum" => Bullet::Auto {
                scheme: element.named("type")?,
                start: element.int("startAt").and_then(|start| u32::try_from(start).ok()),
            },
            "buChar" => Bullet::Character(SmallStr::new(element.attr("char")?)),
            _ => Bullet::Picture(Box::new(Blip::read(element.child_local("blip")?))),
        })
    }

    pub(super) fn write(&self) -> Element {
        match self {
            Bullet::None => a("buNone"),
            Bullet::Auto { scheme, start } => {
                let mut element = a("buAutoNum").with_attr("type", scheme.name());
                element.put("startAt", *start);
                element
            }
            Bullet::Character(character) => a("buChar").with_attr("char", character.clone()),
            Bullet::Picture(blip) => a("buBlip").with_child(blip.write()),
        }
    }
}

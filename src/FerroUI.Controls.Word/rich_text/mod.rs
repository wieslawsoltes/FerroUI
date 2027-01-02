//! Word documents as the rich text of the framework, and the other way round.
//!
//! `RichTextBlock` and `RichEditBox` show a `RichTextDocument`, which has paragraphs with text,
//! lists, links and controls. [`from_document`] gives what such a control can show of a document,
//! and [`to_document`] makes a document of rich text, for a file or to go on with it in the
//! [`WordEditor`](crate::WordEditor):
//!
//! ```ignore
//! box_.rich_document().restore(&rich_text::from_document(&document))?;
//! let document = rich_text::to_document(&box_.rich_document().snapshot());
//! ```

mod read;
mod write;

pub use read::to_document;
pub use write::from_document;

use ferroui_controls::documents::{MarkerStyle, MarkerType};
use ferroui_word_model::NumberFormat;

/// Device-independent pixels of a twip.
const PIXELS_PER_TWIP: f64 = 96.0 / 1440.0;
/// Device-independent pixels of a half-point.
const PIXELS_PER_HALF_POINT: f64 = 96.0 / 144.0;

/// The kinds of numbers that both sides have.
const NUMBERS: [(NumberFormat, MarkerType); 14] = [
    (NumberFormat::Bullet, MarkerType::Bullet),
    (NumberFormat::Decimal, MarkerType::Arabic),
    (
        NumberFormat::LowerLetter,
        MarkerType::LowercaseEnglishLetter,
    ),
    (
        NumberFormat::UpperLetter,
        MarkerType::UppercaseEnglishLetter,
    ),
    (NumberFormat::LowerRoman, MarkerType::LowercaseRoman),
    (NumberFormat::UpperRoman, MarkerType::UppercaseRoman),
    (
        NumberFormat::DecimalEnclosedCircle,
        MarkerType::CircledNumber,
    ),
    (NumberFormat::DecimalFullWidth, MarkerType::ArabicWide),
    (NumberFormat::ArabicAlpha, MarkerType::ArabicDictionary),
    (NumberFormat::ArabicAbjad, MarkerType::ArabicAbjad),
    (NumberFormat::Hebrew1, MarkerType::Hebrew),
    (NumberFormat::ThaiLetters, MarkerType::ThaiAlphabetic),
    (NumberFormat::ThaiNumbers, MarkerType::ThaiNumeric),
    (NumberFormat::HindiNumbers, MarkerType::DevanagariNumeric),
];

/// What is around a number.
const STYLES: [(MarkerStyle, &str, &str); 5] = [
    (MarkerStyle::Period, "", "."),
    (MarkerStyle::Parenthesis, "", ")"),
    (MarkerStyle::Parentheses, "(", ")"),
    (MarkerStyle::Minus, "", "-"),
    (MarkerStyle::Plain, "", ""),
];

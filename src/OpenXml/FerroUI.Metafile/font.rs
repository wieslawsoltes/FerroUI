//! Fonts, and what the parser asks of them.

use std::rc::Rc;

/// A font, without its size.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Font {
    pub family: Rc<str>,
    /// 400 is regular, 700 bold.
    pub weight: u16,
    pub italic: bool,
    /// The font has pictures with codes of its own, and no letters.
    pub is_symbol: bool,
}

/// The sizes of a font, in em.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontSize {
    /// The room above the baseline.
    pub ascent: f64,
    /// The room below it.
    pub descent: f64,
    /// The mean width of the characters.
    pub average: f64,
}

/// What text needs of the fonts while a file is read. Without it a file is read with
/// [`RoughFonts`].
pub trait FontMetrics {
    fn size(&self, font: &Font) -> FontSize;
    /// The width of each unit of a text, in em.
    fn widths(&self, font: &Font, text: &[u16]) -> Vec<f64>;
}

/// Sizes that are about right for most fonts: for a file that is read without a render backend.
#[derive(Clone, Copy, Debug, Default)]
pub struct RoughFonts;

impl FontMetrics for RoughFonts {
    fn size(&self, _font: &Font) -> FontSize {
        FontSize {
            ascent: 0.9,
            descent: 0.2,
            average: 0.45,
        }
    }

    fn widths(&self, _font: &Font, text: &[u16]) -> Vec<f64> {
        vec![0.5; text.len()]
    }
}

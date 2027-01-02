use crate::fonts::Face;
use ferroui_rendering_contracts::media::text_formatting::TextShaperOptions;
use ferroui_rendering_contracts::media::FontFeature;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;

/// Which of the fonts of a run a character takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FontSlot {
    /// U+0000 to U+007F.
    Ascii = 0,
    /// Other Latin, Greek, Cyrillic and symbols.
    HighAnsi = 1,
    EastAsia = 2,
    /// Scripts that need shaping, such as Arabic, Hebrew, Thai and the Indic scripts.
    Complex = 3,
}

/// A font of a run.
#[derive(Clone, Debug)]
pub struct FontSpec {
    pub family: Arc<str>,
    /// The em size in pixels.
    pub size: f32,
    /// 400 is regular, 700 bold.
    pub weight: u16,
    pub italic: bool,
}

impl PartialEq for FontSpec {
    fn eq(&self, other: &Self) -> bool {
        self.size.to_bits() == other.size.to_bits()
            && self.weight == other.weight
            && self.italic == other.italic
            && self.family == other.family
    }
}
impl Eq for FontSpec {}
impl Hash for FontSpec {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.family.hash(state);
        (self.size.to_bits(), self.weight, self.italic).hash(state);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Caps {
    #[default]
    None,
    All,
    /// Lower case letters become capitals of four fifths of the size.
    Small,
}

/// What decides the glyphs and the room of a run. What only decides how it is painted (colours,
/// underlines) is not here; the runs carry a number of the caller for that.
#[derive(Clone, Debug)]
pub struct RunStyle {
    /// The fonts, by [`FontSlot`].
    pub fonts: [FontSpec; 4],
    /// Characters that exist in both Latin and East Asian fonts take the East Asian one.
    pub east_asian_hint: bool,
    /// The whole run takes the font for complex scripts.
    pub complex: bool,
    /// The run reads from right to left: neutral characters in it do as well.
    pub right_to_left: bool,
    pub caps: Caps,
    /// Room added after each character.
    pub spacing: f32,
    /// The width of the characters, 1 for their own.
    pub scale: f32,
    /// How far the run is raised above the baseline.
    pub rise: f32,
    pub kerning: bool,
    /// Standard ligatures (`liga`, `clig`).
    pub ligatures: bool,
    /// Contextual alternates (`calt`).
    pub contextual: bool,
    pub features: Vec<FontFeature>,
    /// A language tag.
    pub language: Option<Arc<str>>,
}

impl RunStyle {
    /// A style with one font for all characters, with kerning and ligatures.
    pub fn new(family: &str, size: f32) -> Self {
        let font = FontSpec {
            family: family.into(),
            size,
            weight: 400,
            italic: false,
        };
        Self {
            fonts: [font.clone(), font.clone(), font.clone(), font],
            east_asian_hint: false,
            complex: false,
            right_to_left: false,
            caps: Caps::None,
            spacing: 0.0,
            scale: 1.0,
            rise: 0.0,
            kerning: true,
            ligatures: true,
            contextual: true,
            features: Vec::new(),
            language: None,
        }
    }

    fn key(&self) -> ([bool; 6], Caps, [u32; 3]) {
        (
            [
                self.east_asian_hint,
                self.complex,
                self.right_to_left,
                self.kerning,
                self.ligatures,
                self.contextual,
            ],
            self.caps,
            [
                self.spacing.to_bits(),
                self.scale.to_bits(),
                self.rise.to_bits(),
            ],
        )
    }
}

impl PartialEq for RunStyle {
    fn eq(&self, other: &Self) -> bool {
        self.key() == other.key()
            && self.fonts == other.fonts
            && self.language == other.language
            && self.features == other.features
    }
}
impl Eq for RunStyle {}
impl Hash for RunStyle {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key().hash(state);
        self.fonts.hash(state);
        self.language.hash(state);
        self.features.hash(state);
    }
}

/// A font of a style, found.
pub(crate) struct SlotFont {
    pub face: Rc<Face>,
    pub options: TextShaperOptions,
}

/// A [`RunStyle`] with its fonts, from [`TextContext::style`](crate::TextContext::style).
pub struct TextStyle {
    pub(crate) style: RunStyle,
    pub(crate) slots: [SlotFont; 4],
    /// The first slot with the same font as each slot, so that text does not fall apart where two
    /// slots have one font.
    pub(crate) same: [u8; 4],
    /// The features for scripts without shaping of their own.
    pub(crate) plain_features: Option<Rc<Vec<FontFeature>>>,
    pub(crate) complex_features: Option<Rc<Vec<FontFeature>>>,
    /// No feature is on: a character is its glyph.
    pub(crate) direct: bool,
}

impl TextStyle {
    pub fn style(&self) -> &RunStyle {
        &self.style
    }

    pub fn face(&self, slot: FontSlot) -> &Rc<Face> {
        &self.slots[slot as usize].face
    }

    pub fn size(&self, slot: FontSlot) -> f64 {
        f64::from(self.style.fonts[slot as usize].size)
    }

    /// The slot that text without a character, such as an empty paragraph, is measured with.
    pub fn base_slot(&self) -> FontSlot {
        if self.style.complex {
            FontSlot::Complex
        } else if self.style.east_asian_hint {
            FontSlot::EastAsia
        } else {
            FontSlot::Ascii
        }
    }
}

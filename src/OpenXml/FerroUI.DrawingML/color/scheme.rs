//! The twelve colors of a theme and the names a document uses for them.

use super::Rgba;

/// A color of a color scheme (`a:clrScheme`), in the order of the schema.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum SchemeSlot {
    Dark1,
    Light1,
    Dark2,
    Light2,
    Accent1,
    Accent2,
    Accent3,
    Accent4,
    Accent5,
    Accent6,
    Hyperlink,
    FollowedHyperlink,
}

impl SchemeSlot {
    pub const ALL: [SchemeSlot; 12] = [
        SchemeSlot::Dark1,
        SchemeSlot::Light1,
        SchemeSlot::Dark2,
        SchemeSlot::Light2,
        SchemeSlot::Accent1,
        SchemeSlot::Accent2,
        SchemeSlot::Accent3,
        SchemeSlot::Accent4,
        SchemeSlot::Accent5,
        SchemeSlot::Accent6,
        SchemeSlot::Hyperlink,
        SchemeSlot::FollowedHyperlink,
    ];

    /// The name of the color in a theme and in a color map.
    pub fn name(self) -> &'static str {
        [
            "dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink",
            "folHlink",
        ][self as usize]
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|slot| slot.name() == name)
    }
}

/// The colors of a theme.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorScheme {
    pub name: String,
    colors: [Rgba; 12],
}

impl ColorScheme {
    pub fn new(name: impl Into<String>, colors: [Rgba; 12]) -> Self {
        Self { name: name.into(), colors }
    }

    pub fn color(&self, slot: SchemeSlot) -> Rgba {
        self.colors[slot as usize]
    }

    pub fn set_color(&mut self, slot: SchemeSlot, color: Rgba) {
        self.colors[slot as usize] = color;
    }
}

impl Default for ColorScheme {
    /// The colors of the Office theme of 2013 to 2022, which most files without a theme assume.
    fn default() -> Self {
        let colors = [
            0x00_0000, 0xFF_FFFF, 0x44_546A, 0xE7_E6E6, 0x44_72C4, 0xED_7D31, 0xA5_A5A5, 0xFF_C000, 0x5B_9BD5,
            0x70_AD47, 0x05_63C1, 0x95_4F72,
        ];
        Self::new("Office", colors.map(Rgba::from_rgb))
    }
}

/// A name of `a:schemeClr` (`ST_SchemeColorVal`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SchemeColor {
    /// `bg1`, which a color map gives a color of the scheme.
    Background1,
    Text1,
    Background2,
    Text2,
    /// A color of the scheme itself. The accents and the hyperlinks go through the map too.
    Slot(SchemeSlot),
    /// `phClr`: the color a shape gives to a style of the theme.
    Placeholder,
}

impl SchemeColor {
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "bg1" => SchemeColor::Background1,
            "tx1" => SchemeColor::Text1,
            "bg2" => SchemeColor::Background2,
            "tx2" => SchemeColor::Text2,
            "phClr" => SchemeColor::Placeholder,
            _ => SchemeColor::Slot(SchemeSlot::from_name(name)?),
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            SchemeColor::Background1 => "bg1",
            SchemeColor::Text1 => "tx1",
            SchemeColor::Background2 => "bg2",
            SchemeColor::Text2 => "tx2",
            SchemeColor::Placeholder => "phClr",
            SchemeColor::Slot(slot) => slot.name(),
        }
    }
}

/// The colors of the scheme that the names of a slide, a sheet or a page stand for (`p:clrMap`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColorMap {
    pub background1: SchemeSlot,
    pub text1: SchemeSlot,
    pub background2: SchemeSlot,
    pub text2: SchemeSlot,
    /// Accent 1 to 6, then the hyperlink and the followed hyperlink.
    pub others: [SchemeSlot; 8],
}

impl Default for ColorMap {
    /// Dark text on a light background.
    fn default() -> Self {
        Self {
            background1: SchemeSlot::Light1,
            text1: SchemeSlot::Dark1,
            background2: SchemeSlot::Light2,
            text2: SchemeSlot::Dark2,
            others: std::array::from_fn(|index| SchemeSlot::ALL[4 + index]),
        }
    }
}

impl ColorMap {
    /// The color of the scheme for a name; `None` for the placeholder color, which has none.
    pub fn slot(&self, color: SchemeColor) -> Option<SchemeSlot> {
        Some(match color {
            SchemeColor::Background1 => self.background1,
            SchemeColor::Text1 => self.text1,
            SchemeColor::Background2 => self.background2,
            SchemeColor::Text2 => self.text2,
            // `dk1` and its like name the scheme directly.
            SchemeColor::Slot(slot) if (slot as usize) < 4 => slot,
            SchemeColor::Slot(slot) => self.others[slot as usize - 4],
            SchemeColor::Placeholder => return None,
        })
    }
}

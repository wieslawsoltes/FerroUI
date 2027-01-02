//! How cells look: fonts, fills, borders, alignment and number formats, each combination kept once.

use crate::number_format::NumberFormat;
use crate::store::StyleId;
use rustc_hash::FxHashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// A number that is compared and hashed by its bits, so that it can be a part of a style.
#[derive(Clone, Copy, Debug, Default)]
pub struct Exact(pub f64);

impl PartialEq for Exact {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_bits() == other.0.to_bits()
    }
}

impl Eq for Exact {}

impl Hash for Exact {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.to_bits().hash(state);
    }
}

impl From<f64> for Exact {
    fn from(number: f64) -> Self {
        Self(number)
    }
}

/// A color as a file states it. [`Palette::resolve`] turns it into the color that is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Color {
    /// The color of the window: text is black and the background is white.
    #[default]
    Automatic,
    /// `0xAARRGGBB`.
    Argb(u32),
    /// A color of the theme, from 0 (light 1) to 11 (followed hyperlink), lighter or darker by the tint.
    Theme { index: u8, tint: Exact },
    /// A color of the palette of 56 colors that Excel 2003 had.
    Indexed { index: u8, tint: Exact },
}

impl Color {
    pub const BLACK: Self = Self::Argb(0xFF00_0000);
    pub const WHITE: Self = Self::Argb(0xFFFF_FFFF);

    pub const fn rgb(rgb: u32) -> Self {
        Self::Argb(0xFF00_0000 | rgb)
    }

    pub const fn theme(index: u8, tint: f64) -> Self {
        Self::Theme { index, tint: Exact(tint) }
    }
}

/// The palette of Excel 2003, from index 8 on; 0 to 7 repeat its first eight colors.
pub const INDEXED_COLORS: [u32; 56] = [
    0x000000, 0xFFFFFF, 0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0xFF00FF, 0x00FFFF, 0x800000, 0x008000, 0x000080, 0x808000,
    0x800080, 0x008080, 0xC0C0C0, 0x808080, 0x9999FF, 0x993366, 0xFFFFCC, 0xCCFFFF, 0x660066, 0xFF8080, 0x0066CC, 0xCCCCFF,
    0x000080, 0xFF00FF, 0xFFFF00, 0x00FFFF, 0x800080, 0x800000, 0x008080, 0x0000FF, 0x00CCFF, 0xCCFFFF, 0xCCFFCC, 0xFFFF99,
    0x99CCFF, 0xFF99CC, 0xCC99FF, 0xFFCC99, 0x3366FF, 0x33CCCC, 0x99CC00, 0xFFCC00, 0xFF9900, 0xFF6600, 0x666699, 0x969696,
    0x003366, 0x339966, 0x003300, 0x333300, 0x993300, 0x993366, 0x333399, 0x333333,
];

/// The colors the theme and the palette of a workbook give to [`Color`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Palette {
    /// Light 1, dark 1, light 2, dark 2, six accents, hyperlink and followed hyperlink, as `0xRRGGBB`.
    /// This is the order of the indexes in cells; a theme part has dark 1 before light 1.
    pub theme: [u32; 12],
    /// From index 8 on, as [`INDEXED_COLORS`].
    pub indexed: Vec<u32>,
}

impl Default for Palette {
    /// The Office theme of 2013 to 2022.
    fn default() -> Self {
        Self {
            theme: [
                0xFFFFFF, 0x000000, 0xE7E6E6, 0x44546A, 0x4472C4, 0xED7D31, 0xA5A5A5, 0xFFC000, 0x5B9BD5, 0x70AD47, 0x0563C1,
                0x954F72,
            ],
            indexed: INDEXED_COLORS.to_vec(),
        }
    }
}

impl Palette {
    /// The color as `0xAARRGGBB`; `None` for the automatic one.
    pub fn resolve(&self, color: Color) -> Option<u32> {
        let (rgb, tint) = match color {
            Color::Automatic => return None,
            // Excel does not use the alpha value of a cell color.
            Color::Argb(argb) => (argb, 0.0),
            Color::Theme { index, tint } => (*self.theme.get(usize::from(index))?, tint.0),
            Color::Indexed { index, tint } => {
                let index = usize::from(index);
                (*self.indexed.get(if index < 8 { index } else { index - 8 })?, tint.0)
            }
        };
        Some(0xFF00_0000 | tinted(rgb & 0xFF_FFFF, tint))
    }
}

/// A color that is lighter (`tint` above 0) or darker, by changing its luminance.
fn tinted(rgb: u32, tint: f64) -> u32 {
    if tint == 0.0 || !tint.is_finite() {
        return rgb;
    }
    let [_, red, green, blue] = rgb.to_be_bytes().map(|byte| f64::from(byte) / 255.0);
    let (high, low) = (red.max(green).max(blue), red.min(green).min(blue));
    let (sum, range) = (high + low, high - low);
    let luminance = sum / 2.0;
    let saturation = if range == 0.0 { 0.0 } else { range / if luminance <= 0.5 { sum } else { 2.0 - sum } };
    let hue = if range == 0.0 {
        0.0
    } else if high == red {
        ((green - blue) / range).rem_euclid(6.0)
    } else if high == green {
        (blue - red) / range + 2.0
    } else {
        (red - green) / range + 4.0
    };
    let tint = tint.clamp(-1.0, 1.0);
    let luminance = if tint < 0.0 { luminance * (1.0 + tint) } else { luminance * (1.0 - tint) + tint };
    let chroma = (1.0 - (2.0 * luminance - 1.0).abs()) * saturation;
    let channel = |offset: f64| {
        let position = (hue + offset).rem_euclid(6.0);
        let share = (2.0 - (position - 2.0).abs().min(2.0)).min(1.0);
        ((luminance - chroma / 2.0 + chroma * share) * 255.0).round() as u32
    };
    channel(2.0) << 16 | channel(0.0) << 8 | channel(4.0)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Underline {
    #[default]
    None,
    Single,
    Double,
    SingleAccounting,
    DoubleAccounting,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FontPosition {
    #[default]
    Baseline,
    Superscript,
    Subscript,
}

/// Whether the name of a font follows the theme.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FontScheme {
    #[default]
    None,
    Major,
    Minor,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Font {
    pub name: Arc<str>,
    /// In points.
    pub size: Exact,
    pub color: Color,
    pub bold: bool,
    pub italic: bool,
    pub strikethrough: bool,
    pub outline: bool,
    pub shadow: bool,
    pub underline: Underline,
    pub position: FontPosition,
    pub scheme: FontScheme,
    /// The family and the character set as a file states them; 0 where it says nothing.
    pub family: u8,
    pub charset: u8,
}

impl Default for Font {
    fn default() -> Self {
        Self {
            name: "Calibri".into(),
            size: Exact(11.0),
            color: Color::theme(1, 0.0),
            bold: false,
            italic: false,
            strikethrough: false,
            outline: false,
            shadow: false,
            underline: Underline::None,
            position: FontPosition::Baseline,
            scheme: FontScheme::Minor,
            family: 2,
            charset: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PatternType {
    #[default]
    None,
    Solid,
    Gray125,
    Gray0625,
    LightGray,
    MediumGray,
    DarkGray,
    DarkHorizontal,
    DarkVertical,
    DarkDown,
    DarkUp,
    DarkGrid,
    DarkTrellis,
    LightHorizontal,
    LightVertical,
    LightDown,
    LightUp,
    LightGrid,
    LightTrellis,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GradientFill {
    /// Degrees from the left edge, clockwise, of a linear gradient.
    pub angle: Exact,
    /// The inner rectangle of a gradient from the edges to a rectangle (left, top, right, bottom,
    /// from 0 to 1); `None` for a linear one.
    pub path: Option<[Exact; 4]>,
    /// Positions from 0 to 1 and their colors.
    pub stops: Vec<(Exact, Color)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Fill {
    /// In a solid fill the foreground is the color of the cell.
    Pattern {
        pattern: PatternType,
        foreground: Color,
        background: Color,
    },
    Gradient(Arc<GradientFill>),
}

impl Default for Fill {
    fn default() -> Self {
        Self::Pattern { pattern: PatternType::None, foreground: Color::Automatic, background: Color::Automatic }
    }
}

impl Fill {
    pub const fn solid(color: Color) -> Self {
        Self::Pattern { pattern: PatternType::Solid, foreground: color, background: Color::Automatic }
    }

    pub const fn is_none(&self) -> bool {
        matches!(self, Self::Pattern { pattern: PatternType::None, .. })
    }
}

/// In the order of their weight: where two cells have different borders on one edge, the heavier is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BorderStyle {
    #[default]
    None,
    Hair,
    Dotted,
    DashDotDot,
    DashDot,
    Dashed,
    Thin,
    MediumDashDotDot,
    SlantDashDot,
    MediumDashDot,
    MediumDashed,
    Medium,
    Thick,
    Double,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Border {
    pub style: BorderStyle,
    pub color: Color,
}

impl Border {
    pub const fn new(style: BorderStyle, color: Color) -> Self {
        Self { style, color }
    }

    pub const fn is_none(&self) -> bool {
        matches!(self.style, BorderStyle::None)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Borders {
    pub left: Border,
    pub right: Border,
    pub top: Border,
    pub bottom: Border,
    pub diagonal: Border,
    /// From the lower left to the upper right corner.
    pub diagonal_up: bool,
    pub diagonal_down: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum HorizontalAlignment {
    /// Text to the left, numbers to the right, errors and logical values in the middle.
    #[default]
    General,
    Left,
    Center,
    Right,
    Fill,
    Justify,
    CenterAcrossSelection,
    Distributed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum VerticalAlignment {
    Top,
    Center,
    #[default]
    Bottom,
    Justify,
    Distributed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ReadingOrder {
    #[default]
    Context,
    LeftToRight,
    RightToLeft,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Alignment {
    pub horizontal: HorizontalAlignment,
    pub vertical: VerticalAlignment,
    pub wrap: bool,
    pub shrink_to_fit: bool,
    pub justify_last_line: bool,
    /// In steps of three characters.
    pub indent: u8,
    /// Degrees counterclockwise from -90 to 90.
    pub rotation: i8,
    /// The letters stand upright, one below the other.
    pub is_stacked: bool,
    pub reading_order: ReadingOrder,
}

/// What a protected worksheet forbids in a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Protection {
    pub locked: bool,
    pub hidden: bool,
}

impl Default for Protection {
    fn default() -> Self {
        Self { locked: true, hidden: false }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CellStyle {
    pub font: Font,
    pub fill: Fill,
    pub borders: Borders,
    pub alignment: Alignment,
    pub protection: Protection,
    /// The code of the number format, such as `#,##0.00`.
    pub number_format: Arc<str>,
    /// The index of the named style it comes from, in [`StyleTable::named`].
    pub named: u32,
    /// The text began with an apostrophe: it is text, whatever it looks like.
    pub quote_prefix: bool,
    /// The cell shows the button of a field of a pivot table.
    pub pivot_button: bool,
}

impl Default for CellStyle {
    fn default() -> Self {
        Self {
            font: Font::default(),
            fill: Fill::default(),
            borders: Borders::default(),
            alignment: Alignment::default(),
            protection: Protection::default(),
            number_format: "General".into(),
            named: 0,
            quote_prefix: false,
            pivot_button: false,
        }
    }
}

impl CellStyle {
    /// The style with a change beneath it, such as that of a table: what the style says itself stays.
    pub fn over(&self, change: &StyleChange) -> Self {
        let mut new = self.clone();
        let default = Self::default();
        if self.fill.is_none() {
            if let Some(fill) = &change.fill {
                new.fill = fill.clone();
            }
        }
        if self.font.color == default.font.color || self.font.color == Color::Automatic {
            new.font.color = change.font_color.unwrap_or(self.font.color);
        }
        new.font.bold |= change.bold == Some(true);
        new.font.italic |= change.italic == Some(true);
        let borders = &mut new.borders;
        for (own, other) in [
            (&mut borders.left, change.left),
            (&mut borders.right, change.right),
            (&mut borders.top, change.top),
            (&mut borders.bottom, change.bottom),
        ] {
            if own.is_none() {
                *own = other.unwrap_or_default();
            }
        }
        new
    }
}

/// The parts of a style that a named style sets. The others stay when it is applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StyleParts {
    pub number_format: bool,
    pub font: bool,
    pub fill: bool,
    pub borders: bool,
    pub alignment: bool,
    pub protection: bool,
}

impl Default for StyleParts {
    fn default() -> Self {
        Self { number_format: true, font: true, fill: true, borders: true, alignment: true, protection: true }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedStyle {
    pub name: Arc<str>,
    pub style: CellStyle,
    pub parts: StyleParts,
    /// The number of a style Excel knows, such as 0 for Normal.
    pub built_in: Option<u32>,
    pub is_hidden: bool,
}

/// A change of some parts of a style: what conditional formats and the parts of table styles have,
/// and what a command such as Bold does to the cells of a selection.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct StyleChange {
    pub font_name: Option<Arc<str>>,
    pub font_size: Option<Exact>,
    pub font_color: Option<Color>,
    pub font_scheme: Option<FontScheme>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub strikethrough: Option<bool>,
    pub underline: Option<Underline>,
    pub position: Option<FontPosition>,
    pub fill: Option<Fill>,
    pub left: Option<Border>,
    pub right: Option<Border>,
    pub top: Option<Border>,
    pub bottom: Option<Border>,
    /// The line, and whether it goes up and down.
    pub diagonal: Option<(Border, bool, bool)>,
    /// The borders between the cells of a range, used where a change belongs to a range.
    pub inner_horizontal: Option<Border>,
    pub inner_vertical: Option<Border>,
    pub horizontal: Option<HorizontalAlignment>,
    pub vertical: Option<VerticalAlignment>,
    pub wrap: Option<bool>,
    pub shrink_to_fit: Option<bool>,
    pub indent: Option<u8>,
    pub rotation: Option<i8>,
    pub is_stacked: Option<bool>,
    pub reading_order: Option<ReadingOrder>,
    pub number_format: Option<Arc<str>>,
    pub locked: Option<bool>,
    pub formula_hidden: Option<bool>,
}

fn set<T: Clone>(target: &mut T, value: &Option<T>) {
    if let Some(value) = value {
        target.clone_from(value);
    }
}

impl StyleChange {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The change that gives a cell the look of `style`.
    pub fn all_of(style: &CellStyle) -> Self {
        let (font, borders, alignment) = (&style.font, &style.borders, &style.alignment);
        Self {
            font_name: Some(font.name.clone()),
            font_size: Some(font.size),
            font_color: Some(font.color),
            font_scheme: Some(font.scheme),
            bold: Some(font.bold),
            italic: Some(font.italic),
            strikethrough: Some(font.strikethrough),
            underline: Some(font.underline),
            position: Some(font.position),
            fill: Some(style.fill.clone()),
            left: Some(borders.left),
            right: Some(borders.right),
            top: Some(borders.top),
            bottom: Some(borders.bottom),
            diagonal: Some((borders.diagonal, borders.diagonal_up, borders.diagonal_down)),
            inner_horizontal: None,
            inner_vertical: None,
            horizontal: Some(alignment.horizontal),
            vertical: Some(alignment.vertical),
            wrap: Some(alignment.wrap),
            shrink_to_fit: Some(alignment.shrink_to_fit),
            indent: Some(alignment.indent),
            rotation: Some(alignment.rotation),
            is_stacked: Some(alignment.is_stacked),
            reading_order: Some(alignment.reading_order),
            number_format: Some(style.number_format.clone()),
            locked: Some(style.protection.locked),
            formula_hidden: Some(style.protection.hidden),
        }
    }

    /// Whether a style has all that the change would give it.
    pub fn is_in(&self, style: &CellStyle) -> bool {
        let mut changed = style.clone();
        self.apply(&mut changed);
        // A name of a font is the same whether the font was picked or comes from the theme.
        if self.font_scheme.is_none() {
            changed.font.scheme = style.font.scheme;
        }
        changed == *style
    }

    pub fn apply(&self, style: &mut CellStyle) {
        let font = &mut style.font;
        if self.font_name.is_some() {
            // A font that was picked by its name does not follow the theme any more.
            font.scheme = FontScheme::None;
        }
        set(&mut font.name, &self.font_name);
        set(&mut font.scheme, &self.font_scheme);
        set(&mut font.size, &self.font_size);
        set(&mut font.color, &self.font_color);
        set(&mut font.bold, &self.bold);
        set(&mut font.italic, &self.italic);
        set(&mut font.strikethrough, &self.strikethrough);
        set(&mut font.underline, &self.underline);
        set(&mut font.position, &self.position);
        set(&mut style.fill, &self.fill);
        let borders = &mut style.borders;
        set(&mut borders.left, &self.left);
        set(&mut borders.right, &self.right);
        set(&mut borders.top, &self.top);
        set(&mut borders.bottom, &self.bottom);
        if let Some((line, up, down)) = self.diagonal {
            borders.diagonal = line;
            borders.diagonal_up = up;
            borders.diagonal_down = down;
        }
        let alignment = &mut style.alignment;
        set(&mut alignment.horizontal, &self.horizontal);
        set(&mut alignment.vertical, &self.vertical);
        set(&mut alignment.wrap, &self.wrap);
        set(&mut alignment.shrink_to_fit, &self.shrink_to_fit);
        set(&mut alignment.indent, &self.indent);
        set(&mut alignment.rotation, &self.rotation);
        set(&mut alignment.is_stacked, &self.is_stacked);
        set(&mut alignment.reading_order, &self.reading_order);
        set(&mut style.number_format, &self.number_format);
        set(&mut style.protection.locked, &self.locked);
        set(&mut style.protection.hidden, &self.formula_hidden);
    }

    /// This change, and where it says nothing, `other`.
    pub fn or(mut self, other: &Self) -> Self {
        macro_rules! fill_in {
            ($($field:ident),*) => { $(if self.$field.is_none() { self.$field.clone_from(&other.$field); })* };
        }
        fill_in!(
            font_name,
            font_size,
            font_color,
            font_scheme,
            bold,
            italic,
            strikethrough,
            underline,
            position,
            fill,
            left,
            right,
            top,
            bottom,
            diagonal,
            inner_horizontal,
            inner_vertical,
            horizontal,
            vertical,
            wrap,
            shrink_to_fit,
            indent,
            rotation,
            is_stacked,
            reading_order,
            number_format,
            locked,
            formula_hidden
        );
        self
    }
}

/// The styles of a workbook. Cells refer to them with a [`StyleId`].
#[derive(Clone, Debug)]
pub struct StyleTable {
    styles: Vec<Arc<CellStyle>>,
    ids: FxHashMap<Arc<CellStyle>, StyleId>,
    formats: FxHashMap<Arc<str>, Arc<NumberFormat>>,
    /// The format of each style.
    format_of: Vec<Arc<NumberFormat>>,
    /// The named styles; the first is Normal.
    pub named: Vec<NamedStyle>,
}

impl Default for StyleTable {
    fn default() -> Self {
        Self::new(CellStyle::default())
    }
}

impl StyleTable {
    /// A table in which cells without a style look like `normal`.
    pub fn new(normal: CellStyle) -> Self {
        let mut table = Self {
            styles: Vec::new(),
            ids: FxHashMap::default(),
            formats: FxHashMap::default(),
            format_of: Vec::new(),
            named: vec![NamedStyle {
                name: "Normal".into(),
                style: normal.clone(),
                parts: StyleParts::default(),
                built_in: Some(0),
                is_hidden: false,
            }],
        };
        table.add(normal);
        table
    }

    /// The number of a style, which is added if no cell had it yet.
    pub fn add(&mut self, style: CellStyle) -> StyleId {
        if let Some(&id) = self.ids.get(&style) {
            return id;
        }
        let id = self.push(style);
        self.ids.insert(self.styles[id.0 as usize].clone(), id);
        id
    }

    /// Adds a style under the next number even if an equal one exists. Reading a file needs it,
    /// whose cells refer to styles by their position.
    pub fn push(&mut self, style: CellStyle) -> StyleId {
        let id = StyleId(self.styles.len() as u32);
        let format = self.format_for(&style.number_format);
        self.format_of.push(format);
        let style = Arc::new(style);
        self.ids.entry(style.clone()).or_insert(id);
        self.styles.push(style);
        id
    }

    fn format_for(&mut self, code: &Arc<str>) -> Arc<NumberFormat> {
        self.formats.entry(code.clone()).or_insert_with(|| Arc::new(NumberFormat::parse(code))).clone()
    }

    /// The style; the default one for an unknown number.
    pub fn get(&self, id: StyleId) -> &Arc<CellStyle> {
        self.styles.get(id.0 as usize).unwrap_or(&self.styles[0])
    }

    pub fn number_format(&self, id: StyleId) -> &Arc<NumberFormat> {
        self.format_of.get(id.0 as usize).unwrap_or(&self.format_of[0])
    }

    /// The style `id` with a change.
    pub fn changed(&mut self, id: StyleId, change: &StyleChange) -> StyleId {
        let mut style = CellStyle::clone(self.get(id));
        change.apply(&mut style);
        self.add(style)
    }

    /// The style `id` after the named style `index` was applied to it.
    pub fn with_named(&mut self, id: StyleId, index: u32) -> StyleId {
        let Some(named) = self.named.get(index as usize) else { return id };
        let mut style = CellStyle::clone(self.get(id));
        let (parts, source) = (named.parts, named.style.clone());
        if parts.number_format {
            style.number_format = source.number_format;
        }
        if parts.font {
            style.font = source.font;
        }
        if parts.fill {
            style.fill = source.fill;
        }
        if parts.borders {
            style.borders = source.borders;
        }
        if parts.alignment {
            style.alignment = source.alignment;
        }
        if parts.protection {
            style.protection = source.protection;
        }
        style.named = index;
        self.add(style)
    }

    /// Whether a format is the same in both tables, which are states of one workbook.
    pub fn is_same(&self, other: &Self, id: StyleId) -> bool {
        match (self.styles.get(id.0 as usize), other.styles.get(id.0 as usize)) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
            _ => false,
        }
    }

    /// Whether the other table, a later state of this one, has all its formats and maybe more.
    pub fn is_extended_by(&self, other: &Self) -> bool {
        self.styles.len() <= other.styles.len() && self.styles.iter().zip(&other.styles).all(|(a, b)| Arc::ptr_eq(a, b) || a == b)
    }

    pub fn len(&self) -> usize {
        self.styles.len()
    }

    /// Never: there is always the default style.
    pub fn is_empty(&self) -> bool {
        self.styles.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Arc<CellStyle>> {
        self.styles.iter()
    }

    /// Changes the styles themselves. Each keeps its number, so the cells change with it.
    pub(crate) fn change_all(&mut self, change: impl Fn(&mut CellStyle)) {
        let styles: Vec<CellStyle> = self.styles.iter().map(|style| CellStyle::clone(style)).collect();
        self.reset(styles.into_iter().map(|mut style| {
            change(&mut style);
            style
        }));
    }

    /// Replaces all styles, as when a file is read.
    pub fn reset(&mut self, styles: impl IntoIterator<Item = CellStyle>) {
        self.styles.clear();
        self.ids.clear();
        self.format_of.clear();
        for style in styles {
            self.push(style);
        }
        if self.styles.is_empty() {
            self.push(CellStyle::default());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_styles_have_one_number() {
        let mut table = StyleTable::default();
        let bold = table.changed(StyleId(0), &StyleChange { bold: Some(true), ..Default::default() });
        assert_ne!(bold, StyleId(0));
        assert_eq!(table.changed(StyleId(0), &StyleChange { bold: Some(true), ..Default::default() }), bold);
        assert_eq!(table.changed(bold, &StyleChange { bold: Some(false), ..Default::default() }), StyleId(0));
        assert_eq!(table.len(), 2);
    }

    #[test]
    fn colors_resolve_through_theme_palette_and_tint() {
        let palette = Palette::default();
        assert_eq!(palette.resolve(Color::Automatic), None);
        assert_eq!(palette.resolve(Color::theme(4, 0.0)), Some(0xFF44_72C4));
        assert_eq!(palette.resolve(Color::Indexed { index: 10, tint: Exact(0.0) }), Some(0xFFFF_0000));
        assert_eq!(palette.resolve(Color::Indexed { index: 2, tint: Exact(0.0) }), Some(0xFFFF_0000));
        // "Blue, Accent 1, Lighter 80%" and "Darker 50%" as Excel shows them.
        assert_eq!(palette.resolve(Color::theme(4, 0.799_981_688_894_314)), Some(0xFFDA_E3F3));
        assert_eq!(palette.resolve(Color::theme(4, -0.499_984_740_745_262)), Some(0xFF20_3864));
        // "White, Background 1, Darker 15%".
        assert_eq!(palette.resolve(Color::theme(0, -0.149_998_474_074_526)), Some(0xFFD9_D9D9));
        assert_eq!(palette.resolve(Color::theme(40, 0.0)), None);
    }

    #[test]
    fn a_named_style_sets_only_its_parts() {
        let mut table = StyleTable::default();
        let bold = table.changed(StyleId(0), &StyleChange { bold: Some(true), ..Default::default() });
        table.named.push(NamedStyle {
            name: "Percent".into(),
            style: CellStyle { number_format: "0%".into(), ..Default::default() },
            parts: StyleParts {
                font: false,
                fill: false,
                borders: false,
                alignment: false,
                protection: false,
                ..Default::default()
            },
            built_in: Some(5),
            is_hidden: false,
        });
        let percent = table.with_named(bold, 1);
        assert!(table.get(percent).font.bold);
        assert_eq!(&*table.get(percent).number_format, "0%");
        assert_eq!(table.number_format(percent).code(), "0%");
        assert_eq!(table.get(percent).named, 1);
    }

    #[test]
    fn the_first_change_wins() {
        let first = StyleChange { bold: Some(true), ..Default::default() };
        let second = StyleChange { bold: Some(false), italic: Some(true), ..Default::default() };
        let both = first.or(&second);
        assert_eq!((both.bold, both.italic), (Some(true), Some(true)));
    }
}

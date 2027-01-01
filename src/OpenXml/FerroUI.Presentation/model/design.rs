//! The designs that come with the editor: colors, fonts, backgrounds and decorations for the usual
//! layouts. They are made here, and are not those of another application.

use super::sheet::{Background, Sheet};
use super::{PlaceholderKind, Presentation, Shape};
use ferroui_drawingml::color::{ColorScheme, DrawingColor, Rgba, SchemeColor as C, SchemeSlot, TransformKind};
use ferroui_drawingml::fill::{Fill, GradientFill};
use ferroui_drawingml::properties::{Geometry, StyleReference};
use ferroui_drawingml::text::{
    Bullet, BulletSize, CharacterProperties, ParagraphProperties, TextAlignment, TextAnchor, TextCaps,
};
use ferroui_drawingml::theme::FontScheme;
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use std::sync::Arc;
use PlaceholderKind as K;

const ACCENT1: C = C::Slot(SchemeSlot::Accent1);
const ACCENT2: C = C::Slot(SchemeSlot::Accent2);
const ACCENT3: C = C::Slot(SchemeSlot::Accent3);
const ACCENT4: C = C::Slot(SchemeSlot::Accent4);
const ACCENT5: C = C::Slot(SchemeSlot::Accent5);

/// Colors for a theme: the text and the background, a second pair of them, six accents and the links.
type Colors = [u32; 12];

/// A design of the gallery.
pub struct Design {
    pub name: &'static str,
    colors: Colors,
    /// The font of titles and the one of all other text.
    fonts: (&'static str, &'static str),
    dress: fn(&mut Dresser),
}

/// A set of colors of the gallery.
pub struct DesignColors {
    pub name: &'static str,
    colors: Colors,
}

/// A pair of fonts of the gallery.
pub struct DesignFonts {
    pub name: &'static str,
    pub major: &'static str,
    pub minor: &'static str,
}

fn scheme(name: &str, colors: &Colors) -> ColorScheme {
    ColorScheme::new(name, colors.map(Rgba::from_rgb))
}

fn fonts(name: &str, major: &str, minor: &str) -> FontScheme {
    let mut fonts = FontScheme { name: name.to_owned(), ..FontScheme::default() };
    (fonts.major.latin, fonts.minor.latin) = (major.to_owned(), minor.to_owned());
    fonts
}

const PLAIN: Colors = [
    0x000000, 0xFFFFFF, 0x1F2A44, 0xE9EBEF, 0x1F6FB5, 0xE0762B, 0x3C9A5F, 0xC9A21A, 0x7A5BB0, 0x2FA0A8, 0x1F6FB5,
    0x7A5BB0,
];
const HORIZON: Colors = [
    0x22303C, 0xFFFFFF, 0x17415F, 0xEAF1F5, 0x1B7FA6, 0xF2A03D, 0x6CB5A5, 0xD95D4A, 0x5B6C8F, 0x9CC14B, 0x1B7FA6,
    0x5B6C8F,
];
const SLATE: Colors = [
    0xFFFFFF, 0x23272E, 0xDDE3EA, 0x343B45, 0xF0B429, 0x5CC8D7, 0xEF6F6C, 0x8FD694, 0xB79CED, 0xF79D65, 0x5CC8D7,
    0xB79CED,
];
const MEADOW: Colors = [
    0x24331F, 0xFFFFFF, 0x2F5D3A, 0xEFF5E6, 0x4F9D4A, 0xA3C644, 0xE3B23C, 0x2D8A8A, 0x8C6A45, 0xD2693C, 0x2D8A8A,
    0x8C6A45,
];
const EMBER: Colors = [
    0x3A2420, 0xFFFFFF, 0x7C2D21, 0xFBF1EC, 0xD1492F, 0xF08A3C, 0xF2C14E, 0x8E3B46, 0x5C6B73, 0x9DB4A0, 0xD1492F,
    0x8E3B46,
];
const HARBOR: Colors = [
    0x1C2541, 0xFFFFFF, 0x0B3C5D, 0xE8EEF4, 0x328CC1, 0xD9B310, 0x1D5E83, 0x6FA287, 0xB3574C, 0x7D7ABC, 0x328CC1,
    0x7D7ABC,
];
const DRAFT: Colors = [
    0x2B2B2B, 0xFAFAF7, 0x3D4F5C, 0xE6E8E3, 0x2A6F97, 0xE4572E, 0x76B041, 0xFFC914, 0x17BEBB, 0x6D597A, 0x2A6F97,
    0x6D597A,
];
const BLOOM: Colors = [
    0x3B2A4A, 0xFFFFFF, 0x5E3C7D, 0xF7F0FA, 0xA14EBF, 0xE8638B, 0xF6A65A, 0x5A8DEE, 0x3DB8A0, 0xC7B446, 0x5A8DEE,
    0xA14EBF,
];
const INK: Colors = [
    0x111111, 0xFFFFFF, 0x3A3A3A, 0xF2F0EB, 0x111111, 0xB3261E, 0x6B6B6B, 0xA88B5A, 0x44606E, 0x8F8F8F, 0xB3261E,
    0x44606E,
];
const DUNE: Colors = [
    0x3E3225, 0xFDF8EF, 0x6B4F2E, 0xF1E4CD, 0xB9772D, 0xD9A441, 0x7E8C54, 0xA44A3F, 0x4E7C87, 0x8C7B6B, 0x4E7C87,
    0xA44A3F,
];
const NIGHT: Colors = [
    0xFFFFFF, 0x10162F, 0xC9D3F2, 0x1E2A55, 0x6C8CFF, 0xFF7EB6, 0x3FD2C7, 0xFFD166, 0xB388FF, 0xFF9F6B, 0x8FB3FF,
    0xD0A8FF,
];

static DESIGNS: [Design; 11] = [
    Design { name: "Plain", colors: PLAIN, fonts: ("Calibri Light", "Calibri"), dress: |_| {} },
    Design { name: "Horizon", colors: HORIZON, fonts: ("Segoe UI Semibold", "Segoe UI"), dress: horizon },
    Design { name: "Slate", colors: SLATE, fonts: ("Century Gothic", "Century Gothic"), dress: slate },
    Design { name: "Meadow", colors: MEADOW, fonts: ("Trebuchet MS", "Trebuchet MS"), dress: meadow },
    Design { name: "Ember", colors: EMBER, fonts: ("Franklin Gothic Medium", "Franklin Gothic Book"), dress: ember },
    Design { name: "Harbor", colors: HARBOR, fonts: ("Corbel", "Corbel"), dress: harbor },
    Design { name: "Draft", colors: DRAFT, fonts: ("Consolas", "Calibri"), dress: draft },
    Design { name: "Bloom", colors: BLOOM, fonts: ("Candara", "Candara"), dress: bloom },
    Design { name: "Ink", colors: INK, fonts: ("Georgia", "Georgia"), dress: ink },
    Design { name: "Dune", colors: DUNE, fonts: ("Garamond", "Garamond"), dress: dune },
    Design { name: "Night", colors: NIGHT, fonts: ("Segoe UI Light", "Segoe UI"), dress: night },
];

static COLORS: [DesignColors; 16] = [
    DesignColors { name: "Plain", colors: PLAIN },
    DesignColors {
        name: "Grayscale",
        colors: [
            0x000000, 0xFFFFFF, 0x000000, 0xF8F8F8, 0xDDDDDD, 0xB2B2B2, 0x969696, 0x808080, 0x5F5F5F, 0x4D4D4D,
            0x5F5F5F, 0x919191,
        ],
    },
    DesignColors { name: "Horizon", colors: HORIZON },
    DesignColors { name: "Harbor", colors: HARBOR },
    DesignColors {
        name: "Glacier",
        colors: [
            0x1B2A33, 0xFFFFFF, 0x2C4A5A, 0xE6F1F4, 0x3A86A8, 0x7FC8D9, 0x2A9D8F, 0x9AD1B5, 0x5566A6, 0xA9B4D0,
            0x3A86A8, 0x5566A6,
        ],
    },
    DesignColors { name: "Meadow", colors: MEADOW },
    DesignColors {
        name: "Citrus",
        colors: [
            0x2E3314, 0xFFFFFF, 0x556B14, 0xF6F8E4, 0x9BBB1E, 0xF5B700, 0xF2811D, 0x4BA56B, 0xD64550, 0x3E8FB0,
            0x3E8FB0, 0xD64550,
        ],
    },
    DesignColors { name: "Dune", colors: DUNE },
    DesignColors { name: "Ember", colors: EMBER },
    DesignColors {
        name: "Rosewood",
        colors: [
            0x35181F, 0xFFFFFF, 0x6D2438, 0xFAEEF0, 0xB23A54, 0xE07A7F, 0xF2B5A0, 0x7A5C8E, 0x4F7C83, 0xC6A15B,
            0xB23A54, 0x7A5C8E,
        ],
    },
    DesignColors { name: "Bloom", colors: BLOOM },
    DesignColors {
        name: "Orchid",
        colors: [
            0x2B1B3D, 0xFFFFFF, 0x4B2C73, 0xF3EEFA, 0x7B4FC9, 0xB57BE0, 0xE28FC4, 0x4F86D9, 0x42B3B0, 0xE5B453,
            0x4F86D9, 0x7B4FC9,
        ],
    },
    DesignColors { name: "Draft", colors: DRAFT },
    DesignColors { name: "Ink", colors: INK },
    DesignColors { name: "Slate", colors: SLATE },
    DesignColors { name: "Night", colors: NIGHT },
];

static FONTS: [DesignFonts; 16] = [
    DesignFonts { name: "Plain", major: "Calibri Light", minor: "Calibri" },
    DesignFonts { name: "Aptos", major: "Aptos Display", minor: "Aptos" },
    DesignFonts { name: "Arial", major: "Arial", minor: "Arial" },
    DesignFonts { name: "Candara", major: "Candara", minor: "Candara" },
    DesignFonts { name: "Century Gothic", major: "Century Gothic", minor: "Century Gothic" },
    DesignFonts { name: "Corbel", major: "Corbel", minor: "Corbel" },
    DesignFonts { name: "Draft", major: "Consolas", minor: "Calibri" },
    DesignFonts { name: "Franklin Gothic", major: "Franklin Gothic Medium", minor: "Franklin Gothic Book" },
    DesignFonts { name: "Garamond", major: "Garamond", minor: "Garamond" },
    DesignFonts { name: "Georgia", major: "Georgia", minor: "Georgia" },
    DesignFonts { name: "Georgia and Verdana", major: "Georgia", minor: "Verdana" },
    DesignFonts { name: "Gill Sans", major: "Gill Sans MT", minor: "Gill Sans MT" },
    DesignFonts { name: "Segoe UI", major: "Segoe UI Semibold", minor: "Segoe UI" },
    DesignFonts { name: "Times New Roman and Arial", major: "Times New Roman", minor: "Arial" },
    DesignFonts { name: "Trebuchet", major: "Trebuchet MS", minor: "Trebuchet MS" },
    DesignFonts { name: "Tahoma and Cambria", major: "Tahoma", minor: "Cambria" },
];

impl Design {
    pub fn all() -> &'static [Design] {
        &DESIGNS
    }

    /// A presentation in this design, with one title slide.
    pub fn build(&self) -> Presentation {
        self.build_with_size(Presentation::WIDE)
    }

    pub fn build_with_size(&self, size: (i64, i64)) -> Presentation {
        let mut dresser = Dresser { document: Presentation::with_size(size), size };
        dresser.document.change_theme(0, |theme| {
            theme.set_name(self.name);
            theme.set_colors(scheme(self.name, &self.colors));
            theme.set_fonts(fonts(self.name, self.fonts.0, self.fonts.1));
        });
        (self.dress)(&mut dresser);
        dresser.document
    }
}

impl DesignColors {
    pub fn all() -> &'static [DesignColors] {
        &COLORS
    }

    pub fn scheme(&self) -> ColorScheme {
        scheme(self.name, &self.colors)
    }
}

impl DesignFonts {
    pub fn all() -> &'static [DesignFonts] {
        &FONTS
    }

    pub fn scheme(&self) -> FontScheme {
        fonts(self.name, self.major, self.minor)
    }
}

/// The numbers of the layouts of a new presentation.
const TITLE_SLIDE: usize = 0;
const SECTION: usize = 2;

/// A place in thousandths of the size of the slide: left, top, width and height.
type Part = [i64; 4];

/// Changes a new presentation into one with a design.
struct Dresser {
    document: Presentation,
    size: (i64, i64),
}

fn solid(color: C) -> Fill {
    Fill::Solid(DrawingColor::scheme(color))
}

/// A color that lets some of what is behind it through.
fn clear(color: C, percent: i32) -> Fill {
    Fill::Solid(DrawingColor::scheme(color).with(TransformKind::Alpha, percent * 1_000))
}

impl Dresser {
    fn bounds(&self, [left, top, width, height]: Part) -> EmuRect {
        let (x, y) = (|part: i64| part * self.size.0 / 1_000, |part: i64| part * self.size.1 / 1_000);
        EmuRect::new(x(left), y(top), x(width), y(height))
    }

    fn on_master(&mut self, change: impl FnOnce(&mut Sheet)) {
        self.document.change_master(0, change);
    }

    fn on_layout(&mut self, layout: usize, change: impl FnOnce(&mut Sheet)) {
        self.document.change_layout(0, layout, change);
    }

    /// Decorations for a layout, each with the name of its shape, or for the master without a number. They are behind all else; the
    /// first one is the lowest. A layout with its own does not show those of the master.
    fn decorate(&mut self, layout: Option<usize>, parts: &[(&str, Part, Fill)]) {
        let shapes: Vec<_> = parts
            .iter()
            .map(|(shape, part, fill)| {
                let mut drawn = Shape::new(Geometry::of_name(shape), self.bounds(*part));
                let properties = drawn.properties_mut();
                (properties.fill, properties.line) = (Some(fill.clone()), Some(Arc::default()));
                Arc::make_mut(properties.line.as_mut().expect("the line was set")).fill = Some(Fill::None);
                drawn
            })
            .collect();
        let add = |sheet: &mut Sheet| {
            let count = sheet.shapes.len();
            for shape in shapes {
                sheet.add_shape(shape, "Decoration");
            }
            let added = sheet.shapes.len() - count;
            sheet.shapes.rotate_right(added);
            if layout.is_some() {
                sheet.set_shows_master_shapes(false);
            }
        };
        match layout {
            Some(layout) => self.on_layout(layout, add),
            None => self.on_master(add),
        }
    }

    /// One of the backgrounds of the theme, in a color.
    fn background(&mut self, layout: Option<usize>, index: u32, color: C) {
        let background = Some(Background::Theme(StyleReference::new(1_000 + index, DrawingColor::scheme(color))));
        match layout {
            Some(layout) => self.on_layout(layout, |sheet| sheet.background = background),
            None => self.on_master(|sheet| sheet.background = background),
        }
    }

    /// Puts the placeholders of a kind elsewhere, and sets how their text looks.
    fn place(&mut self, layout: Option<usize>, kind: K, part: Part, text: impl Fn(&mut Look)) {
        let bounds = self.bounds(part);
        let change = |sheet: &mut Sheet| {
            for shape in &mut sheet.shapes {
                if !shape.placeholder.as_ref().is_some_and(|place| place.kind == kind) {
                    continue;
                }
                let shape = Arc::make_mut(shape);
                shape.set_transform(Some(Transform2D::new(bounds)));
                shape.properties_mut().geometry.get_or_insert_with(Geometry::rectangle);
                let mut look = Look::default();
                text(&mut look);
                let body = shape.text_mut();
                if look.anchor.is_some() {
                    Arc::make_mut(&mut body.properties).anchor = look.anchor;
                }
                let styles = Arc::make_mut(&mut body.list_style);
                let level = Arc::make_mut(styles.levels[0].get_or_insert_with(Arc::default));
                look.add_to(level);
            }
        };
        match layout {
            Some(layout) => self.on_layout(layout, change),
            None => self.on_master(change),
        }
    }

    /// Changes the look of all titles, or of all other text, at each level.
    fn style(&mut self, is_title: bool, change: impl Fn(usize, &mut ParagraphProperties)) {
        self.on_master(|sheet| {
            let styles = Arc::make_mut(sheet.text_styles.get_or_insert_with(Arc::default));
            let list = Arc::make_mut(if is_title { &mut styles.title } else { &mut styles.body });
            for (index, level) in list.levels.iter_mut().enumerate() {
                if let Some(level) = level {
                    change(index, Arc::make_mut(level));
                }
            }
        });
    }

    fn title_look(&mut self, look: &Look) {
        self.style(true, |_, level| look.add_to(level));
    }

    fn bullets(&mut self, bullets: [&str; 2], color: C) {
        self.style(false, |index, level| {
            let bullet = bullets[index % 2];
            level.bullet = Some(Bullet::Character(bullet.into()));
            // The wide ones get some room before the text.
            level.bullet_size = matches!(bullet, "■" | "●" | "+" | "—").then_some(BulletSize::Percent(70_000));
            level.bullet_color = Some(ferroui_drawingml::text::BulletColor::Own(DrawingColor::scheme(color)));
        });
    }
}

/// What a design changes of a text.
#[derive(Clone, Copy, Default)]
struct Look {
    anchor: Option<TextAnchor>,
    alignment: Option<TextAlignment>,
    points: Option<f64>,
    color: Option<C>,
    is_bold: bool,
    is_upper: bool,
}

impl Look {
    fn add_to(&self, level: &mut ParagraphProperties) {
        if self.alignment.is_some() {
            level.alignment = self.alignment;
        }
        let characters: &mut CharacterProperties = Arc::make_mut(level.characters.get_or_insert_with(Arc::default));
        if let Some(points) = self.points {
            characters.size = Some((points * 100.0) as i32);
        }
        if let Some(color) = self.color {
            characters.fill = Some(solid(color));
        }
        if self.is_bold {
            characters.bold = Some(true);
        }
        if self.is_upper {
            characters.caps = Some(TextCaps::All);
        }
    }
}

/// A band at the foot, and the sea and the sky on the title slide.
fn horizon(dress: &mut Dresser) {
    dress
        .decorate(None, &[("rect", [0, 968, 1_000, 32], solid(ACCENT1)), ("rect", [0, 960, 1_000, 8], solid(ACCENT2))]);
    dress.title_look(&Look { color: Some(C::Text2), points: Some(40.0), ..Look::default() });
    for layout in [TITLE_SLIDE, SECTION] {
        dress.decorate(
            Some(layout),
            &[
                ("rect", [0, 660, 1_000, 340], solid(C::Text2)),
                ("rect", [0, 648, 1_000, 12], solid(ACCENT2)),
                ("ellipse", [770, 180, 130, 231], clear(ACCENT2, 85)),
            ],
        );
    }
    let low = |look: &mut Look| {
        (look.alignment, look.anchor) = (Some(TextAlignment::Left), Some(TextAnchor::Bottom));
        look.points = Some(54.0);
    };
    let light = |look: &mut Look| {
        (look.alignment, look.anchor) = (Some(TextAlignment::Left), Some(TextAnchor::Top));
        look.color = Some(C::Background1);
    };
    dress.place(Some(TITLE_SLIDE), K::CenteredTitle, [70, 180, 660, 440], low);
    dress.place(Some(TITLE_SLIDE), K::Subtitle, [70, 700, 800, 180], light);
    dress.place(Some(SECTION), K::Title, [70, 180, 660, 440], low);
    dress.place(Some(SECTION), K::Body, [70, 700, 800, 180], light);
}

/// Light text on gray, with a yellow bar beside the titles.
fn slate(dress: &mut Dresser) {
    dress.decorate(None, &[("rect", [0, 75, 12, 150], solid(ACCENT1))]);
    dress.title_look(&Look { points: Some(36.0), ..Look::default() });
    dress.bullets(["■", "–"], ACCENT1);
    for layout in [TITLE_SLIDE, SECTION] {
        dress.decorate(
            Some(layout),
            &[("rect", [0, 0, 340, 1_000], solid(C::Background2)), ("rect", [340, 0, 8, 1_000], solid(ACCENT1))],
        );
    }
    let title = |look: &mut Look| {
        (look.alignment, look.anchor) = (Some(TextAlignment::Left), Some(TextAnchor::Bottom));
        look.points = Some(48.0);
    };
    let below = |look: &mut Look| {
        (look.alignment, look.color) = (Some(TextAlignment::Left), Some(ACCENT1));
    };
    dress.place(Some(TITLE_SLIDE), K::CenteredTitle, [400, 200, 540, 380], title);
    dress.place(Some(TITLE_SLIDE), K::Subtitle, [400, 610, 540, 200], below);
    dress.place(Some(SECTION), K::Title, [400, 200, 540, 380], title);
    dress.place(Some(SECTION), K::Body, [400, 610, 540, 200], below);
}

/// A green field at the left side, with hills on the title slide.
fn meadow(dress: &mut Dresser) {
    dress.decorate(None, &[("rect", [0, 0, 22, 1_000], solid(ACCENT1)), ("rect", [22, 0, 6, 1_000], solid(ACCENT2))]);
    dress.title_look(&Look { color: Some(C::Text2), points: Some(40.0), ..Look::default() });
    dress.bullets(["●", "○"], ACCENT1);
    dress.background(Some(TITLE_SLIDE), 1, C::Background2);
    dress.background(Some(SECTION), 1, C::Background2);
    for layout in [TITLE_SLIDE, SECTION] {
        dress.decorate(
            Some(layout),
            &[
                ("ellipse", [-150, 700, 800, 900], clear(ACCENT2, 80)),
                ("ellipse", [300, 740, 900, 1_000], solid(ACCENT1)),
                ("ellipse", [-300, 820, 900, 800], solid(C::Text2)),
            ],
        );
    }
    dress.place(Some(TITLE_SLIDE), K::CenteredTitle, [100, 120, 800, 320], |look| look.color = Some(C::Text2));
    dress.place(Some(TITLE_SLIDE), K::Subtitle, [100, 455, 800, 170], |_| {});
    dress.place(Some(SECTION), K::Title, [70, 120, 860, 320], |look| look.color = Some(C::Text2));
    dress.place(Some(SECTION), K::Body, [70, 455, 860, 170], |_| {});
}

/// Triangles that glow in a corner; the title slide is all red.
fn ember(dress: &mut Dresser) {
    dress.decorate(
        None,
        &[("rtTriangle", [0, 860, 130, 140], solid(ACCENT1)), ("rtTriangle", [0, 920, 210, 80], clear(ACCENT2, 75))],
    );
    dress.title_look(&Look { color: Some(ACCENT1), points: Some(40.0), ..Look::default() });
    dress.bullets(["▪", "–"], ACCENT2);
    for layout in [TITLE_SLIDE, SECTION] {
        dress.background(Some(layout), 1, C::Text2);
        dress.decorate(
            Some(layout),
            &[
                ("rtTriangle", [0, 350, 620, 650], clear(ACCENT1, 70)),
                ("rtTriangle", [0, 600, 900, 400], clear(ACCENT2, 60)),
                ("rtTriangle", [0, 820, 1_000, 180], clear(ACCENT3, 75)),
            ],
        );
    }
    let title = |look: &mut Look| {
        (look.alignment, look.anchor) = (Some(TextAlignment::Right), Some(TextAnchor::Bottom));
        look.color = Some(C::Background1);
    };
    let below = |look: &mut Look| {
        (look.alignment, look.color) = (Some(TextAlignment::Right), Some(ACCENT3));
    };
    dress.place(Some(TITLE_SLIDE), K::CenteredTitle, [200, 100, 730, 330], title);
    dress.place(Some(TITLE_SLIDE), K::Subtitle, [400, 445, 530, 160], below);
    dress.place(Some(SECTION), K::Title, [200, 100, 730, 330], title);
    dress.place(Some(SECTION), K::Body, [400, 445, 530, 160], below);
}

/// White titles on a deep blue band.
fn harbor(dress: &mut Dresser) {
    dress.decorate(
        None,
        &[("rect", [0, 0, 1_000, 190], solid(C::Text2)), ("rect", [0, 190, 1_000, 10], solid(ACCENT2))],
    );
    dress.place(None, K::Title, [60, 25, 880, 140], |_| {});
    dress.place(None, K::Body, [60, 250, 880, 650], |_| {});
    dress.title_look(&Look { color: Some(C::Background1), points: Some(36.0), ..Look::default() });
    // Those layouts have their titles elsewhere.
    for layout in [7, 8, 10] {
        dress.decorate(Some(layout), &[("rect", [0, 0, 1_000, 30], solid(C::Text2))]);
        dress.on_layout(layout, |sheet| {
            for shape in &mut sheet.shapes {
                if shape.placeholder.as_ref().is_some_and(|place| place.kind == K::Title) {
                    let styles = Arc::make_mut(&mut Arc::make_mut(shape).text_mut().list_style);
                    let level = Arc::make_mut(styles.levels[0].get_or_insert_with(Arc::default));
                    Look { color: Some(C::Text2), ..Look::default() }.add_to(level);
                }
            }
        });
    }
    dress.place(Some(4), K::Title, [60, 25, 880, 140], |_| {});
    for layout in [TITLE_SLIDE, SECTION] {
        dress.background(Some(layout), 1, C::Text2);
        dress.decorate(
            Some(layout),
            &[("rect", [0, 585, 1_000, 10], solid(ACCENT2)), ("rect", [0, 595, 1_000, 405], solid(ACCENT3))],
        );
    }
    let light = |look: &mut Look| look.color = Some(C::Background1);
    dress.place(Some(TITLE_SLIDE), K::CenteredTitle, [100, 180, 800, 380], light);
    dress.place(Some(TITLE_SLIDE), K::Subtitle, [100, 640, 800, 200], light);
    dress.place(Some(SECTION), K::Title, [60, 180, 880, 380], light);
    dress.place(Some(SECTION), K::Body, [60, 640, 880, 200], light);
}

/// The lines of a drawing board behind everything.
fn draft(dress: &mut Dresser) {
    let line = clear(ACCENT1, 18);
    let mut lines: Vec<(&str, Part, Fill)> =
        (1..16).map(|index| ("rect", [index * 1_000 / 16, 0, 1, 1_000], line.clone())).collect();
    lines.extend((1..9).map(|index| ("rect", [0, index * 1_000 / 9, 1_000, 2], line.clone())));
    dress.decorate(None, &lines);
    dress.title_look(&Look { color: Some(ACCENT1), points: Some(38.0), ..Look::default() });
    dress.bullets(["+", "-"], ACCENT2);
    for layout in [TITLE_SLIDE, SECTION] {
        let mut parts = lines.clone();
        parts.extend([
            ("rect", [125, 222, 750, 445], solid(C::Background1)),
            ("halfFrame", [110, 195, 60, 107], solid(ACCENT2)),
            ("rect", [125, 655, 750, 12], solid(ACCENT1)),
        ]);
        dress.decorate(Some(layout), &parts);
    }
    dress.place(Some(TITLE_SLIDE), K::CenteredTitle, [150, 240, 700, 270], |look| look.points = Some(48.0));
    dress.place(Some(TITLE_SLIDE), K::Subtitle, [150, 520, 700, 120], |_| {});
    dress.place(Some(SECTION), K::Title, [150, 240, 700, 270], |look| look.points = Some(48.0));
    dress.place(Some(SECTION), K::Body, [150, 520, 700, 120], |_| {});
}

/// Circles in many colors that lie over each other.
fn bloom(dress: &mut Dresser) {
    let petals = |scale: i64, left: i64, top: i64| -> Vec<(&str, Part, Fill)> {
        [(0, 120, ACCENT1), (110, 0, ACCENT2), (230, 130, ACCENT3), (115, 260, ACCENT4)]
            .map(|(x, y, color)| {
                let part = [left + x * scale / 100, top + y * scale / 56, 200 * scale / 100, 200 * scale / 56];
                ("ellipse", part, clear(color, 45))
            })
            .into()
    };
    dress.decorate(None, &petals(38, 865, -75));
    dress.title_look(&Look { color: Some(C::Text2), points: Some(40.0), ..Look::default() });
    dress.bullets(["•", "◦"], ACCENT2);
    for layout in [TITLE_SLIDE, SECTION] {
        dress.decorate(Some(layout), &petals(110, 560, 40));
    }
    let title = |look: &mut Look| {
        (look.alignment, look.anchor) = (Some(TextAlignment::Left), Some(TextAnchor::Bottom));
        (look.color, look.points) = (Some(C::Text2), Some(54.0));
    };
    let below = |look: &mut Look| look.alignment = Some(TextAlignment::Left);
    dress.place(Some(TITLE_SLIDE), K::CenteredTitle, [70, 190, 560, 380], title);
    dress.place(Some(TITLE_SLIDE), K::Subtitle, [70, 590, 480, 220], below);
    dress.place(Some(SECTION), K::Title, [70, 190, 560, 380], title);
    dress.place(Some(SECTION), K::Body, [70, 590, 480, 220], below);
}

/// Black rules and serifs, as in a newspaper.
fn ink(dress: &mut Dresser) {
    dress.decorate(None, &[("rect", [60, 55, 880, 12], solid(C::Text1)), ("rect", [60, 235, 880, 3], solid(C::Text1))]);
    dress.place(None, K::Title, [60, 80, 880, 145], |_| {});
    dress.place(None, K::Body, [60, 275, 880, 620], |_| {});
    dress.place(Some(4), K::Title, [60, 80, 880, 145], |_| {});
    for layout in [7, 8, 10] {
        dress.decorate(Some(layout), &[("rect", [60, 40, 880, 12], solid(C::Text1))]);
    }
    dress.title_look(&Look { points: Some(38.0), is_bold: true, ..Look::default() });
    dress.bullets(["—", "·"], ACCENT2);
    for layout in [TITLE_SLIDE, SECTION] {
        dress.decorate(
            Some(layout),
            &[
                ("rect", [100, 180, 800, 22], solid(C::Text1)),
                ("rect", [100, 212, 800, 4], solid(C::Text1)),
                ("rect", [100, 800, 800, 4], solid(C::Text1)),
                ("rect", [470, 630, 60, 6], solid(ACCENT2)),
            ],
        );
    }
    let title = |look: &mut Look| {
        (look.alignment, look.anchor) = (Some(TextAlignment::Center), Some(TextAnchor::Center));
        look.points = Some(54.0);
    };
    let below = |look: &mut Look| look.alignment = Some(TextAlignment::Center);
    dress.place(Some(TITLE_SLIDE), K::CenteredTitle, [100, 240, 800, 370], title);
    dress.place(Some(TITLE_SLIDE), K::Subtitle, [100, 655, 800, 125], below);
    dress.place(Some(SECTION), K::Title, [100, 240, 800, 370], title);
    dress.place(Some(SECTION), K::Body, [100, 655, 800, 125], below);
}

/// Sand that gets darker toward the foot, with the lines of dunes.
fn dune(dress: &mut Dresser) {
    let sand = Fill::Gradient(Box::new(GradientFill::linear(
        90.0,
        [C::Background1, C::Background2].map(DrawingColor::scheme),
    )));
    let waves = |top: i64| {
        vec![
            ("rect", [0, 0, 1_000, 1_000], sand.clone()),
            ("wave", [-50, top, 1_100, 1_000 - top + 120], clear(ACCENT2, 30)),
            ("wave", [-120, top + 50, 1_240, 1_000 - top + 120], clear(ACCENT1, 35)),
        ]
    };
    dress.decorate(None, &waves(880));
    dress.title_look(&Look { color: Some(C::Text2), points: Some(42.0), ..Look::default() });
    dress.bullets(["•", "–"], ACCENT1);
    for layout in [TITLE_SLIDE, SECTION] {
        dress.decorate(Some(layout), &waves(640));
    }
    dress.place(Some(TITLE_SLIDE), K::CenteredTitle, [120, 120, 760, 310], |look| look.points = Some(60.0));
    dress.place(Some(TITLE_SLIDE), K::Subtitle, [120, 440, 760, 170], |look| look.color = Some(ACCENT1));
    dress.place(Some(SECTION), K::Title, [70, 120, 860, 310], |look| look.points = Some(60.0));
    dress.place(Some(SECTION), K::Body, [70, 440, 860, 170], |look| look.color = Some(ACCENT1));
}

/// A dark sky with a planet.
fn night(dress: &mut Dresser) {
    let sky = Fill::Gradient(Box::new(GradientFill::linear(
        60.0,
        [C::Background1, C::Background2].map(DrawingColor::scheme),
    )));
    let stars = [
        (80, 90, 5),
        (190, 210, 3),
        (330, 70, 4),
        (455, 160, 3),
        (610, 60, 5),
        (720, 250, 3),
        (870, 110, 4),
        (950, 320, 3),
        (40, 420, 3),
        (925, 560, 4),
    ];
    let star = |(x, y, size): (i64, i64, i64)| ("ellipse", [x, y, size, size * 16 / 9], clear(C::Text1, 70));
    let mut parts = vec![("rect", [0, 0, 1_000, 1_000], sky)];
    let mut title = parts.clone();
    parts.push(("ellipse", [900, 850, 170, 302], clear(ACCENT1, 35)));
    dress.decorate(None, &parts);
    title.extend(stars.map(star));
    title.extend([
        ("ellipse", [560, 480, 560, 996], clear(ACCENT5, 22)),
        ("ellipse", [610, 569, 460, 818], clear(ACCENT1, 55)),
    ]);
    dress.title_look(&Look { points: Some(40.0), ..Look::default() });
    dress.bullets(["•", "·"], ACCENT3);
    for layout in [TITLE_SLIDE, SECTION] {
        dress.decorate(Some(layout), &title);
    }
    let left = |look: &mut Look| look.alignment = Some(TextAlignment::Left);
    dress.place(Some(TITLE_SLIDE), K::CenteredTitle, [70, 170, 700, 350], left);
    dress.place(Some(TITLE_SLIDE), K::Subtitle, [70, 535, 480, 200], |look| {
        (look.alignment, look.color) = (Some(TextAlignment::Left), Some(ACCENT3));
    });
    dress.place(Some(SECTION), K::Title, [70, 170, 700, 350], left);
    dress.place(Some(SECTION), K::Body, [70, 535, 480, 200], |look| look.color = Some(ACCENT3));
}

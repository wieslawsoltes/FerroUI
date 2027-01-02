//! The theme of a document: its colors, its fonts and the styles that shapes refer to
//! (ECMA-376 Part 1, 20.1.6 and 20.1.4).

use crate::color::{ColorScheme, DrawingColor, SchemeSlot};
use crate::effect::Effects;
use crate::fill::{Fill, FILLS};
use crate::line::Line;
use crate::three_d::{Scene3D, Shape3D};
use crate::xml::a;
use ferroui_openxml::{Element, Ns, Result};
use std::sync::Arc;

/// The fonts of a theme for headings or for the body: one for each kind of script, and more for
/// single scripts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FontCollection {
    pub latin: String,
    pub east_asian: String,
    pub complex_script: String,
    /// The script (ISO 15924) and its font.
    pub scripts: Vec<(String, String)>,
}

impl FontCollection {
    pub(crate) fn read(element: &Element) -> Self {
        let typeface =
            |name| element.child_local(name).and_then(|font| font.attr("typeface")).unwrap_or_default().to_owned();
        Self {
            latin: typeface("latin"),
            east_asian: typeface("ea"),
            complex_script: typeface("cs"),
            scripts: element
                .elements()
                .filter(|font| font.local == "font")
                .filter_map(|font| Some((font.attr("script")?.to_owned(), font.attr("typeface")?.to_owned())))
                .collect(),
        }
    }

    pub(crate) fn write(&self, local: &str) -> Element {
        let font = |name: &str, typeface: &str| a(name).with_attr("typeface", typeface);
        a(local)
            .with_child(font("latin", &self.latin))
            .with_child(font("ea", &self.east_asian))
            .with_child(font("cs", &self.complex_script))
            .with_children(
                self.scripts
                    .iter()
                    .map(|(script, typeface)| font("font", typeface).with_attr("script", script.as_str())),
            )
    }

    /// The font of a script (ISO 15924), such as `Jpan`.
    pub fn script(&self, script: &str) -> Option<&str> {
        self.scripts.iter().find(|(known, _)| known == script).map(|(_, font)| font.as_str())
    }
}

/// The fonts of a theme.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontScheme {
    pub name: String,
    /// For headings.
    pub major: FontCollection,
    /// For the body.
    pub minor: FontCollection,
}

impl Default for FontScheme {
    fn default() -> Self {
        let font = |latin: &str| FontCollection { latin: latin.to_owned(), ..FontCollection::default() };
        Self { name: "Office".to_owned(), major: font("Calibri Light"), minor: font("Calibri") }
    }
}

impl FontScheme {
    pub fn read(element: &Element) -> Self {
        let fonts = |name| element.child_local(name).map(FontCollection::read).unwrap_or_default();
        Self {
            name: element.attr("name").unwrap_or_default().to_owned(),
            major: fonts("majorFont"),
            minor: fonts("minorFont"),
        }
    }

    pub fn write(&self) -> Element {
        a("fontScheme")
            .with_attr("name", self.name.as_str())
            .with_child(self.major.write("majorFont"))
            .with_child(self.minor.write("minorFont"))
    }

    /// The family a typeface of a document stands for: `+mj-lt`, `+mn-ea` and their like are fonts
    /// of the theme. `script` (ISO 15924) chooses among the fonts of East Asian and complex scripts.
    /// `None` when the theme names none.
    pub fn resolve<'a>(&'a self, typeface: &'a str, script: Option<&str>) -> Option<&'a str> {
        let Some(reference) = typeface.strip_prefix('+') else {
            return (!typeface.is_empty()).then_some(typeface);
        };
        let (collection, kind) = reference.split_once('-')?;
        let fonts = if collection == "mj" { &self.major } else { &self.minor };
        let font = match kind {
            "ea" => &fonts.east_asian,
            "cs" => &fonts.complex_script,
            _ => &fonts.latin,
        };
        if font.is_empty() {
            script.and_then(|script| fonts.script(script))
        } else {
            Some(font)
        }
    }
}

/// The effects of one style of the theme.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EffectStyle {
    pub effects: Effects,
    pub scene: Option<Arc<Scene3D>>,
    pub shape: Option<Arc<Shape3D>>,
}

/// The fills, lines and effects that the styles of shapes choose from, each from subtle to
/// intense.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FormatScheme {
    pub name: String,
    pub fills: Vec<Fill>,
    pub lines: Vec<Line>,
    pub effects: Vec<EffectStyle>,
    pub backgrounds: Vec<Fill>,
}

impl FormatScheme {
    pub fn read(element: &Element) -> Self {
        let list = |name| element.child_local(name).into_iter().flat_map(Element::elements);
        Self {
            name: element.attr("name").unwrap_or_default().to_owned(),
            fills: list("fillStyleLst").filter_map(Fill::read).collect(),
            lines: list("lnStyleLst").map(Line::read).collect(),
            effects: list("effectStyleLst")
                .map(|style| EffectStyle {
                    effects: Effects::find(style).unwrap_or_default(),
                    scene: style.child_local("scene3d").map(|scene| Arc::new(Scene3D::read(scene))),
                    shape: style.child_local("sp3d").map(|shape| Arc::new(Shape3D::read(shape))),
                })
                .collect(),
            backgrounds: list("bgFillStyleLst").filter_map(Fill::read).collect(),
        }
    }

    /// The fill of an index of a style: from 1 the fills, from 1001 the ones for a background, and
    /// none for 0 and 1000.
    pub fn fill(&self, index: u32) -> Option<&Fill> {
        match index {
            0 | 1000 => None,
            1..1000 => self.fills.get(index as usize - 1),
            _ => self.backgrounds.get(index as usize - 1001),
        }
    }

    pub fn line(&self, index: u32) -> Option<&Line> {
        self.lines.get((index as usize).checked_sub(1)?)
    }

    pub fn effect(&self, index: u32) -> Option<&EffectStyle> {
        self.effects.get((index as usize).checked_sub(1)?)
    }
}

/// The part of a theme. What this crate does not read stays in it and is written back.
#[derive(Clone, Debug)]
pub struct Theme {
    element: Arc<Element>,
    pub colors: ColorScheme,
    pub fonts: FontScheme,
    pub formats: FormatScheme,
}

impl PartialEq for Theme {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.element, &other.element) || self.element == other.element
    }
}

const THEME: [&str; 5] = ["themeElements", "objectDefaults", "extraClrSchemeLst", "custClrLst", "extLst"];
const THEME_ELEMENTS: [&str; 4] = ["clrScheme", "fontScheme", "fmtScheme", "extLst"];

impl Theme {
    /// Reads `a:theme`, or an override of one (`a:themeOverride`), whose parts are direct children.
    pub fn read(element: Element) -> Self {
        let parts = element.child_local("themeElements").unwrap_or(&element);
        Self {
            colors: parts.child_local("clrScheme").map(ColorScheme::read).unwrap_or_default(),
            fonts: parts.child_local("fontScheme").map(FontScheme::read).unwrap_or_default(),
            formats: parts.child_local("fmtScheme").map(FormatScheme::read).unwrap_or_default(),
            element: Arc::new(element),
        }
    }

    pub fn parse(bytes: &[u8]) -> Result<Self> {
        Ok(Self::read(Element::parse_bytes(bytes)?))
    }

    /// The Office theme of 2013 to 2022.
    pub fn office() -> Self {
        Self::read(office_theme())
    }

    pub fn name(&self) -> &str {
        self.element.attr("name").unwrap_or_default()
    }

    pub fn set_name(&mut self, name: &str) {
        Arc::make_mut(&mut self.element).set_attr(Ns::NONE, "name", name);
    }

    pub fn element(&self) -> &Arc<Element> {
        &self.element
    }

    /// The theme with the parts that an override has in their place.
    pub fn with_override(&self, over: &Element) -> Self {
        let mut theme = self.clone();
        for part in over.elements() {
            match &*part.local {
                "clrScheme" => theme.set_colors(ColorScheme::read(part)),
                "fontScheme" => theme.set_fonts(FontScheme::read(part)),
                "fmtScheme" => {
                    theme.formats = FormatScheme::read(part);
                    theme.set_part(&["fmtScheme"], part.clone());
                }
                _ => {}
            }
        }
        theme
    }

    fn set_part(&mut self, slot: &[&str], part: Element) {
        let element = Arc::make_mut(&mut self.element);
        let parts = match element.child_mut(Ns::A, "themeElements") {
            Some(parts) => parts,
            None => {
                element.children.insert(0, ferroui_openxml::xml::Node::Element(a("themeElements")));
                match element.child_mut(Ns::A, "themeElements") {
                    Some(parts) => parts,
                    None => return,
                }
            }
        };
        crate::xml::set_child(parts, &THEME_ELEMENTS, slot, Some(part));
    }

    /// Changes the colors. The ones that stay the same keep their form, such as a system color.
    pub fn set_colors(&mut self, colors: ColorScheme) {
        let mut part = colors.write();
        if let Some(old) = self.element.path(Ns::A, &["themeElements", "clrScheme"]) {
            for slot in SchemeSlot::ALL {
                if self.colors.color(slot) == colors.color(slot) {
                    if let (Some(new), Some(old)) = (part.child_mut(Ns::A, slot.name()), old.child(Ns::A, slot.name()))
                    {
                        new.clone_from(old);
                    }
                }
            }
        }
        self.set_part(&["clrScheme"], part);
        self.colors = colors;
    }

    pub fn set_fonts(&mut self, fonts: FontScheme) {
        self.set_part(&["fontScheme"], fonts.write());
        self.fonts = fonts;
    }

    /// What a new shape (`spDef`), line (`lnDef`) or text box (`txDef`) starts from.
    pub fn object_default(&self, name: &str) -> Option<&Element> {
        self.element.child_local("objectDefaults")?.child_local(name)
    }

    /// Sets what new objects start from; the element has the name of their kind.
    pub fn set_object_default(&mut self, default: Element) {
        let element = Arc::make_mut(&mut self.element);
        if element.child(Ns::A, "objectDefaults").is_none() {
            crate::xml::set_child(element, &THEME, &["objectDefaults"], Some(a("objectDefaults")));
        }
        if let Some(defaults) = element.child_mut(Ns::A, "objectDefaults") {
            let name = default.local.to_string();
            crate::xml::set_child(defaults, &["spDef", "lnDef", "txDef", "extLst"], &[&name], Some(default));
        }
    }

    /// The colors the author of the theme added (`a:custClrLst`), with their names.
    pub fn custom_colors(&self) -> impl Iterator<Item = (&str, DrawingColor)> {
        self.element
            .child_local("custClrLst")
            .into_iter()
            .flat_map(Element::elements)
            .filter_map(|color| Some((color.attr("name").unwrap_or_default(), DrawingColor::find(color)?)))
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::office()
    }
}

/// A theme with the colors, fonts and styles new documents start with.
fn office_theme() -> Element {
    use crate::color::{SchemeColor, TransformKind::*};
    use crate::fill::{GradientFill, GradientStop};
    use crate::line::{CompoundLine, DashKind, LineCap, LineDash, LineJoin, PenAlignment};
    use crate::picture::Alignment;
    let placeholder = || DrawingColor::scheme(SchemeColor::Placeholder);
    let gradient = |stops: [(i32, DrawingColor); 3]| {
        let mut gradient = GradientFill::linear(90.0, []);
        gradient.stops = stops.map(|(position, color)| GradientStop { position, color }).into();
        Fill::Gradient(Box::new(gradient))
    };
    let fills = [
        Fill::Solid(placeholder()),
        gradient([
            (
                0,
                placeholder().with(LuminanceModulation, 110_000).with(SaturationModulation, 105_000).with(Tint, 67_000),
            ),
            (
                50_000,
                placeholder().with(LuminanceModulation, 105_000).with(SaturationModulation, 103_000).with(Tint, 73_000),
            ),
            (
                100_000,
                placeholder().with(LuminanceModulation, 105_000).with(SaturationModulation, 109_000).with(Tint, 81_000),
            ),
        ]),
        gradient([
            (
                0,
                placeholder().with(SaturationModulation, 103_000).with(LuminanceModulation, 102_000).with(Tint, 94_000),
            ),
            (
                50_000,
                placeholder()
                    .with(SaturationModulation, 110_000)
                    .with(LuminanceModulation, 100_000)
                    .with(Shade, 100_000),
            ),
            (
                100_000,
                placeholder().with(LuminanceModulation, 99_000).with(SaturationModulation, 120_000).with(Shade, 78_000),
            ),
        ]),
    ];
    let line = |width| Line {
        cap: Some(LineCap::Flat),
        compound: Some(CompoundLine::Single),
        alignment: Some(PenAlignment::Center),
        dash: Some(LineDash::Preset(DashKind::Solid)),
        join: Some(LineJoin::Miter(Some(800_000))),
        ..Line::solid(placeholder(), width)
    };
    let shadow = crate::effect::OuterShadow {
        alignment: Alignment::Center,
        ..crate::effect::OuterShadow::new(DrawingColor::rgb(0).with(Alpha, 63_000), 57_150, 19_050, 5_400_000)
    };
    let effects = [
        Effects::default(),
        Effects::default(),
        Effects { outer_shadow: Some(Box::new(shadow)), ..Effects::default() },
    ];
    let backgrounds = [
        Fill::Solid(placeholder()),
        Fill::Solid(placeholder().with(Tint, 95_000).with(SaturationModulation, 170_000)),
        gradient([
            (
                0,
                placeholder()
                    .with(Tint, 93_000)
                    .with(SaturationModulation, 150_000)
                    .with(Shade, 98_000)
                    .with(LuminanceModulation, 102_000),
            ),
            (
                50_000,
                placeholder()
                    .with(Tint, 98_000)
                    .with(SaturationModulation, 130_000)
                    .with(Shade, 90_000)
                    .with(LuminanceModulation, 103_000),
            ),
            (100_000, placeholder().with(Shade, 63_000).with(SaturationModulation, 120_000)),
        ]),
    ];
    let mut colors = ColorScheme::default().write();
    // The two colors that follow the system, as Office writes them.
    for (slot, name, last) in [("dk1", "windowText", "000000"), ("lt1", "window", "FFFFFF")] {
        if let Some(color) = colors.child_mut(Ns::A, slot) {
            *color = a(slot).with_child(a("sysClr").with_attr("val", name).with_attr("lastClr", last));
        }
    }
    let formats = a("fmtScheme")
        .with_attr("name", "Office")
        .with_child(a("fillStyleLst").with_children(fills.iter().map(Fill::write)))
        .with_child(a("lnStyleLst").with_children([6_350, 12_700, 19_050].map(|width| line(width).write("ln"))))
        .with_child(
            a("effectStyleLst").with_children(effects.map(|effects| a("effectStyle").with_child(effects.write()))),
        )
        .with_child(a("bgFillStyleLst").with_children(backgrounds.iter().map(Fill::write)));
    a("theme")
        .with_attr("name", "Office Theme")
        .with_child(a("themeElements").with_child(colors).with_child(FontScheme::default().write()).with_child(formats))
        .with_child(a("objectDefaults"))
        .with_child(a("extraClrSchemeLst"))
}

/// Whether an element is one that [`FormatScheme`] reads as a fill.
pub(crate) fn is_fill(element: &Element) -> bool {
    FILLS.contains(&&*element.local)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Rgba;

    #[test]
    fn the_office_theme_has_its_parts_and_follows_the_schema() {
        let theme = Theme::office();
        assert_eq!((theme.formats.fills.len(), theme.formats.lines.len()), (3, 3));
        assert_eq!((theme.formats.effects.len(), theme.formats.backgrounds.len()), (3, 3));
        assert_eq!(theme.colors, ColorScheme::default());
        assert_eq!(ferroui_openxml::schema::validate(theme.element(), 10), []);
        let again = Theme::parse(&theme.element().to_part()).unwrap();
        assert_eq!(again, theme);
    }

    #[test]
    fn a_changed_color_leaves_the_others_as_they_were() {
        let mut theme = Theme::office();
        let mut colors = theme.colors.clone();
        colors.set_color(SchemeSlot::Accent1, Rgba::from_rgb(0x12_3456));
        theme.set_colors(colors);
        let again = Theme::parse(&theme.element().to_part()).unwrap();
        assert_eq!(again.colors.color(SchemeSlot::Accent1), Rgba::from_rgb(0x12_3456));
        let scheme = again.element().path(Ns::A, &["themeElements", "clrScheme", "dk1"]).unwrap();
        assert!(scheme.child_local("sysClr").is_some());
    }

    #[test]
    fn a_font_of_the_theme_is_found_by_its_reference() {
        let mut fonts = FontScheme::default();
        fonts.minor.scripts.push(("Jpan".into(), "Yu Gothic".into()));
        assert_eq!(fonts.resolve("+mj-lt", None), Some("Calibri Light"));
        assert_eq!(fonts.resolve("+mn-ea", Some("Jpan")), Some("Yu Gothic"));
        assert_eq!(fonts.resolve("+mn-ea", None), None);
        assert_eq!(fonts.resolve("Arial", None), Some("Arial"));
    }
}

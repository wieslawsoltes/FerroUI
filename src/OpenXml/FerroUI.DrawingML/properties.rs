//! The properties of a shape (`spPr`) and the references of its style to the theme (`style`)
//! (ECMA-376 Part 1, 20.1.2.2.35 and 20.1.2.2.37).

use crate::color::{ColorContext, ColorMap, DrawingColor, Rgba, SchemeColor, SchemeSlot, TransformKind};
use crate::effect::Effects;
use crate::fill::{Fill, FILLS};
use crate::geometry::{GeometryDefinition, PresetShape, ShapeGeometry};
use crate::line::Line;
use crate::theme::Theme;
use crate::three_d::{Scene3D, Shape3D};
use crate::transform::Transform2D;
use crate::xml::{a, named_enum, set_child, ElementExt, Named};
use ferroui_geometry::{Matrix, Point, Size};
use ferroui_openxml::units::{pixels_to_emu, EMU_PER_PIXEL};
use ferroui_openxml::{Element, Ns, SmallStr};
use std::sync::Arc;

/// The outline of a shape.
#[derive(Clone, Debug, PartialEq)]
pub enum Geometry {
    Preset(PresetGeometry),
    Custom(Arc<GeometryDefinition>),
}

/// A preset shape with the adjust values it changes.
#[derive(Clone, Debug, PartialEq)]
pub struct PresetGeometry {
    pub shape: PresetShape,
    pub adjusts: Vec<(SmallStr, f64)>,
}

impl Geometry {
    pub fn preset(shape: PresetShape) -> Self {
        Geometry::Preset(PresetGeometry { shape, adjusts: Vec::new() })
    }

    /// The preset of a name of the schema, or a rectangle.
    pub fn of_name(name: &str) -> Self {
        PresetShape::from_name(name).map_or_else(Self::rectangle, Self::preset)
    }

    pub fn rectangle() -> Self {
        // The name is one of the generated table; its tests read every one.
        PresetShape::from_name("rect").map_or_else(|| Geometry::Custom(Arc::default()), Self::preset)
    }

    /// Reads `a:prstGeom` or `a:custGeom`.
    pub fn read(element: &Element) -> Option<Self> {
        match &*element.local {
            "prstGeom" => {
                let adjusts = element
                    .child_local("avLst")
                    .into_iter()
                    .flat_map(Element::elements)
                    .filter_map(|guide| {
                        let value = guide.attr("fmla")?.trim().strip_prefix("val")?.trim().parse().ok()?;
                        Some((SmallStr::new(guide.attr("name")?), value))
                    })
                    .collect();
                let shape = PresetShape::from_name(element.attr("prst")?).or_else(|| PresetShape::from_name("rect"))?;
                Some(Geometry::Preset(PresetGeometry { shape, adjusts }))
            }
            "custGeom" => Some(Geometry::Custom(Arc::new(GeometryDefinition::read(element)))),
            _ => None,
        }
    }

    /// Writes `a:prstGeom` or `a:custGeom`.
    pub fn write(&self) -> Element {
        match self {
            Geometry::Preset(preset) => Self::write_preset(preset),
            Geometry::Custom(definition) => definition.write(),
        }
    }

    /// The preset as `a:prstGeom`.
    pub fn write_preset(preset: &PresetGeometry) -> Element {
        a("prstGeom").with_attr("prst", preset.shape.name()).with_child(a("avLst").with_children(
            preset.adjusts.iter().map(|(name, value)| {
                a("gd").with_attr("name", name.clone()).with_attr("fmla", format!("val {}", value.round() as i64))
            }),
        ))
    }

    /// The adjust values that bring a handle of the shape as near to a point as it can go. The point
    /// is in the coordinates of the shape at the size, in pixels.
    ///
    /// The handles are defined the other way around, by formulas that give their place for a
    /// value, so the value is searched for.
    pub fn drag_handle(&self, size: Size, handle: usize, to: Point) -> Vec<(String, f64)> {
        let Geometry::Preset(preset) = self else { return Vec::new() };
        let (width, height) = (pixels_to_emu(size.width) as f64, pixels_to_emu(size.height) as f64);
        let (x, y) = (pixels_to_emu(to.x) as f64, pixels_to_emu(to.y) as f64);
        let definition = preset.shape.definition();
        let mut adjusts: Vec<(String, f64)> =
            preset.adjusts.iter().map(|(name, value)| (name.to_string(), *value)).collect();
        let evaluate = |adjusts: &[(String, f64)]| {
            let adjusts: Vec<(&str, f64)> = adjusts.iter().map(|(name, value)| (name.as_str(), *value)).collect();
            definition.evaluate(width, height, &adjusts).handles.into_iter().nth(handle)
        };
        let mut names: Vec<String> = Vec::new();
        for _ in 0..2 {
            for is_first in [true, false] {
                let Some(found) = evaluate(&adjusts) else { return Vec::new() };
                let Some(axis) = (if is_first { found.first } else { found.second }) else { continue };
                let mut distance = |value: f64| {
                    match adjusts.iter_mut().find(|(name, _)| *name == axis.adjust) {
                        Some((_, known)) => *known = value,
                        None => adjusts.push((axis.adjust.clone(), value)),
                    }
                    evaluate(&adjusts)
                        .map_or(f64::MAX, |found| (found.position.x - x).powi(2) + (found.position.y - y).powi(2))
                };
                let value = nearest(axis.minimum.min(axis.maximum), axis.minimum.max(axis.maximum), &mut distance);
                distance(value);
                if !names.contains(&axis.adjust) {
                    names.push(axis.adjust);
                }
            }
        }
        adjusts.retain(|(name, _)| names.contains(name));
        adjusts
    }

    /// The outlines at a size in device-independent pixels.
    pub fn evaluate(&self, size: Size) -> ShapeGeometry {
        // Custom geometry can name lengths in EMU, so it is calculated in them.
        let (width, height) = (pixels_to_emu(size.width) as f64, pixels_to_emu(size.height) as f64);
        let mut geometry = match self {
            Geometry::Preset(preset) => {
                let adjusts: Vec<(&str, f64)> =
                    preset.adjusts.iter().map(|(name, value)| (name.as_str(), *value)).collect();
                preset.shape.definition().evaluate(width, height, &adjusts)
            }
            Geometry::Custom(definition) => definition.evaluate(width, height, &[]),
        };
        let scale = 1.0 / EMU_PER_PIXEL as f64;
        let matrix = Matrix::create_scale(scale, scale);
        for path in &mut geometry.paths {
            *path = path.transformed(matrix);
        }
        geometry.text_rectangle *= scale;
        for site in &mut geometry.connections {
            site.position *= scale;
        }
        for handle in &mut geometry.handles {
            handle.position *= scale;
        }
        geometry
    }
}

named_enum! {
    /// How something is shown where there are no colors (`ST_BlackWhiteMode`).
    pub enum BlackWhiteMode {
        Color = "clr",
        Automatic = "auto",
        Gray = "gray",
        LightGray = "ltGray",
        InverseGray = "invGray",
        GrayWhite = "grayWhite",
        BlackGray = "blackGray",
        BlackWhite = "blackWhite",
        Black = "black",
        White = "white",
        Hidden = "hidden",
    }
}

/// `p:spPr`, `wps:spPr`, `xdr:spPr`, `c:spPr` and `pic:spPr`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShapeProperties {
    pub black_white: Option<BlackWhiteMode>,
    pub transform: Option<Transform2D>,
    pub geometry: Option<Geometry>,
    pub fill: Option<Fill>,
    pub line: Option<Arc<Line>>,
    pub effects: Option<Arc<Effects>>,
    pub scene: Option<Arc<Scene3D>>,
    pub shape: Option<Arc<Shape3D>>,
    /// What other programs and newer versions say (`a:extLst`).
    pub extensions: Option<Arc<Element>>,
}

/// The order of the children of the shape properties.
pub const SHAPE_PROPERTIES: [&str; 15] = [
    "xfrm",
    "custGeom",
    "prstGeom",
    "noFill",
    "solidFill",
    "gradFill",
    "blipFill",
    "pattFill",
    "grpFill",
    "ln",
    "effectLst",
    "effectDag",
    "scene3d",
    "sp3d",
    "extLst",
];

impl ShapeProperties {
    pub fn read(element: &Element) -> Self {
        let mut properties = Self { black_white: element.named("bwMode"), ..Self::default() };
        for child in element.elements() {
            match &*child.local {
                "xfrm" => properties.transform = Some(Transform2D::read(child)),
                "prstGeom" | "custGeom" => properties.geometry = Geometry::read(child),
                "ln" => properties.line = Some(Arc::new(Line::read(child))),
                "effectLst" | "effectDag" => properties.effects = Some(Arc::new(Effects::read(child))),
                "scene3d" => properties.scene = Some(Arc::new(Scene3D::read(child))),
                "sp3d" => properties.shape = Some(Arc::new(Shape3D::read(child))),
                "extLst" => properties.extensions = Some(Arc::new(child.clone())),
                _ if crate::theme::is_fill(child) => properties.fill = Fill::read(child),
                _ => {}
            }
        }
        properties
    }

    /// Writes the properties as an element of a name, such as `p:spPr`.
    pub fn write(&self, ns: Ns, local: &str) -> Element {
        let mut element = Element::new(ns, local);
        element.put_named("bwMode", self.black_white);
        element.push_some(self.transform.map(|transform| transform.write(Ns::A)));
        element.push_some(self.geometry.as_ref().map(Geometry::write));
        element.push_some(self.fill.as_ref().map(Fill::write));
        element.push_some(self.line.as_ref().map(|line| line.write("ln")));
        element.push_some(self.effects.as_ref().map(|effects| effects.write()));
        element.push_some(self.scene.as_ref().map(|scene| scene.write()));
        element.push_some(self.shape.as_ref().map(|shape| shape.write()));
        element.push_some(self.extensions.as_deref().cloned());
        element
    }
}

/// Changes of the element of the shape properties. Everything else in it stays as it is.
pub mod edit {
    use super::*;

    pub fn set_transform(properties: &mut Element, transform: Option<&Transform2D>) {
        set_child(properties, &SHAPE_PROPERTIES, &["xfrm"], transform.map(|transform| transform.write(Ns::A)));
    }

    /// Puts `a:prstGeom` or `a:custGeom` in the place of the geometry.
    pub fn set_geometry(properties: &mut Element, geometry: Element) {
        set_child(properties, &SHAPE_PROPERTIES, &["custGeom", "prstGeom"], Some(geometry));
    }

    pub fn set_fill(properties: &mut Element, fill: Option<&Fill>) {
        set_child(properties, &SHAPE_PROPERTIES, &FILLS, fill.map(Fill::write));
    }

    pub fn set_line(properties: &mut Element, line: Option<&Line>) {
        set_child(properties, &SHAPE_PROPERTIES, &["ln"], line.map(|line| line.write("ln")));
    }

    pub fn set_effects(properties: &mut Element, effects: Option<&Effects>) {
        set_child(properties, &SHAPE_PROPERTIES, &Effects::ELEMENTS, effects.map(Effects::write));
    }

    pub fn set_three_d(properties: &mut Element, scene: Option<&Scene3D>, shape: Option<&Shape3D>) {
        set_child(properties, &SHAPE_PROPERTIES, &["scene3d"], scene.map(Scene3D::write));
        set_child(properties, &SHAPE_PROPERTIES, &["sp3d"], shape.map(Shape3D::write));
    }
}

/// A reference to a style of the theme, with the color that `phClr` stands for in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StyleReference {
    pub index: u32,
    pub color: Option<DrawingColor>,
}

impl StyleReference {
    pub fn new(index: u32, color: DrawingColor) -> Self {
        Self { index, color: Some(color) }
    }

    pub fn read(element: &Element) -> Self {
        Self {
            index: element.attr("idx").and_then(|index| index.trim().parse().ok()).unwrap_or(0),
            color: DrawingColor::find(element),
        }
    }

    pub fn write(&self, ns: Ns, local: &str) -> Element {
        let mut element = Element::new(ns, local).with_attr("idx", self.index.to_string());
        element.push_some(self.color.as_ref().map(DrawingColor::write));
        element
    }
}

named_enum! {
    /// The fonts of the theme a style uses.
    pub enum FontIndex { None = "none", Major = "major", Minor = "minor" }
}

/// `p:style` and its like.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeStyle {
    pub line: StyleReference,
    pub fill: StyleReference,
    pub effect: StyleReference,
    pub font: FontIndex,
    pub font_color: Option<DrawingColor>,
}

named_enum! {
    /// How much there is to see of a style of the theme, by the names it has in the gallery.
    pub enum StyleEffect {
        ColoredOutline = "Colored Outline",
        ColoredFill = "Colored Fill",
        LightOutline = "Light 1 Outline, Colored Fill",
        Subtle = "Subtle Effect",
        Moderate = "Moderate Effect",
        Intense = "Intense Effect",
    }
}

impl StyleEffect {
    pub const ALL: [Self; 6] =
        [Self::ColoredOutline, Self::ColoredFill, Self::LightOutline, Self::Subtle, Self::Moderate, Self::Intense];
}

impl ShapeStyle {
    /// The colors the gallery has each style in.
    pub const COLORS: [SchemeColor; 7] = [
        SchemeColor::Slot(SchemeSlot::Dark1),
        SchemeColor::Slot(SchemeSlot::Accent1),
        SchemeColor::Slot(SchemeSlot::Accent2),
        SchemeColor::Slot(SchemeSlot::Accent3),
        SchemeColor::Slot(SchemeSlot::Accent4),
        SchemeColor::Slot(SchemeSlot::Accent5),
        SchemeColor::Slot(SchemeSlot::Accent6),
    ];

    fn with(indexes: [u32; 3], color: SchemeColor, font_color: SchemeColor) -> Self {
        let reference = |index| StyleReference::new(index, DrawingColor::scheme(color));
        Self {
            line: reference(indexes[0]),
            fill: reference(indexes[1]),
            effect: reference(indexes[2]),
            font: FontIndex::Minor,
            font_color: Some(DrawingColor::scheme(font_color)),
        }
    }

    /// A style of the gallery for shapes.
    pub fn of_gallery(effect: StyleEffect, color: SchemeColor) -> Self {
        let (dark, light) = (SchemeColor::Slot(SchemeSlot::Dark1), SchemeColor::Slot(SchemeSlot::Light1));
        match effect {
            StyleEffect::ColoredOutline => {
                let fill = StyleReference::new(1, DrawingColor::scheme(light));
                Self { fill, ..Self::with([2, 1, 0], color, dark) }
            }
            StyleEffect::ColoredFill => {
                let line = DrawingColor::scheme(color).with(TransformKind::Shade, 50_000);
                Self { line: StyleReference::new(2, line), ..Self::with([2, 1, 0], color, light) }
            }
            StyleEffect::LightOutline => {
                let line = StyleReference::new(3, DrawingColor::scheme(light));
                Self { line, ..Self::with([3, 1, 1], color, light) }
            }
            StyleEffect::Subtle => Self::with([1, 2, 1], color, dark),
            StyleEffect::Moderate => Self::with([1, 3, 2], color, light),
            StyleEffect::Intense => Self::with([0, 3, 3], color, light),
        }
    }

    /// A style of the gallery for lines; `weight` is 1, 2 or 3.
    pub fn of_line(weight: u32, color: SchemeColor) -> Self {
        Self::with([weight, 0, weight.saturating_sub(1)], color, SchemeColor::Text1)
    }

    /// The style of a shape that was just drawn.
    pub fn new_shape() -> Self {
        Self::of_gallery(StyleEffect::ColoredFill, SchemeColor::Slot(SchemeSlot::Accent1))
    }

    /// The style of a line that was just drawn.
    pub fn new_line() -> Self {
        Self::of_line(1, SchemeColor::Slot(SchemeSlot::Accent1))
    }

    pub fn read(element: &Element) -> Self {
        let reference = |name| element.child_local(name).map(StyleReference::read).unwrap_or_default();
        let font = element.child_local("fontRef");
        Self {
            line: reference("lnRef"),
            fill: reference("fillRef"),
            effect: reference("effectRef"),
            font: font.and_then(|font| font.named("idx")).unwrap_or(FontIndex::None),
            font_color: font.and_then(DrawingColor::find),
        }
    }

    pub fn write(&self, ns: Ns) -> Element {
        let mut font = a("fontRef").with_attr("idx", self.font.name());
        font.push_some(self.font_color.as_ref().map(DrawingColor::write));
        Element::new(ns, "style")
            .with_child(self.line.write(Ns::A, "lnRef"))
            .with_child(self.fill.write(Ns::A, "fillRef"))
            .with_child(self.effect.write(Ns::A, "effectRef"))
            .with_child(font)
    }
}

/// The theme and the color map that the colors of a shape are resolved with.
#[derive(Clone, Copy, Debug)]
pub struct ThemeContext<'a> {
    pub theme: &'a Theme,
    pub map: &'a ColorMap,
}

impl<'a> ThemeContext<'a> {
    /// What the colors of a style stand for when a shape gives it the color `placeholder`.
    pub fn colors(&self, placeholder: Option<Rgba>) -> ColorContext<'a> {
        ColorContext { scheme: &self.theme.colors, map: self.map, placeholder }
    }

    pub fn resolve(&self, color: &DrawingColor) -> Rgba {
        color.resolve(&self.colors(None))
    }
}

/// A value with the color `phClr` stands for in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Styled<T> {
    pub value: T,
    pub placeholder: Option<Rgba>,
}

/// How a shape looks, after everything it inherits.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Appearance {
    pub fill: Option<Styled<Fill>>,
    pub line: Option<Styled<Line>>,
    pub effects: Option<Styled<Arc<Effects>>>,
    pub scene: Option<Arc<Scene3D>>,
    pub shape: Option<Arc<Shape3D>>,
}

/// What a shape says about its look: its properties, and the styles of the theme that stand for what
/// they do not say.
#[derive(Clone, Copy, Debug)]
pub struct Level<'a> {
    pub properties: &'a ShapeProperties,
    pub style: Option<&'a ShapeStyle>,
}

impl Appearance {
    /// What `chain` gives together: the properties of the shape first, then those of the shapes it
    /// inherits from, and last the styles of the theme that `style` refers to. `group` is the fill
    /// of the group around the shape.
    pub fn resolve(
        chain: &[&ShapeProperties],
        style: Option<&ShapeStyle>,
        group: Option<&Styled<Fill>>,
        context: ThemeContext<'_>,
    ) -> Self {
        let last = chain.len().saturating_sub(1);
        let level = |(index, properties)| Level { properties, style: style.filter(|_| index == last) };
        let levels: Vec<Level<'_>> = chain.iter().copied().enumerate().map(level).collect();
        Self::inherited(&levels, group, context)
    }

    /// What a shape and those that it inherits from give together, the shape first. The style of a
    /// shape comes before everything that it inherits.
    pub fn inherited(levels: &[Level<'_>], group: Option<&Styled<Fill>>, context: ThemeContext<'_>) -> Self {
        let formats = &context.theme.formats;
        let color = |reference: &StyleReference| reference.color.as_ref().map(|color| context.resolve(color));
        let own = |fill: &Fill| match fill {
            Fill::Group => group.cloned(),
            fill => Some(Styled { value: fill.clone(), placeholder: None }),
        };
        // A gradient without colors says nothing.
        let says = |fill: &&Fill| !matches!(fill, Fill::Gradient(gradient) if gradient.stops.is_empty());
        let fill = levels.iter().find_map(|level| match level.properties.fill.as_ref().filter(says) {
            Some(fill) => Some(own(fill)),
            None => {
                let style = level.style?;
                let value = formats.fill(style.fill.index)?.clone();
                Some(Some(Styled { value, placeholder: color(&style.fill) }))
            }
        });
        let mut line: Option<Styled<Line>> = None;
        for level in levels {
            let mut add = |own: &Line, placeholder| {
                let line = line.get_or_insert_with(|| Styled { value: Line::default(), placeholder: None });
                line.value.inherit(own);
                line.placeholder = placeholder;
            };
            if let Some(own) = &level.properties.line {
                add(own, None);
            }
            let themed = level.style.and_then(|style| Some((formats.line(style.line.index)?, color(&style.line))));
            if let Some((themed, placeholder)) = themed {
                add(themed, placeholder);
                break;
            }
        }
        let themed = |level: &Level<'_>| formats.effect(level.style?.effect.index);
        let effects = levels.iter().find_map(|level| match &level.properties.effects {
            Some(effects) => Some(Styled { value: Arc::clone(effects), placeholder: None }),
            None => {
                let value = Arc::new(themed(level)?.effects.clone());
                Some(Styled { value, placeholder: color(&level.style?.effect) })
            }
        });
        let scene = |level: &Level<'_>| level.properties.scene.clone().or_else(|| themed(level)?.scene.clone());
        let shape = |level: &Level<'_>| level.properties.shape.clone().or_else(|| themed(level)?.shape.clone());
        Self {
            fill: fill.flatten(),
            line,
            effects: effects.filter(|effects| !effects.value.is_empty()),
            scene: levels.iter().find_map(scene),
            shape: levels.iter().find_map(shape),
        }
    }
}

/// The value between two others for which a function is smallest. It may have more than one low place
/// when the values go around a circle, so the best of some samples is where the search begins.
fn nearest(minimum: f64, maximum: f64, distance: &mut dyn FnMut(f64) -> f64) -> f64 {
    const SAMPLES: i32 = 24;
    let step = (maximum - minimum) / f64::from(SAMPLES);
    if step <= 0.0 || !step.is_finite() {
        return minimum;
    }
    let samples = (0..=SAMPLES).map(|index| minimum + step * f64::from(index));
    let best = samples.map(|value| (value, distance(value))).min_by(|one, two| one.1.total_cmp(&two.1));
    let best = best.map_or(minimum, |(value, _)| value);
    let (mut low, mut high) = ((best - step).max(minimum), (best + step).min(maximum));
    while high - low > 0.5 {
        let third = (high - low) / 3.0;
        if distance(low + third) <= distance(high - third) {
            high -= third;
        } else {
            low += third;
        }
    }
    ((low + high) / 2.0).round()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::SchemeColor;
    use crate::color::SchemeSlot::{Accent1, Accent2, Light1};
    use crate::xml::parse;

    const PROPERTIES: &str = r#"<a:spPr bwMode="ltGray"><a:xfrm><a:off x="1" y="2"/><a:ext cx="3" cy="4"/></a:xfrm><a:prstGeom prst="roundRect"><a:avLst><a:gd name="adj" fmla="val 25000"/></a:avLst></a:prstGeom><a:solidFill><a:schemeClr val="accent2"/></a:solidFill><a:ln w="12700"/><a:effectLst/><a:extLst><a:ext uri="{1}"><a:noFill/></a:ext></a:extLst></a:spPr>"#;

    #[test]
    fn the_properties_are_written_as_they_were_read() {
        let element = parse(PROPERTIES);
        assert_eq!(ShapeProperties::read(&element).write(Ns::A, "spPr"), element);
        let style = parse(
            r#"<a:style><a:lnRef idx="2"><a:schemeClr val="accent1"/></a:lnRef><a:fillRef idx="1001"/><a:effectRef idx="0"/><a:fontRef idx="minor"><a:schemeClr val="lt1"/></a:fontRef></a:style>"#,
        );
        assert_eq!(ShapeStyle::read(&style).write(Ns::A), style);
    }

    #[test]
    fn a_change_keeps_the_order_and_what_it_does_not_touch() {
        let mut element = parse(PROPERTIES);
        edit::set_fill(&mut element, None);
        edit::set_effects(&mut element, None);
        edit::set_fill(&mut element, Some(&Fill::None));
        edit::set_geometry(
            &mut element,
            Geometry::write_preset(&PresetGeometry {
                shape: PresetShape::from_name("ellipse").unwrap(),
                adjusts: vec![],
            }),
        );
        let names: Vec<_> = element.elements().map(|child| child.local.to_string()).collect();
        assert_eq!(names, ["xfrm", "prstGeom", "noFill", "ln", "extLst"]);
    }

    #[test]
    fn a_shape_takes_from_its_style_what_it_does_not_say() {
        let theme = Theme::office();
        let context = ThemeContext { theme: &theme, map: &ColorMap::default() };
        let scheme = |slot| DrawingColor::scheme(SchemeColor::Slot(slot));
        let style = ShapeStyle {
            line: StyleReference::new(2, scheme(Accent1)),
            fill: StyleReference::new(1, scheme(Accent1)),
            effect: StyleReference::new(3, scheme(Accent1)),
            font: FontIndex::Minor,
            font_color: Some(scheme(Light1)),
        };
        let own = ShapeProperties::read(&parse(r#"<a:spPr><a:ln w="100"/></a:spPr>"#));
        let appearance = Appearance::resolve(&[&own], Some(&style), None, context);
        let fill = appearance.fill.unwrap();
        let Fill::Solid(color) = &fill.value else { panic!("{fill:?}") };
        assert_eq!(color.resolve(&context.colors(fill.placeholder)), theme.colors.color(Accent1));
        let line = appearance.line.unwrap();
        assert_eq!(line.value.width, Some(100));
        assert!(line.value.is_visible());
        assert!(appearance.effects.unwrap().value.outer_shadow.is_some());

        let own = ShapeProperties::read(&parse(PROPERTIES));
        let appearance = Appearance::resolve(&[&own], Some(&style), None, context);
        assert_eq!(appearance.fill.unwrap().value, Fill::Solid(scheme(Accent2)));
        assert_eq!(appearance.effects, None, "an empty list removes the effects of the style");
    }
}

//! Effects on a shape or a text: shadows, glow, reflection, soft edges and blur
//! (ECMA-376 Part 1, 20.1.8).

use crate::color::DrawingColor;
use crate::fill::Fill;
use crate::picture::Alignment;
use crate::xml::{a, named_enum, ElementExt, Named};
use ferroui_openxml::{Element, Ns};
use std::sync::Arc;

named_enum! {
    /// How a fill overlay is mixed with what is under it.
    pub enum BlendMode {
        Over = "over", Multiply = "mult", Screen = "screen", Darken = "darken", Lighten = "lighten",
    }
}

/// `a:outerShdw`. Lengths are in EMU, angles in 60,000ths of a degree, scales in thousandths of a
/// percent.
#[derive(Clone, Debug, PartialEq)]
pub struct OuterShadow {
    pub color: DrawingColor,
    pub blur: i64,
    pub distance: i64,
    pub direction: i32,
    pub scale: (i32, i32),
    pub skew: (i32, i32),
    pub alignment: Alignment,
    pub rotates_with_shape: bool,
}

impl OuterShadow {
    pub fn new(color: DrawingColor, blur: i64, distance: i64, direction: i32) -> Self {
        Self {
            color,
            blur,
            distance,
            direction,
            scale: (100_000, 100_000),
            skew: (0, 0),
            alignment: Alignment::TopLeft,
            rotates_with_shape: false,
        }
    }
}

/// `a:innerShdw`.
#[derive(Clone, Debug, PartialEq)]
pub struct InnerShadow {
    pub color: DrawingColor,
    pub blur: i64,
    pub distance: i64,
    pub direction: i32,
}

/// `a:reflection`.
#[derive(Clone, Debug, PartialEq)]
pub struct Reflection {
    pub blur: i64,
    /// The opacity at the edge nearest to the shape and where it is.
    pub start: (i32, i32),
    /// The opacity at the far end and where it is.
    pub end: (i32, i32),
    pub distance: i64,
    pub direction: i32,
    pub fade_direction: i32,
    pub scale: (i32, i32),
    pub skew: (i32, i32),
    pub alignment: Alignment,
    pub rotates_with_shape: bool,
}

/// `a:effectLst`. An empty one removes the effects of the style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Effects {
    pub blur: Option<(i64, bool)>,
    pub overlay: Option<Box<(BlendMode, Fill)>>,
    /// The color and the radius.
    pub glow: Option<Box<(DrawingColor, i64)>>,
    pub inner_shadow: Option<Box<InnerShadow>>,
    pub outer_shadow: Option<Box<OuterShadow>>,
    /// `a:prstShdw`, as it is; it is drawn as an outer shadow.
    pub preset_shadow: Option<Arc<Element>>,
    pub reflection: Option<Box<Reflection>>,
    pub soft_edge: Option<i64>,
    /// `a:effectDag`, which takes the place of the list and is kept as it is.
    pub graph: Option<Arc<Element>>,
}

impl Effects {
    pub const ELEMENTS: [&'static str; 2] = ["effectLst", "effectDag"];

    /// The effects inside an element such as `p:spPr`.
    pub fn find(parent: &Element) -> Option<Self> {
        let element = parent.elements().find(|child| Self::ELEMENTS.contains(&&*child.local))?;
        Some(Self::read(element))
    }

    pub fn read(element: &Element) -> Self {
        let mut effects = Self::default();
        if element.local == "effectDag" {
            effects.graph = Some(Arc::new(element.clone()));
        }
        for child in element.elements() {
            let emu = |name| child.emu(name).unwrap_or(0);
            let angle = |name| child.int(name).unwrap_or(0);
            let percent = |name, default| child.percent(name).unwrap_or(default);
            let color = || DrawingColor::find(child).unwrap_or_else(|| DrawingColor::rgb(0));
            match &*child.local {
                "blur" => effects.blur = Some((emu("rad"), child.flag("grow").unwrap_or(true))),
                "fillOverlay" => {
                    effects.overlay =
                        Fill::find(child).map(|fill| Box::new((child.named("blend").unwrap_or(BlendMode::Over), fill)));
                }
                "glow" => effects.glow = Some(Box::new((color(), emu("rad")))),
                "innerShdw" => {
                    effects.inner_shadow = Some(Box::new(InnerShadow {
                        color: color(),
                        blur: emu("blurRad"),
                        distance: emu("dist"),
                        direction: angle("dir"),
                    }));
                }
                "outerShdw" => {
                    effects.outer_shadow = Some(Box::new(OuterShadow {
                        color: color(),
                        blur: emu("blurRad"),
                        distance: emu("dist"),
                        direction: angle("dir"),
                        scale: (percent("sx", 100_000), percent("sy", 100_000)),
                        skew: (angle("kx"), angle("ky")),
                        alignment: child.named("algn").unwrap_or(Alignment::Bottom),
                        rotates_with_shape: child.flag("rotWithShape").unwrap_or(true),
                    }));
                }
                "prstShdw" => effects.preset_shadow = Some(Arc::new(child.clone())),
                "reflection" => {
                    effects.reflection = Some(Box::new(Reflection {
                        blur: emu("blurRad"),
                        start: (percent("stA", 100_000), percent("stPos", 0)),
                        end: (percent("endA", 0), percent("endPos", 100_000)),
                        distance: emu("dist"),
                        direction: angle("dir"),
                        fade_direction: child.int("fadeDir").unwrap_or(5_400_000),
                        scale: (percent("sx", 100_000), percent("sy", 100_000)),
                        skew: (angle("kx"), angle("ky")),
                        alignment: child.named("algn").unwrap_or(Alignment::Bottom),
                        rotates_with_shape: child.flag("rotWithShape").unwrap_or(true),
                    }));
                }
                "softEdge" => effects.soft_edge = Some(emu("rad")),
                _ => {}
            }
        }
        effects
    }

    pub fn write(&self) -> Element {
        if let Some(graph) = &self.graph {
            return Element::clone(graph);
        }
        fn attributes(mut element: Element, values: &[(&str, i64, i64)]) -> Element {
            for (name, value, default) in values {
                element.put(name, (value != default).then_some(*value));
            }
            element
        }
        let wide = i64::from;
        let mut element = a("effectLst");
        element.push_some(self.blur.map(|(radius, grows)| {
            let mut blur = a("blur").with_attr("rad", radius.to_string());
            blur.put_flag("grow", (!grows).then_some(false));
            blur
        }));
        element.push_some(
            self.overlay
                .as_deref()
                .map(|(blend, fill)| a("fillOverlay").with_attr("blend", blend.name()).with_child(fill.write())),
        );
        element.push_some(
            self.glow
                .as_deref()
                .map(|(color, radius)| color.write_in(Ns::A, "glow").with_attr("rad", radius.to_string())),
        );
        element.push_some(self.inner_shadow.as_deref().map(|shadow| {
            attributes(
                shadow.color.write_in(Ns::A, "innerShdw"),
                &[("blurRad", shadow.blur, 0), ("dist", shadow.distance, 0), ("dir", wide(shadow.direction), 0)],
            )
        }));
        element.push_some(self.outer_shadow.as_deref().map(|shadow| {
            let mut element = attributes(
                shadow.color.write_in(Ns::A, "outerShdw"),
                &[
                    ("blurRad", shadow.blur, 0),
                    ("dist", shadow.distance, 0),
                    ("dir", wide(shadow.direction), 0),
                    ("sx", wide(shadow.scale.0), 100_000),
                    ("sy", wide(shadow.scale.1), 100_000),
                    ("kx", wide(shadow.skew.0), 0),
                    ("ky", wide(shadow.skew.1), 0),
                ],
            );
            element.put_named("algn", (shadow.alignment != Alignment::Bottom).then_some(shadow.alignment));
            element.put_flag("rotWithShape", (!shadow.rotates_with_shape).then_some(false));
            element
        }));
        element.push_some(self.preset_shadow.as_deref().cloned());
        element.push_some(self.reflection.as_deref().map(|reflection| {
            let mut element = attributes(
                a("reflection"),
                &[
                    ("blurRad", reflection.blur, 0),
                    ("stA", wide(reflection.start.0), 100_000),
                    ("stPos", wide(reflection.start.1), 0),
                    ("endA", wide(reflection.end.0), 0),
                    ("endPos", wide(reflection.end.1), 100_000),
                    ("dist", reflection.distance, 0),
                    ("dir", wide(reflection.direction), 0),
                    ("fadeDir", wide(reflection.fade_direction), 5_400_000),
                    ("sx", wide(reflection.scale.0), 100_000),
                    ("sy", wide(reflection.scale.1), 100_000),
                    ("kx", wide(reflection.skew.0), 0),
                    ("ky", wide(reflection.skew.1), 0),
                ],
            );
            element.put_named("algn", (reflection.alignment != Alignment::Bottom).then_some(reflection.alignment));
            element.put_flag("rotWithShape", (!reflection.rotates_with_shape).then_some(false));
            element
        }));
        element.push_some(self.soft_edge.map(|radius| a("softEdge").with_attr("rad", radius.to_string())));
        element
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The outer shadow, or the one that stands for a preset shadow.
    pub fn shadow(&self) -> Option<OuterShadow> {
        if let Some(shadow) = self.outer_shadow.as_deref() {
            return Some(shadow.clone());
        }
        let preset = self.preset_shadow.as_deref()?;
        let color = DrawingColor::find(preset)?;
        Some(OuterShadow::new(color, 0, preset.emu("dist").unwrap_or(0), preset.int("dir").unwrap_or(0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::parse;

    #[test]
    fn effects_are_written_as_they_were_read() {
        let element = parse(
            r#"<a:effectLst><a:blur rad="5" grow="0"/><a:fillOverlay blend="mult"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:fillOverlay><a:glow rad="63500"><a:schemeClr val="accent2"><a:satMod val="175000"/></a:schemeClr></a:glow><a:innerShdw blurRad="1" dist="2" dir="3"><a:prstClr val="black"/></a:innerShdw><a:outerShdw blurRad="50800" dist="38100" dir="2700000" sx="90000" algn="tl" rotWithShape="0"><a:prstClr val="black"><a:alpha val="40000"/></a:prstClr></a:outerShdw><a:prstShdw prst="shdw1"><a:prstClr val="black"/></a:prstShdw><a:reflection blurRad="6350" stA="52000" endA="300" endPos="35000" dir="5400000" sy="-100000" algn="bl" rotWithShape="0"/><a:softEdge rad="112500"/></a:effectLst>"#,
        );
        let effects = Effects::read(&element);
        let written = effects.write();
        assert_eq!(Effects::read(&written), effects);
        for (written, read) in written.elements().zip(element.elements()) {
            let sorted = |element: &Element| {
                let mut attributes: Vec<_> = element
                    .attributes
                    .iter()
                    .map(|attribute| (attribute.local.clone(), attribute.value.clone()))
                    .collect();
                attributes.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
                attributes
            };
            assert_eq!(written.local, read.local);
            assert_eq!(sorted(written), sorted(read));
        }
    }
}

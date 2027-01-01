//! Colors in the markup.

use super::{ColorBase, ColorContext, ColorMap, ColorScheme, ColorTransform, DrawingColor, SchemeColor, SchemeSlot};
use super::{Rgba, TransformKind};
use crate::xml::{a, ElementExt};
use ferroui_openxml::{units, Element, Ns};
use smallvec::SmallVec;

fn hex(text: &str) -> Option<u32> {
    units::hex_color(text).map(|[red, green, blue]| u32::from_be_bytes([0, red, green, blue]))
}

impl DrawingColor {
    /// The color of a color element (`a:srgbClr` and its like).
    pub fn read(element: &Element) -> Option<Self> {
        let percent = |name| element.percent(name).unwrap_or(0);
        let base = match &*element.local {
            "srgbClr" => ColorBase::Rgb(hex(element.attr("val")?)?),
            "scrgbClr" => ColorBase::LinearRgb { red: percent("r"), green: percent("g"), blue: percent("b") },
            "hslClr" => ColorBase::Hsl {
                hue: element.int("hue").unwrap_or(0),
                saturation: percent("sat"),
                luminance: percent("lum"),
            },
            "sysClr" => ColorBase::System {
                name: element.attr("val").unwrap_or_default().into(),
                last: element.attr("lastClr").and_then(hex),
            },
            "schemeClr" => ColorBase::Scheme(SchemeColor::from_name(element.attr("val")?)?),
            "prstClr" => ColorBase::Preset(element.attr("val")?.into()),
            _ => return None,
        };
        let transforms: SmallVec<[ColorTransform; 2]> = element
            .elements()
            .filter_map(|child| {
                let kind = TransformKind::from_name(&child.local)?;
                let value = match kind {
                    TransformKind::Hue | TransformKind::HueOffset => child.int("val"),
                    _ => child.percent("val"),
                };
                Some(ColorTransform { kind, value: value.unwrap_or(0) })
            })
            .collect();
        Some(Self { base, transforms })
    }

    /// The color inside an element, such as `a:solidFill` or `a:highlight`.
    pub fn find(parent: &Element) -> Option<Self> {
        parent.elements().find_map(Self::read)
    }

    pub fn write(&self) -> Element {
        let mut element = match &self.base {
            ColorBase::Rgb(value) => a("srgbClr").with_attr("val", format!("{value:06X}")),
            ColorBase::LinearRgb { red, green, blue } => a("scrgbClr")
                .with_attr("r", red.to_string())
                .with_attr("g", green.to_string())
                .with_attr("b", blue.to_string()),
            ColorBase::Hsl { hue, saturation, luminance } => a("hslClr")
                .with_attr("hue", hue.to_string())
                .with_attr("sat", saturation.to_string())
                .with_attr("lum", luminance.to_string()),
            ColorBase::System { name, last } => {
                let mut element = a("sysClr").with_attr("val", &**name);
                element.put("lastClr", last.map(|last| format!("{last:06X}")));
                element
            }
            ColorBase::Scheme(color) => a("schemeClr").with_attr("val", color.name()),
            ColorBase::Preset(name) => a("prstClr").with_attr("val", &**name),
        };
        for transform in &self.transforms {
            let mut child = a(transform.kind.name());
            if transform.kind.has_value() {
                child.put("val", Some(transform.value));
            }
            element.push(child);
        }
        element
    }

    /// An element with the color in it.
    pub fn write_in(&self, ns: Ns, local: &str) -> Element {
        Element::new(ns, local).with_child(self.write())
    }
}

impl ColorScheme {
    /// Reads `a:clrScheme`. A color that is missing is the one of the Office theme.
    pub fn read(element: &Element) -> Self {
        let (none, map) = (Self::default(), ColorMap::default());
        let mut scheme = none.clone();
        scheme.name = element.attr("name").unwrap_or_default().to_owned();
        let context = ColorContext { scheme: &none, map: &map, placeholder: None };
        for slot in SchemeSlot::ALL {
            if let Some(color) = element.child_local(slot.name()).and_then(DrawingColor::find) {
                scheme.set_color(slot, color.resolve(&context));
            }
        }
        scheme
    }

    pub fn write(&self) -> Element {
        let rgb = |color: Rgba| DrawingColor::rgb(color.to_color().to_uint32());
        a("clrScheme")
            .with_attr("name", self.name.as_str())
            .with_children(SchemeSlot::ALL.map(|slot| rgb(self.color(slot)).write_in(Ns::A, slot.name())))
    }
}

const MAP_ATTRIBUTES: [&str; 12] =
    ["bg1", "tx1", "bg2", "tx2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"];

impl ColorMap {
    /// Reads the attributes of `p:clrMap`, `a:overrideClrMapping` or `c:clrMapOvr`.
    pub fn read(element: &Element) -> Self {
        let mut map = Self::default();
        let slot = |name: &str| element.attr(name).and_then(SchemeSlot::from_name);
        for (index, name) in MAP_ATTRIBUTES.iter().enumerate() {
            let Some(slot) = slot(name) else { continue };
            match index {
                0 => map.background1 = slot,
                1 => map.text1 = slot,
                2 => map.background2 = slot,
                3 => map.text2 = slot,
                _ => map.others[index - 4] = slot,
            }
        }
        map
    }

    pub fn write(&self, ns: Ns, local: &str) -> Element {
        let slots = [self.background1, self.text1, self.background2, self.text2].into_iter().chain(self.others);
        MAP_ATTRIBUTES
            .iter()
            .zip(slots)
            .fold(Element::new(ns, local), |element, (name, slot)| element.with_attr(name, slot.name()))
    }
}

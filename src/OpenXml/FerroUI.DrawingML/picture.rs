//! Pictures: which image, which part of it, how it covers a shape, and what changes its colors
//! (ECMA-376 Part 1, 20.1.8.13 and 20.1.8.14).

use crate::color::DrawingColor;
use crate::fill::{Fill, RelativeInsets, TileFlip};
use crate::xml::{a, extension, named_enum, relationship, ElementExt, Named};
use ferroui_openxml::{Element, Ns, SmallStr};
use std::sync::Arc;

named_enum! {
    /// A corner, a side or the centre of a rectangle (`ST_RectAlignment`).
    pub enum Alignment {
        TopLeft = "tl", Top = "t", TopRight = "tr", Left = "l", Center = "ctr", Right = "r", BottomLeft = "bl",
        Bottom = "b", BottomRight = "br",
    }
}

impl Alignment {
    /// The place in a rectangle of size 1: 0, 0.5 or 1 from the left and from the top.
    pub fn fraction(self) -> (f64, f64) {
        let index = self as usize;
        ((index % 3) as f64 / 2.0, (index / 3) as f64 / 2.0)
    }
}

/// A change of the colors of a picture, in the order of the document.
#[derive(Clone, Debug, PartialEq)]
pub enum PictureEffect {
    /// The opacity, in thousandths of a percent.
    Opacity(i32),
    Grayscale,
    /// Black and white at a threshold of the luminance.
    BlackAndWhite(i32),
    /// Brightness and contrast, from -100% to 100%.
    Luminance {
        brightness: i32,
        contrast: i32,
    },
    /// The luminance mapped between two colors.
    Duotone(DrawingColor, DrawingColor),
    /// A color replaced by another one, usually a transparent one.
    ColorChange {
        from: DrawingColor,
        to: DrawingColor,
        uses_alpha: bool,
    },
    /// Every color replaced, the alpha kept.
    ColorReplace(DrawingColor),
    /// A shift of hue (60,000ths of a degree) and of luminance. The saturation is changed by a part
    /// of what it is: -100 % makes gray, 100 % makes twice of it.
    Hsl {
        hue: i32,
        saturation: i32,
        luminance: i32,
    },
    /// A shift toward (positive) or away from a hue.
    Tint {
        hue: i32,
        amount: i32,
    },
    AlphaThreshold(i32),
    AlphaCeiling,
    AlphaFloor,
    AlphaInverse,
    AlphaReplace(i32),
    /// The radius in EMU.
    Blur(i64),
    /// What is not drawn, and written back as it is.
    Other(Arc<Element>),
}

impl PictureEffect {
    fn read(element: &Element) -> Option<Self> {
        let percent = |name, default| element.percent(name).unwrap_or(default);
        let color = |name| element.child_local(name).and_then(DrawingColor::find);
        let other = || PictureEffect::Other(Arc::new(element.clone()));
        Some(match &*element.local {
            "extLst" => return None,
            "alphaModFix" => PictureEffect::Opacity(percent("amt", 100_000)),
            "grayscl" => PictureEffect::Grayscale,
            "biLevel" => PictureEffect::BlackAndWhite(percent("thresh", 50_000)),
            "lum" => PictureEffect::Luminance { brightness: percent("bright", 0), contrast: percent("contrast", 0) },
            "duotone" => {
                let mut colors = element.elements().filter_map(DrawingColor::read);
                match (colors.next(), colors.next()) {
                    (Some(dark), Some(light)) => PictureEffect::Duotone(dark, light),
                    _ => other(),
                }
            }
            "clrChange" => match (color("clrFrom"), color("clrTo")) {
                (Some(from), Some(to)) => {
                    PictureEffect::ColorChange { from, to, uses_alpha: element.flag("useA").unwrap_or(true) }
                }
                _ => other(),
            },
            "clrRepl" => DrawingColor::find(element).map_or_else(other, PictureEffect::ColorReplace),
            "hsl" => PictureEffect::Hsl {
                hue: element.int("hue").unwrap_or(0),
                saturation: percent("sat", 0),
                luminance: percent("lum", 0),
            },
            "tint" => PictureEffect::Tint { hue: element.int("hue").unwrap_or(0), amount: percent("amt", 0) },
            "alphaBiLevel" => PictureEffect::AlphaThreshold(percent("thresh", 50_000)),
            "alphaCeiling" => PictureEffect::AlphaCeiling,
            "alphaFloor" => PictureEffect::AlphaFloor,
            "alphaInv" => PictureEffect::AlphaInverse,
            "alphaRepl" => PictureEffect::AlphaReplace(percent("a", 100_000)),
            "blur" => PictureEffect::Blur(element.emu("rad").unwrap_or(0)),
            _ => other(),
        })
    }

    fn write(&self) -> Element {
        let with = |local: &str, attributes: &[(&str, i64)]| {
            attributes.iter().fold(a(local), |element, (name, value)| element.with_attr(name, value.to_string()))
        };
        match self {
            PictureEffect::Opacity(amount) => with("alphaModFix", &[("amt", i64::from(*amount))]),
            PictureEffect::Grayscale => a("grayscl"),
            PictureEffect::BlackAndWhite(threshold) => with("biLevel", &[("thresh", i64::from(*threshold))]),
            PictureEffect::Luminance { brightness, contrast } => {
                let mut element = a("lum");
                element.put("bright", (*brightness != 0).then_some(*brightness));
                element.put("contrast", (*contrast != 0).then_some(*contrast));
                element
            }
            PictureEffect::Duotone(dark, light) => a("duotone").with_child(dark.write()).with_child(light.write()),
            PictureEffect::ColorChange { from, to, uses_alpha } => {
                let mut element =
                    a("clrChange").with_child(from.write_in(Ns::A, "clrFrom")).with_child(to.write_in(Ns::A, "clrTo"));
                element.put_flag("useA", (!uses_alpha).then_some(false));
                element
            }
            PictureEffect::ColorReplace(color) => color.write_in(Ns::A, "clrRepl"),
            PictureEffect::Hsl { hue, saturation, luminance } => with(
                "hsl",
                &[("hue", i64::from(*hue)), ("sat", i64::from(*saturation)), ("lum", i64::from(*luminance))],
            ),
            PictureEffect::Tint { hue, amount } => {
                with("tint", &[("hue", i64::from(*hue)), ("amt", i64::from(*amount))])
            }
            PictureEffect::AlphaThreshold(threshold) => with("alphaBiLevel", &[("thresh", i64::from(*threshold))]),
            PictureEffect::AlphaCeiling => a("alphaCeiling"),
            PictureEffect::AlphaFloor => a("alphaFloor"),
            PictureEffect::AlphaInverse => a("alphaInv"),
            PictureEffect::AlphaReplace(alpha) => with("alphaRepl", &[("a", i64::from(*alpha))]),
            PictureEffect::Blur(radius) => with("blur", &[("rad", *radius)]),
            PictureEffect::Other(element) => Element::clone(element),
        }
    }
}

const SVG_EXTENSION: &str = "{96DAC541-7B7A-43D3-8B79-37D633B846F1}";

/// `a:blip`: an image of the document and the effects on it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Blip {
    /// The relationship of an image in the package.
    pub embed: Option<SmallStr>,
    /// The relationship of an image outside.
    pub link: Option<SmallStr>,
    pub compression: Option<SmallStr>,
    pub effects: Vec<PictureEffect>,
    pub extensions: Option<Arc<Element>>,
}

impl Blip {
    pub fn embedded(relationship: impl Into<SmallStr>) -> Self {
        Self { embed: Some(relationship.into()), ..Self::default() }
    }

    pub fn read(element: &Element) -> Self {
        Self {
            embed: relationship(element, "embed"),
            link: relationship(element, "link"),
            compression: element.attr("cstate").map(SmallStr::new),
            effects: element.elements().filter_map(PictureEffect::read).collect(),
            extensions: element.extensions(),
        }
    }

    pub fn write(&self) -> Element {
        let mut element = a("blip");
        for (name, id) in [("embed", &self.embed), ("link", &self.link)] {
            if let Some(id) = id {
                element.set_attr(Ns::R, name, id.clone());
            }
        }
        element.put("cstate", self.compression.as_ref());
        for effect in &self.effects {
            element.push(effect.write());
        }
        element.push_some(self.extensions.as_deref().cloned());
        element
    }

    /// The relationship of the vector form of the picture, of which `embed` is the fallback.
    pub fn svg(&self) -> Option<&str> {
        extension(self.extensions.as_deref()?, SVG_EXTENSION)?.attr_ns(Ns::R, "embed")
    }

    pub fn set_svg(&mut self, relationship: Option<&str>) {
        let svg = relationship.map(|id| Element::new(Ns::ASVG, "svgBlip").with_attr_ns(Ns::R, "embed", id));
        let mut list = self.extensions.as_deref().cloned().unwrap_or_else(|| Element::new(Ns::A, "extLst"));
        list.children.retain(
            |node| !matches!(node, ferroui_openxml::xml::Node::Element(one) if one.attr("uri") == Some(SVG_EXTENSION)),
        );
        if let Some(svg) = svg {
            list.push(Element::new(Ns::A, "ext").with_attr("uri", SVG_EXTENSION).with_child(svg));
        }
        self.extensions = (!list.children.is_empty()).then(|| Arc::new(list));
    }

    /// Sets the opacity in the place of the ones that there are, from 0 to 1.
    pub fn set_opacity(&mut self, opacity: f64) {
        self.effects.retain(|effect| !matches!(effect, PictureEffect::Opacity(_)));
        if opacity < 1.0 {
            self.effects.push(PictureEffect::Opacity((opacity.max(0.0) * 100_000.0).round() as i32));
        }
    }

    /// The product of the opacities, from 0 to 1.
    pub fn opacity(&self) -> f64 {
        self.effects
            .iter()
            .map(|effect| match effect {
                PictureEffect::Opacity(amount) => (f64::from(*amount) / 100_000.0).clamp(0.0, 1.0),
                _ => 1.0,
            })
            .product()
    }
}

/// How a picture covers an area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PictureMode {
    /// Once, over the area inside the insets.
    Stretch(RelativeInsets),
    /// As many times as needed.
    Tile {
        /// In EMU.
        offset: (i64, i64),
        /// In thousandths of a percent.
        scale: (i32, i32),
        flip: TileFlip,
        alignment: Alignment,
    },
}

impl PictureMode {
    /// As many times as needed from the corner at the top on the left, in the size of the picture.
    pub const REPEATED: Self =
        Self::Tile { offset: (0, 0), scale: (100_000, 100_000), flip: TileFlip::None, alignment: Alignment::TopLeft };
}

/// `a:blipFill`, `p:blipFill` and `pic:blipFill`.
#[derive(Clone, Debug, PartialEq)]
pub struct PictureFill {
    pub blip: Blip,
    /// What is cut off at each side of the image; negative adds an empty margin.
    pub crop: RelativeInsets,
    pub mode: Option<PictureMode>,
    pub rotates_with_shape: Option<bool>,
    pub dpi: Option<i32>,
}

impl PictureFill {
    pub fn stretched(blip: Blip) -> Self {
        Self {
            blip,
            crop: RelativeInsets::ZERO,
            mode: Some(PictureMode::Stretch(RelativeInsets::ZERO)),
            rotates_with_shape: None,
            dpi: None,
        }
    }

    pub fn read(element: &Element) -> Self {
        let mode = element.elements().find_map(|child| match &*child.local {
            "stretch" => Some(PictureMode::Stretch(
                child.child_local("fillRect").map_or(RelativeInsets::ZERO, RelativeInsets::read),
            )),
            "tile" => Some(PictureMode::Tile {
                offset: (child.emu("tx").unwrap_or(0), child.emu("ty").unwrap_or(0)),
                scale: (child.percent("sx").unwrap_or(100_000), child.percent("sy").unwrap_or(100_000)),
                flip: child.named("flip").unwrap_or(TileFlip::None),
                alignment: child.named("algn").unwrap_or(Alignment::TopLeft),
            }),
            _ => None,
        });
        Self {
            blip: element.child_local("blip").map(Blip::read).unwrap_or_default(),
            crop: element.child_local("srcRect").map_or(RelativeInsets::ZERO, RelativeInsets::read),
            mode,
            rotates_with_shape: element.flag("rotWithShape"),
            dpi: element.int("dpi"),
        }
    }

    /// Writes the fill in a namespace: the one of DrawingML for a shape, another for a picture.
    pub fn write(&self, ns: Ns) -> Element {
        let mut element = Element::new(ns, "blipFill");
        element.put("dpi", self.dpi);
        element.put_flag("rotWithShape", self.rotates_with_shape);
        element.push(self.blip.write());
        if self.crop != RelativeInsets::ZERO {
            element.push(self.crop.write("srcRect"));
        }
        element.push_some(self.mode.map(|mode| {
            match mode {
                PictureMode::Stretch(insets) => a("stretch").with_child(insets.write("fillRect")),
                PictureMode::Tile { offset, scale, flip, alignment } => a("tile")
                    .with_attr("tx", offset.0.to_string())
                    .with_attr("ty", offset.1.to_string())
                    .with_attr("sx", scale.0.to_string())
                    .with_attr("sy", scale.1.to_string())
                    .with_attr("flip", flip.name())
                    .with_attr("algn", alignment.name()),
            }
        }));
        element
    }
}

impl From<PictureFill> for Fill {
    fn from(fill: PictureFill) -> Self {
        Fill::Picture(Box::new(fill))
    }
}

//! The properties of a run of characters (`a:rPr`, `a:defRPr`, `a:endParaRPr`).

use super::{common_fields, inherit_fields};
use crate::color::DrawingColor;
use crate::effect::Effects;
use crate::fill::{Fill, FILLS};
use crate::line::Line;
use crate::xml::{a, named_enum, relationship, set_child, ElementExt};
use ferroui_openxml::{Element, Ns, SmallStr};
use std::sync::Arc;

named_enum! {
    pub enum UnderlineKind {
        None = "none", Words = "words", Single = "sng", Double = "dbl", Heavy = "heavy", Dotted = "dotted",
        DottedHeavy = "dottedHeavy", Dash = "dash", DashHeavy = "dashHeavy", DashLong = "dashLong",
        DashLongHeavy = "dashLongHeavy", DotDash = "dotDash", DotDashHeavy = "dotDashHeavy",
        DotDotDash = "dotDotDash", DotDotDashHeavy = "dotDotDashHeavy", Wavy = "wavy", WavyHeavy = "wavyHeavy",
        WavyDouble = "wavyDbl",
    }
}

named_enum! {
    pub enum StrikeKind { None = "noStrike", Single = "sngStrike", Double = "dblStrike" }
}

named_enum! {
    pub enum TextCaps { None = "none", Small = "small", All = "all" }
}

/// A font (`a:latin`, `a:ea`, `a:cs`, `a:sym`, `a:buFont`). A name such as `+mn-lt` is a font of the
/// theme.
#[derive(Clone, Debug, PartialEq)]
pub struct TextFont {
    pub typeface: SmallStr,
    pub panose: Option<SmallStr>,
    pub pitch_family: Option<i32>,
    pub charset: Option<i32>,
}

impl TextFont {
    pub fn new(typeface: &str) -> Self {
        Self { typeface: SmallStr::new(typeface), panose: None, pitch_family: None, charset: None }
    }

    pub fn read(element: &Element) -> Self {
        Self {
            typeface: SmallStr::new(element.attr("typeface").unwrap_or_default()),
            panose: element.attr("panose").map(SmallStr::new),
            pitch_family: element.int("pitchFamily"),
            charset: element.int("charset"),
        }
    }

    pub fn write(&self, local: &str) -> Element {
        let mut element = a(local).with_attr("typeface", self.typeface.clone());
        element.put("panose", self.panose.as_ref());
        element.put("pitchFamily", self.pitch_family);
        element.put("charset", self.charset);
        element
    }
}

/// The line of an underline.
#[derive(Clone, Debug, PartialEq)]
pub enum UnderlineLine {
    /// The outline of the text.
    Text,
    Own(Line),
}

/// The fill of an underline.
#[derive(Clone, Debug, PartialEq)]
pub enum UnderlineFill {
    /// The fill of the text.
    Text,
    Own(Fill),
}

/// A click or a hover action of text or of a shape (`a:hlinkClick`, `a:hlinkMouseOver`).
#[derive(Clone, Debug, PartialEq)]
pub struct Hyperlink(Arc<Element>);

impl Hyperlink {
    /// A link to the target of a relationship. The identifier is empty for an action without one.
    pub fn new(relationship: &str, action: Option<&str>, tooltip: Option<&str>) -> Self {
        let mut element = a("hlinkClick").with_attr_ns(Ns::R, "id", relationship);
        element.put("action", action);
        element.put("tooltip", tooltip);
        Self(Arc::new(element))
    }

    pub fn read(element: &Element) -> Self {
        Self(Arc::new(element.clone()))
    }

    pub fn relationship(&self) -> Option<SmallStr> {
        relationship(&self.0, "id")
    }

    /// Lets the link use another relationship, for a text that gets to another part.
    pub fn set_relationship(&mut self, id: &str) {
        Arc::make_mut(&mut self.0).set_attr(Ns::R, "id", id);
    }

    /// What the link does, such as `ppaction://hlinksldjump`. `None` opens its target.
    pub fn action(&self) -> Option<&str> {
        self.0.attr("action").filter(|action| !action.is_empty())
    }

    pub fn tooltip(&self) -> Option<&str> {
        self.0.attr("tooltip").filter(|tooltip| !tooltip.is_empty())
    }

    /// Whether the text of the link keeps its own color, which an extension says.
    pub(super) fn keeps_color(&self, extension: &str) -> bool {
        self.0
            .child_local("extLst")
            .and_then(|extensions| crate::xml::extension(extensions, extension))
            .is_some_and(|color| color.attr("val") == Some("tx"))
    }

    /// The sound that is played with it.
    pub fn sound(&self) -> Option<SmallStr> {
        relationship(self.0.child_local("snd")?, "embed")
    }

    pub fn write(&self, local: &str) -> Element {
        let mut element = Element::clone(&self.0);
        element.local = SmallStr::new(local);
        element
    }
}

/// What a run of characters looks like. What is `None` is inherited.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CharacterProperties {
    /// The size in hundredths of a point.
    pub size: Option<i32>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<UnderlineKind>,
    pub strike: Option<StrikeKind>,
    pub caps: Option<TextCaps>,
    /// The size from which on pairs are kerned, in hundredths of a point; 0 always.
    pub kerning: Option<i32>,
    /// Room between characters in hundredths of a point.
    pub spacing: Option<i32>,
    /// How far the text is raised, in thousandths of a percent of its size.
    pub baseline: Option<i32>,
    pub language: Option<SmallStr>,
    pub alternative_language: Option<SmallStr>,
    /// No spelling errors are shown.
    pub no_proof: Option<bool>,
    pub line: Option<Arc<Line>>,
    pub fill: Option<Fill>,
    pub effects: Option<Arc<Effects>>,
    pub highlight: Option<DrawingColor>,
    pub underline_line: Option<UnderlineLine>,
    pub underline_fill: Option<UnderlineFill>,
    pub latin: Option<TextFont>,
    pub east_asian: Option<TextFont>,
    pub complex: Option<TextFont>,
    pub symbol: Option<TextFont>,
    pub click: Option<Hyperlink>,
    pub hover: Option<Hyperlink>,
    /// Attributes that only matter to the program that wrote them, such as `dirty`.
    pub other: Vec<(SmallStr, SmallStr)>,
    pub extensions: Option<Arc<Element>>,
}

const KNOWN: [&str; 12] =
    ["sz", "b", "i", "u", "strike", "cap", "kern", "spc", "baseline", "lang", "altLang", "noProof"];

impl CharacterProperties {
    /// The smallest and the largest size PowerPoint allows, in hundredths of a point.
    pub const SIZES: std::ops::RangeInclusive<i32> = 100..=400_000;

    pub fn read(element: &Element) -> Self {
        let mut properties = Self {
            size: element.int("sz"),
            bold: element.flag("b"),
            italic: element.flag("i"),
            underline: element.named("u"),
            strike: element.named("strike"),
            caps: element.named("cap"),
            kerning: element.int("kern"),
            spacing: element.int("spc"),
            baseline: element.percent("baseline"),
            language: element.attr("lang").map(SmallStr::new),
            alternative_language: element.attr("altLang").map(SmallStr::new),
            no_proof: element.flag("noProof"),
            other: element
                .attributes
                .iter()
                .filter(|attribute| {
                    attribute.ns == Ns::NONE && !KNOWN.contains(&&*attribute.local)
                        // A spelling error of the text as it was when it was saved.
                        && attribute.local != "err"
                })
                .map(|attribute| (attribute.local.clone(), attribute.value.clone()))
                .collect(),
            extensions: element.extensions(),
            ..Self::default()
        };
        for child in element.elements() {
            match &*child.local {
                "ln" => properties.line = Some(Arc::new(Line::read(child))),
                "effectLst" | "effectDag" => properties.effects = Some(Arc::new(Effects::read(child))),
                "highlight" => properties.highlight = DrawingColor::find(child),
                "uLnTx" => properties.underline_line = Some(UnderlineLine::Text),
                "uLn" => properties.underline_line = Some(UnderlineLine::Own(Line::read(child))),
                "uFillTx" => properties.underline_fill = Some(UnderlineFill::Text),
                "uFill" => {
                    properties.underline_fill = child.elements().find_map(Fill::read).map(UnderlineFill::Own);
                }
                "latin" => properties.latin = Some(TextFont::read(child)),
                "ea" => properties.east_asian = Some(TextFont::read(child)),
                "cs" => properties.complex = Some(TextFont::read(child)),
                "sym" => properties.symbol = Some(TextFont::read(child)),
                "hlinkClick" => properties.click = Some(Hyperlink::read(child)),
                "hlinkMouseOver" => properties.hover = Some(Hyperlink::read(child)),
                _ if crate::theme::is_fill(child) => properties.fill = Fill::read(child),
                _ => {}
            }
        }
        properties
    }

    /// Writes the properties as `a:rPr`, `a:defRPr` or `a:endParaRPr`.
    pub fn write(&self, local: &str) -> Element {
        let mut element = a(local);
        element.put("lang", self.language.as_ref());
        element.put("altLang", self.alternative_language.as_ref());
        element.put("sz", self.size);
        element.put_flag("b", self.bold);
        element.put_flag("i", self.italic);
        element.put_named("u", self.underline);
        element.put_named("strike", self.strike);
        element.put("kern", self.kerning);
        element.put_named("cap", self.caps);
        element.put("spc", self.spacing);
        element.put("baseline", self.baseline);
        element.put_flag("noProof", self.no_proof);
        for (name, value) in &self.other {
            element.set_attr(Ns::NONE, name, value.clone());
        }
        element.push_some(self.line.as_ref().map(|line| line.write("ln")));
        element.push_some(self.fill.as_ref().map(Fill::write));
        element.push_some(self.effects.as_ref().map(|effects| effects.write()));
        element.push_some(self.highlight.as_ref().map(|color| a("highlight").with_child(color.write())));
        element.push_some(self.underline_line.as_ref().map(|line| match line {
            UnderlineLine::Text => a("uLnTx"),
            UnderlineLine::Own(line) => line.write("uLn"),
        }));
        element.push_some(self.underline_fill.as_ref().map(|fill| match fill {
            UnderlineFill::Text => a("uFillTx"),
            UnderlineFill::Own(fill) => a("uFill").with_child(fill.write()),
        }));
        let fonts = [(&self.latin, "latin"), (&self.east_asian, "ea"), (&self.complex, "cs"), (&self.symbol, "sym")];
        for (font, name) in fonts {
            element.push_some(font.as_ref().map(|font| font.write(name)));
        }
        element.push_some(self.click.as_ref().map(|link| link.write("hlinkClick")));
        element.push_some(self.hover.as_ref().map(|link| link.write("hlinkMouseOver")));
        element.push_some(self.extensions.as_deref().cloned());
        element
    }

    /// Takes from `base` what these properties do not say. Links are not inherited.
    pub fn inherit(&mut self, base: &Self) {
        inherit_fields!(self, base;
            size, bold, italic, underline, strike, caps, kerning, spacing, baseline, language,
            alternative_language, no_proof, fill, effects, highlight, underline_line, underline_fill, latin,
            east_asian, complex, symbol,
        );
        match (&mut self.line, &base.line) {
            (Some(own), Some(base)) if own.width.is_none() || own.fill.is_none() => Arc::make_mut(own).inherit(base),
            (own @ None, base) => own.clone_from(base),
            _ => {}
        }
    }

    /// The same with the values that stand for what is not said, where there is one.
    pub fn completed(&self) -> Self {
        let mut complete = self.clone();
        complete.size.get_or_insert(1_800);
        complete.bold.get_or_insert(false);
        complete.italic.get_or_insert(false);
        complete.underline.get_or_insert(UnderlineKind::None);
        complete.strike.get_or_insert(StrikeKind::None);
        complete.caps.get_or_insert(TextCaps::None);
        complete.spacing.get_or_insert(0);
        complete.baseline.get_or_insert(0);
        complete
    }

    /// Forgets what is not the same in `other`, for what several characters have in common.
    pub fn keep_common(&mut self, other: &Self) {
        common_fields!(self, other;
            size, bold, italic, underline, strike, caps, kerning, spacing, baseline, language,
            alternative_language, no_proof, line, fill, effects, highlight, underline_line, underline_fill,
            latin, east_asian, complex, symbol, click, hover, extensions,
        );
    }

    /// Takes over what `change` says and leaves the rest as it is.
    pub fn apply(&mut self, change: &Self) {
        let mut merged = change.clone();
        merged.inherit(self);
        merged.click = change.click.clone().or_else(|| self.click.take());
        merged.hover = change.hover.clone().or_else(|| self.hover.take());
        merged.other = std::mem::take(&mut self.other);
        merged.extensions = change.extensions.clone().or_else(|| self.extensions.take());
        *self = merged;
    }

    /// The size in points; 18 where nothing says one.
    pub fn points(&self) -> f64 {
        f64::from(self.size.unwrap_or(1_800)) / 100.0
    }

    /// Changes the fill of an element of this type and leaves the rest as it is.
    pub fn set_fill_in(element: &mut Element, fill: Option<&Fill>) {
        const ORDER: [&str; 20] = [
            "ln",
            "noFill",
            "solidFill",
            "gradFill",
            "blipFill",
            "pattFill",
            "grpFill",
            "effectLst",
            "effectDag",
            "highlight",
            "uLnTx",
            "uLn",
            "uFillTx",
            "uFill",
            "latin",
            "ea",
            "cs",
            "sym",
            "hlinkClick",
            "hlinkMouseOver",
        ];
        set_child(element, &ORDER, &FILLS, fill.map(Fill::write));
    }
}

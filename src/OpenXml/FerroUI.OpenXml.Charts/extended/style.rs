//! How the parts of a chart look that say nothing themselves: what the style part beside the chart
//! has for them ([MS-ODRAWXML] 2.23.3, `cs:chartStyle`), or what Office takes without one.

use super::c;
use crate::looks::{self, Place};
use ferroui_openxml::xml::{Element, Node};
use ferroui_openxml::Ns;

pub(super) struct Style<'a> {
    /// `cs:chartStyle`.
    pub part: Option<&'a Element>,
    /// The kind of the chart, as the file names it.
    pub layout: &'a str,
}

/// What a child is one of several for: an element has only one fill.
fn slot(name: &str) -> &str {
    match name {
        "noFill" | "solidFill" | "gradFill" | "blipFill" | "pattFill" | "grpFill" => "fill",
        "effectLst" | "effectDag" => "effect",
        "prstDash" | "custDash" => "dash",
        "round" | "bevel" | "miter" => "join",
        "custGeom" | "prstGeom" => "geometry",
        name => name,
    }
}

/// What an element says over what it inherits.
pub(super) fn over(mut base: Element, own: &Element) -> Element {
    for attribute in &own.attributes {
        base.set_attr(attribute.ns, &attribute.local, attribute.value.clone());
    }
    for child in own.elements() {
        let same = base.elements_mut().find(|old| slot(&old.local) == slot(&child.local));
        match same {
            Some(old) if child.local == "ln" => *old = over(old.clone(), child),
            Some(old) => *old = child.clone(),
            None => base.push(child.clone()),
        }
    }
    base
}

/// `c:txPr` with one paragraph.
fn text(body: Element, paragraph: Element, characters: Element) -> Element {
    let end = Element::new(Ns::A, "endParaRPr").with_attr("lang", "en-US");
    c("txPr")
        .with_child(body)
        .with_child(Element::new(Ns::A, "lstStyle"))
        .with_child(Element::new(Ns::A, "p").with_child(paragraph.with_child(characters)).with_child(end))
}

/// The text properties with everything that they say of the characters in one place. Excel writes it
/// to the end of the paragraph.
pub(super) fn gathered(own: &Element) -> Element {
    let mut all = own.clone();
    for paragraph in all.elements_mut().filter(|child| child.local == "p") {
        let end = match paragraph.child(Ns::A, "r") {
            Some(_) => None,
            None => paragraph.child(Ns::A, "endParaRPr").cloned(),
        };
        let Some(end) =
            end.filter(|end| end.attributes.iter().any(|attribute| attribute.local != "lang") || !end.children.is_empty())
        else {
            continue;
        };
        let language = end.attr("lang").map(str::to_owned);
        paragraph.children.retain(|node| !matches!(node, Node::Element(child) if child.local == "endParaRPr"));
        if paragraph.child(Ns::A, "pPr").is_none() {
            paragraph.children.insert(0, Node::Element(Element::new(Ns::A, "pPr")));
        }
        if let Some(properties) = paragraph.child_mut(Ns::A, "pPr") {
            let mut characters = super::renamed(&end, Ns::A, "defRPr");
            characters.remove_attr(Ns::NONE, "lang");
            match properties.child_mut(Ns::A, "defRPr") {
                Some(own) => *own = over(own.clone(), &characters),
                None => properties.push(characters),
            }
        }
        let end = Element::new(Ns::A, "endParaRPr").with_attr("lang", language.as_deref().unwrap_or("en-US"));
        paragraph.push(end);
    }
    all
}

fn characters_of(text: &Element) -> Option<&Element> {
    text.child(Ns::A, "p")?.child(Ns::A, "pPr")?.child(Ns::A, "defRPr")
}

impl Style<'_> {
    /// `c:spPr` for an object such as `gridlineMajor`.
    fn base_shape(&self, object: &str) -> Option<Element> {
        if let Some(part) = self.part {
            // Office draws the axis of the values like the other one, whatever its style says.
            let object = if object == "valueAxis" { "categoryAxis" } else { object };
            let own = part.child_local(object).and_then(|object| object.child_local("spPr"));
            if object != "plotArea" || own.is_some() {
                return own.map(|own| super::renamed(own, Ns::C, "spPr"));
            }
        }
        match object {
            // Without a format of its own it is not filled, as it is in the other charts.
            "plotArea" => Some(c("spPr").with_child(Element::new(Ns::A, "noFill"))),
            "seriesLine" => looks::connectors().child(Ns::C, "spPr").cloned(),
            "chartArea" => looks::chart_space(Place::Worksheet, false).child(Ns::C, "spPr").cloned(),
            "categoryAxis" | "valueAxis" | "gridlineMajor" => Some(looks::fragment(&looks::thin_line(15))),
            "gridlineMinor" => Some(looks::fragment(&looks::thin_line(5))),
            _ => None,
        }
    }

    fn base_text(&self, object: &str) -> Option<Element> {
        if let Some(part) = self.part {
            let own = part.child_local(object)?;
            let mut characters = own.child_local("defRPr").map(|own| super::renamed(own, Ns::A, "defRPr"));
            let characters = characters.get_or_insert_with(|| Element::new(Ns::A, "defRPr"));
            if characters.attr("b").is_none() {
                characters.set_attr(Ns::NONE, "b", "0");
            }
            if let Some(color) = own.child_local("fontRef").and_then(|font| font.elements().next()) {
                let fill = Element::new(Ns::A, "solidFill").with_child(color.clone());
                characters.children.insert(0, Node::Element(fill));
            }
            return Some(text(Element::new(Ns::A, "bodyPr"), Element::new(Ns::A, "pPr"), characters.clone()));
        }
        let size = match object {
            "title" => 1400,
            "axisTitle" => 1000,
            _ => 900,
        };
        let mut text = looks::text_properties(size, None);
        if object == "dataLabel" {
            let color = match self.layout {
                "treemap" | "sunburst" => r#"<a:schemeClr val="bg1"/>"#.to_owned(),
                _ => looks::soft(75),
            };
            text = text.replace(&looks::soft(65), &color);
        }
        Some(looks::fragment(&text))
    }

    /// What an object is filled and framed with.
    pub fn shape(&self, object: &str, own: Option<&Element>) -> Option<Element> {
        match (self.base_shape(object), own) {
            (Some(base), Some(own)) => Some(over(base, own)),
            (base, own) => base.or_else(|| own.map(|own| super::renamed(own, Ns::C, "spPr"))),
        }
    }

    /// How the text of an object looks. Excel writes it into the properties of the end of the
    /// paragraph.
    pub fn text(&self, object: &str, own: Option<&Element>) -> Option<Element> {
        let Some(base) = self.base_text(object) else {
            return own.map(|own| super::renamed(&gathered(own), Ns::C, "txPr"));
        };
        let Some(own) = own.map(gathered) else { return Some(base) };
        let mut characters = characters_of(&base).cloned()?;
        let paragraph = own.child(Ns::A, "p");
        let run = paragraph.and_then(|paragraph| paragraph.child(Ns::A, "r")?.child(Ns::A, "rPr"));
        for own in [characters_of(&own), run].into_iter().flatten() {
            characters = over(characters, own);
        }
        let body = base.child(Ns::A, "bodyPr").cloned().unwrap_or_default();
        let body = own.child(Ns::A, "bodyPr").map_or_else(|| body.clone(), |own| over(body.clone(), own));
        let properties = paragraph.and_then(|paragraph| paragraph.child(Ns::A, "pPr"));
        let properties = properties.map_or_else(|| Element::new(Ns::A, "pPr"), |own| super::without(own, &["defRPr"]));
        Some(text(body, properties, characters))
    }
}

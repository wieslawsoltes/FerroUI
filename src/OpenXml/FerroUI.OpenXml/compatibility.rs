//! Markup compatibility and extensibility (ECMA-376 part 3): which of several contents a reader
//! takes.

use crate::{Element, Ns};

/// The content of an `mc:AlternateContent` for a reader that understands the namespaces
/// `understands` says: the first choice whose requirements it meets, or the fallback.
pub fn select(alternate: &Element, understands: impl Fn(Ns) -> bool) -> Option<&Element> {
    alternate
        .children_named(Ns::MC, "Choice")
        .find(|choice| meets(choice, &understands))
        .or_else(|| fallback(alternate))
}

pub fn fallback(alternate: &Element) -> Option<&Element> {
    alternate.child(Ns::MC, "Fallback")
}

fn meets(choice: &Element, understands: &impl Fn(Ns) -> bool) -> bool {
    let Some(requires) = choice.attr("Requires") else {
        return false;
    };
    requires.split_ascii_whitespace().all(|prefix| {
        choice
            .declarations
            .iter()
            .find(|(declared, _)| declared == prefix)
            .is_some_and(|(_, ns)| understands(*ns))
    })
}

/// An `mc:AlternateContent` with a choice that requires one namespace, and a fallback.
pub fn alternate(requires: Ns, choice: Element, fallback: Option<Element>) -> Element {
    let mut alternate = Element::new(Ns::MC, "AlternateContent").with_child(
        Element::new(Ns::MC, "Choice")
            .with_declaration(requires)
            .with_attr("Requires", requires.prefix())
            .with_child(choice),
    );
    if let Some(fallback) = fallback {
        alternate.push(Element::new(Ns::MC, "Fallback").with_child(fallback));
    }
    alternate
}

/// The versions of the markup for the kinds of charts that came with Office 2016: what each of them
/// is called, its namespace, and the layouts that are only in it. All others are in the first one.
const CHART_VERSIONS: [(&str, &str, &[&str]); 3] = [
    (
        "cx4",
        "http://schemas.microsoft.com/office/drawing/2016/5/10/chartex",
        &["regionMap"],
    ),
    (
        "cx2",
        "http://schemas.microsoft.com/office/drawing/2015/10/21/chartex",
        &["funnel"],
    ),
    (
        "cx1",
        "http://schemas.microsoft.com/office/drawing/2015/9/8/chartex",
        &[],
    ),
];

/// The namespace that the choice with the frame of a chart (`cx:chart`) requires, from the part
/// with the chart (`cx:chartSpace`). The frame of an older kind (`c:chartSpace`) is in no choice.
pub fn chart_requirement(space: &Element) -> Option<Ns> {
    if !space.is(Ns::CX, "chartSpace") {
        return None;
    }
    let has = |layouts: &[&str]| {
        let mut is_there = layouts.is_empty();
        space.visit(&mut |element| {
            let layout = element.attr("layoutId");
            is_there |= element.is(Ns::CX, "series")
                && layout.is_some_and(|layout| layouts.contains(&layout));
        });
        is_there
    };
    let version = CHART_VERSIONS.iter().find(|(_, _, layouts)| has(layouts));
    version.map(|(prefix, uri, _)| Ns::intern(uri, prefix))
}

/// Whether a choice that requires `ns` has the frame of a chart that came with Office 2016, other
/// than a map, whose borders are not in the file.
pub fn is_chart_requirement(ns: Ns) -> bool {
    let uri = ns.uri();
    ns == Ns::CX || CHART_VERSIONS[1..].iter().any(|known| *known.1 == *uri)
}

/// Replaces every `mc:AlternateContent` below `element` by the content [`select`] takes.
pub fn resolve(element: &mut Element, understands: &dyn Fn(Ns) -> bool) {
    use crate::xml::Node;
    let mut index = 0;
    while index < element.children.len() {
        if let Node::Element(child) = &mut element.children[index] {
            if child.is(Ns::MC, "AlternateContent") {
                let content = select(child, understands)
                    .map(|taken| taken.children.clone())
                    .unwrap_or_default();
                element.children.splice(index..=index, content);
                continue;
            }
            resolve(child, understands);
        }
        index += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chart_requires_the_version_with_its_kind() {
        let space = |ns: &str, layout: &str| {
            let text = format!(
                r#"<x:chartSpace xmlns:x="{ns}"><x:series layoutId="{layout}"/></x:chartSpace>"#
            );
            chart_requirement(&Element::parse(&text).unwrap())
        };
        let new = Ns::CX.uri();
        let of_kind = |layout: &str| {
            let required = space(&new, layout).unwrap();
            (required.prefix().to_string(), is_chart_requirement(required))
        };
        assert_eq!(of_kind("waterfall"), ("cx1".to_owned(), true));
        assert_eq!(of_kind("funnel"), ("cx2".to_owned(), true));
        assert_eq!(of_kind("regionMap"), ("cx4".to_owned(), false));
        assert_eq!(space(&Ns::C.uri(), "funnel"), None);
        assert!(!is_chart_requirement(Ns::WPS));
    }

    #[test]
    fn the_first_choice_that_is_understood_is_taken() {
        let element = alternate(
            Ns::WPS,
            Element::new(Ns::WPS, "wsp"),
            Some(Element::new(Ns::V, "shape")),
        );
        let read = Element::parse(&element.to_xml()).unwrap();
        assert!(select(&read, |ns| ns == Ns::WPS)
            .unwrap()
            .child(Ns::WPS, "wsp")
            .is_some());
        assert!(select(&read, |_| false)
            .unwrap()
            .child(Ns::V, "shape")
            .is_some());
        let mut root =
            Element::new(Ns::W, "r").with_child(Element::new(Ns::W, "x").with_child(read));
        resolve(&mut root, &|_| false);
        assert!(root
            .path(Ns::W, &["x"])
            .unwrap()
            .child(Ns::V, "shape")
            .is_some());
    }
}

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

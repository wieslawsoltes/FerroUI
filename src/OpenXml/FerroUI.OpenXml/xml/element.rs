use super::{Reader, Writer};
use crate::{Ns, Result, SmallStr};
use std::hash::{Hash, Hasher};

/// An attribute of an [`Element`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Attribute {
    pub ns: Ns,
    pub local: SmallStr,
    pub value: SmallStr,
}

/// The content of an [`Element`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Node {
    Element(Element),
    Text(SmallStr),
}

/// An element with everything in it, as plain data: small parts, and the markup of a part that is
/// kept as it is because nothing interprets it.
#[derive(Clone, Debug, Default)]
pub struct Element {
    pub ns: Ns,
    pub local: SmallStr,
    /// The namespaces declared at this element, with their prefixes. They carry no meaning beside
    /// the names (equality leaves them out); the writer keeps them.
    pub declarations: Vec<(SmallStr, Ns)>,
    pub attributes: Vec<Attribute>,
    pub children: Vec<Node>,
}

impl PartialEq for Element {
    fn eq(&self, other: &Self) -> bool {
        self.ns == other.ns
            && self.local == other.local
            && self.attributes == other.attributes
            && self.children == other.children
    }
}
impl Eq for Element {}
impl Hash for Element {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.ns.hash(state);
        self.local.hash(state);
        self.attributes.hash(state);
        self.children.hash(state);
    }
}

impl Element {
    pub fn new(ns: Ns, local: &str) -> Self {
        Self {
            ns,
            local: local.into(),
            ..Self::default()
        }
    }

    /// Reads the root element of a part.
    pub fn parse(text: &str) -> Result<Self> {
        let mut reader = Reader::new(text);
        reader.root()?;
        let root = reader.read_element()?;
        reader.next()?;
        Ok(root)
    }

    /// Reads the root element of the bytes of a part.
    pub fn parse_bytes(bytes: &[u8]) -> Result<Self> {
        Self::parse(&super::decode(bytes)?)
    }

    pub fn is(&self, ns: Ns, local: &str) -> bool {
        self.ns == ns && self.local == local
    }

    /// The element as the text of a part, with the XML declaration.
    pub fn to_part(&self) -> Vec<u8> {
        let mut writer = Writer::part();
        writer.element(self);
        writer.finish()
    }

    /// The element as text, without the XML declaration.
    pub fn to_xml(&self) -> String {
        let mut writer = Writer::new();
        writer.element(self);
        String::from_utf8(writer.finish()).unwrap_or_default()
    }

    // Building.

    pub fn with_attr(mut self, local: &str, value: impl Into<SmallStr>) -> Self {
        self.set_attr(Ns::NONE, local, value);
        self
    }

    pub fn with_attr_ns(mut self, ns: Ns, local: &str, value: impl Into<SmallStr>) -> Self {
        self.set_attr(ns, local, value);
        self
    }

    pub fn with_child(mut self, child: Element) -> Self {
        self.push(child);
        self
    }

    pub fn with_children(mut self, children: impl IntoIterator<Item = Element>) -> Self {
        self.children
            .extend(children.into_iter().map(Node::Element));
        self
    }

    pub fn with_text(mut self, text: impl Into<SmallStr>) -> Self {
        self.children.push(Node::Text(text.into()));
        self
    }

    pub fn with_declaration(mut self, ns: Ns) -> Self {
        self.declarations.push((ns.prefix(), ns));
        self
    }

    pub fn push(&mut self, child: Element) {
        self.children.push(Node::Element(child));
    }

    /// Sets an attribute, replacing the value it has.
    pub fn set_attr(&mut self, ns: Ns, local: &str, value: impl Into<SmallStr>) {
        let value = value.into();
        match self
            .attributes
            .iter_mut()
            .find(|attribute| attribute.ns == ns && attribute.local == local)
        {
            Some(attribute) => attribute.value = value,
            None => self.attributes.push(Attribute {
                ns,
                local: local.into(),
                value,
            }),
        }
    }

    pub fn remove_attr(&mut self, ns: Ns, local: &str) -> Option<SmallStr> {
        let index = self
            .attributes
            .iter()
            .position(|attribute| attribute.ns == ns && attribute.local == local)?;
        Some(self.attributes.remove(index).value)
    }

    // Reading.

    /// The value of the attribute `local`, whichever namespace it is in.
    pub fn attr(&self, local: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|attribute| attribute.local == local)
            .map(|attribute| attribute.value.as_str())
    }

    pub fn attr_ns(&self, ns: Ns, local: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|attribute| attribute.ns == ns && attribute.local == local)
            .map(|attribute| attribute.value.as_str())
    }

    /// The child elements.
    pub fn elements(&self) -> impl DoubleEndedIterator<Item = &Element> {
        self.children.iter().filter_map(|node| match node {
            Node::Element(element) => Some(element),
            Node::Text(_) => None,
        })
    }

    pub fn elements_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut Element> {
        self.children.iter_mut().filter_map(|node| match node {
            Node::Element(element) => Some(element),
            Node::Text(_) => None,
        })
    }

    /// The first child of that name.
    pub fn child(&self, ns: Ns, local: &str) -> Option<&Element> {
        self.elements().find(|element| element.is(ns, local))
    }

    pub fn child_mut(&mut self, ns: Ns, local: &str) -> Option<&mut Element> {
        self.elements_mut().find(|element| element.is(ns, local))
    }

    /// The first child of that local name, whichever namespace it is in.
    pub fn child_local(&self, local: &str) -> Option<&Element> {
        self.elements().find(|element| element.local == local)
    }

    pub fn children_named<'e>(
        &'e self,
        ns: Ns,
        local: &'e str,
    ) -> impl DoubleEndedIterator<Item = &'e Element> {
        self.elements().filter(move |element| element.is(ns, local))
    }

    /// The element at the end of a path of first children of one namespace.
    pub fn path(&self, ns: Ns, path: &[&str]) -> Option<&Element> {
        path.iter()
            .try_fold(self, |element, local| element.child(ns, local))
    }

    /// The attribute `val` of the child `local`, as most properties are written.
    pub fn child_val(&self, ns: Ns, local: &str) -> Option<&str> {
        self.child(ns, local)?.attr("val")
    }

    /// The first element of that name among the descendants, in document order.
    pub fn descendant(&self, ns: Ns, local: &str) -> Option<&Element> {
        self.elements().find_map(|element| {
            if element.is(ns, local) {
                Some(element)
            } else {
                element.descendant(ns, local)
            }
        })
    }

    /// Calls `visit` for this element and every descendant, in document order.
    pub fn visit<'e>(&'e self, visit: &mut dyn FnMut(&'e Element)) {
        visit(self);
        for element in self.elements() {
            element.visit(visit);
        }
    }

    /// Calls `visit` for this element and every descendant, each before its content.
    pub fn visit_mut(&mut self, visit: &mut dyn FnMut(&mut Element)) {
        visit(self);
        for element in self.elements_mut() {
            element.visit_mut(visit);
        }
    }

    /// The text of the element and its descendants.
    pub fn text(&self) -> String {
        let mut out = String::new();
        self.append_text(&mut out);
        out
    }

    fn append_text(&self, out: &mut String) {
        for node in &self.children {
            match node {
                Node::Element(element) => element.append_text(out),
                Node::Text(text) => out.push_str(text),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_element_reads_back_as_it_was_built() {
        let element = Element::new(Ns::W, "p")
            .with_attr_ns(Ns::W14, "paraId", "01234567")
            .with_child(
                Element::new(Ns::W, "pPr").with_child(Element::new(Ns::W, "jc").with_attr_ns(
                    Ns::W,
                    "val",
                    "center",
                )),
            )
            .with_child(
                Element::new(Ns::W, "r").with_child(
                    Element::new(Ns::W, "t")
                        .with_attr_ns(Ns::XML, "space", "preserve")
                        .with_text(" a & <b> \u{1F600} "),
                ),
            );
        let text = element.to_xml();
        let read = Element::parse(&text).unwrap();
        assert_eq!(read, element, "{text}");
        assert_eq!(
            read.path(Ns::W, &["pPr", "jc"]).unwrap().attr("val"),
            Some("center")
        );
        assert_eq!(
            read.child(Ns::W, "pPr").unwrap().child_val(Ns::W, "jc"),
            Some("center")
        );
        assert_eq!(read.text(), " a & <b> \u{1F600} ");
        assert!(read.descendant(Ns::W, "t").is_some());
    }

    #[test]
    fn indentation_is_not_content_but_the_space_of_a_text_is() {
        let element = Element::parse("<a>\n  <b> </b>\n  <c/>\n</a>").unwrap();
        assert_eq!(element.children.len(), 2);
        assert_eq!(element.child_local("b").unwrap().text(), " ");
    }

    #[test]
    fn prefixes_named_in_values_stay_declared() {
        let text = "<r xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" xmlns:q=\"urn:q\"><mc:AlternateContent><mc:Choice Requires=\"q\"><q:x/></mc:Choice></mc:AlternateContent></r>";
        let root = Element::parse(text).unwrap();
        let alternate = root.child(Ns::MC, "AlternateContent").unwrap();
        let again = Element::parse(&alternate.to_xml()).unwrap();
        let choice = again.child(Ns::MC, "Choice").unwrap();
        assert_eq!(
            choice
                .declarations
                .iter()
                .filter(|(prefix, _)| *prefix == *"q")
                .count(),
            1
        );
    }
}

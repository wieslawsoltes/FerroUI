use super::{escape::escape_attribute, escape::escape_text, Element, Node};
use crate::{Ns, SmallStr};

/// Writes XML without building a tree. A namespace that no element around declares is declared
/// where it is first used, with its usual prefix.
pub struct Writer {
    out: Vec<u8>,
    /// Where the name of each open element is in `out`.
    open: Vec<(usize, usize)>,
    scopes: Vec<(SmallStr, Ns, usize)>,
    /// The start tag of the last element is not closed yet: attributes may follow.
    in_tag: bool,
    strict: bool,
}

impl Default for Writer {
    fn default() -> Self {
        Self::new()
    }
}

impl Writer {
    pub fn new() -> Self {
        Self {
            out: Vec::new(),
            open: Vec::new(),
            scopes: Vec::new(),
            in_tag: false,
            strict: false,
        }
    }

    /// A writer of a whole part: it begins with the XML declaration.
    pub fn part() -> Self {
        let mut writer = Self::new();
        writer.out.extend_from_slice(
            b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n",
        );
        writer
    }

    /// Writes the names that the namespaces have in the Strict form of ISO/IEC 29500. This is for
    /// a whole part, so it comes before the first element.
    pub fn set_strict(&mut self, strict: bool) {
        self.strict = strict;
    }

    /// The bytes written. Elements still open are ended.
    pub fn finish(mut self) -> Vec<u8> {
        while !self.open.is_empty() {
            self.end();
        }
        self.out
    }

    /// The number of bytes written so far.
    pub fn len(&self) -> usize {
        self.out.len()
    }

    pub fn is_empty(&self) -> bool {
        self.out.is_empty()
    }

    fn close_tag(&mut self) {
        if self.in_tag {
            self.out.push(b'>');
            self.in_tag = false;
        }
    }

    /// The prefix in scope for `ns`; `None` when no element declares it.
    fn prefix_of(&self, ns: Ns, attribute: bool) -> Option<SmallStr> {
        if ns == Ns::XML {
            return Some("xml".into());
        }
        self.scopes
            .iter()
            .rev()
            .enumerate()
            .find_map(|(distance, (prefix, bound, _))| {
                let hidden = || {
                    let newer = self.scopes.len() - distance..;
                    self.scopes[newer]
                        .iter()
                        .any(|(other, _, _)| other == prefix)
                };
                (*bound == ns && !(attribute && prefix.is_empty()) && !hidden())
                    .then(|| prefix.clone())
            })
    }

    fn free_prefix(&self, ns: Ns) -> SmallStr {
        let wanted = ns.prefix();
        let taken = |prefix: &str| self.scopes.iter().any(|(other, _, _)| *other == *prefix);
        if !wanted.is_empty() && !taken(&wanted) {
            return wanted;
        }
        let stem = if wanted.is_empty() { "ns" } else { &wanted };
        (1..)
            .map(|number| SmallStr::from(format!("{stem}{number}")))
            .find(|prefix| !taken(prefix))
            .unwrap_or_default()
    }

    fn write_declaration(&mut self, prefix: &str, ns: Ns) {
        self.out.extend_from_slice(if prefix.is_empty() {
            b" xmlns"
        } else {
            b" xmlns:"
        });
        self.out.extend_from_slice(prefix.as_bytes());
        self.out.extend_from_slice(b"=\"");
        let other = self.strict.then(|| ns.strict_uri()).flatten();
        match other {
            Some(name) => escape_attribute(&mut self.out, &name),
            None => escape_attribute(&mut self.out, &ns.uri()),
        }
        self.out.push(b'"');
    }

    /// Starts an element.
    pub fn start(&mut self, ns: Ns, local: &str) -> &mut Self {
        self.start_with(ns, local, &[])
    }

    /// Starts an element that declares namespaces: the root of a part. The element itself may be in
    /// one of them.
    pub fn start_with(
        &mut self,
        ns: Ns,
        local: &str,
        declarations: &[(SmallStr, Ns)],
    ) -> &mut Self {
        self.close_tag();
        let depth = self.open.len() + 1;
        self.scopes.extend(
            declarations
                .iter()
                .map(|(prefix, ns)| (prefix.clone(), *ns, depth)),
        );
        let mut undeclared = None;
        let prefix = if ns == Ns::NONE {
            // No prefix means the default namespace, which has to be none here.
            let default = self
                .scopes
                .iter()
                .rev()
                .find(|(prefix, _, _)| prefix.is_empty());
            if default.is_some_and(|(_, bound, _)| *bound != Ns::NONE) {
                undeclared = Some(SmallStr::EMPTY);
            }
            SmallStr::EMPTY
        } else {
            self.prefix_of(ns, false).unwrap_or_else(|| {
                let prefix = self.free_prefix(ns);
                undeclared = Some(prefix.clone());
                prefix
            })
        };
        self.out.push(b'<');
        let name = self.out.len();
        if !prefix.is_empty() {
            self.out.extend_from_slice(prefix.as_bytes());
            self.out.push(b':');
        }
        self.out.extend_from_slice(local.as_bytes());
        self.open.push((name, self.out.len()));
        self.in_tag = true;
        for (prefix, ns) in declarations {
            self.write_declaration(prefix, *ns);
        }
        if let Some(prefix) = undeclared {
            self.write_declaration(&prefix, ns);
            self.scopes.push((prefix, ns, depth));
        }
        self
    }

    /// Writes an attribute without a namespace of the element just started.
    pub fn attr(&mut self, local: &str, value: &str) -> &mut Self {
        self.attr_ns(Ns::NONE, local, value)
    }

    pub fn attr_ns(&mut self, ns: Ns, local: &str, value: &str) -> &mut Self {
        debug_assert!(self.in_tag, "an attribute after the content of its element");
        if ns == Ns::NONE {
            self.out.push(b' ');
        } else {
            let prefix = self.prefix_of(ns, true).unwrap_or_else(|| {
                let prefix = self.free_prefix(ns);
                self.write_declaration(&prefix, ns);
                self.scopes.push((prefix.clone(), ns, self.open.len()));
                prefix
            });
            self.out.push(b' ');
            self.out.extend_from_slice(prefix.as_bytes());
            self.out.push(b':');
        }
        self.out.extend_from_slice(local.as_bytes());
        self.out.extend_from_slice(b"=\"");
        escape_attribute(&mut self.out, value);
        self.out.push(b'"');
        self
    }

    pub fn attr_int(&mut self, ns: Ns, local: &str, value: i64) -> &mut Self {
        let mut digits = [0u8; 20];
        let mut at = digits.len();
        let mut rest = value.unsigned_abs();
        loop {
            at -= 1;
            digits[at] = b'0' + (rest % 10) as u8;
            rest /= 10;
            if rest == 0 {
                break;
            }
        }
        if value < 0 {
            at -= 1;
            digits[at] = b'-';
        }
        self.attr_ns(
            ns,
            local,
            std::str::from_utf8(&digits[at..]).unwrap_or_default(),
        )
    }

    /// Writes text into the element.
    pub fn text(&mut self, text: &str) -> &mut Self {
        self.close_tag();
        escape_text(&mut self.out, text);
        self
    }

    /// Ends the element started last.
    pub fn end(&mut self) -> &mut Self {
        let depth = self.open.len();
        let Some((start, end)) = self.open.pop() else {
            return self;
        };
        if self.in_tag {
            self.out.extend_from_slice(b"/>");
            self.in_tag = false;
        } else {
            self.out.extend_from_slice(b"</");
            self.out.extend_from_within(start..end);
            self.out.push(b'>');
        }
        while self
            .scopes
            .last()
            .is_some_and(|(_, _, declared)| *declared == depth)
        {
            self.scopes.pop();
        }
        self
    }

    /// Writes an element with its content.
    pub fn element(&mut self, element: &Element) -> &mut Self {
        self.open(element);
        for node in &element.children {
            match node {
                Node::Element(child) => {
                    self.element(child);
                }
                Node::Text(text) => {
                    self.text(text);
                }
            }
        }
        self.end()
    }

    /// Starts an element with its declarations and attributes. Its content is up to the caller.
    pub fn open(&mut self, element: &Element) -> &mut Self {
        // A declaration the elements around already make is not repeated.
        let needed: Vec<_> = element
            .declarations
            .iter()
            .filter(|(prefix, ns)| {
                self.scopes
                    .iter()
                    .rev()
                    .find(|(other, _, _)| other == prefix)
                    .map(|(_, bound, _)| bound)
                    != Some(ns)
            })
            .cloned()
            .collect();
        self.start_with(element.ns, &element.local, &needed);
        for attribute in &element.attributes {
            self.attr_ns(attribute.ns, &attribute.local, &attribute.value);
        }
        self
    }

    /// Writes an element that only has the attribute `val`, in the namespace of the element: the
    /// form of most properties of WordprocessingML.
    pub fn val(&mut self, ns: Ns, local: &str, value: &str) -> &mut Self {
        self.start(ns, local).attr_ns(ns, "val", value).end()
    }

    /// Writes an element without attributes and content.
    pub fn empty(&mut self, ns: Ns, local: &str) -> &mut Self {
        self.start(ns, local).end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn namespaces_are_declared_where_they_are_first_used() {
        let mut writer = Writer::new();
        writer.start_with(Ns::W, "document", &[("w".into(), Ns::W)]);
        writer
            .start(Ns::W, "p")
            .attr_ns(Ns::W14, "paraId", "1")
            .attr_int(Ns::W, "n", -12)
            .end();
        writer.val(Ns::W, "jc", "a\"b").empty(Ns::W, "br").text("<");
        let text = String::from_utf8(writer.finish()).unwrap();
        let (w, w14) = (Ns::W.uri(), Ns::W14.uri());
        assert_eq!(
            text,
            format!("<w:document xmlns:w=\"{w}\"><w:p xmlns:w14=\"{w14}\" w14:paraId=\"1\" w:n=\"-12\"/><w:jc w:val=\"a&quot;b\"/><w:br/>&lt;</w:document>")
        );
    }

    #[test]
    fn a_default_namespace_serves_elements_and_not_attributes() {
        let mut writer = Writer::new();
        writer.start_with(Ns::X, "worksheet", &[(SmallStr::EMPTY, Ns::X)]);
        writer
            .start(Ns::X, "c")
            .attr("r", "A1")
            .attr_ns(Ns::X, "q", "1")
            .end();
        writer.start(Ns::NONE, "plain").end();
        let text = String::from_utf8(writer.finish()).unwrap();
        let root = Element::parse(&text).unwrap();
        assert!(text.starts_with("<worksheet xmlns="));
        assert_eq!(
            root.child(Ns::X, "c").unwrap().attr_ns(Ns::X, "q"),
            Some("1")
        );
        assert!(root.child(Ns::NONE, "plain").is_some());
    }

    #[test]
    fn a_prefix_in_use_for_another_namespace_is_not_taken_over() {
        let one = Ns::intern("urn:prefix-test:1", "same");
        let two = Ns::intern("urn:prefix-test:2", "same");
        let element = Element::new(one, "a")
            .with_child(Element::new(two, "b").with_child(Element::new(one, "c")));
        assert_eq!(Element::parse(&element.to_xml()).unwrap(), element);
    }
}

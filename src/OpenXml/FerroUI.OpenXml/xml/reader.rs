use super::{escape::unescape, Attribute, Element, Node};
use crate::{Error, Ns, Result, SmallStr};
use std::borrow::Cow;

/// Elements nested deeper than this are refused: the tree is walked with recursion.
const MAX_DEPTH: usize = 512;

/// What [`Reader::next`] found.
#[derive(Clone, Debug, PartialEq)]
pub enum Event<'a> {
    Start(Start<'a>),
    End,
    Text(Cow<'a, str>),
    Eof,
}

/// The start of an element. Its attributes are read from the [`Reader`] until the next event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Start<'a> {
    pub ns: Ns,
    pub local: &'a str,
}

impl Start<'_> {
    pub fn is(&self, ns: Ns, local: &str) -> bool {
        self.ns == ns && self.local == local
    }
}

/// An attribute as it stands in the text: its value is not unescaped yet.
#[derive(Clone, Copy, Debug)]
pub struct RawAttribute<'a> {
    pub prefix: &'a str,
    pub local: &'a str,
    pub raw: &'a str,
}

impl<'a> RawAttribute<'a> {
    pub fn value(&self) -> Cow<'a, str> {
        unescape(self.raw)
    }
}

#[derive(Clone)]
struct Binding<'a> {
    prefix: &'a str,
    ns: Ns,
    depth: usize,
}

/// A namespace-aware pull reader over the text of a part. It copies nothing it does not have to:
/// names, attributes and plain text borrow from the text. Comments and processing instructions are
/// skipped; a document type declaration is an error, as the packaging conventions require.
///
/// The names of ISO/IEC 29500 Strict documents are reported as their Transitional counterparts.
/// A clone reads ahead without moving the reader.
#[derive(Clone)]
pub struct Reader<'a> {
    text: &'a str,
    position: usize,
    attributes: Vec<RawAttribute<'a>>,
    bindings: Vec<Binding<'a>>,
    open: Vec<&'a str>,
    /// The element just started was `<a/>`: its end comes next.
    empty: bool,
    current: Option<Start<'a>>,
}

impl<'a> Reader<'a> {
    pub fn new(text: &'a str) -> Self {
        Self {
            text: text.strip_prefix('\u{FEFF}').unwrap_or(text),
            position: 0,
            attributes: Vec::new(),
            bindings: Vec::new(),
            open: Vec::new(),
            empty: false,
            current: None,
        }
    }

    /// The number of elements open at the current position.
    pub fn depth(&self) -> usize {
        self.open.len()
    }

    /// The byte offset of the next event.
    pub fn position(&self) -> usize {
        self.position
    }

    #[cold]
    fn error<T>(&self, message: impl Into<String>) -> Result<T> {
        Err(Error::Xml {
            offset: self.position,
            message: message.into(),
        })
    }

    /// Moves to the next event.
    #[allow(clippy::should_implement_trait)] // It returns borrowed events and errors, like a cursor.
    pub fn next(&mut self) -> Result<Event<'a>> {
        if self.empty {
            self.empty = false;
            self.close();
            return Ok(Event::End);
        }
        loop {
            let rest = &self.text.as_bytes()[self.position..];
            let Some(&first) = rest.first() else {
                if self.open.is_empty() {
                    return Ok(Event::Eof);
                }
                return self.error("the text ends inside an element");
            };
            if first != b'<' {
                let length = memchr::memchr(b'<', rest).unwrap_or(rest.len());
                let raw = &self.text[self.position..self.position + length];
                self.position += length;
                if self.open.is_empty() {
                    if raw.trim().is_empty() {
                        continue;
                    }
                    return self.error("text outside of the root element");
                }
                return Ok(Event::Text(unescape(raw)));
            }
            match rest.get(1) {
                Some(b'/') => return self.end(),
                Some(b'?') => self.skip_past(b"?>", "an unfinished processing instruction")?,
                Some(b'!') => {
                    if rest.starts_with(b"<!--") {
                        self.skip_past(b"-->", "an unfinished comment")?;
                    } else if rest.starts_with(b"<![CDATA[") {
                        let start = self.position + 9;
                        self.skip_past(b"]]>", "an unfinished CDATA section")?;
                        return Ok(Event::Text(Cow::Borrowed(
                            &self.text[start..self.position - 3],
                        )));
                    } else {
                        return self.error("a document type declaration is not allowed");
                    }
                }
                _ => return self.start().map(Event::Start),
            }
        }
    }

    fn skip_past(&mut self, end: &[u8], message: &str) -> Result<()> {
        match memchr::memmem::find(&self.text.as_bytes()[self.position + 2..], end) {
            Some(at) => {
                self.position += 2 + at + end.len();
                Ok(())
            }
            None => self.error(message),
        }
    }

    fn close(&mut self) {
        let depth = self.open.len();
        while self
            .bindings
            .last()
            .is_some_and(|binding| binding.depth == depth)
        {
            self.bindings.pop();
        }
        self.open.pop();
    }

    fn end(&mut self) -> Result<Event<'a>> {
        let start = self.position + 2;
        let Some(length) = memchr::memchr(b'>', &self.text.as_bytes()[start..]) else {
            return self.error("an unfinished end tag");
        };
        let name = self.text[start..start + length].trim_end();
        if self.open.last() != Some(&name) {
            return self.error(format!("the end tag {name} does not match its start"));
        }
        self.position = start + length + 1;
        self.close();
        Ok(Event::End)
    }

    fn start(&mut self) -> Result<Start<'a>> {
        let bytes = self.text.as_bytes();
        let start = self.position + 1;
        let mut at = start;
        while at < bytes.len() && !matches!(bytes[at], b' ' | b'\t' | b'\r' | b'\n' | b'/' | b'>') {
            at += 1;
        }
        let name = &self.text[start..at];
        if name.is_empty() {
            return self.error("an element without a name");
        }
        if self.open.len() == MAX_DEPTH {
            return Err(Error::Limit("nested elements"));
        }
        self.open.push(name);
        let depth = self.open.len();
        self.attributes.clear();
        loop {
            while at < bytes.len() && matches!(bytes[at], b' ' | b'\t' | b'\r' | b'\n') {
                at += 1;
            }
            match bytes.get(at) {
                Some(b'>') => {
                    at += 1;
                    break;
                }
                Some(b'/') if bytes.get(at + 1) == Some(&b'>') => {
                    at += 2;
                    self.empty = true;
                    break;
                }
                Some(_) => {}
                None => return self.error("an unfinished start tag"),
            }
            let name_start = at;
            while at < bytes.len()
                && !matches!(bytes[at], b'=' | b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/')
            {
                at += 1;
            }
            let name = &self.text[name_start..at];
            while at < bytes.len() && matches!(bytes[at], b' ' | b'\t' | b'\r' | b'\n') {
                at += 1;
            }
            if name.is_empty() || bytes.get(at) != Some(&b'=') {
                return self.error("an attribute without a value");
            }
            at += 1;
            while at < bytes.len() && matches!(bytes[at], b' ' | b'\t' | b'\r' | b'\n') {
                at += 1;
            }
            let Some(&quote @ (b'"' | b'\'')) = bytes.get(at) else {
                return self.error("an attribute value without quotes");
            };
            let Some(length) = memchr::memchr(quote, &bytes[at + 1..]) else {
                return self.error("an unfinished attribute value");
            };
            let raw = &self.text[at + 1..at + 1 + length];
            at += length + 2;
            let (prefix, local) = split_name(name);
            if prefix == "xmlns" || (prefix.is_empty() && local == "xmlns") {
                let bound = if prefix.is_empty() { "" } else { local };
                let ns = if raw.is_empty() {
                    Ns::NONE
                } else {
                    Ns::intern(&unescape(raw), bound)
                };
                self.bindings.push(Binding {
                    prefix: bound,
                    ns,
                    depth,
                });
            } else {
                self.attributes.push(RawAttribute { prefix, local, raw });
            }
        }
        self.position = at;
        let (prefix, local) = split_name(name);
        let Some(ns) = self.namespace(prefix) else {
            return self.error(format!("the prefix {prefix} is not declared"));
        };
        let start = Start { ns, local };
        self.current = Some(start);
        Ok(start)
    }

    /// The namespace a prefix stands for at the current element (`""`: the default namespace).
    pub fn namespace(&self, prefix: &str) -> Option<Ns> {
        match self
            .bindings
            .iter()
            .rev()
            .find(|binding| binding.prefix == prefix)
        {
            Some(binding) => Some(binding.ns),
            None if prefix.is_empty() => Some(Ns::NONE),
            None if prefix == "xml" => Some(Ns::XML),
            None => None,
        }
    }

    /// The attributes of the element just started, without the namespace declarations.
    pub fn attributes(&self) -> &[RawAttribute<'a>] {
        &self.attributes
    }

    /// The value of the attribute `local`, whichever namespace it is in: WordprocessingML qualifies
    /// its attributes, the other vocabularies do not.
    pub fn attr(&self, local: &str) -> Option<Cow<'a, str>> {
        self.raw_attr(local).map(unescape)
    }

    /// [`attr`](Self::attr) without unescaping: for numbers, tokens and references.
    pub fn raw_attr(&self, local: &str) -> Option<&'a str> {
        self.attributes
            .iter()
            .find(|attribute| attribute.local == local)
            .map(|attribute| attribute.raw)
    }

    /// The value of the attribute `local` of the namespace `ns`.
    pub fn attr_ns(&self, ns: Ns, local: &str) -> Option<Cow<'a, str>> {
        self.attributes
            .iter()
            .find(|attribute| attribute.local == local && self.attribute_namespace(attribute) == ns)
            .map(RawAttribute::value)
    }

    fn attribute_namespace(&self, attribute: &RawAttribute<'_>) -> Ns {
        if attribute.prefix.is_empty() {
            Ns::NONE
        } else {
            self.namespace(attribute.prefix).unwrap_or(Ns::NONE)
        }
    }

    /// Moves to the next child of the element the reader is in, over any text, and returns `None`
    /// after the end of that element. The child returned before has to be read whole
    /// ([`read_element`](Self::read_element), [`text_content`](Self::text_content),
    /// [`skip_element`](Self::skip_element) or this function until `None`).
    pub fn next_child(&mut self) -> Result<Option<Start<'a>>> {
        loop {
            match self.next()? {
                Event::Start(start) => return Ok(Some(start)),
                Event::End | Event::Eof => return Ok(None),
                Event::Text(_) => {}
            }
        }
    }

    /// Moves to the root element.
    pub fn root(&mut self) -> Result<Start<'a>> {
        match self.next_child()? {
            Some(start) => Ok(start),
            None => self.error("the text has no root element"),
        }
    }

    /// Moves past the element just started.
    pub fn skip_element(&mut self) -> Result<()> {
        let depth = self.open.len();
        while self.open.len() >= depth {
            self.next()?;
        }
        Ok(())
    }

    /// The text of the element just started, and moves past it.
    pub fn text_content(&mut self) -> Result<Cow<'a, str>> {
        let depth = self.open.len();
        let mut content = Cow::Borrowed("");
        loop {
            match self.next()? {
                Event::Text(text) if content.is_empty() => content = text,
                Event::Text(text) => content.to_mut().push_str(&text),
                Event::End if self.open.len() < depth => return Ok(content),
                _ => {}
            }
        }
    }

    /// The element just started with its content, and moves past it.
    pub fn read_element(&mut self) -> Result<Element> {
        // The elements around the one being read.
        let mut outer: Vec<Element> = Vec::new();
        let mut element = self.started_element()?;
        loop {
            match self.next()? {
                Event::Start(_) => {
                    outer.push(std::mem::replace(&mut element, self.started_element()?))
                }
                Event::Text(text) => match element.children.last_mut() {
                    Some(Node::Text(last)) => *last = format!("{last}{text}").into(),
                    _ => element.children.push(Node::Text(text.into())),
                },
                Event::End => {
                    // Text between elements is the indentation of the file.
                    if element
                        .children
                        .iter()
                        .any(|node| matches!(node, Node::Element(_)))
                    {
                        element.children.retain(
                            |node| !matches!(node, Node::Text(text) if text.trim().is_empty()),
                        );
                    }
                    let Some(mut parent) = outer.pop() else {
                        return Ok(element);
                    };
                    parent.children.push(Node::Element(element));
                    element = parent;
                }
                Event::Eof => return self.error("the text ends inside an element"),
            }
        }
    }

    /// The element just started, without content.
    fn started_element(&self) -> Result<Element> {
        let Some(start) = self.current else {
            return self.error("no element has started");
        };
        let mut element = Element::new(start.ns, start.local);
        let depth = self.open.len();
        element.declarations = self
            .bindings
            .iter()
            .filter(|binding| binding.depth == depth)
            .map(|binding| (SmallStr::new(binding.prefix), binding.ns))
            .collect();
        element.attributes = self
            .attributes
            .iter()
            .map(|attribute| Attribute {
                ns: self.attribute_namespace(attribute),
                local: attribute.local.into(),
                value: attribute.value().into(),
            })
            .collect();
        self.keep_prefixes(&mut element);
        Ok(element)
    }

    /// Markup compatibility names namespaces by their prefixes inside of attribute values. The
    /// element keeps the declarations of those, so it means the same wherever it is written.
    fn keep_prefixes(&self, element: &mut Element) {
        for index in 0..element.attributes.len() {
            let attribute = &element.attributes[index];
            let names = (attribute.ns == Ns::MC
                && matches!(
                    &*attribute.local,
                    "Ignorable"
                        | "ProcessContent"
                        | "MustUnderstand"
                        | "PreserveElements"
                        | "PreserveAttributes"
                ))
                || (element.ns == Ns::MC && attribute.local == "Requires");
            if !names {
                continue;
            }
            let value = attribute.value.clone();
            for name in value.split_ascii_whitespace() {
                let prefix = split_name(name).0;
                let prefix = if prefix.is_empty() { name } else { prefix };
                if let Some(ns) = self.namespace(prefix) {
                    if !element
                        .declarations
                        .iter()
                        .any(|(declared, _)| declared == prefix)
                    {
                        element.declarations.push((prefix.into(), ns));
                    }
                }
            }
        }
    }
}

fn split_name(name: &str) -> (&str, &str) {
    match memchr::memchr(b':', name.as_bytes()) {
        Some(at) => (&name[..at], &name[at + 1..]),
        None => ("", name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

    #[test]
    fn elements_attributes_and_text_are_reported_with_their_namespaces() {
        let text = format!(
            "<?xml version=\"1.0\"?><!-- c --><w:p xmlns:w=\"{W}\" w:x='1 &amp; 2' y=\"z\"><w:t>a&lt;b</w:t><w:br/><![CDATA[<q>]]></w:p>\n"
        );
        let mut reader = Reader::new(&text);
        let start = reader.root().unwrap();
        assert!(start.is(Ns::W, "p"));
        assert_eq!(reader.attr("x").unwrap(), "1 & 2");
        assert_eq!(reader.attr_ns(Ns::W, "x").unwrap(), "1 & 2");
        assert_eq!(reader.attr_ns(Ns::W, "y"), None);
        assert_eq!(reader.attr_ns(Ns::NONE, "y").unwrap(), "z");
        assert!(reader.next_child().unwrap().unwrap().is(Ns::W, "t"));
        assert_eq!(reader.text_content().unwrap(), "a<b");
        assert!(reader.next_child().unwrap().unwrap().is(Ns::W, "br"));
        reader.skip_element().unwrap();
        assert_eq!(reader.next().unwrap(), Event::Text("<q>".into()));
        assert_eq!(reader.next().unwrap(), Event::End);
        assert_eq!(reader.next().unwrap(), Event::Eof);
    }

    #[test]
    fn strict_names_are_read_as_transitional_ones() {
        let text = "<document xmlns=\"http://purl.oclc.org/ooxml/wordprocessingml/main\"/>";
        assert!(Reader::new(text).root().unwrap().is(Ns::W, "document"));
    }

    #[test]
    fn a_namespace_ends_with_its_element() {
        let text = "<a><b xmlns=\"urn:one\"><c/></b><d/></a>";
        let root = Element::parse(text).unwrap();
        assert_eq!(root.ns, Ns::NONE);
        let b = root.elements().next().unwrap();
        assert_eq!(&*b.ns.uri(), "urn:one");
        assert_eq!(b.elements().next().unwrap().ns, b.ns);
        assert_eq!(root.elements().nth(1).unwrap().ns, Ns::NONE);
    }

    #[test]
    fn damaged_text_is_an_error() {
        for text in [
            "",
            "<a>",
            "<a></b>",
            "<a b></a>",
            "<a b=c/>",
            "<a b=\"c/>",
            "<x:a/>",
            "<a/>text",
            "<!DOCTYPE a><a/>",
            "<a><!-- </a>",
            "< a/>",
        ] {
            assert!(Element::parse(text).is_err(), "{text}");
        }
        let deep = "<a>".repeat(MAX_DEPTH + 1);
        assert_eq!(
            Element::parse(&deep).unwrap_err(),
            Error::Limit("nested elements")
        );
    }
}

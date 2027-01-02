//! The content models and attributes of the elements of Office Open XML, from the schema data of
//! Microsoft's Open XML SDK (`schema.bin`, written by `scripts/openxml/generate-schema.py`).
//!
//! An element of one name has different content in different places, so an element is looked up
//! below its parent: [`Schema::root`] gives the type of the root of a part, [`Type::child`] goes
//! on from there.

use crate::xml::Node;
use crate::{Element, Ns, SmallStr};
use rustc_hash::FxHashMap;
use std::fmt;
use std::io::Read;
use std::sync::OnceLock;

// The data, deflated. All numbers are little-endian:
//   strings:  u16 count, then u8 length and UTF-8 each (qualified names and enumeration values)
//   enums:    u16 count, then u16 count and u16 strings each
//   elements: u16 count, then each
//     u16 name, u8 text content, u8 count of attributes, then each
//       u16 name, u8 kind | 0x80 when required, for an integer i64 minimum and maximum,
//       for an enumeration u16 its number
//     u16 count of children, then u16 name and u16 element each (0xFFFF: not known)
//     u16 length of the content model, then particles, each
//       u8 kind (0 element, 1 sequence, 2 choice, 3 all, 4 any), u8 minimum, u8 maximum (0: none),
//       u16 name of the element or count of the particles that follow
static DATA: &[u8] = include_bytes!("schema.bin");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    String,
    OnOff,
    Boolean,
    Integer { min: i64, max: i64 },
    Double,
    Hex,
    Date,
    Base64,
    Enum(u16),
    List,
}

#[derive(Debug)]
struct AttributeModel {
    ns: Ns,
    local: SmallStr,
    kind: Kind,
    required: bool,
}

#[derive(Debug)]
struct Particle {
    min: u8,
    max: u8,
    content: Content,
}

#[derive(Debug)]
enum Content {
    Element(Ns, SmallStr),
    Sequence(Vec<Particle>),
    Choice(Vec<Particle>),
    All(Vec<Particle>),
    Any,
}

#[derive(Debug)]
struct Model {
    ns: Ns,
    text: bool,
    attributes: Vec<AttributeModel>,
    children: Vec<(Ns, SmallStr, u16)>,
    content: Option<Particle>,
}

/// The schema of all vocabularies. It is unpacked when it is first asked for.
pub struct Schema {
    models: Vec<Model>,
    enums: Vec<Vec<SmallStr>>,
    by_name: FxHashMap<(Ns, SmallStr), Vec<u16>>,
}

/// The type of an element at a place in a document.
#[derive(Clone, Copy)]
pub struct Type {
    index: u16,
}

/// A place where a document does not follow the schema.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    /// The elements from the root, as `/w:document/w:body/w:p[3]`.
    pub path: String,
    pub message: String,
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path, self.message)
    }
}

struct Cursor<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, length: usize) -> &'a [u8] {
        let taken = &self.data[self.at..self.at + length];
        self.at += length;
        taken
    }
    fn u8(&mut self) -> u8 {
        self.take(1)[0]
    }
    fn u16(&mut self) -> u16 {
        let bytes = self.take(2);
        u16::from_le_bytes([bytes[0], bytes[1]])
    }
    fn i64(&mut self) -> i64 {
        i64::from_le_bytes(self.take(8).try_into().unwrap_or_default())
    }
}

impl Schema {
    pub fn get() -> &'static Self {
        static SCHEMA: OnceLock<Schema> = OnceLock::new();
        SCHEMA.get_or_init(|| {
            let mut data = Vec::new();
            // The data is part of the library; a test reads all of it.
            let _ = flate2::read::DeflateDecoder::new(DATA).read_to_end(&mut data);
            Self::load(&data)
        })
    }

    fn load(data: &[u8]) -> Self {
        let mut cursor = Cursor { data, at: 0 };
        let strings: Vec<&str> = (0..cursor.u16())
            .map(|_| {
                let length = usize::from(cursor.u8());
                std::str::from_utf8(cursor.take(length)).unwrap_or_default()
            })
            .collect();
        let enums = (0..cursor.u16())
            .map(|_| {
                (0..cursor.u16())
                    .map(|_| strings[usize::from(cursor.u16())].into())
                    .collect()
            })
            .collect();
        let mut prefixes: FxHashMap<&str, Ns> = FxHashMap::default();
        let names: Vec<(Ns, SmallStr)> = strings
            .iter()
            .map(|name| match name.split_once(':') {
                Some((prefix, local)) => {
                    let ns = *prefixes
                        .entry(prefix)
                        .or_insert_with(|| Ns::of_prefix(prefix).unwrap_or(Ns::NONE));
                    (ns, local.into())
                }
                None => (Ns::NONE, (*name).into()),
            })
            .collect();
        let mut by_name: FxHashMap<(Ns, SmallStr), Vec<u16>> = FxHashMap::default();
        let count = cursor.u16();
        let mut models = Vec::with_capacity(usize::from(count));
        for index in 0..count {
            let (ns, local) = names[usize::from(cursor.u16())].clone();
            let text = cursor.u8() != 0;
            let attributes = (0..cursor.u8())
                .map(|_| {
                    let (ns, local) = names[usize::from(cursor.u16())].clone();
                    let kind = cursor.u8();
                    AttributeModel {
                        ns,
                        local,
                        required: kind & 0x80 != 0,
                        kind: match kind & 0x7F {
                            1 => Kind::OnOff,
                            2 => Kind::Boolean,
                            3 => Kind::Integer {
                                min: cursor.i64(),
                                max: cursor.i64(),
                            },
                            4 => Kind::Double,
                            5 => Kind::Hex,
                            6 => Kind::Date,
                            7 => Kind::Base64,
                            8 => Kind::Enum(cursor.u16()),
                            9 => Kind::List,
                            _ => Kind::String,
                        },
                    }
                })
                .collect();
            let children = (0..cursor.u16())
                .map(|_| {
                    let (ns, local) = names[usize::from(cursor.u16())].clone();
                    (ns, local, cursor.u16())
                })
                .collect();
            let content = (cursor.u16() != 0).then(|| read_particle(&mut cursor, &names));
            by_name.entry((ns, local)).or_default().push(index);
            models.push(Model {
                ns,
                text,
                attributes,
                children,
                content,
            });
        }
        Self {
            models,
            enums,
            by_name,
        }
    }

    /// The type of an element without regard to its place: for the root of a part, or for an
    /// element that has one type everywhere.
    pub fn root(&self, ns: Ns, local: &str) -> Option<Type> {
        let candidates = self.by_name.get(&(ns, SmallStr::new(local)))?;
        // A name with several types is a root in its richest one (`w:document`, `c:chartSpace`).
        let index = *candidates
            .iter()
            .max_by_key(|&&index| self.models[usize::from(index)].children.len())?;
        Some(Type { index })
    }

    fn model(&self, of: Type) -> &Model {
        &self.models[usize::from(of.index)]
    }
}

fn read_particle(cursor: &mut Cursor<'_>, names: &[(Ns, SmallStr)]) -> Particle {
    let (kind, min, max) = (cursor.u8(), cursor.u8(), cursor.u8());
    let number = cursor.u16();
    let mut items = || (0..number).map(|_| read_particle(cursor, names)).collect();
    let content = match kind {
        0 => {
            let (ns, local) = names[usize::from(number)].clone();
            Content::Element(ns, local)
        }
        1 => Content::Sequence(items()),
        2 => Content::Choice(items()),
        3 => Content::All(items()),
        _ => Content::Any,
    };
    Particle { min, max, content }
}

impl Type {
    /// The type of a child element of this name.
    pub fn child(self, ns: Ns, local: &str) -> Option<Self> {
        let model = Schema::get().model(self);
        let (_, _, index) = model
            .children
            .iter()
            .find(|(known, name, _)| *known == ns && *name == *local)?;
        (*index != u16::MAX).then_some(Self { index: *index })
    }

    /// The values the attribute may have, when it is an enumeration.
    pub fn values(self, attribute: &str) -> Option<&'static [SmallStr]> {
        let schema = Schema::get();
        let attribute = schema
            .model(self)
            .attributes
            .iter()
            .find(|known| known.local == *attribute)?;
        match attribute.kind {
            Kind::Enum(number) => schema.enums.get(usize::from(number)).map(Vec::as_slice),
            _ => None,
        }
    }

    /// The position of a child element in the order of the content model. Children that may follow
    /// each other in any order have the same one.
    fn ranks(self) -> FxHashMap<(Ns, SmallStr), u32> {
        /// `shared`: what follows repeats as a whole, so all of it has one rank.
        fn walk(
            particle: &Particle,
            rank: &mut u32,
            shared: bool,
            out: &mut FxHashMap<(Ns, SmallStr), u32>,
        ) {
            let repeats = match &particle.content {
                Content::Element(ns, local) => {
                    *rank += u32::from(!shared);
                    out.entry((*ns, local.clone())).or_insert(*rank);
                    return;
                }
                Content::All(_) => true,
                _ => particle.max != 1,
            };
            if repeats && !shared {
                *rank += 1;
            }
            let shared = shared || repeats;
            match &particle.content {
                Content::Sequence(items) | Content::All(items) => {
                    for item in items {
                        walk(item, rank, shared, out);
                    }
                }
                Content::Choice(items) => {
                    // The alternatives begin at the same place.
                    let start = *rank;
                    for item in items {
                        let mut end = start;
                        walk(item, &mut end, shared, out);
                        *rank = end.max(*rank);
                    }
                }
                Content::Element(..) | Content::Any => {}
            }
        }
        let mut ranks = FxHashMap::default();
        if let Some(content) = &Schema::get().model(self).content {
            walk(content, &mut 0, false, &mut ranks);
        }
        ranks
    }
}

/// Puts the children of `element` and of its descendants into the order the schema asks for. Office
/// refuses files with properties in another order. Children the schema does not know keep their
/// place behind the one before them.
pub fn sort_children(element: &mut Element) {
    if let Some(root) = Schema::get().root(element.ns, &element.local) {
        sort(element, root);
    }
}

fn sort(element: &mut Element, of: Type) {
    if element.elements().nth(1).is_some() {
        let ranks = of.ranks();
        let mut last = 0;
        let keys: Vec<u32> = element
            .children
            .iter()
            .map(|node| {
                if let Node::Element(child) = node {
                    last = ranks
                        .get(&(child.ns, child.local.clone()))
                        .copied()
                        .unwrap_or(last);
                }
                last
            })
            .collect();
        if !keys.is_sorted() {
            let mut keyed: Vec<_> = keys
                .into_iter()
                .zip(std::mem::take(&mut element.children))
                .collect();
            keyed.sort_by_key(|(key, _)| *key);
            element.children = keyed.into_iter().map(|(_, node)| node).collect();
        }
    }
    for child in element.elements_mut() {
        if let Some(of) = of.child(child.ns, &child.local) {
            sort(child, of);
        }
    }
}

/// The places where the element does not follow the schema, at most `limit`. Markup of namespaces
/// the schema does not know, and alternate content, are not looked into.
pub fn validate(element: &Element, limit: usize) -> Vec<Issue> {
    let mut issues = Vec::new();
    let path = format!("/{}", qualified(element.ns, &element.local));
    match Schema::get().root(element.ns, &element.local) {
        Some(root) => check(element, root, &path, limit, &mut issues),
        None => issues.push(Issue {
            path,
            message: "the element is not in the schema".into(),
        }),
    }
    issues
}

fn qualified(ns: Ns, local: &str) -> String {
    match &*ns.prefix() {
        "" => local.to_owned(),
        prefix => format!("{prefix}:{local}"),
    }
}

fn check(element: &Element, of: Type, path: &str, limit: usize, issues: &mut Vec<Issue>) {
    let schema = Schema::get();
    let model = schema.model(of);
    let mut report = |message: String| {
        issues.push(Issue {
            path: path.to_owned(),
            message,
        })
    };
    for attribute in &element.attributes {
        let known = model
            .attributes
            .iter()
            .find(|known| known.ns == attribute.ns && known.local == attribute.local);
        match known {
            Some(known) => {
                if let Some(message) = check_value(schema, known.kind, &attribute.value) {
                    report(format!("the attribute {}: {message}", attribute.local));
                }
            }
            // Attributes of other namespaces are extensions.
            None if attribute.ns == Ns::NONE || attribute.ns == model.ns => {
                report(format!("the attribute {} is not allowed", attribute.local));
            }
            None => {}
        }
    }
    for known in model.attributes.iter().filter(|known| known.required) {
        if element.attr_ns(known.ns, &known.local).is_none() {
            report(format!("the attribute {} is missing", known.local));
        }
    }
    if !model.text
        && element
            .children
            .iter()
            .any(|node| matches!(node, Node::Text(text) if !text.trim().is_empty()))
    {
        report("text is not allowed".into());
    }
    let children: Vec<&Element> = element
        .elements()
        .filter(|child| child.ns != Ns::MC)
        .collect();
    let alternates = element.elements().any(|child| child.ns == Ns::MC);
    match &model.content {
        Some(content) if !alternates => {
            let mut at = 0;
            let matched = match_particle(content, &children, &mut at);
            if let Some(child) = children.get(at) {
                report(format!(
                    "the element {} is not expected here",
                    qualified(child.ns, &child.local)
                ));
            } else if !matched {
                report("an element is missing".into());
            }
        }
        None if !children.is_empty() => report("elements are not allowed".into()),
        _ => {}
    }
    let mut counts: FxHashMap<(Ns, &str), usize> = FxHashMap::default();
    for child in children {
        if issues.len() >= limit {
            return;
        }
        let number = counts.entry((child.ns, &child.local)).or_default();
        *number += 1;
        if let Some(of) = of.child(child.ns, &child.local) {
            let path = format!("{path}/{}[{number}]", qualified(child.ns, &child.local));
            check(child, of, &path, limit, issues);
        }
    }
}

/// Matches the children from `at` on. The content models are deterministic, so the first particle
/// that takes a child is the only one that can.
fn match_particle(particle: &Particle, children: &[&Element], at: &mut usize) -> bool {
    let mut times = 0u32;
    loop {
        let before = *at;
        let matched = match &particle.content {
            Content::Element(ns, local) => {
                let found = children.get(*at).is_some_and(|child| child.is(*ns, local));
                *at += usize::from(found);
                found
            }
            Content::Any => {
                let found = *at < children.len();
                *at += usize::from(found);
                found
            }
            Content::Sequence(items) => items.iter().all(|item| match_particle(item, children, at)),
            Content::Choice(items) => {
                let mut empty = false;
                let taken = items.iter().any(|item| {
                    let start = *at;
                    let matched = match_particle(item, children, at);
                    empty |= matched && *at == start;
                    if !matched && *at == start {
                        return false;
                    }
                    *at > start
                });
                taken || empty || items.is_empty()
            }
            Content::All(items) => {
                let mut left: Vec<&Particle> = items.iter().collect();
                loop {
                    let start = *at;
                    let found = left
                        .iter()
                        .position(|item| match_particle(item, children, at) && *at > start);
                    match found {
                        Some(index) => drop(left.remove(index)),
                        None => break,
                    }
                }
                left.iter().all(|item| item.min == 0)
            }
        };
        if !matched {
            // A group that stopped in its middle is an error at the child it stopped at.
            return *at == before && times >= u32::from(particle.min);
        }
        times += 1;
        if *at == before {
            return true;
        }
        if particle.max != 0 && times == u32::from(particle.max) {
            return true;
        }
    }
}

fn check_value(schema: &Schema, kind: Kind, value: &str) -> Option<String> {
    let valid = match kind {
        Kind::String | Kind::List => true,
        Kind::OnOff => matches!(value, "0" | "1" | "true" | "false" | "on" | "off"),
        Kind::Boolean => matches!(value, "0" | "1" | "true" | "false"),
        Kind::Integer { min, max } => match value.trim().parse::<i64>() {
            Ok(number) => (min..=max).contains(&number),
            // The Strict form writes percentages and lengths with their unit.
            Err(_) => crate::units::percent(value)
                .or_else(|| crate::units::twips(value))
                .is_some(),
        },
        Kind::Double => value.trim().parse::<f64>().is_ok() || matches!(value, "INF" | "-INF"),
        Kind::Hex => {
            value.len().is_multiple_of(2) && value.bytes().all(|byte| byte.is_ascii_hexdigit())
        }
        Kind::Date => value.len() >= 10 && value.as_bytes()[4] == b'-',
        Kind::Base64 => value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"+/= \r\n\t".contains(&byte)),
        Kind::Enum(number) => schema.enums[usize::from(number)]
            .iter()
            .any(|known| *known == *value),
    };
    (!valid).then(|| format!("{value:?} is not a valid value"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn element(content: &str) -> Element {
        let text = format!("<w:p xmlns:w=\"{}\">{content}</w:p>", Ns::W.uri());
        Element::parse(&text).unwrap()
    }

    #[test]
    fn every_element_of_the_schema_is_loaded() {
        let schema = Schema::get();
        assert!(schema.models.len() > 4000);
        for (ns, local) in [
            (Ns::W, "document"),
            (Ns::X, "worksheet"),
            (Ns::P, "sld"),
            (Ns::C, "chartSpace"),
            (Ns::A, "theme"),
        ] {
            assert!(schema.root(ns, local).is_some(), "{local}");
        }
        assert!(schema.models.iter().all(|model| model.ns != Ns::NONE));
    }

    #[test]
    fn properties_are_put_into_the_order_of_the_schema() {
        let mut p = element("<w:pPr><w:jc w:val=\"center\"/><w:ind w:left=\"1\"/><w:pStyle w:val=\"a\"/><w:keepNext/></w:pPr><w:r/><w:bookmarkEnd w:id=\"1\"/><w:r/>");
        assert!(!validate(&p, 10).is_empty());
        sort_children(&mut p);
        let order: Vec<_> = p
            .child(Ns::W, "pPr")
            .unwrap()
            .elements()
            .map(|child| child.local.to_string())
            .collect();
        assert_eq!(order, ["pStyle", "keepNext", "ind", "jc"]);
        let order: Vec<_> = p.elements().map(|child| child.local.to_string()).collect();
        assert_eq!(order, ["pPr", "r", "bookmarkEnd", "r"]);
        assert_eq!(validate(&p, 10), []);
    }

    #[test]
    fn what_the_schema_does_not_allow_is_reported() {
        let issues = validate(
            &element("<w:pPr><w:jc w:val=\"middle\"/><w:jc/></w:pPr><w:tbl/>"),
            10,
        );
        let text = issues
            .iter()
            .map(|issue| format!("{issue}\n"))
            .collect::<String>();
        for expected in [
            "/w:p: the element w:tbl is not expected here",
            "/w:p/w:pPr[1]: the element w:jc is not expected here",
            "/w:p/w:pPr[1]/w:jc[1]: the attribute val: \"middle\" is not a valid value",
            "/w:p/w:pPr[1]/w:jc[2]: the attribute val is missing",
        ] {
            assert!(text.contains(expected), "{expected} in\n{text}");
        }
        let p = Schema::get().root(Ns::W, "p").unwrap();
        let jc = p
            .child(Ns::W, "pPr")
            .and_then(|of| of.child(Ns::W, "jc"))
            .unwrap();
        assert!(jc
            .values("val")
            .unwrap()
            .iter()
            .any(|value| *value == *"both"));
    }
}

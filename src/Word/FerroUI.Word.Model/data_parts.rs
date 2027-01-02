//! The custom XML parts of a document: the data that content controls are bound to, and the
//! sources of citations.

use crate::{Document, Str};
use ferroui_openxml::{ct, rel, Element, Ns, Package};
use std::fmt::Write;
use std::sync::Arc;

/// Larger ones are data of other programs, which nothing here looks at.
const MAX_SIZE: u64 = 8 << 20;

/// A custom XML part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataPart {
    /// Where it is in the file; empty for a new one.
    pub(crate) uri: Str,
    /// The identifier that content controls name it by, in braces.
    pub id: Option<Str>,
    pub element: Arc<Element>,
}

/// The parts that a document refers to.
pub(crate) fn read(package: &Package, main: &str) -> Vec<DataPart> {
    let mut parts = Vec::new();
    for relationship in package.rels(main) {
        if relationship.external || *relationship.rel_type != *rel::CUSTOM_XML {
            continue;
        }
        let uri = ferroui_openxml::resolve_target(main, &relationship.target);
        let Some(part) = package.part(&uri).filter(|part| part.size() <= MAX_SIZE) else {
            continue;
        };
        // Ink has the same relationship, and belongs to the text.
        if part.content_type() == ct::INK {
            continue;
        }
        // What is no XML stays as it is in the package.
        let Ok(element) = part.element() else {
            continue;
        };
        let id = package
            .related(&uri, rel::CUSTOM_XML_PROPERTIES)
            .and_then(|properties| package.part(&properties)?.element().ok())
            .and_then(|properties| properties.attr_ns(Ns::DS, "itemID").map(Str::from));
        parts.push(DataPart {
            uri: uri.into(),
            id,
            element: Arc::new(element),
        });
    }
    parts
}

/// Writes the parts that are not those which were read.
pub(crate) fn write(package: &mut Package, main: &str, parts: &[DataPart], known: &[DataPart]) {
    for gone in known {
        if !parts.iter().any(|part| part.uri == gone.uri) {
            package.rels_mut(main).retain(|relationship| {
                relationship.external
                    || *ferroui_openxml::resolve_target(main, &relationship.target) != *gone.uri
            });
        }
    }
    for part in parts {
        if let Some(old) = known.iter().find(|old| old.uri == part.uri) {
            if old.element != part.element {
                if let Some(slot) = package.part_mut(&part.uri) {
                    slot.set_data(part.element.to_part());
                }
            }
            continue;
        }
        let uri = package.free_uri("/customXml/item", "xml");
        package.add_related(
            main,
            rel::CUSTOM_XML,
            &uri,
            "application/xml",
            part.element.to_part(),
        );
        let Some(id) = &part.id else { continue };
        let mut schemas = Element::new(Ns::DS, "schemaRefs");
        let schema = part.element.ns.uri();
        if !schema.is_empty() {
            schemas.push(Element::new(Ns::DS, "schemaRef").with_attr_ns(Ns::DS, "uri", schema));
        }
        let properties = Element::new(Ns::DS, "datastoreItem")
            .with_attr_ns(Ns::DS, "itemID", id.clone())
            .with_child(schemas);
        let name = uri.replace("/customXml/item", "/customXml/itemProps");
        package.add_related(
            &uri,
            rel::CUSTOM_XML_PROPERTIES,
            &name,
            ct::CUSTOM_XML_PROPERTIES,
            properties.to_part(),
        );
    }
}

/// An identifier in braces that is made of a text, so the same document is always written the same.
pub(crate) fn id_of(text: &str) -> Str {
    // Two different starts of the same simple hash.
    let hash = |start: u64| {
        text.bytes().fold(start, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01B3)
        })
    };
    let (high, low) = (hash(0xCBF2_9CE4_8422_2325), hash(0x8422_2325_CBF2_9CE4));
    let mut id = String::with_capacity(38);
    let _ = write!(
        id,
        "{{{:08X}-{:04X}-4{:03X}-{:04X}-{:012X}}}",
        high >> 32,
        (high >> 16) & 0xFFFF,
        high & 0xFFF,
        0x8000 | (low >> 48) & 0x3FFF,
        low & 0xFFFF_FFFF_FFFF,
    );
    id.into()
}

impl Document {
    /// The custom XML parts.
    pub fn data_parts(&self) -> &[DataPart] {
        &self.data
    }

    /// The part with a root element.
    pub(crate) fn data_part(&self, ns: Ns, root: &str) -> Option<&DataPart> {
        self.data.iter().find(|part| part.element.is(ns, root))
    }

    /// Puts a root element in the place of the one with the same name, or adds a part for it.
    pub(crate) fn set_data_part(&mut self, element: Element) {
        let (ns, local, element) = (element.ns, element.local.clone(), Arc::new(element));
        let parts = Arc::make_mut(&mut self.data);
        match parts.iter_mut().find(|part| part.element.is(ns, &local)) {
            Some(part) => part.element = element,
            None => {
                let id = id_of(&format!("{}{}{}", ns.uri(), local, parts.len()));
                parts.push(DataPart {
                    uri: Str::default(),
                    id: Some(id),
                    element,
                });
            }
        }
    }
}

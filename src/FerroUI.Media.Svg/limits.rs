//! The bounds of an untrusted SVG document, checked before it is converted.

use crate::SvgError;
use std::collections::HashMap;
use usvg::roxmltree;

/// The bounds of an SVG document. A document outside them fails to decode with
/// [`SvgError::TooLarge`] or [`SvgError::TooComplex`] before any of it is converted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SvgLimits {
    /// The largest document, in bytes (16 MiB by default).
    pub max_bytes: usize,
    /// The deepest nesting of elements, `use` references included (128 by default).
    pub max_depth: u32,
    /// The most elements the document may have once every `use` element is replaced by what
    /// it references (1,000,000 by default): a few nested `use` elements can otherwise expand
    /// exponentially.
    pub max_nodes: u64,
}

impl Default for SvgLimits {
    fn default() -> Self {
        Self {
            max_bytes: 16 * 1024 * 1024,
            max_depth: 128,
            max_nodes: 1_000_000,
        }
    }
}

impl SvgLimits {
    /// Limits with the given values.
    pub fn new(max_bytes: usize, max_depth: u32, max_nodes: u64) -> Self {
        Self {
            max_bytes,
            max_depth,
            max_nodes,
        }
    }

    /// Checks the size, the nesting and the expanded size of `bytes`.
    pub(crate) fn check(&self, bytes: &[u8]) -> Result<(), SvgError> {
        if bytes.len() > self.max_bytes {
            return Err(SvgError::TooLarge {
                bytes: bytes.len(),
                limit: self.max_bytes,
            });
        }
        // A compressed document (`.svgz`) is not read: usvg is built without `svgz`.
        let text = std::str::from_utf8(bytes)
            .map_err(|_| SvgError::Invalid("the document is not UTF-8 text".into()))?;
        let options = roxmltree::ParsingOptions {
            allow_dtd: true,
            // Each element of the document is a node; with its text and attributes, the parser
            // needs a few per element.
            nodes_limit: u32::try_from(self.max_nodes.saturating_mul(4)).unwrap_or(u32::MAX),
            // No external entity is resolved (the default); roxmltree bounds the expansion of
            // the internal ones.
            ..roxmltree::ParsingOptions::default()
        };
        let document = roxmltree::Document::parse_with_options(text, options)
            .map_err(|error| SvgError::Invalid(error.to_string()))?;
        let mut ids = HashMap::new();
        for node in document.descendants().filter(roxmltree::Node::is_element) {
            if let Some(id) = node.attribute("id") {
                ids.entry(id).or_insert(node.id());
            }
        }
        let mut expansion = Expansion {
            document: &document,
            ids,
            sizes: HashMap::new(),
            limits: self,
        };
        expansion.size(document.root_element(), 1)?;
        Ok(())
    }
}

/// The number of elements of the document with its `use` elements expanded, computed once per
/// element (so a chain of `use` elements costs its length, not its expansion).
struct Expansion<'a, 'input> {
    document: &'a roxmltree::Document<'input>,
    ids: HashMap<&'a str, roxmltree::NodeId>,
    /// The expanded size of each element, `None` while it is being computed (a cycle).
    sizes: HashMap<roxmltree::NodeId, Option<u64>>,
    limits: &'a SvgLimits,
}

impl<'a, 'input> Expansion<'a, 'input> {
    fn size(&mut self, node: roxmltree::Node<'a, 'input>, depth: u32) -> Result<u64, SvgError> {
        if depth > self.limits.max_depth {
            return Err(SvgError::TooComplex(format!(
                "elements nest deeper than {}",
                self.limits.max_depth
            )));
        }
        match self.sizes.get(&node.id()) {
            Some(Some(size)) => return Ok(*size),
            // A `use` that reaches itself: usvg skips it, so it adds nothing.
            Some(None) => return Ok(0),
            None => {}
        }
        self.sizes.insert(node.id(), None);
        let mut size: u64 = 1;
        for child in node.children().filter(roxmltree::Node::is_element) {
            size = size.saturating_add(self.size(child, depth + 1)?);
            self.bound(size)?;
        }
        if node.tag_name().name() == "use" {
            if let Some(target) = self.target(node) {
                size = size.saturating_add(self.size(target, depth + 1)?);
                self.bound(size)?;
            }
        }
        self.sizes.insert(node.id(), Some(size));
        Ok(size)
    }

    /// The element a `use` element references by `href` or `xlink:href`.
    fn target(&self, node: roxmltree::Node<'a, 'input>) -> Option<roxmltree::Node<'a, 'input>> {
        let href = node
            .attributes()
            .find(|attribute| attribute.name() == "href")
            .map(|attribute| attribute.value())?;
        let id = href.trim().strip_prefix('#')?;
        self.ids.get(id).and_then(|id| self.document.get_node(*id))
    }

    fn bound(&self, size: u64) -> Result<(), SvgError> {
        if size > self.limits.max_nodes {
            return Err(SvgError::TooComplex(format!(
                "its use elements expand to more than {} elements",
                self.limits.max_nodes
            )));
        }
        Ok(())
    }
}

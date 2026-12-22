//! The paths of bindings and the names of properties in markup. The grammar is that of FerroUI: .NET gets the texts of a path it has not
//! read before, and makes its nodes of them.

use crate::managed_media::give;
use ferroui_base::data::core::parsers::binding_expression_grammar::{BindingExpressionGrammar, Node};
use ferroui_base::data::core::ExpressionParseError;
use ferroui_capi_base::FerroSlice;
use ferroui_capi::{FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_INVALID_VALUE, FERRO_OK};
use ferroui_markup::markup::parsers::PropertyParser;
use std::ffi::c_char;

/// What separates the texts.
const NEXT: &str = "\u{1f}";

fn flag(is_set: bool) -> &'static str {
    if is_set { "1" } else { "" }
}

/// What a node is, as `path_nodes` of `bridge.json` names it, and what .NET makes it of. The source itself is no node.
fn texts_of(node: &Node) -> Vec<String> {
    let texts: &[&str] = match node {
        Node::EmptyExpression | Node::SelfNode => &[],
        Node::PropertyName { accepts_null, property_name } => &["property", flag(*accepts_null), property_name],
        Node::AttachedPropertyName { accepts_null, namespace, type_name, property_name } => &["attached", flag(*accepts_null), namespace, type_name, property_name],
        Node::Indexer { arguments } => return ["indexer".into(), arguments.len().to_string()].into_iter().chain(arguments.iter().cloned()).collect(),
        Node::Not => &["not"],
        Node::Stream => &["stream"],
        Node::Name { name } => &["name", name],
        Node::Ancestor { namespace, type_name: Some(type_name), level } if !type_name.is_empty() => &["parent", namespace.as_deref().unwrap_or_default(), type_name, &level.to_string()],
        Node::Ancestor { level, .. } => &["any", &level.to_string()],
        Node::TypeCast { namespace, type_name } => &["cast", namespace, type_name],
    };
    texts.iter().map(ToString::to_string).collect()
}

/// Whether a path names its source, and its nodes in the order they are read: what is negated is negated last.
fn path_of(text: &str) -> Result<Vec<String>, ExpressionParseError> {
    if let Some(at) = text.find(NEXT) {
        return Err(ExpressionParseError::new(text[..at].chars().count() as i32, "A path cannot have the character U+001F."));
    }
    let (nodes, _) = BindingExpressionGrammar::parse(text)?;
    let is_rooted = nodes.iter().any(|node| matches!(node, Node::SelfNode | Node::Name { .. } | Node::Ancestor { .. }));
    let (last, first): (Vec<&Node>, Vec<&Node>) = nodes.iter().partition(|node| node.is_transform_node());
    Ok(std::iter::once(flag(is_rooted).into()).chain(first.into_iter().chain(last).flat_map(texts_of)).collect())
}

/// The namespace, the owner and the name of a property.
fn property_of(text: &str) -> Result<Vec<String>, ExpressionParseError> {
    let (namespace, owner, name) = PropertyParser::parse(text)?;
    Ok(vec![namespace.unwrap_or_default(), owner.unwrap_or_default(), name])
}

/// The texts of the path of a binding, with U+001F between them: `1` when it names its source, or nothing, and then what each node is and what it is
/// made of; for the name of a property its namespace, its owner and the name. A text that is no path has the status of an invalid value, and the
/// column and the message are there. The bytes are the caller's (`ferro_slice_release`). It calls nobody; any thread.
///
/// # Safety
/// `text` has `length` bytes, `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_path(text: *const c_char, length: i64, is_property: bool, out: *mut FerroSlice) -> FerroStatus {
    let (false, Ok(length)) = (text.is_null(), usize::try_from(length)) else {
        return FERRO_INVALID_ARGUMENT;
    };
    // SAFETY: the caller's.
    let text = String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(text.cast(), length) });
    let (status, texts) = match if is_property { property_of(&text) } else { path_of(&text) } {
        Ok(texts) => (FERRO_OK, texts),
        Err(error) => (FERRO_INVALID_VALUE, vec![error.column().to_string(), error.message().into()]),
    };
    // SAFETY: the caller's.
    match unsafe { give(texts.join(NEXT).into_bytes(), out) } {
        FERRO_OK => status,
        failed => failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(text: &str) -> String {
        path_of(text).unwrap().join("|")
    }

    #[test]
    fn the_texts_say_what_each_node_is() {
        assert_eq!(texts("Foo.Bar"), "|property||Foo|property||Bar");
        assert_eq!(texts("$parent[a:B;1].(Grid.Row)"), "1|parent|a|B|1|attached|||Grid|Row");
        assert_eq!(texts("$parent[2]"), "1|any|2");
        assert_eq!(texts("#name.Items[1, two]^"), "1|name|name|property||Items|indexer|2|1|two|stream");
    }

    #[test]
    fn a_path_may_be_its_source() {
        assert_eq!(texts("."), "");
        assert_eq!(texts("$self"), "1");
    }

    #[test]
    fn what_is_negated_is_negated_last() {
        assert_eq!(texts("!!Foo"), "|property||Foo|not|not");
    }

    #[test]
    fn what_separates_the_texts_is_in_none() {
        let error = path_of("Items[a\u{1f}not]").unwrap_err();
        assert_eq!(error.column(), 7);
    }

    #[test]
    fn a_property_has_a_namespace_and_an_owner() {
        assert_eq!(property_of("(a:Grid.Row)").unwrap(), ["a", "Grid", "Row"]);
        assert_eq!(property_of("").unwrap_err().message(), "Expected property name.");
    }
}

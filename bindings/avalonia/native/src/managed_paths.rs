//! The paths of bindings and the names of properties in markup. The grammar is that of FerroUI: .NET gets the parts of a text it has not
//! read before, and makes its accessors of them.

use crate::managed_media::give;
use ferroui_base::data::core::parsers::binding_expression_grammar::{BindingExpressionGrammar, Node};
use ferroui_base::data::core::ExpressionParseError;
use ferroui_capi_base::FerroSlice;
use ferroui_capi::{FerroStatus, FERRO_INVALID_ARGUMENT};
use ferroui_markup::markup::parsers::PropertyParser;
use std::ffi::c_char;

/// What separates the parts of a path, and the texts of a part, of which the first says what it is.
const PARTS: &str = "\u{1f}";
const TEXTS: &str = "\u{1e}";

fn part(texts: &[&str]) -> String {
    texts.join(TEXTS)
}

fn flag(is_set: bool) -> &'static str {
    if is_set {
        "1"
    } else {
        ""
    }
}

/// What .NET makes of a node: `None` for the source itself.
fn part_of(node: &Node) -> Option<String> {
    Some(match node {
        Node::EmptyExpression => return None,
        Node::PropertyName { accepts_null, property_name } => part(&["property", flag(*accepts_null), property_name]),
        Node::AttachedPropertyName { accepts_null, namespace, type_name, property_name } => part(&["attached", flag(*accepts_null), namespace, type_name, property_name]),
        Node::Indexer { arguments } => std::iter::once("indexer").chain(arguments.iter().map(String::as_str)).collect::<Vec<_>>().join(TEXTS),
        Node::Not => part(&["not"]),
        Node::Stream => part(&["stream"]),
        Node::SelfNode => part(&["self"]),
        Node::Name { name } => part(&["name", name]),
        Node::Ancestor { namespace, type_name, level } => part(&["parent", namespace.as_deref().unwrap_or_default(), type_name.as_deref().unwrap_or_default(), &level.to_string()]),
        Node::TypeCast { namespace, type_name } => part(&["cast", namespace, type_name]),
    })
}

/// The parts of a path in the order they are read: what is negated is negated last.
fn path_of(text: &str) -> Result<Vec<String>, ExpressionParseError> {
    let (nodes, _) = BindingExpressionGrammar::parse(text)?;
    let (last, first): (Vec<&Node>, Vec<&Node>) = nodes.iter().partition(|node| node.is_transform_node());
    Ok(first.into_iter().chain(last).filter_map(part_of).collect())
}

/// The namespace, the owner and the name of a property.
fn property_of(text: &str) -> Result<Vec<String>, ExpressionParseError> {
    let (namespace, owner, name) = PropertyParser::parse(text)?;
    Ok(vec![part(&["property", &namespace.unwrap_or_default(), &owner.unwrap_or_default(), &name])])
}

/// The parts of the path of a binding, or of the name of a property, as one text: what each is, and what it names, with U+001E between
/// them and U+001F between the parts. A text that is no path has the part `error` with the column and the message. The bytes are the
/// caller's (`ferro_slice_release`). It calls nobody; any thread.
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
    let parts = if is_property { property_of(&text) } else { path_of(&text) };
    let parts = parts.unwrap_or_else(|error| vec![part(&["error", &error.column().to_string(), error.message()])]);
    // SAFETY: the caller's.
    unsafe { give(parts.join(PARTS).into_bytes(), out) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(text: &str) -> Vec<String> {
        path_of(text).unwrap().iter().map(|part| part.replace(TEXTS, "|")).collect()
    }

    #[test]
    fn the_parts_say_what_they_are() {
        assert_eq!(parts("Foo.Bar"), ["property||Foo", "property||Bar"]);
        assert_eq!(parts("$parent[a:B;1].(Grid.Row)"), ["parent|a|B|1", "attached|||Grid|Row"]);
        assert_eq!(parts("#name.Items[1, two]^"), ["name|name", "property||Items", "indexer|1|two", "stream"]);
        assert_eq!(parts("."), Vec::<String>::new());
    }

    #[test]
    fn what_is_negated_is_negated_last() {
        assert_eq!(parts("!!Foo"), ["property||Foo", "not", "not"]);
    }

    #[test]
    fn a_property_has_a_namespace_and_an_owner() {
        assert_eq!(property_of("(a:Grid.Row)").unwrap(), [part(&["property", "a", "Grid", "Row"])]);
        assert_eq!(property_of("").unwrap_err().message(), "Expected property name.");
    }
}

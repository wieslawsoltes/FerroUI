//! Remove a plain native wrapper while leaving authored child source in place.
use crate::layout::single_content;
use crate::layout_attributes::framework_namespace;
use crate::{LayoutContext, Result, ToolError, error, require};
use ferroui_designer_core::{Ast, Document, Node, NodeId, NodeKind, SourceSpan, TextPatch};
use serde::Serialize;
use std::collections::BTreeMap;

#[path = "layout_unwrap_properties.rs"]
mod properties;
#[path = "layout_unwrap_bindings.rs"]
mod bindings;
pub use properties::{is_unwrap_layout_property, supports_layout_unwrap_wrapper};

/// The lexical children that replace a wrapper in one authored content slot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectionUnwrap {
    pub wrapper: NodeId,
    pub parent: NodeId,
    pub container: NodeId,
    pub children: Vec<NodeId>,
    #[serde(skip)]
    patches: Vec<TextPatch>,
}

impl SelectionUnwrap {
    /// Apply these disjoint splices together in the reviewed document revision.
    pub fn xaml_patches(&self) -> &[TextPatch] {
        &self.patches
    }
}

/// Adopt the existing parent layout and retain each child's authored source.
///
/// The wrapper and its optional explicit content slot are the only syntax
/// removed. Verify the resulting lexical positions in a private core snapshot.
pub fn plan_selection_unwrap(document: &Document, wrapper: NodeId) -> Result<SelectionUnwrap> {
    require(
        document.is_valid(),
        "Repair the source before removing a layout wrapper",
    )?;
    let ast = document.ast();
    let wrapper = ast
        .node(wrapper)
        .filter(|node| node.kind == NodeKind::Element)
        .ok_or_else(|| ToolError("Select one authored layout wrapper".into()))?;
    require(
        framework_namespace(wrapper.namespace_uri.as_deref())
            && supports_layout_unwrap_wrapper(wrapper.local_name()),
        "Select a plain native layout wrapper",
    )?;
    let container = wrapper
        .parent
        .and_then(|id| ast.node(id))
        .ok_or_else(|| ToolError("The document root cannot be unwrapped".into()))?;
    let parent = if container.kind == NodeKind::PropertyElement {
        container
            .parent
            .and_then(|id| ast.node(id))
            .ok_or_else(|| ToolError("The wrapper has no authored layout parent".into()))?
    } else {
        container
    };
    require(
        parent.kind == NodeKind::Element
            && framework_namespace(parent.namespace_uri.as_deref())
            && (supports_layout_unwrap_wrapper(parent.local_name())
                || single_content(parent.local_name())),
        "This parent has no supported content slot for the lifted controls",
    )?;
    let bounds = BTreeMap::new();
    let context = LayoutContext::new(document, &bounds);
    let destination = content_slot(&context, parent)?;
    require(
        destination.id == container.id,
        "The wrapper is outside the parent's authored content slot",
    )?;
    properties::check_wrapper_attributes(ast, wrapper)?;
    let content = content_slot(&context, wrapper)?;
    require(
        wrapper
            .children
            .iter()
            .filter_map(|&id| ast.node(id))
            .all(|node| node.kind != NodeKind::PropertyElement || node.id == content.id),
        "The wrapper owns property elements other than its content slot. Move them before removing it.",
    )?;
    if content.id != wrapper.id {
        require(
            content.attributes.is_empty(),
            "The explicit wrapper content slot has its own attributes or namespace scope",
        )?;
    }
    let children = direct_elements(ast, content);
    require(
        !children.is_empty(),
        "The layout wrapper has no authored children to lift",
    )?;
    require(
        wrapper.local_name() != "Border" || children.len() == 1,
        "A Border wrapper must have one authored child",
    )?;
    let siblings = direct_elements(ast, container);
    let index = siblings
        .iter()
        .position(|&id| id == wrapper.id)
        .ok_or_else(|| ToolError("The wrapper is no longer in the authored child list".into()))?;
    require(
        !single_content(parent.local_name()) || (siblings.len() == 1 && children.len() == 1),
        "The parent accepts only one child",
    )?;
    bindings::check_promoted_bindings(ast, &children)?;
    let mut patches = Vec::new();
    remove_tags(document, wrapper, &mut patches)?;
    if content.id != wrapper.id {
        remove_tags(document, content, &mut patches)?;
    }
    patches.sort_by_key(|patch| patch.span.start);
    let mut result = document.snapshot_without_history();
    result
        .apply_text_patches(
            document.revision(),
            "Review layout removal",
            patches.clone(),
        )
        .map_err(error)?;
    let mut expected = siblings;
    expected.splice(index..=index, children.iter().copied());
    let actual = result
        .ast()
        .node(container.id)
        .map(|node| direct_elements(result.ast(), node))
        .unwrap_or_default();
    require(
        actual == expected
            && result.ast().node(wrapper.id).is_none()
            && (content.id == wrapper.id || result.ast().node(content.id).is_none())
            && children.iter().all(|&id| {
                let Some(before) = ast.node(id) else {
                    return false;
                };
                result.ast().node(id).is_some_and(|after| {
                    after.parent == Some(container.id)
                        && after.namespace_uri == before.namespace_uri
                        && result.source()[after.span.range()]
                            == document.source()[before.span.range()]
                })
            }),
        "Removing this wrapper cannot preserve the authored child identities and order",
    )?;
    Ok(SelectionUnwrap {
        wrapper: wrapper.id,
        parent: parent.id,
        container: container.id,
        children,
        patches,
    })
}

fn direct_elements(ast: &Ast, parent: &Node) -> Vec<NodeId> {
    parent
        .children
        .iter()
        .copied()
        .filter(|&id| {
            ast.node(id)
                .is_some_and(|child| child.kind == NodeKind::Element)
        })
        .collect()
}

fn content_slot<'a>(context: &LayoutContext<'a>, owner: &'a Node) -> Result<&'a Node> {
    let ast = context.document.ast();
    let content = ast
        .node(context.content_container(owner.id)?)
        .ok_or_else(|| ToolError("The authored content slot changed".into()))?;
    let slots = owner
        .children
        .iter()
        .filter_map(|&id| ast.node(id))
        .filter(|node| {
            node.kind == NodeKind::PropertyElement
                && node
                    .local_name()
                    .rsplit_once('.')
                    .is_some_and(|(_, name)| matches!(name, "Children" | "Child" | "Content"))
        });
    let expected_count = if content.id == owner.id { 0 } else { 1 };
    require(
        slots.count() == expected_count,
        "The parent has ambiguous authored content slots",
    )?;
    if content.id != owner.id {
        require(
            valid_slot(owner.local_name(), content)
                && direct_elements(ast, owner).is_empty()
                && content
                    .children
                    .iter()
                    .filter_map(|&id| ast.node(id))
                    .all(|node| node.kind != NodeKind::PropertyElement),
            "This explicit authored content slot cannot accept lifted controls",
        )?;
    }
    for node in [owner, content] {
        require(
            !node
                .children
                .iter()
                .filter_map(|&id| ast.node(id))
                .any(|child| {
                    child.kind == NodeKind::CData
                        || (child.kind == NodeKind::Text
                            && child
                                .text
                                .as_deref()
                                .is_some_and(|value| !value.trim().is_empty()))
                }),
            "The content slot mixes controls with authored text",
        )?;
    }
    let (_, member) = expected_slot(owner.local_name());
    require(
        !owner.attributes.iter().any(|attr| {
            !attr.is_namespace() && attr.name.rsplit([':', '.']).next() == Some(member)
        }),
        "An authored content attribute owns this slot",
    )?;
    Ok(content)
}

fn expected_slot(owner: &str) -> (&str, &str) {
    match owner {
        "Border" | "Decorator" | "Viewbox" => ("Decorator", "Child"),
        name if single_content(name) => ("ContentControl", "Content"),
        _ => ("Panel", "Children"),
    }
}

fn valid_slot(owner: &str, content: &Node) -> bool {
    let (base, member) = expected_slot(owner);
    content
        .local_name()
        .rsplit_once('.')
        .is_some_and(|(declaring, name)| {
            (declaring == owner || declaring == base) && name == member
        })
        && framework_namespace(content.namespace_uri.as_deref())
}

fn remove_tags(document: &Document, node: &Node, patches: &mut Vec<TextPatch>) -> Result<()> {
    let closing = node
        .closing_span
        .ok_or_else(|| ToolError("The layout wrapper must contain an explicit child".into()))?;
    let preserve = std::iter::successors(Some(node), |node| {
        node.parent.and_then(|id| document.ast().node(id))
    })
    .find_map(|node| node.attribute("xml:space"))
        == Some("preserve");
    for span in [node.opening_span, closing] {
        let span = if preserve {
            span
        } else {
            tag_line(document.source(), span)
        };
        patches.push(TextPatch {
            span,
            replacement: String::new(),
        });
    }
    Ok(())
}

fn tag_line(source: &str, span: SourceSpan) -> SourceSpan {
    let start = source[..span.start]
        .rfind('\n')
        .map_or(0, |index| index + 1);
    let end = source[span.end..]
        .find('\n')
        .map_or(source.len(), |index| span.end + index);
    if source[start..span.start]
        .bytes()
        .all(|byte| matches!(byte, b' ' | b'\t'))
        && source[span.end..end]
            .bytes()
            .all(|byte| matches!(byte, b' ' | b'\t' | b'\r'))
    {
        SourceSpan::new(start, if end < source.len() { end + 1 } else { end })
    } else {
        span
    }
}

#[cfg(test)]
#[path = "layout_unwrap_source_tests.rs"]
mod tests;

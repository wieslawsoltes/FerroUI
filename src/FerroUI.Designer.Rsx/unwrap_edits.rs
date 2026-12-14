//! Lift mapped layout children out of a structural Rust wrapper.
use crate::catalog::Children;
use crate::layout_edits::{layout_order, program_count};
use crate::registered::Class;
use crate::source_edits::merge_insertions;
use crate::xaml::XamlTree;
use crate::{RsxChildEdit, RsxNode, RsxPreviewMarkup, RsxProjection};
use ferroui_designer_core::{Document, Edit, NodeId, TextPatch};
use ferroui_designer_tools::{is_unwrap_layout_property, supports_layout_unwrap_wrapper};
use ferroui_view_syntax::{Attribute, Node};
use std::collections::{BTreeMap, BTreeSet};
use syn::ext::IdentExt;

#[path = "unwrap_source.rs"]
mod source;
#[cfg(test)]
#[path = "unwrap_edits_tests.rs"]
mod tests;

impl RsxProjection<'_> {
    /// Validate a native unwrap draft and retain the original Rust children and their source ranges.
    /// The draft lifts existing children in order, preserving their IDs and property values.
    pub fn unwrap_layout(
        &self,
        current: &Document,
        draft: &Document,
        wrapper: NodeId,
    ) -> Result<RsxChildEdit, String> {
        self.unwrap_layout_with_attributes(current, draft, wrapper, &[])
    }

    /// Validate the lifted Rust children and exact literal anchor changes in a Canvas draft.
    pub fn unwrap_layout_with_attributes(
        &self,
        current: &Document,
        draft: &Document,
        wrapper: NodeId,
        attributes: &[Edit],
    ) -> Result<RsxChildEdit, String> {
        let markup = self.preview_markup();
        if !current.is_valid() || current.source() != markup.source || !draft.is_valid() {
            return Err("Use the current Rust projection before removing its wrapper".into());
        }
        let original = current
            .ast()
            .elements()
            .filter_map(|node| {
                Some((
                    node.id,
                    markup.controls.binary_search(&node.span.start).ok()?,
                ))
            })
            .collect::<BTreeMap<_, _>>();
        let parent = current
            .ast()
            .node(wrapper)
            .and_then(|node| node.parent)
            .ok_or("The Rust wrapper needs an authored parent")?;
        let parent_index = *original
            .get(&parent)
            .ok_or("The parent has no Rust mapping")?;
        let wrapper_index = *original
            .get(&wrapper)
            .ok_or("The wrapper has no Rust mapping")?;
        let container = &self.nodes[parent_index];
        let wrapper_node = &self.nodes[wrapper_index];
        if !container.editable_children()
            || !container.child_indices.contains(&wrapper_index)
            || (container.class.children() != Children::Panel
                && wrapper_node.child_indices.len() != 1)
        {
            return Err("The Rust container cannot accept the lifted children".into());
        }
        validate_wrapper(self.source, wrapper_node)?;

        let mut order = Vec::new();
        layout_order(draft, draft.ast().root(), &mut order);
        let mut expected = original
            .iter()
            .filter(|(node, _)| **node != wrapper)
            .collect::<Vec<_>>();
        expected.sort_unstable_by_key(|(_, index)| **index);
        if !order.iter().eq(expected.into_iter().map(|(node, _)| node)) {
            return Err(
                "The wrapper draft changed the order or identity of surviving controls".into(),
            );
        }

        let values = self.unwrap_anchor_edits(container, wrapper_node, &original, attributes)?;
        let patches = vec![self.lift_wrapper_source(parent_index, wrapper_node, values)?];
        let authored_source = TextPatch::apply_all(self.source, patches.clone())
            .map_err(|error| error.to_string())?;
        let modules = self.draft_module_sources(&authored_source)?;
        let actual = self.catalog.project_with_modules(
            &authored_source,
            self.invocation.start,
            modules.as_ref(),
        )?;
        let state_classes = original
            .iter()
            .filter_map(|(&node, &index)| {
                let groups = self.states.get(&index)?;
                Some((
                    node,
                    (
                        groups.anchor.as_str(),
                        self.nodes[index].properties.contains_key("Classes"),
                    ),
                ))
            })
            .collect();
        let expected = XamlTree::layout(draft, self.catalog, &state_classes)?;
        if actual.invocation.start != self.invocation.start
            || actual.nodes.len() != order.len()
            || actual.omitted_count != self.omitted_count
            || actual.animation_issues.len() != self.animation_issues.len()
            || actual.style_issues.len() != self.style_issues.len()
            || actual.tree != expected.tree
            || !actual.matches_behavior_models(&expected.behavior_models())
            || program_count(self, &BTreeSet::new()) != program_count(&actual, &BTreeSet::new())
        {
            return Err(
                "Removing the wrapper would change an unmapped Rust control or declaration".into(),
            );
        }
        for (&table, node) in order.iter().zip(&actual.nodes) {
            if !node
                .columns
                .as_ref()
                .map(|columns| columns.matches_layout(draft, table))
                .transpose()?
                .unwrap_or(true)
            {
                return Err("Removing the wrapper would change authored Rust columns".into());
            }
        }
        let RsxPreviewMarkup {
            source: projected_source,
            controls: starts,
            ..
        } = actual.preview_markup();
        Ok(RsxChildEdit {
            patches,
            controls: order
                .iter()
                .copied()
                .zip(actual.nodes.iter().map(|node| node.name))
                .collect(),
            projected_starts: order.into_iter().zip(starts).collect(),
            authored_source,
            projected_source,
        })
    }

    fn unwrap_anchor_edits(
        &self,
        parent: &RsxNode,
        wrapper: &RsxNode,
        indices: &BTreeMap<NodeId, usize>,
        attributes: &[Edit],
    ) -> Result<BTreeMap<usize, Vec<TextPatch>>, String> {
        let mut values = BTreeMap::<usize, Vec<TextPatch>>::new();
        if attributes.is_empty() {
            return Ok(values);
        }
        if !matches!(&parent.class, Class::Builtin(kind) if kind == "Canvas") {
            return Err("Keep Canvas Positions needs a native Rust Canvas parent".into());
        }
        for &child in &wrapper.child_indices {
            if let Some(name) = self.nodes[child]
                .expressions
                .keys()
                .find(|name| canvas_anchor(name))
            {
                return Err(format!(
                    "{name} is a Rust expression; resolve it before keeping Canvas positions"
                ));
            }
        }
        let mut seen = BTreeSet::new();
        for edit in attributes {
            let (node, name, value) = match edit {
                Edit::SetAttribute { node, name, value } => (node, name, Some(value.as_str())),
                Edit::RemoveAttribute { node, name } => (node, name, None),
                _ => return Err("Keeping Canvas positions only changes authored anchors".into()),
            };
            let index = *indices
                .get(node)
                .filter(|index| wrapper.child_indices.contains(index))
                .ok_or("A Canvas anchor edit must target a lifted direct Rust child")?;
            if !canvas_anchor(name) || !seen.insert((index, name)) {
                return Err("Choose one checked edit per Canvas anchor".into());
            }
            let patch = self.layout_value(index, name, value)?;
            values.entry(index).or_default().push(patch);
        }
        for patches in values.values_mut() {
            merge_insertions(patches);
        }
        Ok(values)
    }
}

fn canvas_anchor(name: &str) -> bool {
    matches!(
        name,
        "Canvas.Left" | "Canvas.Top" | "Canvas.Right" | "Canvas.Bottom"
    )
}

fn validate_wrapper(source: &str, wrapper: &RsxNode) -> Result<(), String> {
    let Class::Builtin(kind) = &wrapper.class else {
        return Err("Choose a built-in Rust layout wrapper".into());
    };
    if !supports_layout_unwrap_wrapper(kind) || wrapper.child_indices.is_empty() {
        return Err("Choose a built-in Rust layout wrapper with authored children".into());
    }
    if wrapper.has_dynamic_children() {
        return Err("Move the dynamic children out of this Rust wrapper in source".into());
    }
    let tokens = source[wrapper.span.range()]
        .parse()
        .map_err(|_| "Read the current Rust wrapper tokens first")?;
    let nodes = ferroui_view_syntax::parse(tokens)
        .map_err(|_| "The Rust wrapper constructor is ambiguous")?;
    let [Node::Element(element)] = nodes.as_slice() else {
        return Err("Choose one mapped Rust wrapper constructor".into());
    };
    for attribute in &element.attributes {
        let (owner, name) = match attribute {
            Attribute::Value { owner, name, .. } => {
                (owner.as_ref().map(|owner| owner.unraw().to_string()), name)
            }
            Attribute::Call { name, arguments } if arguments.len() == 1 => (None, name),
            Attribute::Call { name, .. } => {
                return Err(format!(
                    "Keep the Rust wrapper to preserve its `{name}` call"
                ));
            }
        };
        let setter = name.unraw().to_string();
        if owner.is_none() && setter == "children" && wrapper.child_collection.is_some() {
            continue;
        }
        if !wrapper
            .class
            .xaml_property(owner.as_deref(), &setter)
            .is_some_and(|property| {
                wrapper.properties.contains_key(&property)
                    && is_unwrap_layout_property(kind, &property)
            })
        {
            return Err(format!(
                "Keep the Rust wrapper to preserve its `{name}` declaration"
            ));
        }
    }
    Ok(())
}

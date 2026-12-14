//! Translate a checked panel replacement without rebuilding its Rust children.
use crate::layout_edits::{layout_order, program_count};
use crate::registered::Class;
use crate::xaml::XamlTree;
use crate::{RsxChildEdit, RsxPreviewMarkup, RsxProjection};
use ferroui_designer_core::{Document, NodeId, NodeKind, TextPatch};
use ferroui_designer_tools::supports_panel_conversion;
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
#[path = "panel_conversion_tests.rs"]
mod tests;
#[path = "panel_conversion_tokens.rs"]
mod tokens;

impl RsxProjection<'_> {
    /// Convert a built-in flow panel using a native draft that retains the child identities.
    /// The caller supplies canonical destination layout values and the draft's replacement ID.
    pub fn convert_panel(
        &self,
        current: &Document,
        draft: &Document,
        panel: NodeId,
        replacement: NodeId,
        values: &[(&str, String)],
    ) -> Result<RsxChildEdit, String> {
        let markup = self.preview_markup();
        if !current.is_valid() || current.source() != markup.source || !draft.is_valid() {
            return Err("Use the accepted Rust projection before converting its panel".into());
        }
        let mut original: BTreeMap<_, _> = current
            .ast()
            .elements()
            .filter_map(|node| {
                Some((
                    node.id,
                    markup.controls.binary_search(&node.span.start).ok()?,
                ))
            })
            .collect();
        let index = original
            .remove(&panel)
            .ok_or("The panel has no authored Rust mapping")?;
        if original.insert(replacement, index).is_some()
            || replacement == panel
            || draft.ast().node(panel).is_some()
        {
            return Err("The replacement must have its own draft panel identity".into());
        }
        let source = &self.nodes[index];
        let Class::Builtin(from) = &source.class else {
            return Err("Choose a mapped built-in Rust panel".into());
        };
        let target = draft
            .ast()
            .node(replacement)
            .filter(|node| node.kind == NodeKind::Element)
            .and_then(|node| {
                self.catalog
                    .xaml(node.local_name(), node.namespace_uri.as_deref())
            })
            .filter(
                |class| matches!(class, Class::Builtin(name) if supports_panel_conversion(name)),
            )
            .ok_or("Choose a supported built-in replacement panel")?;
        if !supports_panel_conversion(from) || from == target.name() {
            return Err("Choose a different supported built-in Rust panel".into());
        }
        let children = direct_controls(current, panel);
        if source.has_dynamic_children()
            || children != direct_controls(draft, replacement)
            || !children
                .iter()
                .map(|id| original.get(id))
                .eq(source.child_indices.iter().map(Some))
        {
            return Err("Panel conversion needs an unchanged, fully mapped Rust child list".into());
        }
        if (from == "FlexPanel") != (target.name() == "FlexPanel")
            && source.child_indices.iter().any(|&child| {
                let child = &self.nodes[child];
                child
                    .properties
                    .keys()
                    .chain(child.expressions.keys())
                    .any(|key| key.starts_with("Flex."))
            })
        {
            return Err("Remove the children's authored Flex item settings before converting the Rust panel".into());
        }
        let mut order = Vec::new();
        layout_order(draft, draft.ast().root(), &mut order);
        let mut expected = original.iter().collect::<Vec<_>>();
        expected.sort_unstable_by_key(|(_, index)| **index);
        if !order.iter().eq(expected.into_iter().map(|(node, _)| node)) {
            return Err(
                "The panel draft changed the order or identity of surviving controls".into(),
            );
        }

        let patches = tokens::plan(self, index, &target, values)?;
        self.verify_panel_conversion(draft, original, order, patches)
    }

    fn verify_panel_conversion(
        &self,
        draft: &Document,
        original: BTreeMap<NodeId, usize>,
        order: Vec<NodeId>,
        patches: Vec<TextPatch>,
    ) -> Result<RsxChildEdit, String> {
        let authored_source = TextPatch::apply_all(self.source, patches.clone())
            .map_err(|error| error.to_string())?;
        let modules = self.draft_module_sources(&authored_source)?;
        let actual = self.catalog.project_with_modules(
            &authored_source,
            self.invocation.start,
            modules.as_ref(),
        )?;
        let state_classes = original
            .into_iter()
            .filter_map(|(node, index)| {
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
                "The panel conversion would change an unmapped Rust control or declaration".into(),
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
                return Err("The panel conversion would change authored Rust columns".into());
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
}

fn direct_controls(document: &Document, parent: NodeId) -> Vec<NodeId> {
    document
        .ast()
        .element_children(parent)
        .into_iter()
        .filter(|&node| {
            document
                .ast()
                .node(node)
                .is_some_and(|node| node.kind == NodeKind::Element)
        })
        .collect()
}

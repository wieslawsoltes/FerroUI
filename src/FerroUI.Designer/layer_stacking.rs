//! Keep authored child order while changing the native sibling paint order.
use crate::layout_property::{LayoutTarget, RustLayoutMap, RustSource};
use crate::DesignerSession;
use ferroui_base::Visual;
use ferroui_controls::Panel;
use ferroui_designer_core::{Edit, NodeId};
use ferroui_designer_tools::LayoutContext;
use std::collections::{BTreeMap, BTreeSet};

#[path = "layer_stacking_order.rs"]
mod order;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LayerStackDirection {
    Forward,
    Backward,
    Front,
    Back,
}

impl DesignerSession {
    /// Plan exact changes to native `ZIndex`, in the accepted authored scope.
    /// Stable sibling order breaks equal-value ties. A no-op returns no edits.
    pub(crate) fn plan_layer_stacking(
        &self,
        selection: &[NodeId],
        direction: LayerStackDirection,
        rust: Option<RustSource<'_>>,
    ) -> Result<Vec<Edit>, String> {
        self.ensure_writable().map_err(|error| error.to_string())?;
        if !self.can_manipulate() {
            return Err("Open the current design before stacking layers".into());
        }
        if self.is_playing()
            || self.time() != 0.0
            || self.recording()
            || !self.animation.target_elapsed.is_empty()
            || self.has_interaction_preview()
        {
            return Err("Stop timeline and interaction previews before stacking layers".into());
        }
        let Some(&first) = selection.first() else {
            return Err("Select one or more sibling layers".into());
        };
        let selected = selection.iter().copied().collect::<BTreeSet<_>>();
        if selected.len() != selection.len() {
            return Err("Select distinct sibling layers".into());
        }
        let owner = crate::workspace_tools::parent(self, first)?;
        for &node in selection {
            self.ensure_layer_manipulable(node)?;
            if crate::workspace_tools::parent(self, node)? != owner {
                return Err("Stacking needs layers with the same authored parent".into());
            }
        }
        self.ensure_layer_container_context(owner, selection)?;
        let local = if rust.is_none() {
            self.rust
                .as_ref()
                .map(|rust| rust.projection())
                .transpose()?
        } else {
            None
        };
        let rust = rust.or_else(|| {
            local
                .as_ref()
                .map(|projection| (projection.source(), projection))
        });
        let map = rust.map(RustLayoutMap::new);
        let members = members(self, owner, &selected, map.as_ref())?;
        let levels = members
            .iter()
            .map(|member| member.level)
            .collect::<Vec<_>>();
        order::plan(&levels, direction)?
            .into_iter()
            .map(|(index, level)| {
                let member = &members[index];
                Ok(Edit::SetAttribute {
                    node: member.node,
                    name: member.property.clone()?,
                    value: level.to_string(),
                })
            })
            .collect()
    }
}

struct Member {
    node: NodeId,
    level: order::Level,
    property: Result<String, String>,
}

fn members(
    session: &DesignerSession,
    owner: NodeId,
    selected: &BTreeSet<NodeId>,
    map: Option<&RustLayoutMap<'_>>,
) -> Result<Vec<Member>, String> {
    let panel = session
        .preview
        .unique_scenario_visual(owner)
        .map_err(|_| "Open the definition to stack uniquely authored native siblings")?
        .and_then(|visual| visual.cast::<Panel>())
        .filter(|panel| !panel.is_items_host())
        .ok_or("Stacking needs a native panel with authored child layers")?;
    if crate::workspace_tools::is_custom_panel(session, owner) {
        return Err("Stacking needs a panel with stable native sibling order".into());
    }
    if let Some(map) = map {
        let target = LayoutTarget::find(session, owner, Some(map))?
            .ok_or("The parent panel has no current Rust source mapping")?;
        if target
            .rust
            .is_none_or(|(_, node)| node.has_dynamic_children())
        {
            return Err("Stacking needs a complete static Rust child list".into());
        }
    }
    let document = session.document();
    let mut authored = LayoutContext::new(document, &BTreeMap::new())
        .children(owner)
        .map_err(|error| error.to_string())?
        .into_iter()
        .collect::<BTreeSet<_>>();
    if !selected.is_subset(&authored) {
        return Err("Stacking needs direct authored child layers".into());
    }
    let children = panel.visual_children().snapshot();
    let members = children
        .iter()
        .map(|visual| {
            let node = session
                .preview
                .source_id(visual)
                .filter(|node| authored.remove(node))
                .ok_or("Stacking needs the complete authored native sibling list")?;
            member(session, visual, node, selected.contains(&node), map)
        })
        .collect::<Result<Vec<_>, _>>()?;
    if !authored.is_empty() {
        return Err("Stacking needs the complete authored native sibling list".into());
    }
    Ok(members)
}

fn member(
    session: &DesignerSession,
    visual: &Visual,
    node: NodeId,
    selected: bool,
    map: Option<&RustLayoutMap<'_>>,
) -> Result<Member, String> {
    let target = LayoutTarget::find(session, node, map)?
        .filter(|target| std::ptr::eq(visual, &*target.layout.clone().upcast::<Visual>()))
        .ok_or("Stacking needs a unique native visual for each authored sibling")?;
    if target
        .rust
        .is_some_and(|(_, source)| source.expressions.contains_key("ZIndex"))
    {
        return Err("A sibling's computed Rust ZIndex has no exact authored paint order".into());
    }
    let property = (|| {
        let definition = Visual::z_index_property();
        target.guard()?;
        target.check_property(definition.as_property(), "ZIndex")?;
        Ok(target
            .writable_attribute(definition.as_property())?
            .map_or_else(|| "ZIndex".into(), |attribute| attribute.name.clone()))
    })();
    let level = order::Level {
        z: visual.z_index(),
        selected,
        writable: property.is_ok(),
    };
    Ok(Member {
        node,
        level,
        property,
    })
}

#[cfg(test)]
#[path = "layer_stacking_tests.rs"]
mod tests;

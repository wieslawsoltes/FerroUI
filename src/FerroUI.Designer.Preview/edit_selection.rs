use crate::document::DesignDocument;
use crate::protocol::DragOrigin;
use ferroui_designer_core::{ChangeSet, Document, NodeId, NodeKind, TextPatch};
use ferroui_designer_language::{LineIndex, Range};

pub(crate) fn dropped_node(
    document: &Document,
    change: &ChangeSet,
    origin: &DragOrigin,
) -> Option<NodeId> {
    match origin {
        DragOrigin::Node { node, .. } => Some(*node),
        DragOrigin::Nodes { anchor, .. } => Some(*anchor),
        DragOrigin::Asset { .. } | DragOrigin::Image { .. } => change.inserted.iter().copied().find(|id| {
            document.ast().node(*id).is_some_and(|node| {
                node.kind == NodeKind::Element
                    && node
                        .parent
                        .is_none_or(|parent| !change.inserted.contains(&parent))
            })
        }),
    }
}

pub(crate) fn authored_range(
    design: &DesignDocument<'_>,
    draft: &Document,
    patches: &[TextPatch],
    node: NodeId,
) -> Option<Range> {
    let ast = draft.ast();
    if let Some(rsx) = &design.rsx {
        // FerroLean: preview_patch_reverse_tiebreak_order — use TextPatch::apply_all,
        // module-aware reprojection with shifted invocation start, and element-only ordinal lookup.
        let edited = TextPatch::apply_all(design.source, patches.to_vec()).ok()?;
        let modules = rsx.draft_module_sources(&edited).ok()?;
        let start = rsx.invocation_start_after(patches).ok()?;
        let projection = design
            .rsx_catalog()
            .project_with_modules(&edited, start, modules.as_ref())
            .ok()?;
        let index = if projection.nodes.len() == rsx.nodes.len() {
            design.rsx_node(node).map(|(ordinal, _)| ordinal)
        } else {
            None
        }
        .or_else(|| {
            ast.nodes_in_source_order()
                .filter(|entry| entry.kind == NodeKind::Element)
                .position(|entry| entry.id == node)
        })?;
        LineIndex::new(&edited)
            .range(projection.nodes.get(index)?.name)
            .ok()
    } else {
        LineIndex::new(draft.source())
            .range(ast.node(node)?.name_span)
            .ok()
    }
}

/// Map the same controls after an RSX patch that changes only style declarations.
pub(crate) fn rsx_control_ranges(
    design: &DesignDocument<'_>, patches: &[TextPatch], selection: &[NodeId],
) -> Result<Vec<Range>, String> {
    let Some(rsx) = design.rsx.as_ref().filter(|_| !selection.is_empty() && !patches.is_empty())
    else { return Ok(Vec::new()); };
    let edited = TextPatch::apply_all(design.source, patches.to_vec()).map_err(|error| error.to_string())?;
    let modules = rsx.draft_module_sources(&edited)?;
    let projection = design.rsx_catalog().project_with_modules(&edited, rsx.invocation_start_after(patches)?, modules.as_ref())?;
    let index = LineIndex::new(&edited);
    Ok(selection.iter().filter_map(|&id| {
        let (ordinal, _) = design.rsx_node(id)?;
        index.range(projection.nodes.get(ordinal)?.name).ok()
    }).collect())
}

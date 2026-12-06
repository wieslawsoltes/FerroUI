use super::{
    Axis, AxisInfo, Definitions, Document, Edit, GridLength, GridTrackPlacement,
    MAX_GRID_TRACK_MOVE_LENGTH, NodeId, Result, attached_name, content_children, definitions,
    error, integer_property, require, with_track_token,
};
use std::{collections::BTreeMap, ops::Range};

pub(super) fn plan(
    document: &Document,
    panel: NodeId,
    axis: Axis,
    tracks: Range<usize>,
    destination: usize,
    placements: Option<&BTreeMap<NodeId, GridTrackPlacement>>,
) -> Result<Vec<Edit>> {
    let info = AxisInfo::new(axis);
    let definitions = definitions(document, panel, &info)?;
    let count = definitions.values.len();
    require(
        (1..=MAX_GRID_TRACK_MOVE_LENGTH).contains(&tracks.len())
            && tracks.end <= count
            && destination <= count.saturating_sub(tracks.len()),
        format!(
            "Move up to {MAX_GRID_TRACK_MOVE_LENGTH} consecutive Grid tracks within the same axis"
        ),
    )?;
    if tracks.start == destination {
        return Ok(Vec::new());
    }

    let mut order: Vec<_> = (0..count).collect();
    let moved: Vec<_> = order.drain(tracks.clone()).collect();
    order.splice(destination..destination, moved);
    let mut new_index = vec![0; count];
    for (index, &old) in order.iter().enumerate() {
        new_index[old] = index;
    }

    let mut edits = definition_edits(panel, &definitions, tracks, destination, &order)?;
    let children = content_children(document, definitions.owner)?;
    require(
        placements.is_none_or(|placements| placements.len() == children.len()),
        "The Grid contains generated or unmapped children; edit their source",
    )?;
    for child in children {
        let authored = GridTrackPlacement {
            index: integer_property(document, child, info.position, 0)?,
            span: integer_property(document, child, info.span, 1)?,
        };
        let placement = match placements {
            Some(placements) => *placements
                .get(&child.id)
                .ok_or_else(|| error("A Grid child has no resolved placement"))?,
            None => authored,
        };
        require(placement.span > 0, "Grid spans must be positive")?;
        let start = placement.index.min(count - 1);
        let span = placement.span.min(count - start);
        let mapped = &new_index[start..start + span];
        let new_start = *mapped.iter().min().expect("Grid span is positive");
        let new_end = *mapped.iter().max().expect("Grid span is positive");
        require(
            new_end - new_start + 1 == span,
            "Moving these tracks would split a Grid child's occupied span",
        )?;
        // Keep authored/style-owned values when they produce the intended placement.
        // Moving a clipped span can expose more tracks, which requires an explicit span.
        for (property, changed, value) in [
            (info.position, start != new_start, new_start),
            (
                info.span,
                placement.span.min(count - new_start) != span,
                span,
            ),
        ] {
            if changed {
                let name = attached_name(document, child, property, &mut edits)?;
                edits.push(Edit::SetAttribute {
                    node: child.id,
                    name,
                    value: value.to_string(),
                });
            }
        }
    }
    let mut candidate = document.snapshot_without_history();
    candidate
        .apply("Validate Grid track reorder", edits.clone())
        .map_err(error)?;
    Ok(edits)
}

fn definition_edits(
    panel: NodeId,
    definitions: &Definitions<'_>,
    tracks: Range<usize>,
    destination: usize,
    order: &[usize],
) -> Result<Vec<Edit>> {
    if let Some(collection) = definitions.collection {
        let move_track = |offset: usize| Edit::MoveNode {
            node: definitions.nodes[tracks.start + offset].id,
            parent: collection.id,
            index: destination + offset,
        };
        let offsets = 0..tracks.len();
        // A MoveNode index is measured after removing that single node. When the
        // group moves toward the end, move its final member first to retain order.
        return Ok(if destination > tracks.start {
            offsets.rev().map(move_track).collect()
        } else {
            offsets.map(move_track).collect()
        });
    }
    let attribute = definitions
        .attribute
        .ok_or_else(|| error("The Grid axis has no authored tracks to move"))?;
    let parts: Vec<_> = attribute.value.split(',').collect();
    require(
        parts.len() == order.len(),
        "Grid tracks no longer match their source",
    )?;
    for part in &parts {
        GridLength::parse(part)?;
    }
    let value = order
        .iter()
        .enumerate()
        .map(|(index, &old)| with_track_token(parts[index], parts[old].trim()))
        .collect::<Vec<_>>()
        .join(",");
    if value == attribute.value {
        return Ok(Vec::new());
    }
    Ok(vec![Edit::SetAttribute {
        node: panel,
        name: attribute.name.clone(),
        value,
    }])
}

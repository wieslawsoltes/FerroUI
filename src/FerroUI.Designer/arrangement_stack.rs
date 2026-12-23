//! Review native StackPanel spacing as a single source edit.
use super::geometry::{Draft, Position};
use super::rounding;
use crate::layout_property::{LayoutTarget, RustLayoutMap};
use crate::{DesignerSession, workspace_tools};
use ferroui_base::layout::Orientation;
use ferroui_base::{Point, Visual};
use ferroui_controls::{ReversibleStackPanel, StackPanel};
use ferroui_designer_core::{Edit, NodeId};
use ferroui_designer_tools::{Axis, Point as LayoutPoint, Rect, plan_layout_attributes};
use std::collections::{BTreeMap, BTreeSet};

#[path = "arrangement_stack_guards.rs"]
mod guards;
use guards::{check_child, check_owner, check_stable};

pub(super) fn ordered_members(
    session: &DesignerSession,
    owner: NodeId,
    stack: &StackPanel,
    targets: &BTreeMap<NodeId, LayoutTarget<'_>>,
    map: Option<&RustLayoutMap<'_>>,
) -> Result<Vec<NodeId>, String> {
    let children = stack.children().snapshot();
    let mut order = Vec::new();
    let mut seen = BTreeSet::new();
    for child in children.iter() {
        let id = session
            .preview
            .source_id(child)
            .filter(|&id| workspace_tools::parent(session, id).ok() == Some(owner))
            .ok_or("Generated Stack children have no direct authored source order")?;
        if !child.is_visible() {
            let hidden = LayoutTarget::find(session, id, map)?
                .filter(|target| target.layout == *child)
                .ok_or("A hidden Stack child has no stable authored layout mapping")?;
            check_stable(&hidden, Visual::is_visible_property().as_property())?;
            continue;
        }
        let target = targets
            .get(&id)
            .ok_or("Select every visible direct child of the Stack group")?;
        if target.layout != *child || !seen.insert(id) {
            return Err("The Stack group has repeated or generated native children".into());
        }
        order.push(id);
    }
    if order.len() != targets.len() {
        return Err("Select every visible direct child of the Stack group".into());
    }
    if stack
        .downcast_ref::<ReversibleStackPanel>()
        .is_some_and(|stack| stack.reverse_order())
    {
        order.reverse();
    }
    Ok(order)
}

pub(super) fn plan(
    owner: &LayoutTarget<'_>,
    targets: &BTreeMap<NodeId, LayoutTarget<'_>>,
    bounds: &[(NodeId, Rect)],
    order: &[NodeId],
    gap: Option<f64>,
) -> Result<(Draft, Vec<Edit>, f64), String> {
    let stack = owner
        .layout
        .downcast_ref::<StackPanel>()
        .ok_or("Select visible siblings of one native Stack group")?;
    owner.session.ensure_layer_manipulable(owner.node)?;
    if owner
        .rust
        .is_some_and(|(_, mapped)| mapped.has_dynamic_children())
    {
        return Err(
            "The Stack group has dynamic Rust children; use a fully authored child list".into(),
        );
    }
    check_owner(owner, stack)?;
    let owner_transform = stable_transform(&owner.layout, &owner.session.preview.host)?;
    let axis = match stack.orientation() {
        Orientation::Horizontal => Axis::Horizontal,
        Orientation::Vertical => Axis::Vertical,
    };
    let scale = match axis {
        Axis::Horizontal => owner_transform.m11,
        Axis::Vertical => owner_transform.m22,
    };
    let bounds = bounds.iter().copied().collect::<BTreeMap<_, _>>();
    let gaps: Vec<_> = order
        .windows(2)
        .map(|pair| rect_start(axis, bounds[&pair[1]]) - rect_end(axis, bounds[&pair[0]]))
        .collect();
    let current_gap = *gaps
        .first()
        .ok_or("Select two or more visible Stack children")?;
    if !current_gap.is_finite()
        || gaps
            .iter()
            .any(|&value| !rounding::close(value, current_gap))
    {
        return Err("Current item gaps differ. One Spacing value cannot equalize different child margins or visual offsets.".into());
    }
    let gap = gap.unwrap_or_else(|| current_gap.max(0.0));
    if !gap.is_finite() || gap < 0.0 {
        return Err("Enter a finite nonnegative gap".into());
    }
    let gap = if gap == 0.0 { 0.0 } else { gap };
    let current_spacing = stack.spacing();
    let spacing = if rounding::close(gap, current_gap) {
        current_spacing
    } else {
        current_spacing + (gap - current_gap) / scale
    };
    if !spacing.is_finite() {
        return Err("The requested Stack spacing is outside the layout range".into());
    }
    let geometry = StackSpacing {
        axis,
        current_spacing,
        spacing,
        scale,
    };
    let items = draft_items(owner, targets, &bounds, order, geometry)?;
    for pair in items.windows(2) {
        let actual = rect_start(axis, pair[1].after) - rect_end(axis, pair[0].after);
        if !rounding::close(actual, gap) {
            return Err("Native Stack layout cannot produce this exact measured gap".into());
        }
    }
    let edits = spacing_edit(owner, spacing, current_spacing)?;
    Ok((
        Draft {
            axis: axis.into(),
            gap: Some(gap),
            gaps: Some(gaps),
            items,
        },
        edits,
        spacing,
    ))
}

struct StackSpacing {
    axis: Axis,
    current_spacing: f64,
    spacing: f64,
    scale: f64,
}

fn draft_items(
    owner: &LayoutTarget<'_>,
    targets: &BTreeMap<NodeId, LayoutTarget<'_>>,
    bounds: &BTreeMap<NodeId, Rect>,
    order: &[NodeId],
    geometry: StackSpacing,
) -> Result<Vec<Position>, String> {
    let StackSpacing {
        axis,
        current_spacing,
        spacing,
        scale,
    } = geometry;
    let mut items = Vec::with_capacity(order.len());
    let mut current = 0.0;
    let mut proposed = 0.0;
    for &node in order {
        let target = &targets[&node];
        check_child(target)?;
        stable_transform(&target.layout, &owner.layout)?;
        let slot = target
            .layout
            .previous_arrange()
            .ok_or("Wait for the Stack item to finish arranging")?;
        let desired = target.layout.desired_size();
        let (start, length, desired_length) = match axis {
            Axis::Horizontal => (slot.x, slot.width, desired.width),
            Axis::Vertical => (slot.y, slot.height, desired.height),
        };
        if !rounding::close(start, current) || !rounding::close(length, desired_length) {
            return Err(
                "The measured child slots do not match the Stack group's native order".into(),
            );
        }
        let (next, local, delta) = match axis {
            Axis::Horizontal => (
                Point::new(proposed, slot.y),
                LayoutPoint::new(proposed - slot.x, 0.0),
                LayoutPoint::new((proposed - slot.x) * scale, 0.0),
            ),
            Axis::Vertical => (
                Point::new(slot.x, proposed),
                LayoutPoint::new(0.0, proposed - slot.y),
                LayoutPoint::new(0.0, (proposed - slot.y) * scale),
            ),
        };
        rounding::verify_slot_move(&target.layout, slot, next, local)?;
        let before = bounds[&node];
        let after = before
            .translated(delta)
            .map_err(|error| error.to_string())?;
        items.push(Position {
            node,
            before,
            after,
            delta,
        });
        current += desired_length + current_spacing;
        proposed += desired_length + spacing;
    }
    Ok(items)
}

fn stable_transform(from: &Visual, to: &Visual) -> Result<ferroui_base::Matrix, String> {
    from.transform_to_visual(to)
        .and_then(crate::affine_manipulation::affine)
        .filter(|matrix| {
            matrix.m11.is_finite()
                && matrix.m11 > 0.0
                && matrix.m22.is_finite()
                && matrix.m22 > 0.0
                && matrix.m12 == 0.0
                && matrix.m21 == 0.0
        })
        .ok_or_else(|| "Equal Gaps needs stable, axis-aligned Stack and child transforms".into())
}

fn spacing_edit(owner: &LayoutTarget<'_>, spacing: f64, current: f64) -> Result<Vec<Edit>, String> {
    if spacing == current {
        return Ok(Vec::new());
    }
    let property = StackPanel::spacing_property().as_property();
    let value = spacing.to_string();
    if let Some(attribute) = owner.writable_attribute(property)? {
        return Ok(vec![Edit::SetAttribute {
            node: owner.node,
            name: attribute.name.clone(),
            value,
        }]);
    }
    plan_layout_attributes(
        owner.session.document(),
        owner.node,
        &[("Spacing".into(), value)],
    )
    .map_err(|error| error.to_string())
}

fn rect_start(axis: Axis, rect: Rect) -> f64 {
    match axis {
        Axis::Horizontal => rect.x,
        Axis::Vertical => rect.y,
    }
}

fn rect_end(axis: Axis, rect: Rect) -> f64 {
    match axis {
        Axis::Horizontal => rect.right(),
        Axis::Vertical => rect.bottom(),
    }
}

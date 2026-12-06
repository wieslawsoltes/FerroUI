//! Read the current hit-test stack and clip bounds in native artboard coordinates.
use ferroui_base::layout::LayoutHelper;
use ferroui_base::{Rect, Visual};

pub(super) fn inspect(
    visual: &Visual,
    host: &Visual,
    arranged: bool,
) -> (Option<bool>, Option<bool>) {
    if !arranged || !visual.is_effectively_visible() {
        return (None, None);
    }
    let Some((bounds, visible)) = clipped_bounds(visual, host) else {
        return (None, None);
    };
    let epsilon = LayoutHelper::LAYOUT_EPSILON;
    let clipped =
        bounds.width - visible.width > epsilon || bounds.height - visible.height > epsilon;
    let obscured = if visible.contains(bounds.center()) && !visible.is_empty() {
        center_obscured(visual, host, bounds)
    } else {
        None
    };
    (Some(clipped), obscured)
}

fn clipped_bounds(visual: &Visual, host: &Visual) -> Option<(Rect, Rect)> {
    let transform = visual.transform_to_visual(host)?;
    let bounds = Rect::from_size(visual.bounds().size()).transform_to_aabb(transform);
    if !finite(bounds) || bounds.is_empty() {
        return None;
    }
    let mut visible = bounds.intersect(Rect::from_size(host.bounds().size()));
    let mut current = Some(visual.to_ref());
    while let Some(ancestor) = current {
        let transform = ancestor.transform_to_visual(host)?;
        if ancestor.clip_to_bounds() {
            let clip = Rect::from_size(ancestor.bounds().size()).transform_to_aabb(transform);
            if !finite(clip) {
                return None;
            }
            visible = visible.intersect(clip);
        }
        if let Some(clip) = ancestor.clip() {
            let clip = clip.bounds().transform_to_aabb(transform);
            if !finite(clip) {
                return None;
            }
            visible = visible.intersect(clip);
        }
        if std::ptr::eq(&*ancestor, host) {
            return Some((bounds, visible));
        }
        current = ancestor.visual_parent();
    }
    None
}

fn center_obscured(visual: &Visual, host: &Visual, bounds: Rect) -> Option<bool> {
    let hits = host.get_visuals_at_filtered(bounds.center(), &|hit| {
        hit.is_visible() && !hit.is_render_suppressed() && hit.opacity() > 0.0
    });
    // Report coverage only if the selected branch is itself hit at this point.
    // Transparent controls and shapes with an empty center often have no hit.
    hits.iter()
        .position(|hit| inside_branch(hit, visual))
        .map(|index| index > 0)
}

fn inside_branch(visual: &Visual, branch: &Visual) -> bool {
    if std::ptr::eq(visual, branch) {
        return true;
    }
    let mut current = visual.visual_parent();
    while let Some(parent) = current {
        if std::ptr::eq(&*parent, branch) {
            return true;
        }
        current = parent.visual_parent();
    }
    false
}

fn finite(rect: Rect) -> bool {
    [rect.x, rect.y, rect.right(), rect.bottom()]
        .into_iter()
        .all(f64::is_finite)
}

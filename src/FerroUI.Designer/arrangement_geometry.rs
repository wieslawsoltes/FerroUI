//! Draft positions for measured Canvas alignment, distribution, and equal gaps.
use super::{ArrangementAxis, ArrangementOperation};
use ferroui_base::layout::LayoutHelper;
use ferroui_designer_core::NodeId;
use ferroui_designer_tools::{Axis, Point, Rect, align};

type Bounds = (NodeId, Rect);

pub(super) struct Draft {
    pub(super) axis: ArrangementAxis,
    pub(super) gap: Option<f64>,
    pub(super) gaps: Option<Vec<f64>>,
    pub(super) items: Vec<Position>,
}

pub(super) struct Position {
    pub(super) node: NodeId,
    pub(super) before: Rect,
    pub(super) after: Rect,
    pub(super) delta: Point,
}

pub(super) fn draft(
    bounds: &[Bounds],
    operation: ArrangementOperation,
    gap: Option<f64>,
) -> Result<Draft, String> {
    if let Some((axis, alignment)) = operation.alignment() {
        let translations = align(bounds, alignment).map_err(|error| error.to_string())?;
        let items = bounds
            .iter()
            .map(|&(node, before)| translate(node, before, translations[&node]))
            .collect::<Result<_, _>>()?;
        return Ok(Draft {
            axis: axis.into(),
            gap: None,
            gaps: None,
            items,
        });
    }
    if let Some(axis) = operation.distribution() {
        if bounds.len() < 3 {
            return Err("Select at least three controls to distribute".into());
        }
        let sorted = ordered(bounds, axis);
        let first = start(axis, sorted[0].1);
        let last = sorted
            .iter()
            .map(|(_, rect)| end(axis, *rect))
            .fold(first, f64::max);
        let occupied = sorted
            .iter()
            .map(|(_, rect)| length(axis, *rect))
            .sum::<f64>();
        let gap = significant((last - first - occupied) / (sorted.len() - 1) as f64);
        if !gap.is_finite() || gap < 0.0 {
            return Err("The selection needs more space to distribute without overlap".into());
        }
        return fixed_gaps(axis, &sorted, measured_gaps(&sorted, axis)?, gap);
    }
    let (axis, sorted, gaps) = [Axis::Horizontal, Axis::Vertical]
        .into_iter()
        .find_map(|axis| row(bounds, axis).map(|(sorted, gaps)| (axis, sorted, gaps)))
        .ok_or(
            "Select a single row or column with a common cross-axis band and no overlapping items",
        )?;
    let gap = gap.unwrap_or_else(|| gaps.iter().sum::<f64>() / gaps.len() as f64);
    fixed_gaps(axis, &sorted, gaps, gap)
}

fn fixed_gaps(axis: Axis, sorted: &[Bounds], gaps: Vec<f64>, gap: f64) -> Result<Draft, String> {
    if !gap.is_finite() || gap < 0.0 {
        return Err("Enter a finite nonnegative gap".into());
    }
    let gap = if gap == 0.0 { 0.0 } else { gap };
    let mut cursor = start(axis, sorted[0].1);
    let mut items = Vec::with_capacity(sorted.len());
    for &(node, before) in sorted {
        let amount = cursor - start(axis, before);
        let delta = match axis {
            Axis::Horizontal => Point::new(amount, 0.0),
            Axis::Vertical => Point::new(0.0, amount),
        };
        let item = translate(node, before, delta)?;
        cursor = end(axis, item.after) + gap;
        items.push(item);
    }
    Ok(Draft {
        axis: axis.into(),
        gap: Some(gap),
        gaps: Some(gaps),
        items,
    })
}

fn translate(node: NodeId, before: Rect, delta: Point) -> Result<Position, String> {
    let delta = Point::new(significant(delta.x), significant(delta.y));
    let after = before
        .translated(delta)
        .map_err(|error| error.to_string())?;
    Ok(Position {
        node,
        before,
        after,
        delta,
    })
}

fn significant(amount: f64) -> f64 {
    if amount.abs() <= LayoutHelper::LAYOUT_EPSILON {
        0.0
    } else {
        amount
    }
}

fn row(bounds: &[Bounds], axis: Axis) -> Option<(Vec<Bounds>, Vec<f64>)> {
    let cross = match axis {
        Axis::Horizontal => Axis::Vertical,
        Axis::Vertical => Axis::Horizontal,
    };
    let cross_start = bounds
        .iter()
        .map(|(_, rect)| start(cross, *rect))
        .max_by(f64::total_cmp)?;
    let cross_end = bounds
        .iter()
        .map(|(_, rect)| end(cross, *rect))
        .min_by(f64::total_cmp)?;
    if cross_start >= cross_end {
        return None;
    }
    let sorted = ordered(bounds, axis);
    let gaps = measured_gaps(&sorted, axis).ok()?;
    gaps.iter().all(|gap| *gap >= 0.0).then_some((sorted, gaps))
}

fn ordered(bounds: &[Bounds], axis: Axis) -> Vec<Bounds> {
    let mut sorted = bounds.to_vec();
    sorted.sort_by(|(left_id, left), (right_id, right)| {
        start(axis, *left)
            .total_cmp(&start(axis, *right))
            .then(left_id.cmp(right_id))
    });
    sorted
}

fn measured_gaps(sorted: &[Bounds], axis: Axis) -> Result<Vec<f64>, String> {
    let gaps: Vec<_> = sorted
        .windows(2)
        .map(|items| start(axis, items[1].1) - end(axis, items[0].1))
        .collect();
    if gaps.iter().all(|gap| gap.is_finite()) {
        Ok(gaps)
    } else {
        Err("The measured gaps are outside the layout range".into())
    }
}

fn start(axis: Axis, rect: Rect) -> f64 {
    match axis {
        Axis::Horizontal => rect.x,
        Axis::Vertical => rect.y,
    }
}

fn end(axis: Axis, rect: Rect) -> f64 {
    match axis {
        Axis::Horizontal => rect.right(),
        Axis::Vertical => rect.bottom(),
    }
}

fn length(axis: Axis, rect: Rect) -> f64 {
    match axis {
        Axis::Horizontal => rect.width,
        Axis::Vertical => rect.height,
    }
}

#[cfg(test)]
#[path = "arrangement_geometry_tests.rs"]
mod tests;

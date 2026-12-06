//! Infer one measured row or column and compute a fixed-start equal-gap draft.
use super::ArrangementAxis as Axis;
use ferroui_base::layout::LayoutHelper;
use ferroui_designer_core::NodeId;
use ferroui_designer_tools::{Point, Rect};

pub(super) struct Draft {
    pub(super) axis: Axis,
    pub(super) gap: f64,
    pub(super) gaps: Vec<f64>,
    pub(super) items: Vec<Position>,
}

pub(super) struct Position {
    pub(super) node: NodeId,
    pub(super) before: Rect,
    pub(super) after: Rect,
    pub(super) delta: Point,
}

pub(super) fn draft(bounds: &[(NodeId, Rect)], gap: Option<f64>) -> Result<Draft, String> {
    let (axis, sorted, gaps) = [Axis::Horizontal, Axis::Vertical]
        .into_iter()
        .find_map(|axis| row(bounds, axis).map(|(sorted, gaps)| (axis, sorted, gaps)))
        .ok_or(
            "Select a single row or column with a common cross-axis band and no overlapping items",
        )?;
    let gap = gap.unwrap_or_else(|| gaps.iter().sum::<f64>() / gaps.len() as f64);
    if !gap.is_finite() || gap < 0.0 {
        return Err("Enter a finite nonnegative gap".into());
    }
    let gap = if gap == 0.0 { 0.0 } else { gap };
    let mut cursor = axis.start(sorted[0].1);
    let mut items = Vec::with_capacity(sorted.len());
    for (node, before) in sorted {
        let amount = cursor - axis.start(before);
        let amount = significant(amount);
        let delta = axis.delta(amount);
        let after = before
            .translated(delta)
            .map_err(|error| error.to_string())?;
        items.push(Position {
            node,
            before,
            after,
            delta,
        });
        cursor = axis.end(after) + gap;
    }
    Ok(Draft {
        axis,
        gap,
        gaps,
        items,
    })
}

fn significant(amount: f64) -> f64 {
    if amount.abs() <= LayoutHelper::LAYOUT_EPSILON {
        0.0
    } else {
        amount
    }
}

fn row(bounds: &[(NodeId, Rect)], axis: Axis) -> Option<(Vec<(NodeId, Rect)>, Vec<f64>)> {
    let cross = axis.cross();
    let start = bounds
        .iter()
        .map(|(_, rect)| cross.start(*rect))
        .max_by(f64::total_cmp)?;
    let end = bounds
        .iter()
        .map(|(_, rect)| cross.end(*rect))
        .min_by(f64::total_cmp)?;
    if start >= end {
        return None;
    }
    let mut sorted = bounds.to_vec();
    sorted.sort_by(|(left_id, left), (right_id, right)| {
        axis.start(*left)
            .total_cmp(&axis.start(*right))
            .then(left_id.cmp(right_id))
    });
    let gaps: Vec<_> = sorted
        .windows(2)
        .map(|items| axis.start(items[1].1) - axis.end(items[0].1))
        .collect();
    gaps.iter()
        .all(|gap| gap.is_finite() && *gap >= 0.0)
        .then_some((sorted, gaps))
}

impl Axis {
    fn cross(self) -> Self {
        match self {
            Self::Horizontal => Self::Vertical,
            Self::Vertical => Self::Horizontal,
        }
    }

    fn start(self, rect: Rect) -> f64 {
        match self {
            Self::Horizontal => rect.x,
            Self::Vertical => rect.y,
        }
    }

    fn end(self, rect: Rect) -> f64 {
        match self {
            Self::Horizontal => rect.right(),
            Self::Vertical => rect.bottom(),
        }
    }

    fn delta(self, amount: f64) -> Point {
        match self {
            Self::Horizontal => Point::new(amount, 0.0),
            Self::Vertical => Point::new(0.0, amount),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touching_items_contribute_zero_gap_without_changing_endpoints() {
        let bounds = [
            (3, Rect::new(13.0, 35.0, 12.0, 5.0)),
            (1, Rect::new(9.0, 0.0, 12.0, 10.0)),
            (2, Rect::new(0.0, 10.0, 30.0, 10.0)),
        ];
        let model = draft(&bounds, None).unwrap();
        assert!(matches!(model.axis, Axis::Vertical));
        assert_eq!(model.gaps, [0.0, 15.0]);
        assert_eq!(model.gap, 7.5);
        assert_eq!(model.items[0].before, model.items[0].after);
        assert_eq!(model.items[1].after, Rect::new(0.0, 17.5, 30.0, 10.0));
        assert_eq!(model.items[2].before, model.items[2].after);
    }

    #[test]
    fn a_chain_of_pairwise_overlap_is_not_one_shared_cross_axis_band() {
        let bounds = [
            (1, Rect::new(0.0, 0.0, 10.0, 10.0)),
            (2, Rect::new(20.0, 5.0, 10.0, 10.0)),
            (3, Rect::new(40.0, 11.0, 10.0, 10.0)),
        ];
        assert!(draft(&bounds, Some(12.0)).is_err());
    }
}

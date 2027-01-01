//! The algorithm that puts nodes around a circle (`cycle`), with one in the middle or without.

use super::solve::{Length2, Solver};
use crate::model::{AlgorithmKind, ConstraintKind, ParameterKind, PointKind};

/// How far the outline of a node is from its middle, in a direction.
pub(super) fn reach(size: Length2, is_round: bool, direction: Length2) -> f64 {
    let (x, y) = (direction.0.abs(), direction.1.abs());
    let (half_width, half_height) = (size.0 / 2.0, size.1 / 2.0);
    if half_width <= 0.0 || half_height <= 0.0 {
        return 0.0;
    }
    if is_round {
        return 1.0 / ((x / half_width).powi(2) + (y / half_height).powi(2)).sqrt();
    }
    let across = if x > 1e-9 {
        half_width / x
    } else {
        f64::INFINITY
    };
    let down = if y > 1e-9 {
        half_height / y
    } else {
        f64::INFINITY
    };
    across.min(down)
}

impl Solver<'_> {
    /// Whether the shape of a node is an ellipse.
    pub(super) fn is_round(&self, node: usize) -> bool {
        let shape = self
            .node(node)
            .shape
            .and_then(|shape| shape.kind.as_deref());
        matches!(shape, Some("ellipse" | "donut" | "gear6" | "gear9"))
    }

    pub(super) fn cycle(&mut self, node: usize) -> Length2 {
        let found = self.node(node);
        for &child in &self.tree.nodes[node].children {
            self.arrange(child);
        }
        let number = |kind, default: f64| {
            let value = found
                .parameter(kind)
                .and_then(|text| text.trim().parse::<f64>().ok());
            value.filter(|value| value.is_finite()).unwrap_or(default)
        };
        let start = number(ParameterKind::StartAngle, 0.0);
        let span = number(ParameterKind::SpanAngle, 360.0).clamp(-360.0, 360.0);
        let is_transition = |child: usize| {
            matches!(
                self.graph.nodes[self.node(child).context].kind,
                PointKind::SiblingTransition | PointKind::ParentTransition
            )
        };
        let children = self.placed_children(node);
        let (mut ring, mut between) = (Vec::new(), Vec::new());
        for child in children {
            if is_transition(child) {
                // It stands behind the node before it.
                between.push((ring.len(), child));
            } else {
                ring.push(child);
            }
        }
        let has_center = found.parameter(ParameterKind::CenterShapeMapping) == Some("fNode");
        let center = (has_center && !ring.is_empty()).then(|| ring.remove(0));
        let count = ring.len();
        let is_closed = span.abs() > 359.5;
        let step = match (is_closed, count) {
            (true, _) => span / count.max(1) as f64,
            (false, 0 | 1) => 0.0,
            (false, _) => span / (count - 1) as f64,
        };
        let first = if !is_closed && count == 1 {
            start + span / 2.0
        } else {
            start
        };
        let angles: Vec<f64> = ring
            .iter()
            .enumerate()
            .map(|(index, &child)| first + step * (index as f64 + self.node(child).custom.along))
            .collect();
        // 0 is at the top, and it goes clockwise.
        let point = |angle: f64| {
            let (sin, cos) = angle.to_radians().sin_cos();
            (sin, -cos)
        };

        // The smallest circle where the nodes have the distance they want from each other.
        let space = |kind| self.value(node, kind).filter(|value| value.is_finite());
        let gap = space(ConstraintKind::SiblingSpacing).unwrap_or(0.0);
        let mut radius = 0.0_f64;
        let pairs = if is_closed {
            count
        } else {
            count.saturating_sub(1)
        };
        if count > 1 {
            for index in 0..pairs {
                let other = (index + 1) % count;
                let half = (step / 2.0).to_radians().sin().abs();
                let (one, two) = (
                    point(first + step * index as f64),
                    point(first + step * other as f64),
                );
                let direction = (two.0 - one.0, two.1 - one.1);
                let length = direction.0.hypot(direction.1);
                if half < 1e-6 || length < 1e-9 {
                    continue;
                }
                let direction = (direction.0 / length, direction.1 / length);
                let reach = |child| reach(self.sizes[child], self.is_round(child), direction);
                let distance = reach(ring[index]) + reach(ring[other]) + gap;
                radius = radius.max(distance / (2.0 * half));
            }
        }
        if let Some(center) = center {
            let gap = space(ConstraintKind::Spacing).unwrap_or(0.0);
            for (index, &child) in ring.iter().enumerate() {
                let direction = point(first + step * index as f64);
                let inner = reach(self.sizes[center], self.is_round(center), direction);
                let outer = reach(self.sizes[child], self.is_round(child), direction);
                radius = radius.max(inner + outer + gap);
            }
        }
        if let Some(diameter) = space(ConstraintKind::Diameter) {
            // A rule can let the circle grow; without one its size is given.
            let can_grow = found
                .rules
                .iter()
                .any(|rule| rule.kind == ConstraintKind::Diameter);
            radius = if can_grow {
                radius.max(diameter / 2.0)
            } else {
                diameter / 2.0
            };
        }

        let (mut low, mut high) = (
            (f64::INFINITY, f64::INFINITY),
            (f64::NEG_INFINITY, f64::NEG_INFINITY),
        );
        if is_closed && count > 1 {
            // The room is that of the whole circle, also where no node is at its bottom.
            let sizes = ring.iter().map(|&child| self.sizes[child]);
            let most = sizes.fold((0.0_f64, 0.0_f64), |most, size| {
                (most.0.max(size.0), most.1.max(size.1))
            });
            high = (radius + most.0 / 2.0, radius + most.1 / 2.0);
            low = (-high.0, -high.1);
        }
        let mut put = |solver: &mut Self, child: usize, middle: Length2| {
            let size = solver.sizes[child];
            let place = (middle.0 - size.0 / 2.0, middle.1 - size.1 / 2.0);
            solver.places[child] = place;
            low = (low.0.min(place.0), low.1.min(place.1));
            high = (high.0.max(place.0 + size.0), high.1.max(place.1 + size.1));
        };
        let turns = found.parameter(ParameterKind::RotationPath) == Some("alongPath");
        for (&child, &angle) in ring.iter().zip(&angles) {
            let radius = radius * self.node(child).custom.radius.unwrap_or(1.0);
            let (x, y) = point(angle);
            put(self, child, (x * radius, y * radius));
            self.turns[child] = if turns { angle } else { 0.0 };
        }
        for (index, child) in between {
            let angle = first + step * (index as f64 - 0.5);
            let (x, y) = point(angle);
            put(self, child, (x * radius, y * radius));
            self.turns[child] = if turns { angle } else { 0.0 };
        }
        if let Some(center) = center {
            put(self, center, (0.0, 0.0));
        }
        if low.0 > high.0 {
            return (0.0, 0.0);
        }
        for child in self.placed_children(node) {
            self.places[child].0 -= low.0;
            self.places[child].1 -= low.1;
        }
        // The middle of the circle, which the connectors on it turn around.
        self.anchors[node] = (-low.0, -low.1);
        (high.0 - low.0, high.1 - low.1)
    }

    /// The middle of the circle that a connector is on, in the place of the node around it.
    pub(super) fn circle(&self, connector: usize) -> Option<Length2> {
        let parent = self.node(connector).parent?;
        (self.node(parent).kind() == AlgorithmKind::Cycle).then(|| self.anchors[parent])
    }
}

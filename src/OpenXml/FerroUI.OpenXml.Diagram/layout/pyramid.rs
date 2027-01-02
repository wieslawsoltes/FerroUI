//! The algorithm that puts nodes into the levels of a pyramid (`pyra`).

use super::solve::{finite, Length2, Solver};
use crate::model::{ConstraintKind, ParameterKind};

impl Solver<'_> {
    /// Gives a node in a row its place, which counts more than any constraint for it.
    fn set_box(&mut self, node: usize, x: f64, size: Length2) {
        self.set(node, ConstraintKind::Width, size.0);
        self.set(node, ConstraintKind::Height, size.1);
        self.set(node, ConstraintKind::CenterX, x + size.0 / 2.0);
        self.set(node, ConstraintKind::CenterY, size.1 / 2.0);
    }

    pub(super) fn pyramid(&mut self, node: usize) -> Length2 {
        let found = self.node(node);
        let (width, height) = self.extent(node);
        let (width, height) = (finite(width, 0.0), finite(height, 0.0));
        let mut children = self.placed_children(node);
        if children.is_empty() {
            return (width, height);
        }
        let tree = self.tree;
        let named = |parent: usize, kind| {
            let name = found.parameter(kind)?;
            let mut inner = tree.nodes[parent].children.iter().copied();
            inner.find(|&child| *tree.nodes[child].definition.name == *name)
        };
        // The texts beside the pyramid need a part of the room.
        let beside = [
            ParameterKind::PyramidAccentBackgroundNode,
            ParameterKind::PyramidAccentTextNode,
        ];
        let has_accents = children
            .iter()
            .any(|&child| beside.iter().any(|&kind| named(child, kind).is_some()));
        let ratio = self
            .value(node, ConstraintKind::PyramidAccentRatio)
            .unwrap_or(0.0);
        let ratio = if has_accents {
            ratio.clamp(0.0, 0.9)
        } else {
            0.0
        };
        let is_before = found.parameter(ParameterKind::PyramidAccentPosition) == Some("bef");
        let is_stacked = found.parameter(ParameterKind::PyramidAccentTextMargin) == Some("stack");
        let base = width * (1.0 - ratio);
        let left = if is_before { width - base } else { 0.0 };
        // A pyramid stands on its base, unless it is made from the top.
        let is_inverted = found.parameter(ParameterKind::LinearDirection) == Some("fromT");
        if found.parameter(ParameterKind::TextDirection) == Some("fromB") {
            children.reverse();
        }
        let count = children.len() as f64;
        let level_height = height / count;
        for (index, &child) in children.iter().enumerate() {
            let index = index as f64;
            let from_top = if is_inverted {
                count - index
            } else {
                index + 1.0
            };
            let wide = base * from_top / count;
            let place = (left + (base - wide) / 2.0, index * level_height);
            self.set(child, ConstraintKind::Width, wide);
            self.set(child, ConstraintKind::Height, level_height);
            // The slope takes half of the width of the level above it on each side.
            let slope = base / count / 2.0;
            let level = named(child, ParameterKind::PyramidLevelNode);
            if let Some(level) = level {
                self.set_box(level, 0.0, (wide, level_height));
            }
            let accents = beside.iter().filter_map(|&kind| named(child, kind));
            let accents: Vec<(usize, f64, Length2)> = accents
                .map(|accent| {
                    // From the slope at the middle of the level, or from the widest level on.
                    let edge = if is_stacked {
                        base
                    } else {
                        place.0 - left + wide - slope / 2.0
                    };
                    let x = if is_before { 0.0 } else { edge };
                    (accent, x - place.0, (width - edge, level_height))
                })
                .collect();
            for &(accent, x, size) in &accents {
                self.set_box(accent, x, size);
            }
            self.arrange(child);
            // The level is at the corner of its row, whatever stands out of that.
            let corner = level.map_or((0.0, 0.0), |level| self.places[level]);
            for &inner in &tree.nodes[child].children {
                self.places[inner].0 -= corner.0;
                self.places[inner].1 -= corner.1;
            }
            self.places[child] = place;
            self.sizes[child] = (wide, level_height);
            let inset = slope / wide.min(level_height).max(1e-6) * 100_000.0;
            self.adjusts[level.unwrap_or(child)] = Some(inset);
            for (accent, x, size) in accents {
                self.sizes[accent] = size;
                self.places[accent] = (x, 0.0);
            }
        }
        (width, height)
    }
}

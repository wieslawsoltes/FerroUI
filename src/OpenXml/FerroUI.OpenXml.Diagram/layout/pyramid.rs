//! The algorithm that puts nodes into the levels of a pyramid (`pyra`).

use super::solve::{finite, Length2, Solver};
use crate::model::{ConstraintKind, ParameterKind};

impl Solver<'_> {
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
            self.arrange(child);
            self.places[child] = place;
            self.sizes[child] = (wide, level_height);
            // The slope takes half of the width of the level above it on each side.
            let slope = base / count / 2.0;
            let inset = slope / wide.min(level_height).max(1e-6) * 100_000.0;
            let level = named(child, ParameterKind::PyramidLevelNode).unwrap_or(child);
            self.adjusts[level] = Some(inset);
            for kind in beside {
                let Some(accent) = named(child, kind) else {
                    continue;
                };
                // From the slope at the middle of the level, or from the widest level on.
                let edge = if is_stacked {
                    base
                } else {
                    place.0 - left + wide - slope / 2.0
                };
                let size = (width - edge, level_height);
                self.set(accent, ConstraintKind::Width, size.0);
                self.set(accent, ConstraintKind::Height, size.1);
                self.arrange(accent);
                self.sizes[accent] = size;
                let x = if is_before { 0.0 } else { edge };
                self.places[accent] = (x - place.0, 0.0);
            }
        }
        (width, height)
    }
}

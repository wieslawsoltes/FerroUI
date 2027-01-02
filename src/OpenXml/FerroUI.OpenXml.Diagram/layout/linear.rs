//! The algorithms that put nodes at given places (`composite`), into a line (`lin`), and into rows
//! (`snake`).

use super::solve::{alignment, finite, is_vertical, step_down, Length2, Solver, Value};
use crate::model::{AlgorithmKind, ConstraintKind, ParameterKind};

/// Where a node stands beside others that are bigger.
fn part(name: Option<&str>) -> f64 {
    match name {
        Some("l" | "t") => 0.0,
        Some("r" | "b") => 1.0,
        _ => 0.5,
    }
}

impl Solver<'_> {
    /// The children that take room: all but the connectors between them.
    pub(super) fn placed_children(&self, node: usize) -> Vec<usize> {
        let children = self.tree.nodes[node].children.iter().copied();
        children
            .filter(|&child| self.node(child).kind() != AlgorithmKind::Connector)
            .collect()
    }

    /// How much smaller the contents of the line around a node are made.
    pub(super) fn line_scale(&self, node: usize) -> Length2 {
        let parent = self.node(node).parent;
        let line = parent.filter(|&parent| self.node(parent).kind() == AlgorithmKind::Linear);
        line.map_or((1.0, 1.0), |line| self.scales[line])
    }

    /// Every child is where its own constraints put it.
    pub(super) fn composite(&mut self, node: usize) -> Length2 {
        let (mut width, mut height) = self.extent(node);
        let ratio = self.node(node).parameter(ParameterKind::AspectRatio);
        let ratio = ratio.and_then(|text| text.trim().parse::<f64>().ok());
        if let Some(ratio) = ratio.filter(|ratio| *ratio > 0.0 && ratio.is_finite()) {
            // The biggest box of this form that is in the room. The constraints measure it.
            let (old_width, old_height) = (width, height);
            width = width.min(height * ratio);
            height = height.min(width / ratio);
            // A line is made smaller after its nodes have their forms.
            match self.line_scale(node) {
                (1.0, 1.0) => self.whole[node] = (width, height),
                scale => {
                    let (scale, whole) = (scale.0.min(scale.1), self.whole[node]);
                    (width, height) = (whole.0 * scale, whole.1 * scale);
                }
            }
            let cap = self.caps[node];
            width = width.min(cap.0).min(cap.1 * ratio);
            height = height.min(cap.1).min(cap.0 / ratio);
            if (width, height) != (old_width, old_height) {
                self.set(node, ConstraintKind::Width, width);
                self.set(node, ConstraintKind::Height, height);
                self.apply_behind(node, node);
            }
        }
        let children = self.placed_children(node);
        for &child in &children {
            self.is_changed = false;
            self.arrange(child);
            if self.is_changed || self.node(child).custom_scale() != (1.0, 1.0) {
                // Others can be measured on what was made smaller, or what the user scaled.
                self.apply_behind(node, self.tree.nodes[child].end);
            }
            let content = self.sizes[child];
            let extent = self.extent(child);
            let value = |kind| self.value(child, kind).filter(|value| value.is_finite());
            use ConstraintKind as K;
            let place = |near: K, center: K, far: K, offsets: [K; 3], size: f64| {
                // Two of them give the size, which has their offsets then.
                let is_between =
                    value(if near == K::Left { K::Width } else { K::Height }).is_none();
                let count = [near, center, far].map(value).iter().flatten().count();
                let offsets = match (is_between && count > 1, value(near).is_some()) {
                    (false, _) => offsets,
                    (true, true) => [offsets[0], K::None, K::None],
                    (true, false) => [K::None, offsets[1], K::None],
                };
                let offset = |kind| match kind {
                    K::None => 0.0,
                    kind => value(kind).unwrap_or(0.0),
                };
                let [near_offset, center_offset, far_offset] = offsets.map(offset);
                let start = match (value(near), value(center), value(far)) {
                    (Some(near), ..) => near,
                    (_, Some(center), _) => center - size / 2.0,
                    (_, _, Some(far)) => far - size,
                    _ => 0.0,
                };
                start + near_offset + center_offset + far_offset
            };
            let box_width = finite(extent.0, content.0);
            let box_height = finite(extent.1, content.1);
            let x = place(
                K::Left,
                K::CenterX,
                K::Right,
                [K::LeftOffset, K::CenterXOffset, K::RightOffset],
                box_width,
            );
            let y = place(
                K::Top,
                K::CenterY,
                K::Bottom,
                [K::TopOffset, K::CenterYOffset, K::BottomOffset],
                box_height,
            );
            let (dx, dy) = alignment(self.node(child), (box_width, box_height), content);
            self.places[child] = (x + dx, y + dy);
        }
        self.keep_centers(&children);
        // The arrows in it have all of it.
        let has_connector = children.len() < self.node(node).children.len();
        if self.node(node).has_visible_shape() || has_connector {
            return (finite(width, 0.0), finite(height, 0.0));
        }
        // It is as big as what is in it, and not as its constraints say.
        self.shrink_to_contents(node);
        self.sizes[node]
    }

    /// What the user scaled and another shape says the place of is around the middle of what it would
    /// be otherwise.
    fn keep_centers(&mut self, children: &[usize]) {
        for &child in children {
            let scale = self.node(child).custom_scale();
            if scale == (1.0, 1.0) {
                continue;
            }
            let size = self.sizes[child];
            use ConstraintKind as K;
            let way = |size: f64, scale: f64, near, center, far| {
                let more = (size - size / scale) / 2.0;
                match [near, center, far].map(|kind| self.is_given(child, kind)) {
                    [true, ..] => -more,
                    [false, false, true] => more,
                    _ => 0.0,
                }
            };
            let way = (
                way(size.0, scale.0, K::Left, K::CenterX, K::Right),
                way(size.1, scale.1, K::Top, K::CenterY, K::Bottom),
            );
            self.places[child].0 += way.0;
            self.places[child].1 += way.1;
        }
    }

    /// Makes a node as big as what is in it, which starts at its corner then.
    fn shrink_to_contents(&mut self, node: usize) {
        let children = self.placed_children(node);
        let range = |part: fn(Length2) -> f64| {
            let range =
                children
                    .iter()
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |range, &child| {
                        let (place, size) = (part(self.places[child]), part(self.sizes[child]));
                        let is_big = size > 0.0;
                        if is_big {
                            (range.0.min(place), range.1.max(place + size))
                        } else {
                            range
                        }
                    });
            if range.0 < range.1 {
                range
            } else {
                (0.0, 0.0)
            }
        };
        let (x, y) = (range(|size| size.0), range(|size| size.1));
        for &child in &children {
            self.places[child].0 -= x.0;
            self.places[child].1 -= y.0;
        }
        self.sizes[node] = (x.1 - x.0, y.1 - y.0);
    }

    /// The children one after the other.
    pub(super) fn linear(&mut self, node: usize) -> Length2 {
        let found = self.node(node);
        let children = self.tree.nodes[node].children.clone();
        let can_grow = |&child: &usize| {
            let child = self.node(child);
            child.is_endless() || child.grows()
        };
        let can_grow = children.len() > 1 && children.iter().any(can_grow);
        let before = can_grow.then(|| self.saved(node));
        for &child in &children {
            self.arrange(child);
        }
        if let Some(before) = before {
            self.follow_grown(node, &children, &before);
        }
        let down = is_vertical(found);
        let backward = matches!(
            found.parameter(ParameterKind::LinearDirection),
            Some("fromR" | "fromB")
        );
        let along = |size: Length2| if down { (size.1, size.0) } else { size };
        let (mut at, mut low, mut high, mut across) =
            (0.0, f64::INFINITY, f64::NEG_INFINITY, 0.0_f64);
        for &child in &children {
            let (length, width) = along(self.sizes[child]);
            self.places[child].0 = at;
            low = low.min(at).min(at + length);
            high = high.max(at).max(at + length);
            at += length;
            across = across.max(width);
        }
        if low > high {
            return (0.0, 0.0);
        }
        let side = part(if down {
            found.parameter(ParameterKind::NodeHorizontalAlignment)
        } else {
            found.parameter(ParameterKind::NodeVerticalAlignment)
        });
        for &child in &children {
            let (length, width) = along(self.sizes[child]);
            let start = self.places[child].0;
            let start = if backward {
                high - start - length
            } else {
                start - low
            };
            let beside = (across - width) * side;
            self.places[child] = if down {
                (beside, start)
            } else {
                (start, beside)
            };
        }
        if down {
            (across, high - low)
        } else {
            (high - low, across)
        }
    }

    /// Places the children again that are measured on one beside them, when that became longer than
    /// it was said to be: a line as long as what is in it, or a text that made its shape higher. The
    /// measures are those from before the children had their places.
    fn follow_grown(&mut self, node: usize, children: &[usize], before: &[Value]) {
        let mut longer = Vec::new();
        for &child in children {
            let found = self.node(child);
            let is_higher = found.grows() || found.is_endless() && is_vertical(found);
            if !is_higher && !found.is_endless() {
                continue;
            }
            self.restore_part(node, child, before);
            let (content, extent) = (self.sizes[child], self.extent(child));
            let (kind, content, extent) = match is_higher {
                true => (ConstraintKind::Height, content.1, extent.1),
                false => (ConstraintKind::Width, content.0, extent.0),
            };
            if content > extent {
                longer.push((child, kind, content));
            }
            self.set(child, kind, content.max(extent));
        }
        if longer.is_empty() {
            return;
        }
        let others = children.iter().copied();
        let others: Vec<usize> = others
            .filter(|&child| !self.node(child).is_endless() && !self.node(child).grows())
            .collect();
        for &child in &others {
            self.restore_part(node, child, before);
        }
        let extents: Vec<Length2> = others.iter().map(|&child| self.extent(child)).collect();
        for (child, kind, length) in longer {
            self.set(child, kind, length);
        }
        self.apply_behind(node, node);
        for (child, before) in others.into_iter().zip(extents) {
            if self.extent(child) != before {
                self.arrange(child);
            }
        }
    }

    /// The children in rows or columns, as big as they can be.
    pub(super) fn snake(&mut self, node: usize, saved: &[Value]) -> Length2 {
        let found = self.node(node);
        let children = self.tree.nodes[node].children.clone();
        for &child in &children {
            self.arrange(child);
        }
        let is_column = found.parameter(ParameterKind::FlowDirection) == Some("col");
        // The nodes, and what stands between each and the next one.
        let mut items: Vec<(usize, Option<usize>)> = Vec::new();
        for &child in &children {
            let context = self.graph.nodes[self.node(child).context].kind;
            let is_between = context == crate::model::PointKind::SiblingTransition;
            match items.last_mut() {
                Some((_, between @ None)) if is_between => *between = Some(child),
                _ if is_between => {}
                _ => items.push((child, None)),
            }
        }
        if items.is_empty() {
            return (0.0, 0.0);
        }
        let room = self.extent(node);
        let fixed = (found.parameter(ParameterKind::Breakpoint) == Some("fixed")).then(|| {
            let value = found.parameter(ParameterKind::BreakpointFixedValue);
            value
                .and_then(|text| text.trim().parse::<usize>().ok())
                .unwrap_or(2)
                .max(1)
        });
        let balanced = found.parameter(ParameterKind::Breakpoint) == Some("bal");
        let count = items.len();
        // The more nodes are in a row, the less high and the wider is the whole. The best number
        // is the one that leaves the nodes biggest, and of several ones the biggest.
        let (mut best, mut scale) = (count, 0.0);
        let counts = match fixed {
            Some(fixed) => fixed.min(count)..=fixed.min(count),
            None => 1..=count,
        };
        for number in counts {
            let (width, height) = self.rows(node, &items, number, is_column, balanced, false);
            let part = |room: f64, size: f64| {
                if size > 0.0 && room.is_finite() {
                    room / size
                } else {
                    f64::INFINITY
                }
            };
            let found = part(room.0, width).min(part(room.1, height)).min(1.0);
            if found >= scale - 1e-9 {
                (best, scale) = (number, found);
            }
        }
        if scale > 0.0 && scale < 1.0 {
            let scale = step_down(scale);
            self.restore(node, saved, (scale, scale));
            self.apply(node);
            for &child in &children {
                self.arrange(child);
            }
        }
        self.rows(node, &items, best, is_column, balanced, true)
    }

    /// The size of rows with a number of nodes in each, which can be placed at once.
    fn rows(
        &mut self,
        node: usize,
        items: &[(usize, Option<usize>)],
        number: usize,
        is_column: bool,
        balanced: bool,
        place: bool,
    ) -> Length2 {
        let found = self.node(node);
        let along = |size: Length2| if is_column { (size.1, size.0) } else { size };
        let gap = self.value(node, ConstraintKind::Spacing).unwrap_or(0.0);
        let count = items.len();
        let rows = count.div_ceil(number);
        let sizes: Vec<usize> = (0..rows)
            .map(|row| match balanced {
                true => count / rows + usize::from(row < count % rows),
                false => number.min(count - row * number),
            })
            .collect();
        let (mut first, mut offset, mut longest) = (0, 0.0, 0.0_f64);
        // The start, the length and the height of each row with the nodes in it.
        let mut lines: Vec<(usize, usize, f64, f64, f64)> = Vec::with_capacity(rows);
        for (row, &size) in sizes.iter().enumerate() {
            let (mut length, mut height) = (0.0, 0.0_f64);
            for (index, &(child, between)) in items[first..first + size].iter().enumerate() {
                let (long, high) = along(self.sizes[child]);
                length += long;
                height = height.max(high);
                if let Some(between) = between.filter(|_| index + 1 < size) {
                    length += along(self.sizes[between]).0;
                }
            }
            if row > 0 {
                offset += gap;
            }
            lines.push((first, size, length, offset, height));
            offset += height;
            longest = longest.max(length);
            first += size;
        }
        let whole = if is_column {
            (offset, longest)
        } else {
            (longest, offset)
        };
        if !place {
            return whole;
        }
        let corner = found
            .parameter(ParameterKind::GrowDirection)
            .unwrap_or("tL");
        let (from_bottom, from_right) = (corner.starts_with('b'), corner.ends_with('R'));
        let (along_back, across_back) = if is_column {
            (from_bottom, from_right)
        } else {
            (from_right, from_bottom)
        };
        let turns = found.parameter(ParameterKind::ContinueDirection) == Some("revDir");
        // The last row can be in the middle, unless the way goes on where the row before it ends.
        let centered = match found.parameter(ParameterKind::Offset) {
            Some(offset) => offset != "off",
            None => !turns,
        };
        for (row, &(first, size, length, offset, height)) in lines.iter().enumerate() {
            let reverse = along_back != (turns && row % 2 == 1);
            let mut at = if centered {
                (longest - length) / 2.0
            } else {
                0.0
            };
            for (index, &(child, between)) in items[first..first + size].iter().enumerate() {
                let mut put = |child: usize, at: f64| {
                    let (long, high) = along(self.sizes[child]);
                    let start = if reverse { longest - at - long } else { at };
                    let mut beside = offset + (height - high) / 2.0;
                    if across_back {
                        beside = along(whole).1 - beside - high;
                    }
                    self.places[child] = if is_column {
                        (beside, start)
                    } else {
                        (start, beside)
                    };
                    long
                };
                at += put(child, at);
                if let Some(between) = between {
                    // What is behind the last one of a row takes no room.
                    let room = put(between, at);
                    if index + 1 < size {
                        at += room;
                    }
                }
            }
        }
        whole
    }
}

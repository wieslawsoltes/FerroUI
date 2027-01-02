//! The algorithms of trees: a parent with what is under it (`hierRoot`), and the children of a
//! parent beside each other (`hierChild`).

use super::solve::{is_vertical, Length2, Solver};
use crate::model::{AlgorithmKind, ConstraintKind, ParameterKind};

/// Exchanges the directions, for a tree that grows to the side.
fn turn(size: Length2, turned: bool) -> Length2 {
    if turned {
        (size.1, size.0)
    } else {
        size
    }
}

impl Solver<'_> {
    /// A parent and the blocks of its children: those beside its line first (the assistants, which
    /// are the second block), and then the others.
    pub(super) fn hierarchy_root(&mut self, node: usize) -> Length2 {
        let found = self.node(node);
        for child in self.placed_children(node) {
            self.arrange(child);
        }
        let alignment = found
            .parameter(ParameterKind::HierarchyAlignment)
            .unwrap_or("tCtrCh");
        // Everything is placed as if the parent were at the top, and then turned.
        let side = alignment.as_bytes().first().copied().unwrap_or(b't');
        let turned = matches!(side, b'l' | b'r');
        let (mut root, mut blocks) = (None, Vec::new());
        for child in self.placed_children(node) {
            let is_block = self.node(child).kind() == AlgorithmKind::HierarchyChild;
            if is_block {
                // A block without children takes no room, and no space before it.
                if !self.placed_children(child).is_empty() {
                    blocks.push(child);
                }
            } else {
                root.get_or_insert(child);
            }
        }
        let length = |kind| self.value(node, kind).filter(|value| value.is_finite());
        let space = length(ConstraintKind::Spacing).unwrap_or(0.0);
        let (root_width, root_height) =
            root.map_or((0.0, 0.0), |root| turn(self.sizes[root], turned));
        let center = root_width / 2.0;
        let offset = length(ConstraintKind::AlignmentOffset).unwrap_or(0.0);
        // A part of the parent, or a length.
        let offset = if offset.abs() <= 1.0 {
            offset * root_width
        } else {
            offset
        };
        // Assistants hang between the parent and its children.
        let has_assistants = |block: usize| {
            self.placed_children(block).iter().all(|&child| {
                let context = self.node(child).context;
                self.graph.nodes[context].kind == crate::model::PointKind::Assistant
            })
        };
        let (assistants, others): (Vec<usize>, Vec<usize>) =
            blocks.iter().partition(|&&block| has_assistants(block));
        let mut placed: Vec<(usize, Length2)> =
            root.map(|root| (root, (0.0, 0.0))).into_iter().collect();
        let mut down = root_height;
        let count = assistants.len();
        for (index, block) in assistants.into_iter().chain(others).enumerate() {
            let (width, height) = turn(self.sizes[block], turned);
            let anchor = turn(self.anchors[block], turned).0;
            down += space;
            let x = match alignment.get(1..) {
                _ if index < count => center - anchor,
                Some("L" | "T") => offset,
                Some("R" | "B") => root_width - offset - width,
                Some("CtrDes") => center - width / 2.0,
                _ => center - anchor,
            };
            placed.push((block, (x, down)));
            down += height;
        }
        let (mut low, mut high) = (0.0_f64, root_width);
        for &(child, (x, _)) in &placed {
            low = low.min(x);
            high = high.max(x + turn(self.sizes[child], turned).0);
        }
        let whole = (high - low, down);
        let is_backward = matches!(side, b'b' | b'r');
        for (child, (x, y)) in placed {
            let height = turn(self.sizes[child], turned).1;
            let y = if is_backward { whole.1 - y - height } else { y };
            self.places[child] = turn((x - low, y), turned);
        }
        let y = root_height / 2.0;
        let y = if is_backward { whole.1 - y } else { y };
        self.anchors[node] = turn((center - low, y), turned);
        turn(whole, turned)
    }

    /// The children of a parent beside or under each other.
    pub(super) fn hierarchy_child(&mut self, node: usize) -> Length2 {
        let found = self.node(node);
        let mut children = self.placed_children(node);
        for &child in &children {
            self.arrange(child);
        }
        if children.is_empty() {
            self.anchors[node] = (0.0, 0.0);
            return (0.0, 0.0);
        }
        let length = |kind| self.value(node, kind).filter(|value| value.is_finite());
        let gap = length(ConstraintKind::SiblingSpacing).unwrap_or(0.0);
        let direction = found
            .parameter(ParameterKind::LinearDirection)
            .unwrap_or("fromL");
        if found
            .parameter(ParameterKind::SecondaryLinearDirection)
            .is_some()
        {
            let gap_below = length(ConstraintKind::SecondarySiblingSpacing).unwrap_or(gap);
            return self.hang(node, &children, gap, gap_below, direction == "fromR");
        }
        let down = is_vertical(found);
        if matches!(direction, "fromR" | "fromB") {
            children.reverse();
        }
        let width = children
            .iter()
            .map(|&child| turn(self.sizes[child], down).1)
            .fold(0.0, f64::max);
        let side = match found.parameter(ParameterKind::ChildAlignment) {
            Some("r" | "b") => 1.0,
            Some("ctr" | "mid") => 0.5,
            _ => 0.0,
        };
        let mut at = 0.0;
        for (index, &child) in children.iter().enumerate() {
            let (long, high) = turn(self.sizes[child], down);
            if index > 0 {
                at += gap;
            }
            self.places[child] = turn((at, (width - high) * side), down);
            at += long;
        }
        // The parent is in the middle between the first and the last child.
        let middle =
            |child: usize| turn(self.places[child], down).0 + turn(self.anchor(child), down).0;
        let (first, last) = (children[0], children[children.len() - 1]);
        self.anchors[node] = turn(((middle(first) + middle(last)) / 2.0, width / 2.0), down);
        turn((at, width), down)
    }

    /// The middle of the parent in a node of a tree.
    fn anchor(&self, node: usize) -> Length2 {
        match self.node(node).kind() {
            AlgorithmKind::HierarchyRoot | AlgorithmKind::HierarchyChild => self.anchors[node],
            _ => (self.sizes[node].0 / 2.0, self.sizes[node].1 / 2.0),
        }
    }

    /// Children on both sides of the line from their parent.
    fn hang(
        &mut self,
        node: usize,
        children: &[usize],
        gap: f64,
        gap_below: f64,
        backward: bool,
    ) -> Length2 {
        let side = |index: usize| (index % 2 == 1) != backward;
        let mut widths = [0.0_f64; 2];
        for (index, &child) in children.iter().enumerate() {
            let width = &mut widths[usize::from(side(index))];
            *width = width.max(self.sizes[child].0);
        }
        let center = widths[0] + gap / 2.0;
        let mut down = 0.0;
        for (row, pair) in children.chunks(2).enumerate() {
            if row > 0 {
                down += gap_below;
            }
            let mut height = 0.0_f64;
            for (index, &child) in pair.iter().enumerate() {
                let size = self.sizes[child];
                let x = if side(index) {
                    center + gap / 2.0
                } else {
                    center - gap / 2.0 - size.0
                };
                self.places[child] = (x, down);
                height = height.max(size.1);
            }
            down += height;
        }
        self.anchors[node] = (center, down / 2.0);
        // The line from the parent is there also when nothing is on its other side.
        let width = if widths[1] > 0.0 {
            center + gap / 2.0 + widths[1]
        } else {
            center
        };
        if widths[0] > 0.0 {
            return (width, down);
        }
        for &child in children {
            self.places[child].0 -= center;
        }
        self.anchors[node].0 = 0.0;
        (width - center, down)
    }
}

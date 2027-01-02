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

/// How far what is between two heights of a tree goes to both sides.
#[derive(Clone, Copy, Debug)]
struct Row {
    top: f64,
    bottom: f64,
    first: f64,
    last: f64,
}

impl Row {
    /// Whether two rows have a height in common.
    fn is_beside(&self, other: &Self) -> bool {
        self.top < other.bottom - 1e-6 && other.top < self.bottom - 1e-6
    }

    /// Adds a row to the others, or to the one that is as high.
    fn add_to(self, rows: &mut Vec<Self>) {
        let is_same = |other: &&mut Self| {
            (self.top - other.top).abs() < 1e-6 && (self.bottom - other.bottom).abs() < 1e-6
        };
        match rows.iter_mut().find(is_same) {
            Some(row) => {
                row.first = row.first.min(self.first);
                row.last = row.last.max(self.last);
            }
            None => rows.push(self),
        }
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
        let down = is_vertical(found);
        if found
            .parameter(ParameterKind::SecondaryLinearDirection)
            .is_some()
        {
            let gap_below = length(ConstraintKind::SecondarySiblingSpacing).unwrap_or(gap);
            let is_backward = matches!(direction, "fromR" | "fromB");
            return self.hang(node, &children, (gap, gap_below), is_backward, down);
        }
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
        // The next tree is as near as its rows let it: it can reach under the one before.
        let mut before: Vec<Row> = Vec::new();
        let (mut low, mut high) = (0.0_f64, 0.0_f64);
        for &child in &children {
            let (long, across) = turn(self.sizes[child], down);
            let across = (width - across) * side;
            let mut rows = Vec::new();
            self.tree_rows(child, (0.0, across), down, &mut rows);
            let pairs = rows
                .iter()
                .flat_map(|row| before.iter().map(move |other| (row, other)));
            let at = pairs
                .filter(|(row, other)| row.is_beside(other))
                .map(|(row, other)| other.last + gap - row.first)
                .reduce(f64::max);
            let at = at.unwrap_or(if before.is_empty() { 0.0 } else { high + gap });
            self.places[child] = turn((at, across), down);
            for mut row in rows {
                row.first += at;
                row.last += at;
                row.add_to(&mut before);
            }
            (low, high) = (low.min(at), high.max(at + long));
        }
        for &child in &children {
            let (at, across) = turn(self.places[child], down);
            self.places[child] = turn((at - low, across), down);
        }
        // The parent is in the middle between the first and the last child.
        let middle =
            |child: usize| turn(self.places[child], down).0 + turn(self.anchor(child), down).0;
        let (first, last) = (children[0], children[children.len() - 1]);
        self.anchors[node] = turn(((middle(first) + middle(last)) / 2.0, width / 2.0), down);
        turn((high - low, width), down)
    }

    /// What is in the rows of a tree that is at a place.
    fn tree_rows(&self, node: usize, at: Length2, turned: bool, rows: &mut Vec<Row>) {
        let found = self.node(node);
        if matches!(
            found.kind(),
            AlgorithmKind::HierarchyRoot | AlgorithmKind::HierarchyChild
        ) {
            for child in self.placed_children(node) {
                let place = turn(self.places[child], turned);
                self.tree_rows(child, (at.0 + place.0, at.1 + place.1), turned, rows);
            }
            return;
        }
        let (long, across) = turn(self.sizes[node], turned);
        if long > 0.0 && across > 0.0 {
            Row {
                top: at.1,
                bottom: at.1 + across,
                first: at.0,
                last: at.0 + long,
            }
            .add_to(rows);
        }
    }

    /// The middle of the parent in a node of a tree.
    fn anchor(&self, node: usize) -> Length2 {
        match self.node(node).kind() {
            AlgorithmKind::HierarchyRoot | AlgorithmKind::HierarchyChild => self.anchors[node],
            _ => (self.sizes[node].0 / 2.0, self.sizes[node].1 / 2.0),
        }
    }

    /// Children on both sides of the line from their parent, which goes down, or to the side when it is
    /// turned.
    fn hang(
        &mut self,
        node: usize,
        children: &[usize],
        (gap, gap_below): Length2,
        backward: bool,
        turned: bool,
    ) -> Length2 {
        let side = |index: usize| (index % 2 == 1) != backward;
        let mut widths = [0.0_f64; 2];
        for (index, &child) in children.iter().enumerate() {
            let width = &mut widths[usize::from(side(index))];
            *width = width.max(turn(self.sizes[child], turned).0);
        }
        let center = widths[0] + gap / 2.0;
        let mut down = 0.0;
        for (row, pair) in children.chunks(2).enumerate() {
            if row > 0 {
                down += gap_below;
            }
            let mut height = 0.0_f64;
            for (index, &child) in pair.iter().enumerate() {
                let size = turn(self.sizes[child], turned);
                let x = if side(index) {
                    center + gap / 2.0
                } else {
                    center - gap / 2.0 - size.0
                };
                self.places[child] = turn((x, down), turned);
                height = height.max(size.1);
            }
            down += height;
        }
        self.anchors[node] = turn((center, down / 2.0), turned);
        // The line from the parent is there also when nothing is on its other side.
        let width = if widths[1] > 0.0 {
            center + gap / 2.0 + widths[1]
        } else {
            center
        };
        if widths[0] > 0.0 {
            return turn((width, down), turned);
        }
        for &child in children {
            let (x, y) = turn(self.places[child], turned);
            self.places[child] = turn((x - center, y), turned);
        }
        self.anchors[node] = turn((0.0, down / 2.0), turned);
        turn((width - center, down), turned)
    }
}

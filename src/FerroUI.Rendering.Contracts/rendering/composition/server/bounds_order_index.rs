use crate::platform::LtrbRect;

const MAX_LEAF_ENTRIES: usize = 16;
const MAX_CHILDREN: usize = 4;

#[derive(Clone, Copy, Debug)]
struct LeafEntry {
    bounds: LtrbRect,
    order: u32,
}

impl LeafEntry {
    const EMPTY: Self = Self { bounds: LtrbRect::new(0.0, 0.0, 0.0, 0.0), order: 0 };
}

#[derive(Clone, Copy, Debug)]
enum NodeKind {
    Leaf { entries: [LeafEntry; MAX_LEAF_ENTRIES + 1], len: u8 },
    Internal { children: [u32; MAX_CHILDREN + 1], len: u8 },
}

#[derive(Clone, Copy, Debug)]
struct BoundsNode {
    bounds: LtrbRect,
    max_order: u32,
    kind: NodeKind,
}

/// R-tree spatial index tracking maximum assigned draw order per bounding region.
///
/// Reused across frames via [`clear`](Self::clear) to retain vector capacity with zero steady-state
/// heap allocations.
#[derive(Default)]
pub struct BoundsOrderIndex {
    nodes: Vec<BoundsNode>,
    root: Option<usize>,
    /// Reusable traversal stack for branch-and-bound queries and inserts.
    stack: Vec<usize>,
    /// Reusable ancestor path during insertion.
    insert_path: Vec<usize>,
    /// Highest draw order assigned in the current batch.
    max_order: u32,
}

impl BoundsOrderIndex {
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.root = None;
        self.stack.clear();
        self.insert_path.clear();
        self.max_order = 0;
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.root.is_none()
    }

    #[inline]
    pub fn max_order(&self) -> u32 {
        self.max_order
    }

    /// Queries the maximum draw order among all previously inserted bounds intersecting `bounds`,
    /// assigns `order = max_intersecting + 1`, inserts `(bounds, order)`, and returns `order`.
    pub fn insert(&mut self, bounds: LtrbRect) -> u32 {
        let Some(root_idx) = self.root else {
            let mut entries = [LeafEntry::EMPTY; MAX_LEAF_ENTRIES + 1];
            entries[0] = LeafEntry { bounds, order: 1 };
            self.nodes.push(BoundsNode { bounds, max_order: 1, kind: NodeKind::Leaf { entries, len: 1 } });
            self.root = Some(0);
            self.max_order = 1;
            return 1;
        };

        let max_intersecting = self.query_max_order(root_idx, bounds);
        let order = max_intersecting.saturating_add(1);
        self.insert_entry(root_idx, LeafEntry { bounds, order });
        if order > self.max_order {
            self.max_order = order;
        }
        order
    }

    /// Branch-and-bound query returning the highest `order` of any entry intersecting `query`.
    fn query_max_order(&mut self, root_idx: usize, query: LtrbRect) -> u32 {
        let mut best = 0u32;
        self.stack.clear();
        self.stack.push(root_idx);
        while let Some(idx) = self.stack.pop() {
            let node = &self.nodes[idx];
            if node.max_order <= best || !rects_overlap(node.bounds, query) {
                continue;
            }
            match &node.kind {
                NodeKind::Leaf { entries, len } => {
                    for entry in &entries[..*len as usize] {
                        if entry.order > best && rects_overlap(entry.bounds, query) {
                            best = entry.order;
                        }
                    }
                }
                NodeKind::Internal { children, len } => {
                    for &child_u32 in &children[..*len as usize] {
                        let child = child_u32 as usize;
                        let c = &self.nodes[child];
                        if c.max_order > best && rects_overlap(c.bounds, query) {
                            self.stack.push(child);
                        }
                    }
                }
            }
        }
        best
    }

    fn insert_entry(&mut self, root_idx: usize, entry: LeafEntry) {
        self.insert_path.clear();
        let mut current = root_idx;
        loop {
            self.insert_path.push(current);
            match &self.nodes[current].kind {
                NodeKind::Leaf { .. } => break,
                NodeKind::Internal { children, len } => {
                    let count = *len as usize;
                    let mut best_child = children[0] as usize;
                    let mut best_enlargement = f64::INFINITY;
                    let mut best_area = f64::INFINITY;
                    for &child_u32 in &children[..count] {
                        let child = child_u32 as usize;
                        let cb = self.nodes[child].bounds;
                        let united = cb.union(entry.bounds);
                        let area = rect_area(cb);
                        let enlargement = rect_area(united) - area;
                        if enlargement < best_enlargement
                            || (enlargement == best_enlargement && area < best_area)
                        {
                            best_enlargement = enlargement;
                            best_area = area;
                            best_child = child;
                        }
                    }
                    current = best_child;
                }
            }
        }

        // Insert into leaf and split upward if needed.
        let need_leaf_split = {
            let node = &mut self.nodes[current];
            if let NodeKind::Leaf { ref mut entries, ref mut len } = node.kind {
                let n = *len as usize;
                entries[n] = entry;
                *len = (n + 1) as u8;
                node.bounds = node.bounds.union(entry.bounds);
                node.max_order = node.max_order.max(entry.order);
                (n + 1) > MAX_LEAF_ENTRIES
            } else {
                false
            }
        };
        let mut split_child: Option<usize> = need_leaf_split.then(|| self.split_leaf(current));

        // Propagate bounds, max_order, and any splits up the ancestor chain.
        self.insert_path.pop();
        while let Some(parent_idx) = self.insert_path.pop() {
            if let Some(new_child) = split_child.take() {
                let new_bounds = self.nodes[new_child].bounds;
                let new_order = self.nodes[new_child].max_order;
                let need_split = {
                    let parent = &mut self.nodes[parent_idx];
                    if let NodeKind::Internal { ref mut children, ref mut len } = parent.kind {
                        let n = *len as usize;
                        children[n] = new_child as u32;
                        *len = (n + 1) as u8;
                        parent.bounds = parent.bounds.union(new_bounds);
                        parent.max_order = parent.max_order.max(new_order);
                        (n + 1) > MAX_CHILDREN
                    } else {
                        false
                    }
                };
                if need_split {
                    split_child = Some(self.split_internal(parent_idx));
                }
            } else {
                let p = &mut self.nodes[parent_idx];
                p.bounds = p.bounds.union(entry.bounds);
                p.max_order = p.max_order.max(entry.order);
            }
        }

        if let Some(new_sibling) = split_child {
            let old_root = root_idx;
            let bounds = self.nodes[old_root].bounds.union(self.nodes[new_sibling].bounds);
            let max_order = self.nodes[old_root].max_order.max(self.nodes[new_sibling].max_order);
            let new_root = self.nodes.len();
            let mut children = [0u32; MAX_CHILDREN + 1];
            children[0] = old_root as u32;
            children[1] = new_sibling as u32;
            self.nodes.push(BoundsNode {
                bounds,
                max_order,
                kind: NodeKind::Internal { children, len: 2 },
            });
            self.root = Some(new_root);
        }
    }

    fn split_leaf(&mut self, leaf_idx: usize) -> usize {
        let (mut all, count) = match self.nodes[leaf_idx].kind {
            NodeKind::Leaf { entries, len } => (entries, len as usize),
            _ => unreachable!(),
        };
        let parent_bounds = self.nodes[leaf_idx].bounds;
        let split_x = (parent_bounds.right - parent_bounds.left) >= (parent_bounds.bottom - parent_bounds.top);
        all[..count].sort_unstable_by(|a, b| {
            let ka = if split_x { a.bounds.left + a.bounds.right } else { a.bounds.top + a.bounds.bottom };
            let kb = if split_x { b.bounds.left + b.bounds.right } else { b.bounds.top + b.bounds.bottom };
            ka.total_cmp(&kb)
        });
        let mid = count / 2;
        let right_count = count - mid;
        let mut right_entries = [LeafEntry::EMPTY; MAX_LEAF_ENTRIES + 1];
        right_entries[..right_count].copy_from_slice(&all[mid..count]);

        let (left_bounds, left_max) = summarize_leaf(&all[..mid]);
        let (right_bounds, right_max) = summarize_leaf(&right_entries[..right_count]);

        self.nodes[leaf_idx] = BoundsNode {
            bounds: left_bounds,
            max_order: left_max,
            kind: NodeKind::Leaf { entries: all, len: mid as u8 },
        };
        let new_idx = self.nodes.len();
        self.nodes.push(BoundsNode {
            bounds: right_bounds,
            max_order: right_max,
            kind: NodeKind::Leaf { entries: right_entries, len: right_count as u8 },
        });
        new_idx
    }

    fn split_internal(&mut self, node_idx: usize) -> usize {
        let (mut all, count) = match self.nodes[node_idx].kind {
            NodeKind::Internal { children, len } => (children, len as usize),
            _ => unreachable!(),
        };
        let parent_bounds = self.nodes[node_idx].bounds;
        let split_x = (parent_bounds.right - parent_bounds.left) >= (parent_bounds.bottom - parent_bounds.top);
        all[..count].sort_unstable_by(|&a, &b| {
            let ba = self.nodes[a as usize].bounds;
            let bb = self.nodes[b as usize].bounds;
            let ka = if split_x { ba.left + ba.right } else { ba.top + ba.bottom };
            let kb = if split_x { bb.left + bb.right } else { bb.top + bb.bottom };
            ka.total_cmp(&kb)
        });
        let mid = count / 2;
        let right_count = count - mid;
        let mut right_children = [0u32; MAX_CHILDREN + 1];
        right_children[..right_count].copy_from_slice(&all[mid..count]);

        let (left_bounds, left_max) = self.summarize_internal(&all[..mid]);
        let (right_bounds, right_max) = self.summarize_internal(&right_children[..right_count]);

        self.nodes[node_idx] = BoundsNode {
            bounds: left_bounds,
            max_order: left_max,
            kind: NodeKind::Internal { children: all, len: mid as u8 },
        };
        let new_idx = self.nodes.len();
        self.nodes.push(BoundsNode {
            bounds: right_bounds,
            max_order: right_max,
            kind: NodeKind::Internal { children: right_children, len: right_count as u8 },
        });
        new_idx
    }

    fn summarize_internal(&self, children: &[u32]) -> (LtrbRect, u32) {
        let first = &self.nodes[children[0] as usize];
        let mut bounds = first.bounds;
        let mut max_order = first.max_order;
        for &child in &children[1..] {
            let node = &self.nodes[child as usize];
            bounds = bounds.union(node.bounds);
            max_order = max_order.max(node.max_order);
        }
        (bounds, max_order)
    }
}

#[inline]
fn rects_overlap(a: LtrbRect, b: LtrbRect) -> bool {
    a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top
}

#[inline]
fn rect_area(r: LtrbRect) -> f64 {
    (r.right - r.left).max(0.0) * (r.bottom - r.top).max(0.0)
}

fn summarize_leaf(entries: &[LeafEntry]) -> (LtrbRect, u32) {
    let mut bounds = entries[0].bounds;
    let mut max_order = entries[0].order;
    for entry in &entries[1..] {
        bounds = bounds.union(entry.bounds);
        max_order = max_order.max(entry.order);
    }
    (bounds, max_order)
}

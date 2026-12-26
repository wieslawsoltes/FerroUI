//! `CompositionContainerVisual`: every visual has children, so the members
//! of the container class are members of [`CompositionVisual`].

use super::hit_testing::{CompositionHitTestAabbTree, ICompositionHitTester, ORDER_BUCKET_SIZE};
use super::CompositionVisual;
use std::ops::Range;
use std::rc::Rc;

/// A visual that can have children: every visual.
pub type CompositionContainerVisual = CompositionVisual;

/// The number of children from which the children of a visual are indexed
/// for hit testing.
pub(crate) const HIT_TEST_AABB_TREE_THRESHOLD: usize = 32;

impl CompositionVisual {
    pub(crate) fn add_hit_test_child(&self, child: &Rc<CompositionVisual>) {
        let mut tree = self.hit_test_children.borrow_mut();
        let Some(tree) = tree.as_mut() else { return };

        if let Some(order) = self.children().index_of(child) {
            tree.update(child, order as i32);
        }
        Self::update_hit_test_child_order(self, tree);
    }

    pub(crate) fn remove_hit_test_child(&self, child: &Rc<CompositionVisual>) {
        let mut tree = self.hit_test_children.borrow_mut();
        let Some(tree) = tree.as_mut() else { return };

        tree.remove(child);
        Self::update_hit_test_child_order(self, tree);
    }

    /// The children `left`, those of `came` are where these say, and the others that are at the places `changed` now may be at another one than before.
    pub(crate) fn hit_test_children_changed(
        &self,
        left: &[Rc<CompositionVisual>],
        came: &[(usize, Rc<CompositionVisual>)],
        changed: Range<usize>,
    ) {
        let mut tree = self.hit_test_children.borrow_mut();
        let Some(tree) = tree.as_mut() else { return };

        left.iter().for_each(|child| tree.remove(child));
        came.iter().for_each(|(order, child)| tree.update(child, *order as i32));
        changed.for_each(|order| tree.update_order(&self.children().get(order), order as i32));
    }

    pub(crate) fn clear_hit_test_children(&self) {
        if let Some(tree) = self.hit_test_children.borrow_mut().as_mut() {
            tree.clear();
        }
    }

    /// Collects the children that may be hit by `input`, topmost first, each with where it is
    /// among the children, using the hit test index. Returns `false` when the children are
    /// not indexed (there are too few of them).
    pub(crate) fn try_query_hit_test_children<H: ICompositionHitTester>(
        &self,
        input: &H::Input,
        results: &mut Vec<(Rc<CompositionVisual>, usize)>,
    ) -> bool {
        if self.children().count() < HIT_TEST_AABB_TREE_THRESHOLD {
            *self.hit_test_children.borrow_mut() = None;
            return false;
        }

        let compositor = self.compositor();
        let readback = compositor.readback();
        let read_revision = readback.read_revision();
        let mut tree = self.hit_test_children.borrow_mut();
        let tree = tree.get_or_insert_with(|| Box::new(CompositionHitTestAabbTree::new(self.children().clone())));
        tree.hear_written(read_revision, readback);
        tree.query_until::<H, ()>(input, read_revision, &mut |child, index| {
            results.push((child.clone(), index));
            None
        });
        true
    }

    /// Calls `each` with the children that may be hit by `input`, topmost first, and with
    /// where each is among the children, until it answers, using the hit test index. Returns
    /// `None` when the children are not indexed, otherwise the answer (if any).
    pub(crate) fn try_query_hit_test_children_until<H: ICompositionHitTester, R>(
        &self,
        input: &H::Input,
        each: &mut dyn FnMut(&Rc<CompositionVisual>, usize) -> Option<R>,
    ) -> Option<Option<R>> {
        if self.children().count() < HIT_TEST_AABB_TREE_THRESHOLD {
            *self.hit_test_children.borrow_mut() = None;
            return None;
        }

        let compositor = self.compositor();
        let readback = compositor.readback();
        let bucket_count = {
            let read_revision = readback.read_revision();
            let mut tree = self.hit_test_children.borrow_mut();
            let tree = tree.get_or_insert_with(|| Box::new(CompositionHitTestAabbTree::new(self.children().clone())));
            tree.hear_written(read_revision, readback);
            tree.bucket_count()
        };

        let mut candidates: Vec<(Rc<CompositionVisual>, i32)> = Vec::with_capacity(ORDER_BUCKET_SIZE as usize);
        let mut stack: Vec<i32> = Vec::with_capacity(16);

        for i in (0..bucket_count).rev() {
            {
                let mut tree = self.hit_test_children.borrow_mut();
                let Some(tree) = tree.as_mut() else {
                    return Some(None);
                };
                let read_revision = readback.read_revision();
                tree.hear_written(read_revision, readback);
                tree.query_bucket_into::<H>(i, input, read_revision, &mut candidates, &mut stack);
            }
            // Drop the `hit_test_children` borrow before invoking `each`, because custom hit
            // tests (such as `LightDismissOverlayLayer::hit_test`) run re-entrant hit tests
            // against the same visual tree.
            for (child, order) in candidates.drain(..) {
                if let Some(answer) = each(&child, order as usize) {
                    return Some(Some(answer));
                }
            }
        }

        Some(None)
    }

    fn update_hit_test_child_order(&self, tree: &mut CompositionHitTestAabbTree) {
        for (i, child) in self.children().items().iter().enumerate() {
            tree.update_order(child, i as i32);
        }
    }
}

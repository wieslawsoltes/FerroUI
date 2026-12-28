use super::{IDirtyRectCollector, PrimitiveBatchAccumulator, TreeWalkerFrame};
use crate::platform::LtrbRect;
use crate::Matrix;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A pool of stacks, so that tree walks do not allocate.
pub struct StackPool<T> {
    stacks: RefCell<Vec<Vec<T>>>,
}

impl<T> Default for StackPool<T> {
    fn default() -> Self {
        Self { stacks: RefCell::new(Vec::new()) }
    }
}

impl<T> StackPool<T> {
    const MAX_POOLED_STACKS: usize = 8;
    const MAX_RETAINED_CAPACITY: usize = 1024;
    const SHRINK_TARGET_CAPACITY: usize = 256;

    pub fn rent(&self) -> Vec<T> {
        self.stacks.borrow_mut().pop().unwrap_or_default()
    }

    pub fn return_stack(&self, mut stack: Vec<T>) {
        stack.clear();
        if stack.capacity() > Self::MAX_RETAINED_CAPACITY {
            stack.shrink_to(Self::SHRINK_TARGET_CAPACITY);
        }
        let mut stacks = self.stacks.borrow_mut();
        if stacks.len() < Self::MAX_POOLED_STACKS {
            stacks.push(stack);
        }
    }
}

/// What renders drew.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Drawn {
    /// The drawing items, and the visuals with a content of their own.
    pub(super) drawings: u32,
    /// The layers, in layers of an opacity.
    pub(super) layers: u32,
    /// What the rectangles of a walk made of drawings they cut: each time one was drawn again, and
    /// each clip it needed.
    pub(super) cuts: u32,
}

/// The object pools of a server compositor.
#[derive(Default)]
pub struct CompositorPools {
    pub tree_walker_frame_stack_pool: StackPool<TreeWalkerFrame>,
    pub matrix_stack_pool: StackPool<Matrix>,
    pub ltrb_rect_stack_pool: StackPool<LtrbRect>,
    pub double_stack_pool: StackPool<f64>,
    pub int_stack_pool: StackPool<i32>,
    pub dirty_rect_collector_stack_pool: StackPool<Rc<dyn IDirtyRectCollector>>,
    batch_accumulators: RefCell<Vec<PrimitiveBatchAccumulator>>,
    /// What the renders drew and opened since it was asked for.
    drawn: Cell<Drawn>,
}

impl CompositorPools {
    /// A render draws `drawings` and opens layers that cost about `layers` layers of an opacity.
    pub(super) fn note_drawn(&self, drawings: u32, layers: u32) {
        let drawn = self.drawn.get();
        self.drawn.set(Drawn {
            drawings: drawn.drawings.saturating_add(drawings),
            layers: drawn.layers.saturating_add(layers),
            ..drawn
        });
    }

    pub(super) fn note_cuts(&self, cuts: u32) {
        let drawn = self.drawn.get();
        self.drawn.set(Drawn { cuts: drawn.cuts.saturating_add(cuts), ..drawn });
    }

    /// What was noted since the last time.
    pub(super) fn take_drawn(&self) -> Drawn {
        self.drawn.take()
    }

    pub fn rent_batch_accumulator(&self) -> PrimitiveBatchAccumulator {
        self.batch_accumulators.borrow_mut().pop().unwrap_or_default()
    }

    pub fn return_batch_accumulator(&self, mut accumulator: PrimitiveBatchAccumulator) {
        accumulator.clear();
        accumulator.shrink_if_oversized();
        let mut pool = self.batch_accumulators.borrow_mut();
        if pool.len() < 4 {
            pool.push(accumulator);
        }
    }
}

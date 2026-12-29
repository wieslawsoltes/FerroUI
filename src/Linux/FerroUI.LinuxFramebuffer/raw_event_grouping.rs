//! The input queue of a backend that handles input asynchronously.
//!
//! Re-exports the shared standalone raw event grouper from `ferroui-linux-common` and provides
//! [`ManualRawEventGrouperDispatchQueueDispatcherInputProvider`] for integrating a manual queue
//! with [`EpollDispatcherImpl`](crate::EpollDispatcherImpl).

pub use ferroui_linux_common::raw_event_grouping::{
    AutomaticRawEventGrouperDispatchQueue, IRawEventGrouperDispatchQueue, ManualRawEventGrouperDispatchQueue,
    RawEvent, RawEventGrouper, RawEventHandler,
};

use ferroui_platform_core::IManagedDispatcherInputProvider;
use std::rc::Rc;

/// The manual queue as the input of a dispatcher implementation.
pub struct ManualRawEventGrouperDispatchQueueDispatcherInputProvider {
    queue: Rc<ManualRawEventGrouperDispatchQueue>,
}

impl ManualRawEventGrouperDispatchQueueDispatcherInputProvider {
    pub fn new(queue: Rc<ManualRawEventGrouperDispatchQueue>) -> Self {
        Self { queue }
    }
}

impl IManagedDispatcherInputProvider for ManualRawEventGrouperDispatchQueueDispatcherInputProvider {
    fn has_input(&self) -> bool {
        self.queue.has_jobs()
    }

    fn dispatch_next_input_event(&self) {
        self.queue.dispatch_next()
    }
}

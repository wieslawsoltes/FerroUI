//! UI-thread registry mapping [`Visual`]s to their [`IScene3DFrameProvider`]s.

use super::IScene3DFrameProvider;
use crate::{Ref, Visual};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// The most visuals [`find_frame_provider`] looks at: a brush over a large tree records it instead.
const MAX_VISITED: usize = 256;

crate::ferro_thread_local! {
    /// The elements with frames on this thread, by the address of their visual. Most applications
    /// have none, so a look through it costs them nothing.
    static PROVIDERS: RefCell<Vec<(usize, Weak<dyn IScene3DFrameProvider>)>> = const { RefCell::new(Vec::new()) };
}

/// Registers `provider` as the frames of `visual`, for as long as the provider lives.
pub fn register_frame_provider(visual: &Visual, provider: &Rc<dyn IScene3DFrameProvider>) {
    let address = std::ptr::from_ref(visual) as usize;
    PROVIDERS.with(|providers| {
        let mut providers = providers.borrow_mut();
        providers.retain(|(other, weak)| *other != address && weak.strong_count() > 0);
        providers.push((address, Rc::downgrade(provider)));
    });
}

/// The provider of the frames `visual` shows: its own, or that of the first of its descendants
/// that has one. `None` for a visual that shows none.
pub fn find_frame_provider(visual: &Ref<Visual>) -> Option<Rc<dyn IScene3DFrameProvider>> {
    PROVIDERS.with(|providers| {
        let providers = providers.borrow();
        if providers.is_empty() {
            return None;
        }
        let find = |visual: &Visual| {
            let address = std::ptr::from_ref(visual) as usize;
            providers.iter().find(|(other, _)| *other == address).and_then(|(_, weak)| weak.upgrade())
        };
        let mut stack: Vec<Ref<Visual>> = vec![visual.clone()];
        let mut visited = 0;
        while let Some(current) = stack.pop() {
            if let Some(provider) = find(&current) {
                return Some(provider);
            }
            visited += 1;
            if visited >= MAX_VISITED {
                return None;
            }
            if let Some(children) = current.visual_children_snapshot() {
                stack.extend(children.iter().rev().cloned());
            }
        }
        None
    })
}

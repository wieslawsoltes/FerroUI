//! Weak, event-driven target lifetime tracking for compositor physics.

use ferroui_base::reactive::IDisposable;
use ferroui_base::rendering::composition::{CompositionVisual, Compositor, SimulationTarget};
use ferroui_base::{Visual, WeakRef};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// Callbacks never borrow simulation state: layout and detach notifications can
/// arrive while a composition patch is being applied.
#[derive(Default)]
pub(super) struct CompositorWake {
    compositor: RefCell<Option<Weak<Compositor>>>,
    dirty: Cell<bool>,
}

impl CompositorWake {
    pub(super) fn attach(&self, compositor: &Rc<Compositor>) {
        *self.compositor.borrow_mut() = Some(Rc::downgrade(compositor));
        self.dirty.set(true);
    }

    pub(super) fn detach(&self) {
        self.compositor.borrow_mut().take();
    }

    pub(super) fn wake(&self) {
        self.dirty.set(true);
        let compositor = self.compositor.borrow().as_ref().and_then(Weak::upgrade);
        if let Some(compositor) = compositor {
            compositor.wake_simulations();
        }
    }

    pub(super) fn take_dirty(&self) -> bool {
        self.dirty.replace(false)
    }
}

enum WeakTarget {
    Composition(Weak<CompositionVisual>),
    Visual(WeakRef<Visual>),
}

pub(super) struct VisualBinding {
    target: WeakTarget,
    backing: Option<Weak<CompositionVisual>>,
    subscriptions: Vec<Rc<dyn IDisposable>>,
}

impl VisualBinding {
    pub(super) fn new(target: &SimulationTarget, wake: &Rc<CompositorWake>) -> Self {
        let mut subscriptions = Vec::new();
        let target = match target {
            SimulationTarget::Composition(visual) => WeakTarget::Composition(Rc::downgrade(visual)),
            SimulationTarget::Visual(visual) => {
                let signal = wake.clone();
                subscriptions.push(
                    visual
                        .attached_to_visual_tree(move |_| signal.wake())
                        .detach(),
                );
                let signal = wake.clone();
                subscriptions.push(
                    visual
                        .detached_from_visual_tree(move |_| signal.wake())
                        .detach(),
                );
                let signal = wake.clone();
                subscriptions.push(
                    visual
                        .is_effectively_visible_changed(move || signal.wake())
                        .detach(),
                );
                let signal = wake.clone();
                subscriptions.push(
                    visual
                        .property_changed(move |event| {
                            if event.property() == Visual::bounds_property().as_property() {
                                signal.wake();
                            }
                        })
                        .detach(),
                );
                WeakTarget::Visual(visual.downgrade())
            }
        };
        Self {
            target,
            backing: None,
            subscriptions,
        }
    }

    pub(super) fn is_alive(&self) -> bool {
        match &self.target {
            WeakTarget::Composition(visual) => visual.upgrade().is_some_and(|v| !v.is_disposed()),
            WeakTarget::Visual(visual) => visual.upgrade().is_some(),
        }
    }

    pub(super) fn is_target(&self, other: &SimulationTarget) -> bool {
        match (&self.target, other) {
            (WeakTarget::Composition(weak), SimulationTarget::Composition(other)) => weak
                .upgrade()
                .is_some_and(|visual| Rc::ptr_eq(&visual, other)),
            (WeakTarget::Visual(weak), SimulationTarget::Visual(other)) => {
                weak.upgrade().is_some_and(|visual| visual.ptr_eq(other))
            }
            _ => false,
        }
    }

    pub(super) fn resolve(&self) -> Option<(SimulationTarget, Rc<CompositionVisual>)> {
        let target = match &self.target {
            WeakTarget::Composition(visual) => SimulationTarget::composition(visual.upgrade()?),
            WeakTarget::Visual(visual) => {
                let visual = visual.upgrade()?;
                if !visual.is_effectively_visible() {
                    return None;
                }
                SimulationTarget::visual(visual)
            }
        };
        let backing = target.composition_visual()?;
        (!backing.is_disposed()).then_some((target, backing))
    }

    pub(super) fn track_backing(&mut self, backing: &Rc<CompositionVisual>) -> bool {
        let changed = !self
            .backing
            .as_ref()
            .and_then(Weak::upgrade)
            .is_some_and(|previous| Rc::ptr_eq(&previous, backing));
        if changed {
            self.backing = Some(Rc::downgrade(backing));
        }
        changed
    }

    pub(super) fn forget_backing(&mut self) {
        self.backing = None;
    }
}

impl Drop for VisualBinding {
    fn drop(&mut self) {
        for subscription in self.subscriptions.drain(..) {
            subscription.dispose();
        }
    }
}

use crate::animation::animators::{run, ErasedAnimator};
use crate::animation::{Animatable, Animation, IClock};
use crate::reactive::{IDisposable, IObserver, ObservableError, Subscription};
use crate::{Ref, Visual, WeakRef};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// Manages the lifetime of animation instances as determined by the state
/// of the match observable: runs the animation when the match becomes true
/// and disposes it when the match becomes false.
pub(crate) struct DisposeAnimationInstanceSubject {
    this: Weak<Self>,
    animator: Rc<dyn ErasedAnimator>,
    animation: Ref<Animation>,
    control: WeakRef<Animatable>,
    clock: Option<Rc<dyn IClock>>,
    on_complete: Option<Rc<dyn Fn()>>,
    should_pause_on_invisible: bool,
    visual_target: Option<WeakRef<Visual>>,
    last_instance: RefCell<Option<Rc<dyn IDisposable>>>,
    attached_sub: RefCell<Option<Subscription>>,
    last_match: Cell<bool>,
    disposed: Cell<bool>,
}

impl DisposeAnimationInstanceSubject {
    pub(crate) fn new(
        animator: Rc<dyn ErasedAnimator>,
        animation: Ref<Animation>,
        control: Ref<Animatable>,
        clock: Option<Rc<dyn IClock>>,
        on_complete: Option<Rc<dyn Fn()>>,
        should_pause_on_invisible: bool,
        visual_target: Option<Ref<Visual>>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            animator,
            animation,
            // The control owns the style instance or subscription that owns
            // this subject: holding it strongly would keep it alive forever.
            control: control.downgrade(),
            clock,
            on_complete,
            should_pause_on_invisible,
            visual_target: visual_target.as_ref().map(Ref::downgrade),
            last_instance: RefCell::new(None),
            attached_sub: RefCell::new(None),
            last_match: Cell::new(false),
            disposed: Cell::new(false),
        })
    }

    fn dispose_last_instance(&self) {
        let last_instance = self.last_instance.borrow_mut().take();
        if let Some(last_instance) = last_instance {
            last_instance.dispose();
        }
    }

    fn clear_reattach_listener(&self) {
        let attached_sub = self.attached_sub.borrow_mut().take();
        if let Some(attached_sub) = attached_sub {
            attached_sub.dispose();
        }
    }

    fn start_instance(&self) {
        if let Some(control) = self.control.upgrade() {
            let visual_target = self.visual_target.as_ref().and_then(WeakRef::upgrade);
            let restart_on_reattach = (self.on_complete.is_none() && !self.animation.is_preview())
                .then(|| self.this.clone());
            let instance = run(
                &self.animator,
                &self.animation,
                &control,
                self.clock.clone(),
                self.on_complete.clone(),
                self.should_pause_on_invisible,
                visual_target.as_ref(),
                restart_on_reattach,
            );
            *self.last_instance.borrow_mut() = Some(instance);
        }
    }

    /// Called when an active style-driven animation was stopped because its
    /// visual target left the visual tree: listens once for re-attachment so
    /// the still-matching animation resumes automatically.
    pub(crate) fn on_detached_while_running(&self, visual: &Ref<Visual>) {
        if self.disposed.get() || !self.last_match.get() || self.attached_sub.borrow().is_some() {
            return;
        }
        let weak = self.this.clone();
        let subscription = visual.attached_to_visual_tree(move |_| {
            if let Some(this) = weak.upgrade() {
                this.clear_reattach_listener();
                if !this.disposed.get() && this.last_match.get() {
                    this.dispose_last_instance();
                    this.start_instance();
                }
            }
        });
        *self.attached_sub.borrow_mut() = Some(subscription);
    }
}

impl IDisposable for DisposeAnimationInstanceSubject {
    fn dispose(&self) {
        self.disposed.set(true);
        self.clear_reattach_listener();
        self.dispose_last_instance();
    }
}

impl IObserver<bool> for DisposeAnimationInstanceSubject {
    fn on_completed(&self) {}

    fn on_error(&self, _error: ObservableError) {
        self.clear_reattach_listener();
        self.dispose_last_instance();
        self.last_match.set(false);
    }

    fn on_next(&self, match_val: bool) {
        if self.disposed.get() {
            return;
        }
        if match_val != self.last_match.get() {
            self.clear_reattach_listener();
            self.dispose_last_instance();
            self.last_match.set(match_val);

            if match_val {
                self.start_instance();
            }
        }
    }
}

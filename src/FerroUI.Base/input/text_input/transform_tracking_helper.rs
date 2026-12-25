use crate::media::MediaContext;
use crate::reactive::{Disposable, IDisposable, IObservable, Observable, Subscription};
use crate::threading::{Dispatcher, DispatcherPriority};
use crate::utilities::HandlerList;
use crate::{FerroPropertyChangedEventArgs, Matrix, Ref, Visual, WeakRef};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// Tracks the transform of a visual to the root of its visual tree: tells
/// when it changes because the bounds of the visual or of one of its
/// ancestors changed, or because the visual was attached or detached.
///
/// The helper does not keep the tracked visual alive; the visual keeps the
/// helper alive for as long as it is tracked.
pub struct TransformTrackingHelper {
    this: Weak<TransformTrackingHelper>,
    defer_after_render_pass: bool,
    visual: RefCell<Option<WeakRef<Visual>>>,
    queued_for_update: Cell<bool>,
    attachment_subscriptions: RefCell<Vec<Subscription>>,
    /// The visual and its ancestors, each with the token of the handler that hears its bounds.
    heard: RefCell<Vec<(WeakRef<Visual>, u64)>>,
    matrix: Cell<Option<Matrix>>,
    matrix_changed: HandlerList<dyn Fn()>,
}

impl TransformTrackingHelper {
    /// Creates the helper. With `defer_after_render_pass` a change of
    /// bounds is processed after the next render pass, otherwise right
    /// before it.
    pub fn new(defer_after_render_pass: bool) -> Rc<TransformTrackingHelper> {
        Rc::new_cyclic(|this| TransformTrackingHelper {
            this: this.clone(),
            defer_after_render_pass,
            visual: RefCell::new(None),
            queued_for_update: Cell::new(false),
            attachment_subscriptions: RefCell::new(Vec::new()),
            heard: RefCell::new(Vec::new()),
            matrix: Cell::new(None),
            matrix_changed: HandlerList::new(),
        })
    }

    fn strong(&self) -> Rc<TransformTrackingHelper> {
        self.this.upgrade().expect("the helper is alive while it is used")
    }

    fn visual(&self) -> Option<Ref<Visual>> {
        self.visual.borrow().as_ref().and_then(WeakRef::upgrade)
    }

    /// Sets the visual to track, or stops tracking.
    pub fn set_visual(&self, visual: Option<&Ref<Visual>>) {
        self.dispose();
        *self.visual.borrow_mut() = visual.map(Ref::downgrade);

        if let Some(visual) = visual {
            let attached = {
                let this = self.strong();
                visual.attached_to_visual_tree(move |_| this.on_attached_to_visual_tree())
            };
            let detached = {
                let this = self.strong();
                visual.detached_from_visual_tree(move |_| this.on_detached_from_visual_tree())
            };
            self.attachment_subscriptions.borrow_mut().extend([attached, detached]);

            if visual.is_attached_to_visual_tree() {
                self.subscribe_to_parents();
            }
            self.update_matrix();
        }
    }

    /// The transform of the tracked visual to its visual root, if it is
    /// attached to one.
    pub fn matrix(&self) -> Option<Matrix> {
        self.matrix.get()
    }

    /// Raised when [`matrix`](Self::matrix) has changed. Dropping the
    /// returned guard unsubscribes; [`Subscription::detach`] keeps the
    /// handler for the life of the helper.
    pub fn matrix_changed(&self, handler: impl Fn() + 'static) -> Subscription {
        let token = self.matrix_changed.add(Rc::new(handler));
        let weak = self.this.clone();
        Subscription::new(Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                this.matrix_changed.remove(token);
            }
        }))
    }

    /// Stops tracking the visual.
    pub fn dispose(&self) {
        if self.visual.borrow().is_none() {
            return;
        }

        self.unsubscribe_from_parents();
        drop(self.attachment_subscriptions.take());
        *self.visual.borrow_mut() = None;
    }

    fn subscribe_to_parents(&self) {
        let bounds = Visual::bounds_property().as_property().id();
        let this = self.strong();
        let handler: Rc<dyn Fn(&FerroPropertyChangedEventArgs<'_>)> = Rc::new(move |_| this.enqueue_for_update());
        let mut heard = self.heard.borrow_mut();
        let mut visual = self.visual();

        while let Some(v) = visual {
            heard.push((v.downgrade(), v.add_property_changed_handler_for(bounds, handler.clone())));
            visual = v.visual_parent();
        }
    }

    fn unsubscribe_from_parents(&self) {
        for (visual, token) in self.heard.take() {
            if let Some(visual) = visual.upgrade() {
                visual.remove_property_changed_handler(token);
            }
        }
    }

    fn update_matrix(&self) {
        self.queued_for_update.set(false);
        let mut matrix = None;

        if let Some(visual) = self.visual() {
            if let Some(root) = visual.visual_root() {
                matrix = visual.transform_to_visual(&root);
            }
        }

        if self.matrix.get() != matrix {
            self.matrix.set(matrix);

            if !self.matrix_changed.is_empty() {
                for (_, handler) in self.matrix_changed.snapshot().iter() {
                    handler();
                }
            }
        }
    }

    fn on_attached_to_visual_tree(&self) {
        self.subscribe_to_parents();
        self.update_matrix();
    }

    fn enqueue_for_update(&self) {
        if self.queued_for_update.get() {
            return;
        }
        self.queued_for_update.set(true);

        let this = self.strong();
        if self.defer_after_render_pass {
            Dispatcher::ui_thread().post_local(move || this.update_matrix(), DispatcherPriority::AFTER_RENDER);
        } else {
            MediaContext::instance().begin_invoke_on_render(Rc::new(move || this.update_matrix()));
        }
    }

    fn on_detached_from_visual_tree(&self) {
        self.unsubscribe_from_parents();
        self.update_matrix();
    }

    /// Tracks the transform of a visual, calling `cb` with the visual and
    /// its transform whenever it changes. Dropping the returned guard stops
    /// tracking; [`Subscription::detach`] keeps tracking for the life of the
    /// visual.
    pub fn track(
        visual: &Ref<Visual>,
        defer_after_render_pass: bool,
        cb: impl Fn(&Ref<Visual>, Option<Matrix>) + 'static,
    ) -> Subscription {
        let rv = TransformTrackingHelper::new(defer_after_render_pass);
        {
            let weak = Rc::downgrade(&rv);
            let visual = visual.downgrade();
            rv.matrix_changed(move || {
                if let (Some(rv), Some(visual)) = (weak.upgrade(), visual.upgrade()) {
                    cb(&visual, rv.matrix());
                }
            })
            .detach();
        }
        rv.set_visual(Some(visual));
        Subscription::new(rv)
    }

    /// Returns an observable of the transform of a visual to its visual
    /// root.
    pub fn observe(visual: &Ref<Visual>, defer_after_render_pass: bool) -> Rc<dyn IObservable<Option<Matrix>>> {
        let visual = visual.downgrade();
        Observable::create(move |observer| {
            let rv = TransformTrackingHelper::new(defer_after_render_pass);
            {
                let weak = Rc::downgrade(&rv);
                rv.matrix_changed(move || {
                    if let Some(rv) = weak.upgrade() {
                        observer.on_next(rv.matrix());
                    }
                })
                .detach();
            }
            rv.set_visual(visual.upgrade().as_ref());
            rv as Rc<dyn IDisposable>
        })
    }
}

impl IDisposable for TransformTrackingHelper {
    fn dispose(&self) {
        TransformTrackingHelper::dispose(self)
    }
}

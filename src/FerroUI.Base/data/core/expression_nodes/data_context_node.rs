use super::{ExpressionNode, NodeState, SourceNode};
use crate::data::core::ValueTypes;
use crate::data::BindingError;
use crate::reactive::Subscription;
use crate::{BoxedValue, FerroObject, IDataContextProvider, Ref, StyledElement, Visual, WeakRef};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// The source selection shared by the data context nodes.
fn select_data_context_source(
    source: Option<&Option<BoxedValue>>,
    target: &Ref<FerroObject>,
    anchor: Option<&Ref<FerroObject>>,
) -> Option<BoxedValue> {
    if source.is_some() {
        panic!("DataContextNode is invalid in conjunction with a binding source.");
    }
    if <dyn IDataContextProvider>::is_implemented_by(target) {
        return Some(Rc::new(target.clone()));
    }
    if let Some(anchor) = anchor {
        if <dyn IDataContextProvider>::is_implemented_by(anchor) {
            return Some(Rc::new(anchor.clone()));
        }
    }
    panic!("Cannot find a DataContext to bind to.");
}

/// The data context of an object that provides one.
fn data_context_of(object: &FerroObject) -> Option<BoxedValue> {
    object.get_value(StyledElement::data_context_property())
}

/// The data context of an object that provides one, as the value of a node:
/// null, or the contents of a nullable value.
///
/// This is `ValueTypes::normalize` of the property value in a box, without
/// the box: the normal form of a boxed `Option<BoxedValue>` is null for
/// `None` and the normal form of its contents otherwise.
fn data_context_value_of(object: &FerroObject) -> Option<BoxedValue> {
    data_context_of(object).and_then(ValueTypes::normalize)
}

/// A node that reads the data context of its source element.
pub struct DataContextNode {
    this: Weak<DataContextNode>,
    state: NodeState,
    subscription: RefCell<Option<Subscription>>,
}

impl DataContextNode {
    pub fn new() -> Rc<Self> {
        Rc::new_cyclic(|this| Self { this: this.clone(), state: NodeState::new(), subscription: RefCell::new(None) })
    }
}

impl SourceNode for DataContextNode {
    fn select_source(
        &self,
        source: Option<&Option<BoxedValue>>,
        target: &Ref<FerroObject>,
        anchor: Option<&Ref<FerroObject>>,
    ) -> Option<BoxedValue> {
        select_data_context_source(source, target, anchor)
    }
}

impl ExpressionNode for DataContextNode {
    fn state(&self) -> &NodeState {
        &self.state
    }

    fn on_source_changed(&self, source: Option<&BoxedValue>, _data_validation_error: Option<&BindingError>) {
        if !self.state.validate_non_null_source(source) {
            return;
        }
        let source = source.expect("validated");
        match ValueTypes::as_object(&**source).filter(|o| <dyn IDataContextProvider>::is_implemented_by(o)) {
            Some(object) => {
                let weak = self.this.clone();
                let id = StyledElement::data_context_property().id();
                let subscription = object.property_changed(move |e| {
                    if e.property().id() == id {
                        if let Some(this) = weak.upgrade() {
                            let object = this
                                .state
                                .source_object()
                                .filter(|o| <dyn IDataContextProvider>::is_implemented_by(o));
                            if let Some(object) = object {
                                // Deviation (DEVIATIONS.md, Bindings): upstream's
                                // `OnPropertyChanged` sets the new value of the
                                // notification; here the data context is read
                                // again (as in the handler of the parent below).
                                this.state.set_value(data_context_value_of(&object), None);
                            }
                        }
                    }
                });
                self.subscription.replace(Some(Subscription::new(subscription)));
                self.state.set_value(data_context_value_of(&object), None);
            }
            None => self
                .state
                .set_error(&format!("Unable to read DataContext from '{}'.", (**source).type_name())),
        }
    }

    fn unsubscribe(&self, _old_source: &BoxedValue) {
        let subscription = self.subscription.borrow_mut().take();
        if let Some(s) = subscription {
            s.dispose();
        }
    }

    fn as_source_node(&self) -> Option<&dyn SourceNode> {
        Some(self)
    }

    fn is_data_context_node(&self) -> bool {
        true
    }
}

/// A node that reads the data context of the visual parent of its source
/// element. Used when binding the `DataContext` property itself.
pub struct ParentDataContextNode {
    this: Weak<ParentDataContextNode>,
    state: NodeState,
    subscription: RefCell<Option<Subscription>>,
    /// `None` until a parent (or the absence of one) has been recorded.
    ///
    /// Held weakly (DEVIATIONS.md, Bindings): the node belongs to a binding
    /// of the element, which the parent owns as its child; held strongly, as
    /// the managed original holds it, the parent and the element keep each
    /// other alive.
    parent: RefCell<Option<Option<WeakRef<FerroObject>>>>,
    parent_subscription: RefCell<Option<Subscription>>,
}

impl ParentDataContextNode {
    pub fn new() -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            state: NodeState::new(),
            subscription: RefCell::new(None),
            parent: RefCell::new(None),
            parent_subscription: RefCell::new(None),
        })
    }

    fn set_parent(&self, parent: Option<Ref<FerroObject>>) {
        let same = match &*self.parent.borrow() {
            Some(current) => match (current, &parent) {
                (Some(a), Some(b)) => a.ptr_eq(&b.downgrade()),
                (None, None) => true,
                _ => false,
            },
            None => false,
        };
        if same {
            return;
        }
        let old = self.parent_subscription.borrow_mut().take();
        if let Some(s) = old {
            s.dispose();
        }
        self.parent.replace(Some(parent.as_ref().map(Ref::downgrade)));

        match parent.filter(|p| <dyn IDataContextProvider>::is_implemented_by(p)) {
            Some(object) => {
                let weak = self.this.clone();
                let id = StyledElement::data_context_property().id();
                let weak_object = object.downgrade();
                let subscription = object.property_changed(move |e| {
                    if e.property().id() == id {
                        if let (Some(this), Some(object)) = (weak.upgrade(), weak_object.upgrade()) {
                            this.state.set_value(data_context_value_of(&object), None);
                        }
                    }
                });
                self.parent_subscription.replace(Some(Subscription::new(subscription)));
                self.state.set_value(data_context_value_of(&object), None);
            }
            None => self.state.set_value(None, None),
        }
    }
}

impl SourceNode for ParentDataContextNode {
    fn select_source(
        &self,
        source: Option<&Option<BoxedValue>>,
        target: &Ref<FerroObject>,
        anchor: Option<&Ref<FerroObject>>,
    ) -> Option<BoxedValue> {
        select_data_context_source(source, target, anchor)
    }
}

impl ExpressionNode for ParentDataContextNode {
    fn state(&self) -> &NodeState {
        &self.state
    }

    fn on_source_changed(&self, source: Option<&BoxedValue>, _data_validation_error: Option<&BindingError>) {
        if !self.state.validate_non_null_source(source) {
            return;
        }
        let object = source.and_then(|s| ValueTypes::as_object(&**s));
        if let Some(object) = &object {
            let weak = self.this.clone();
            let id = Visual::visual_parent_property().id();
            let weak_object = object.downgrade();
            let subscription = object.property_changed(move |e| {
                if e.property().id() == id {
                    if let (Some(this), Some(object)) = (weak.upgrade(), weak_object.upgrade()) {
                        let parent = object.cast::<Visual>().and_then(|v| v.visual_parent());
                        this.set_parent(parent.map(|p| p.upcast()));
                    }
                }
            });
            self.subscription.replace(Some(Subscription::new(subscription)));
        }
        let parent = object.and_then(|o| o.cast::<Visual>()).and_then(|v| v.visual_parent());
        self.set_parent(parent.map(|p| p.upcast()));
    }

    /// Forgets the parent as well as the element: a node whose source is set again (a binding
    /// that is stopped and started, as a value frame does when its priority is overtaken and
    /// regained) records the parent anew and publishes its data context, so the nodes after it
    /// follow their path again (#1568). Kept, the parent made the next `set_parent` a no-op and
    /// left the rest of the path without a source.
    fn unsubscribe(&self, _old_source: &BoxedValue) {
        let subscription = self.subscription.borrow_mut().take();
        if let Some(s) = subscription {
            s.dispose();
        }
        let parent_subscription = self.parent_subscription.borrow_mut().take();
        if let Some(s) = parent_subscription {
            s.dispose();
        }
        self.parent.replace(None);
    }

    fn as_source_node(&self) -> Option<&dyn SourceNode> {
        Some(self)
    }

    fn is_data_context_node(&self) -> bool {
        true
    }
}

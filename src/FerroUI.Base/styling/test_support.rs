//! Classes shared by the styling tests.
//!
//! The control library is a separate crate, so the tests use minimal
//! layoutable classes in place of the controls used by the tests these were
//! ported from.

use crate::layout::{Layoutable, LayoutableImpl};
use crate::logical_tree::{ChildIndexChangedEventArgs, IChildIndexProvider};
use crate::reactive::{Disposable, IDisposable};
use crate::utilities::HandlerList;
use crate::*;
use std::cell::RefCell;
use std::rc::Rc;

/// A logical root.
#[repr(C)]
pub struct TestRoot {
    base: Layoutable,
}

ferro_class!(TestRoot: Layoutable);
ferro_impl_classes!(TestRoot: FerroObjectImpl, VisualImpl, LayoutableImpl);

crate::ferro_overrides! { impl StyledElementImpl for TestRoot {
    fn is_logical_root(_this: &Self) -> bool {
        true
    }
} }

impl TestRoot {
    pub fn new() -> Ref<Self> {
        instantiate(Self { base: Layoutable::construct() })
    }

    pub fn with_child<T: ObjectType + Upcast<Layoutable> + Upcast<StyledElement> + Upcast<Visual>>(
        child: &Ref<T>,
    ) -> Ref<Self> {
        let root = Self::new();
        set_child(&root, child);
        root
    }
}

/// Makes `child` a logical and visual child of `parent`.
pub fn set_child<P, T>(parent: &Ref<P>, child: &Ref<T>)
where
    P: ObjectType + Upcast<Visual>,
    T: ObjectType + Upcast<StyledElement> + Upcast<Visual>,
{
    let parent: Ref<Visual> = parent.clone().upcast();
    parent.logical_children().add(child.clone().upcast());
    parent.visual_children().add(child.clone().upcast());
}

/// Removes `child` from the logical and visual children of `parent`.
pub fn remove_child<P, T>(parent: &Ref<P>, child: &Ref<T>)
where
    P: ObjectType + Upcast<Visual>,
    T: ObjectType + Upcast<StyledElement> + Upcast<Visual>,
{
    let parent: Ref<Visual> = parent.clone().upcast();
    parent.logical_children().remove(&child.clone().upcast());
    parent.visual_children().remove(&child.clone().upcast());
}

/// A control with a styled string property, a styled number property and a
/// direct property.
#[repr(C)]
pub struct Class1 {
    base: Layoutable,
    direct: RefCell<String>,
}

ferro_class!(Class1: Layoutable);
ferro_impl_classes!(Class1: FerroObjectImpl, StyledElementImpl, VisualImpl, LayoutableImpl);

impl Class1 {
    ferro_property!(pub fn foo_property() -> StyledProperty<String> {
        FerroProperty::register::<Class1, _>("Foo", "foodefault".to_string())
    });

    ferro_property!(pub fn double_property() -> StyledProperty<f64> {
        FerroProperty::register::<Class1, _>("Double", 0.0)
    });

    ferro_property!(pub fn child_property() -> StyledProperty<Option<Ref<Class1>>> {
        FerroProperty::register::<Class1, _>("Child", None)
    });

    ferro_property!(pub fn direct_property() -> DirectProperty<Class1, String> {
        FerroProperty::register_direct::<Class1, _>(
            "Direct",
            |o| o.direct.borrow().clone(),
            Some(|o, v| { o.set_and_raise(Class1::direct_property(), &o.direct, v); }),
            String::new(),
        )
    });

    pub fn construct() -> Self {
        Self { base: Layoutable::construct(), direct: RefCell::new(String::new()) }
    }

    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }

    pub fn foo(&self) -> String {
        self.get_value(Self::foo_property())
    }

    pub fn set_foo(&self, value: &str) {
        self.set_value(Self::foo_property(), value.to_string())
    }

    pub fn double(&self) -> f64 {
        self.get_value(Self::double_property())
    }

    pub fn direct(&self) -> String {
        self.direct.borrow().clone()
    }
}

/// A control derived from [`Class1`].
#[repr(C)]
pub struct Class2 {
    base: Class1,
}

ferro_class!(Class2: Class1);
ferro_impl_classes!(Class2: FerroObjectImpl, StyledElementImpl, VisualImpl, LayoutableImpl);

impl Class2 {
    pub fn new() -> Ref<Self> {
        instantiate(Self { base: Class1::construct() })
    }
}

/// A control unrelated to [`Class1`], styled as itself.
#[repr(C)]
pub struct Class3 {
    base: Layoutable,
}

ferro_class!(Class3: Layoutable);
ferro_impl_classes!(Class3: FerroObjectImpl, StyledElementImpl, VisualImpl, LayoutableImpl);

impl Class3 {
    pub fn new() -> Ref<Self> {
        instantiate(Self { base: Layoutable::construct() })
    }
}

/// A control derived from [`Class1`] that is styled as a [`Class1`].
#[repr(C)]
pub struct StyledAsClass1 {
    base: Class1,
}

ferro_class!(StyledAsClass1: Class1);
ferro_impl_classes!(StyledAsClass1: FerroObjectImpl, VisualImpl, LayoutableImpl);

crate::ferro_overrides! { impl StyledElementImpl for StyledAsClass1 {
    fn style_key_override(_this: &Self) -> &'static TypeInfo {
        Class1::TYPE
    }
} }

impl StyledAsClass1 {
    pub fn new() -> Ref<Self> {
        instantiate(Self { base: Class1::construct() })
    }
}

/// A panel: provides the index of its logical children.
#[repr(C)]
pub struct TestPanel {
    base: Layoutable,
    provider: Rc<PanelIndexProvider>,
}

type ChildIndexHandlers = HandlerList<dyn Fn(&ChildIndexChangedEventArgs)>;

pub struct PanelIndexProvider {
    owner: RefCell<Option<WeakRef<TestPanel>>>,
    handlers: Rc<ChildIndexHandlers>,
}

impl IChildIndexProvider for PanelIndexProvider {
    fn get_child_index(&self, child: &StyledElement) -> i32 {
        let Some(owner) = self.owner.borrow().as_ref().and_then(WeakRef::upgrade) else { return -1 };
        let child = child.to_ref();
        match owner.logical_children().snapshot().iter().position(|c| *c == child) {
            Some(index) => index as i32,
            None => -1,
        }
    }

    fn try_get_total_count(&self) -> Option<i32> {
        let owner = self.owner.borrow().as_ref().and_then(WeakRef::upgrade)?;
        Some(owner.logical_children().count() as i32)
    }

    fn child_index_changed(&self, handler: Rc<dyn Fn(&ChildIndexChangedEventArgs)>) -> Rc<dyn IDisposable> {
        let token = self.handlers.add(handler);
        let handlers = Rc::downgrade(&self.handlers);
        Disposable::create(move || {
            if let Some(handlers) = handlers.upgrade() {
                handlers.remove(token);
            }
        })
    }
}

ferro_class!(TestPanel: Layoutable);
ferro_impl_classes!(TestPanel: VisualImpl, LayoutableImpl);

#[crate::ferro_override]
impl FerroObjectImpl for TestPanel {
    fn constructed(this: &Self) {
        Self::parent_constructed(this);
        *this.provider.owner.borrow_mut() = Some(this.to_ref().downgrade());
    }
}

crate::ferro_overrides! { impl StyledElementImpl for TestPanel {
    fn child_index_provider(this: &Self) -> Option<Rc<dyn IChildIndexProvider>> {
        Some(this.provider.clone())
    }
} }

impl TestPanel {
    pub fn new() -> Ref<Self> {
        instantiate(Self {
            base: Layoutable::construct(),
            provider: Rc::new(PanelIndexProvider { owner: RefCell::new(None), handlers: Rc::new(HandlerList::new()) }),
        })
    }

    /// Adds a child and notifies the listeners of the child index provider,
    /// as a panel does when its children change.
    pub fn add_child<T: ObjectType + Upcast<StyledElement> + Upcast<Visual>>(&self, child: &Ref<T>) {
        self.insert_child(self.logical_children().count(), child)
    }

    pub fn insert_child<T: ObjectType + Upcast<StyledElement> + Upcast<Visual>>(&self, index: usize, child: &Ref<T>) {
        self.logical_children().insert(index, child.clone().upcast());
        self.visual_children().insert(index, child.clone().upcast());
        self.raise(&ChildIndexChangedEventArgs::child_indexes_reset());
    }

    #[allow(dead_code)]
    pub fn remove_child<T: ObjectType + Upcast<StyledElement> + Upcast<Visual>>(&self, child: &Ref<T>) {
        self.logical_children().remove(&child.clone().upcast());
        self.visual_children().remove(&child.clone().upcast());
        self.raise(&ChildIndexChangedEventArgs::child_indexes_reset());
    }

    pub fn listener_count(&self) -> usize {
        self.provider.handlers.len()
    }

    /// Children came or went by the list of `of`: a panel tells who listens to the places of its children, as one with a handler of the list does.
    pub fn children_changed(of: &Ref<StyledElement>) {
        if let Some(panel) = of.cast::<TestPanel>() {
            panel.raise(&ChildIndexChangedEventArgs::child_indexes_reset());
        }
    }

    fn raise(&self, e: &ChildIndexChangedEventArgs) {
        for (_, handler) in self.provider.handlers.snapshot().iter() {
            handler(e);
        }
    }
}

pub use super::testing::try_attach;

/// Records the values a styled property takes on an object, starting with
/// its current value.
pub fn record_values<T: crate::StyledValue>(
    target: &FerroObject,
    property: &'static StyledProperty<T>,
) -> Rc<RefCell<Vec<T>>> {
    let values = Rc::new(RefCell::new(vec![target.get_value(property)]));
    let recorded = values.clone();
    let id = property.id();
    target.property_changed(move |e| {
        if e.property().id() == id {
            recorded.borrow_mut().push(e.get_new_value::<T>());
        }
    }).detach();
    values
}

/// Boxes a value for use as a setter or resource value.
pub fn boxed<T: PartialEq + 'static>(value: T) -> BoxedValue {
    Rc::new(value)
}

crate::ferro_thread_local! {
    /// The elements and properties somebody asked for the expression of.
    static ASKED: std::cell::RefCell<Vec<(*const StyledElement, u32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The expression that gives a property its value. The element has one for a setter that follows a resource from then on.
pub fn expression_of(element: &StyledElement, property: &'static FerroProperty) -> Option<Rc<dyn crate::data::BindingExpressionBase>> {
    ASKED.with(|asked| asked.borrow_mut().push((element, property.id())));
    crate::data::BindingOperations::get_binding_expression_base(element, property)
}

/// The expression of a resource, as the reference has it: from its start it follows the resources and the theme variant of its target.
struct ResourceExpression {
    this: std::rc::Weak<ResourceExpression>,
    base: crate::data::core::UntypedBindingExpressionBase,
    key: &'static str,
    looked_up_at: std::cell::Cell<i32>,
    follows: std::cell::Cell<Option<(WeakRef<StyledElement>, u64, u64)>>,
}

impl ResourceExpression {
    fn new(key: &'static str, priority: crate::data::BindingPriority) -> Rc<Self> {
        Rc::new_cyclic(|this: &std::rc::Weak<Self>| Self {
            this: this.clone(),
            base: crate::data::core::UntypedBindingExpressionBase::new(this.clone(), priority, None, false),
            key,
            looked_up_at: Default::default(),
            follows: Default::default(),
        })
    }

    fn publish(&self, element: &StyledElement) {
        self.looked_up_at.set(crate::controls::ResourcesChangedEventArgs::last_sequence_number());
        self.base.publish_value(crate::data::core::Publish::Value(look_up(self.key, element)), None, false);
    }
}

impl crate::data::core::UntypedBindingExpression for ResourceExpression {
    fn base(&self) -> &crate::data::core::UntypedBindingExpressionBase {
        &self.base
    }

    fn description(&self) -> String {
        format!("DynamicResource {}", self.key)
    }

    fn start_core(&self) {
        let Some(element) = self.base.try_get_target().and_then(|target| target.cast::<StyledElement>()) else { return };
        // Whoever asks for the expression of a setter gets one; the style looks the resource up without it.
        let was_asked = || {
            let id = crate::data::BindingExpressionBase::target_property(self).map(|property| property.id());
            ASKED.with(|asked| asked.borrow().iter().any(|(of, property)| std::ptr::eq(*of, &*element) && Some(*property) == id))
        };
        let may_start = !super::engine::is_enabled() || self.base.priority() == crate::data::BindingPriority::Template || was_asked();
        assert!(may_start, "a style looks the resource up without an expression");
        let (resources, theme) = (self.this.clone(), self.this.clone());
        let resources = element.add_resources_changed_handler(Rc::new(move |change| {
            let Some(this) = resources.upgrade().filter(|this| change.is_newer_than(this.looked_up_at.get())) else { return };
            this.base.try_get_target().and_then(|target| target.cast::<StyledElement>()).iter().for_each(|element| this.publish(element));
        }));
        let theme = element.add_actual_theme_variant_changed_handler(Rc::new(move || {
            let Some(this) = theme.upgrade().filter(|this| this.base.is_running()) else { return };
            this.base.try_get_target().and_then(|target| target.cast::<StyledElement>()).iter().for_each(|element| this.publish(element));
        }));
        self.follows.set(Some((element.downgrade(), resources, theme)));
        self.publish(&element);
    }

    fn stop_core(&self) {
        let Some((element, resources, theme)) = self.follows.take() else { return };
        if let Some(element) = element.upgrade() {
            element.remove_resources_changed_handler(resources);
            element.remove_actual_theme_variant_changed_handler(theme);
        }
    }
}

crate::impl_untyped_binding_expression!(ResourceExpression);

/// A binding that only looks a resource up, as `{DynamicResource key}` of a setter does.
pub struct ResourceBinding(pub &'static str);

impl crate::data::BindingBase for ResourceBinding {
    fn create_instance(
        &self,
        _target: &FerroObject,
        _target_property: Option<&'static FerroProperty>,
        _anchor: Option<&Ref<FerroObject>>,
    ) -> Rc<dyn crate::data::BindingExpressionBase> {
        ResourceExpression::new(self.0, crate::data::BindingPriority::LocalValue)
    }

    fn is_resource_reference(&self) -> bool {
        true
    }

    fn resolve_resource(
        &self,
        target: &StyledElement,
        _property: &'static FerroProperty,
        found: &mut crate::data::ResourceFound,
    ) -> Option<Option<BoxedValue>> {
        assert!(found.theme.is_none_or(|theme| Some(theme) == target.actual_theme_variant().as_ref()), "it has another theme variant by now");
        Some(look_up(self.0, target))
    }
}

/// What the resource is at the element, or that it is unset.
fn look_up(key: &'static str, element: &StyledElement) -> Option<BoxedValue> {
    let found = element.try_find_resource(&key.into(), element.actual_theme_variant().as_ref());
    found.unwrap_or_else(|| Some(FerroProperty::unset_value()))
}

/// A binding of a template that follows a resource, as `{DynamicResource key}` of a part does.
pub struct TemplateResource(pub &'static str);

impl crate::data::BindingBase for TemplateResource {
    fn create_instance(
        &self,
        _target: &FerroObject,
        _target_property: Option<&'static FerroProperty>,
        _anchor: Option<&Ref<FerroObject>>,
    ) -> Rc<dyn crate::data::BindingExpressionBase> {
        ResourceExpression::new(self.0, crate::data::BindingPriority::Template)
    }

    fn is_resource_reference(&self) -> bool {
        true
    }
}

use super::{
    DirectPropertySetterBindingInstance, DirectPropertySetterInstance, IStyleInstance, ISetterInstance,
    ISetterValue, ITemplate, PropertySetterTemplateInstance, SetterBase, SetterInstance, SetterInstanceKind,
    StyleInstance, TargetPropertyPath,
};
use crate::data::{BindingBase, BindingPriority};
use crate::property_store::{BoxedBindingEntry, IValueEntry, SetterBindingEntry, ValueFrame};
use crate::reactive::IObservable;
use crate::{AnyValue, BoxedValue, FerroProperty, StyledElement, StyledProperty, StyledValue};
use std::any::Any;
use std::cell::{Cell, OnceCell, RefCell};
use std::fmt;
use std::rc::Rc;

/// The value of a [`Setter`].
#[derive(Clone)]
pub enum SetterValue {
    /// A plain value, which must hold exactly the value type of the setter's
    /// property.
    Value(BoxedValue),
    /// A source of values: the setter binds the property to it on every
    /// control the style is applied to.
    ///
    /// This is the seam for binding descriptions: a binding class will
    /// create its per-control source where this variant uses the same
    /// observable for every control.
    Binding(Rc<dyn IObservable<BoxedValue>>),
    /// A binding description: the setter instantiates the binding on every
    /// control the style is applied to.
    BindingBase(Rc<dyn BindingBase>),
    /// A template: the setter sets the property to the object the template
    /// builds, building it lazily once per control.
    Template(Rc<dyn ITemplate>),
}

/// A setter for a [`Style`](super::Style).
///
/// A setter describes what will take place when the requirements for a style
/// are met: it sets a property to a value, binds it to a source of values or
/// sets it to the result of a template.
pub struct Setter {
    property: Cell<Option<&'static FerroProperty>>,
    value: RefCell<Held>,
    direct: OnceCell<Rc<DirectPropertySetterInstance>>,
    // WinUI's `Setter.Target` (an opt-in addition, DEVIATIONS.md, WinUI additions to upstream
    // controls): `None`, the default, is the upstream setter.
    target: RefCell<Option<Rc<TargetPropertyPath>>>,
    /// A style has looked at what kind of setter this is (`setters_version`).
    is_known: Cell<bool>,
}

/// The value of a setter as it holds it.
enum Held {
    Value(Option<SetterValue>),
    Resource(ResourceReference),
}

/// A reference to a resource by its key, and what makes the binding of it when somebody asks for the value.
#[derive(Clone, Copy)]
pub(crate) struct ResourceReference(&'static &'static str, fn(&'static str) -> Rc<dyn BindingBase>);

impl ResourceReference {
    pub fn binding(self) -> Rc<dyn BindingBase> {
        (self.1)(self.0)
    }
}

crate::ferro_thread_local! {
    /// Moves when a setter changes that a style has looked at, or a list of setters or animations that a rule was made of: what was made of it is looked at
    /// again.
    static VERSION: Cell<u32> = const { Cell::new(0) };
}

#[cold]
#[optimize(size)]
pub(crate) fn setters_changed() {
    VERSION.with(|version| version.set(version.get().wrapping_add(1)));
}

/// The version of the setters styles have looked at.
#[inline]
pub(in crate::styling) fn setters_version() -> u32 {
    VERSION.with(Cell::get)
}

/// Compares by identity (reference equality), as the reference type this
/// mirrors.
impl PartialEq for Setter {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Default for Setter {
    fn default() -> Self {
        Self {
            property: Cell::new(None),
            value: RefCell::new(Held::Value(None)),
            direct: OnceCell::new(),
            target: RefCell::new(None),
            is_known: Cell::new(false),
        }
    }
}

impl Setter {
    /// Creates a setter without a property or value.
    pub fn empty() -> Rc<Self> {
        Rc::new(Self::default())
    }

    /// Creates a setter that sets a styled property to a value.
    pub fn new<T: StyledValue>(property: &'static StyledProperty<T>, value: T) -> Rc<Self> {
        Self::with_value(property, SetterValue::Value(Rc::new(value)))
    }

    /// Creates a setter that sets a property to an untyped value, which must
    /// hold exactly the property's value type.
    pub fn new_untyped(property: &'static FerroProperty, value: BoxedValue) -> Rc<Self> {
        Self::with_value(property, SetterValue::Value(value))
    }

    /// Creates a setter that binds a property to a source of values.
    pub fn new_binding(property: &'static FerroProperty, source: Rc<dyn IObservable<BoxedValue>>) -> Rc<Self> {
        Self::with_value(property, SetterValue::Binding(source))
    }

    /// Creates a setter that binds a property with a binding (a compiled,
    /// string-path, template or multi binding).
    pub fn new_binding_base(property: &'static FerroProperty, binding: Rc<dyn BindingBase>) -> Rc<Self> {
        Self::with_value(property, SetterValue::BindingBase(binding))
    }

    /// Creates a setter that sets a property to the object built by a
    /// template.
    pub fn new_template(property: &'static FerroProperty, template: Rc<dyn ITemplate>) -> Rc<Self> {
        Self::with_value(property, SetterValue::Template(template))
    }

    /// Creates a setter for a property with the given kind of value.
    pub fn with_value(property: &'static FerroProperty, value: SetterValue) -> Rc<Self> {
        let setter = Self::default();
        setter.property.set(Some(property));
        *setter.value.borrow_mut() = Held::Value(Some(value));
        Rc::new(setter)
    }

    /// Creates a setter that binds a property to the resource `key`; `binding` makes the binding when it is needed.
    #[doc(hidden)]
    pub fn with_resource(property: &'static FerroProperty, key: &'static &'static str, binding: fn(&'static str) -> Rc<dyn BindingBase>) -> Rc<Self> {
        let setter = Self::default();
        setter.property.set(Some(property));
        *setter.value.borrow_mut() = Held::Resource(ResourceReference(key, binding));
        Rc::new(setter)
    }

    /// The property to set.
    pub fn property(&self) -> Option<&'static FerroProperty> {
        self.property.get()
    }

    pub fn set_property(&self, value: Option<&'static FerroProperty>) {
        self.property.set(value);
        self.changed();
    }

    fn changed(&self) {
        if self.is_known.replace(false) {
            setters_changed();
        }
    }

    /// The target of the setter in a visual state (WinUI's `Setter.Target`): the object whose
    /// [`property`](Self::property) the setter sets. `None` (the default) for the setters of
    /// styles, which set the property of the element the style applies to.
    ///
    /// An addition (docs/porting/winui-calculator-gaps.md, section 5.2). A style with a setter
    /// that has a target is an error, as `Setter.Property` in a visual state is in WinUI.
    pub fn target(&self) -> Option<Rc<TargetPropertyPath>> {
        self.target.borrow().clone()
    }

    pub fn set_target(&self, value: Option<Rc<TargetPropertyPath>>) {
        *self.target.borrow_mut() = value;
        self.changed();
    }

    /// The property value.
    #[inline]
    pub fn value(&self) -> Option<SetterValue> {
        if let Held::Value(value) = &*self.value.borrow() {
            return value.clone();
        }
        self.make_binding()
    }

    /// The value lent to `read`, where it is a source of values or a template: what an element can make its entry of without running anything.
    #[inline]
    pub(crate) fn with_source<R>(&self, read: impl FnOnce(&SetterValue) -> R) -> Option<R> {
        match &*self.value.borrow() {
            Held::Value(Some(value @ (SetterValue::Binding(_) | SetterValue::Template(_)))) => Some(read(value)),
            _ => None,
        }
    }

    /// The binding of the resource the setter refers to, which is its value from now on.
    #[cold]
    #[optimize(size)]
    fn make_binding(&self) -> Option<SetterValue> {
        let resource = match &*self.value.borrow() {
            Held::Value(value) => return value.clone(),
            Held::Resource(resource) => *resource,
        };
        let value = Some(SetterValue::BindingBase(resource.binding()));
        *self.value.borrow_mut() = Held::Value(value.clone());
        value
    }

    /// Whether the value is one for all elements: none, or a plain one.
    pub(super) fn is_plain(&self) -> bool {
        matches!(&*self.value.borrow(), Held::Value(None | Some(SetterValue::Value(_))))
    }

    /// The reference to a resource that the value is: its binding, or how to make it where nobody asked for that yet.
    pub(super) fn resource(&self) -> Option<Result<Rc<dyn BindingBase>, ResourceReference>> {
        match &*self.value.borrow() {
            Held::Value(Some(SetterValue::BindingBase(binding))) if binding.is_resource_reference() => Some(Ok(binding.clone())),
            Held::Value(_) => None,
            Held::Resource(resource) => Some(Err(*resource)),
        }
    }

    pub fn set_value(&self, value: Option<SetterValue>) {
        *self.value.borrow_mut() = Held::Value(value);
        self.changed();
    }

    /// Sets a plain value that wants to be notified that it has become a
    /// setter value. `boxed` is the value as it will be set on the property.
    pub fn set_setter_value(&self, value: &dyn ISetterValue, boxed: BoxedValue) {
        value.initialize(self);
        *self.value.borrow_mut() = Held::Value(Some(SetterValue::Value(boxed)));
        self.changed();
    }

    fn ensure_property(&self) -> &'static FerroProperty {
        match self.property.get() {
            Some(property) => property,
            None => panic!("Setter.Property must be set."),
        }
    }

    fn plain_value(&self) -> Option<BoxedValue> {
        match &*self.value.borrow() {
            Held::Value(Some(SetterValue::Value(value))) => Some(value.clone()),
            // A setter without a value sets null, where the property takes it.
            Held::Value(None) => self.property.get().and_then(Self::null_value),
            _ => None,
        }
    }

    /// The null of the value type of `property` (`None` of an optional
    /// type), if the type has one: what a setter whose value is null sets.
    fn null_value(property: &'static FerroProperty) -> Option<BoxedValue> {
        crate::data::core::ValueTypes::null_value(crate::type_names::value_type_of(property))
    }

    fn set_binding(
        &self,
        property: &'static FerroProperty,
        instance: &Rc<StyleInstance>,
        target: &StyledElement,
        source: Rc<dyn IObservable<BoxedValue>>,
    ) -> SetterInstance {
        if !property.is_direct() {
            let frame: Rc<dyn ValueFrame> = instance.clone();
            let entry = BoxedBindingEntry::new(target, Rc::downgrade(&frame), property, source);
            SetterInstance { kind: SetterInstanceKind::Entry(entry), is_setter: false }
        } else {
            target.bind_property_untyped(property, source, BindingPriority::LocalValue);
            SetterInstance {
                kind: SetterInstanceKind::Other(Rc::new(DirectPropertySetterBindingInstance)),
                is_setter: false,
            }
        }
    }

    fn set_binding_base(
        &self,
        property: &'static FerroProperty,
        instance: &Rc<StyleInstance>,
        target: &StyledElement,
        binding: Rc<dyn BindingBase>,
    ) -> SetterInstance {
        if !property.is_direct() {
            // The entry of the style instance's frame instances the binding
            // when its value is first asked for: the expression is created
            // and started when the frame's values are evaluated, stopped when
            // the style is deactivated or detached, and never created for a
            // value that is not evaluated.
            let owner: &crate::FerroObject = target;
            let frame: &dyn ValueFrame = &**instance;
            let entry: Rc<dyn IValueEntry> = SetterBindingEntry::new(owner, property, binding, frame.base().priority());
            SetterInstance { kind: SetterInstanceKind::Entry(entry), is_setter: false }
        } else {
            target.bind_binding(property, &*binding);
            SetterInstance {
                kind: SetterInstanceKind::Other(Rc::new(DirectPropertySetterBindingInstance)),
                is_setter: false,
            }
        }
    }

    /// What a setter that is refused does: nothing.
    #[cfg(feature = "language-binding")]
    fn nothing() -> SetterInstance {
        SetterInstance { kind: SetterInstanceKind::Other(Rc::new(DirectPropertySetterInstance)), is_setter: false }
    }

    fn set_direct_value(&self, property: &'static FerroProperty, target: &StyledElement, value: &BoxedValue) -> SetterInstance {
        let value: &dyn AnyValue = &**value;
        target.set_value_untyped(property, value.as_any(), BindingPriority::LocalValue);
        let direct: Rc<dyn ISetterInstance> =
            self.direct.get_or_init(|| Rc::new(DirectPropertySetterInstance)).clone();
        // The value is set on the control itself, so the style instance
        // cannot be shared: every control needs its own attach.
        SetterInstance { kind: SetterInstanceKind::Other(direct), is_setter: false }
    }
}

impl ISetterInstance for Setter {}

impl SetterBase for Setter {
    fn as_any(&self) -> Option<&dyn Any> {
        Some(self)
    }

    fn as_shared_setter(self: Rc<Self>) -> Option<Rc<Setter>> {
        Some(self)
    }

    fn shared_entry(self: Rc<Self>) -> Option<Rc<dyn IValueEntry>> {
        self.is_known.set(true);
        let property = self.property.get()?;
        if property.is_direct() || self.target.borrow().is_some() || crate::ClassBindingManager::is_classes_binding_property(property).is_some() {
            return None;
        }
        let is_plain = match &*self.value.borrow() {
            Held::Value(Some(SetterValue::Value(value))) => {
                let value: &dyn AnyValue = &**value;
                property.is_valid_value(value.as_any())
            }
            Held::Value(None) => Self::null_value(property).is_some(),
            _ => false,
        };
        is_plain.then(|| self as Rc<dyn IValueEntry>)
    }

    fn instance(self: Rc<Self>, instance: &Rc<StyleInstance>, target: &StyledElement) -> SetterInstance {
        let Some(property) = self.property.get() else {
            crate::refuse!(State, return Self::nothing(), "Setter.Property must be set.");
        };

        if self.target.borrow().is_some() {
            crate::refuse!(
                State,
                return Self::nothing(),
                "Setter.Target is only valid in a visual state, not in '{}'.",
                instance.source_display()
            );
        }

        if property.is_direct() && instance.has_activator() {
            crate::refuse!(
                State,
                return Self::nothing(),
                "Cannot set direct property '{}' in '{}' because the style has an activator.",
                property,
                instance.source_display()
            );
        }

        if instance.has_activator() {
            if let Some(class_property_name) = crate::ClassBindingManager::is_classes_binding_property(property) {
                crate::refuse!(
                    State,
                    return Self::nothing(),
                    "Cannot set Class Binding property '(Classes.{})' in '{}' because the style has an activator.",
                    class_property_name,
                    instance.source_display()
                );
            }
        }

        match self.value() {
            Some(SetterValue::Binding(source)) => self.set_binding(property, instance, target, source),
            Some(SetterValue::BindingBase(binding)) => self.set_binding_base(property, instance, target, binding),
            Some(SetterValue::Template(template)) => SetterInstance {
                kind: SetterInstanceKind::Entry(Rc::new(PropertySetterTemplateInstance::new(property, template, target))),
                is_setter: false,
            },
            Some(SetterValue::Value(value)) => {
                let inner: &dyn AnyValue = &*value;
                if !property.is_valid_value(inner.as_any()) {
                    crate::refuse!(State, return Self::nothing(), "Setter value '{:?}' is not a valid value for property '{}'.", inner, property);
                }
                if property.is_direct() {
                    self.set_direct_value(property, target, &value)
                } else {
                    SetterInstance { kind: SetterInstanceKind::Entry(self), is_setter: true }
                }
            }
            // Null is a value of a property whose type admits it (a reference or
            // nullable type in the managed original); of a value type it is not.
            None => match Self::null_value(property) {
                Some(null) if property.is_direct() => self.set_direct_value(property, target, &null),
                Some(_) => SetterInstance { kind: SetterInstanceKind::Entry(self), is_setter: true },
                None => crate::refuse!(State, Self::nothing(), "Setter value '(null)' is not a valid value for property '{}'.", property),
            },
        }
    }
}

impl IValueEntry for Setter {
    fn property(&self) -> &'static FerroProperty {
        self.ensure_property()
    }

    fn has_value(&self) -> bool {
        true
    }

    fn try_get_value(&self, out: &mut dyn Any) -> bool {
        match self.plain_value() {
            Some(value) => {
                let value: &dyn AnyValue = &*value;
                self.ensure_property().routes().route_copy_value(value.as_any(), out)
            }
            None => false,
        }
    }

    fn get_value_boxed(&self) -> Option<BoxedValue> {
        self.plain_value()
    }

    fn unsubscribe(&self) {}
}

impl fmt::Display for Setter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let property = self.property.get().map(|p| p.name().to_string()).unwrap_or_default();
        match self.value() {
            Some(SetterValue::Value(value)) => write!(f, "Setter: {property} = {:?}", &*value),
            Some(SetterValue::Binding(_)) | Some(SetterValue::BindingBase(_)) => {
                write!(f, "Setter: {property} = (binding)")
            }
            Some(SetterValue::Template(_)) => write!(f, "Setter: {property} = (template)"),
            None => write!(f, "Setter: {property} = "),
        }
    }
}

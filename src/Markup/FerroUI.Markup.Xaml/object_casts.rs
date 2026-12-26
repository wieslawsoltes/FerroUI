//! Type tests on untyped objects: the `is`/`as` casts the managed original
//! performs on the objects of a parent stack, on provide-value targets and
//! on root objects.
//!
//! Not a port of an upstream file. An untyped object ([`BoxedValue`]) holds
//! exactly one Rust type, so "is this parent an `IResourceNode`" needs to
//! know how each kind of object exposes the contract: classes of the object
//! model through their handle conversions, the shared plain types of this
//! crate directly.

use crate::styling::{MergeResourceInclude, ResourceInclude, StyleInclude};
use ferroui_base::controls::{
    resource_preview, IResourceHost, IResourceNode, IResourceProvider, IThemeVariantProvider, ResourceDictionary, ResourceHostRef,
    ResourceKey, ResourceProvider, ResourceValue,
};
use ferroui_base::data::core::{IPropertyInfo, ValueType, ValueTypes, WeakValue};
use ferroui_base::reactive::IDisposable;
use ferroui_base::styling::{IStyle, Setter, StyleBase, Styles, ThemeVariant};
use ferroui_base::{
    AnyValue, BoxedValue, FerroObject, FerroProperty, ObjectType, Ref, StyledElement, TypeInfo,
};
use ferroui_controls::Application;
use std::any::{Any, TypeId};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

/// A type an untyped object can be tested for and viewed as: the `T` of the
/// managed `obj as T`.
///
/// Implemented for the handles of classes (`Ref<T>`, which also accepts
/// handles of derived classes), for shared plain types (`Rc<T>`) and for
/// the contracts the markup runtime looks for.
pub trait FromXamlObject: Sized {
    /// The object as a `Self`, if it is one.
    fn from_xaml_object(value: &BoxedValue) -> Option<Self>;
}

impl<T: ObjectType> FromXamlObject for Ref<T> {
    fn from_xaml_object(value: &BoxedValue) -> Option<Self> {
        as_object(value)?.cast::<T>()
    }
}

impl<T: 'static> FromXamlObject for Rc<T> {
    fn from_xaml_object(value: &BoxedValue) -> Option<Self> {
        rc_of::<T>(value)
    }
}

/// The class instance an untyped value holds, if it holds one.
pub(crate) fn as_object(value: &BoxedValue) -> Option<Ref<FerroObject>> {
    let any: &dyn AnyValue = &**value;
    ValueTypes::as_object(any)
}

/// The shared plain object an untyped value holds: the object itself (the
/// canonical untyped form), its handle or its nullable handle.
pub(crate) fn rc_of<T: 'static>(value: &BoxedValue) -> Option<Rc<T>> {
    if let Some(handle) = value.downcast_ref::<Rc<T>>() {
        return Some(handle.clone());
    }
    if let Some(handle) = value.downcast_ref::<Option<Rc<T>>>() {
        return handle.clone();
    }
    if !value.is::<T>() {
        return None;
    }
    let any: Rc<dyn Any> = value.clone();
    any.downcast::<T>().ok()
}

/// The resource include an untyped value holds: an include, or the include
/// a merging include is.
fn resource_include_of(value: &BoxedValue) -> Option<Rc<ResourceInclude>> {
    rc_of::<ResourceInclude>(value).or_else(|| rc_of::<MergeResourceInclude>(value).map(|merge| merge.base().clone()))
}

/// A resource node found among untyped objects.
///
/// Elements are kept as they are, so that walking a parent stack does not
/// allocate an adapter for each of them.
#[derive(Clone)]
pub enum XamlResourceNode {
    Element(Ref<StyledElement>),
    Node(Rc<dyn IResourceNode>),
}

impl XamlResourceNode {
    /// `IResourceNode.HasResources`.
    pub fn has_resources(&self) -> bool {
        match self {
            XamlResourceNode::Element(element) => IResourceNode::has_resources(&**element),
            XamlResourceNode::Node(node) => node.has_resources(),
        }
    }

    /// `IResourceNode.TryGetResource`.
    pub fn try_get_resource(&self, key: &ResourceKey, theme: Option<&ThemeVariant>) -> Option<ResourceValue> {
        match self {
            XamlResourceNode::Element(element) => resource_preview::lookup(&**element, key, theme),
            XamlResourceNode::Node(node) => resource_preview::lookup(&**node, key, theme),
        }
    }
}

/// What an object around a place of markup is for the look-up of resources.
///
/// A class test walks up the classes of the object, so who keeps an object of a build keeps its kind with it, once somebody
/// asked: a look-up passes over the elements of a template that have no resources by it alone.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum NodeKind {
    /// Resources are not looked up in it.
    NoNode,
    Element,
    Application,
    Dictionary,
    /// Another resource provider.
    Provider,
    Style,
    Styles,
    /// A resource include: no instance of a class, as what follows.
    Include,
    /// A style include or a resource host.
    Plain,
}

impl NodeKind {
    #[inline(never)]
    pub fn of(object: &FerroObject) -> Self {
        if object.is::<StyledElement>() {
            NodeKind::Element
        } else if object.is::<ResourceProvider>() {
            if object.is::<ResourceDictionary>() { NodeKind::Dictionary } else { NodeKind::Provider }
        } else if object.is::<StyleBase>() {
            NodeKind::Style
        } else if object.is::<Styles>() {
            NodeKind::Styles
        } else if object.is::<Application>() {
            NodeKind::Application
        } else {
            NodeKind::NoNode
        }
    }
}

/// What a walk over the objects around a place looks for. The others are passed over, without a handle of them.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Look {
    /// The resource nodes.
    Nodes,
    /// Those that give the resources declared in them a theme variant.
    Variants,
    /// Those that a resource can be found in: not an element that has got neither a dictionary nor styles. An element whose
    /// styles have a dictionary that only merges others says that it has no resources, and finds them.
    Resources,
}

impl Look {
    /// Whether it is for an entry of this `kind`, which is the `object` or a value.
    pub fn takes(self, kind: NodeKind, object: Option<&Ref<FerroObject>>) -> bool {
        match (self, kind, object) {
            (_, NodeKind::NoNode, _) => false,
            (Look::Variants, kind, _) => matches!(kind, NodeKind::Dictionary | NodeKind::Include),
            (Look::Resources, NodeKind::Element, Some(object)) => {
                object.downcast_ref::<StyledElement>().is_some_and(|element| element.may_have_resources()) || resource_preview::is_active()
            }
            _ => true,
        }
    }
}

/// Something around a place of markup. No box and no handle is made for it.
pub(crate) enum Around {
    /// An instance of a class, its kind if that is known, and the type of the box it is in, if it is in one.
    Object(Ref<FerroObject>, Option<NodeKind>, Option<TypeId>),
    /// A value that is no instance of a class.
    Plain(BoxedValue),
    /// No object: what the dictionaries further out gave as the theme variant when the content that is built was declared
    /// ([`content_on_demand`](crate::xaml_il::runtime::compiled::content_on_demand)).
    DeclaredVariant(Option<ThemeVariant>),
}

impl Around {
    #[inline(never)]
    pub fn of(value: BoxedValue) -> Self {
        match as_object(&value) {
            Some(object) => Around::Object(object, None, Some((*value).as_any().type_id())),
            None => Around::Plain(value),
        }
    }

    /// The instance of a class it is.
    pub fn object(&self) -> Option<&Ref<FerroObject>> {
        match self {
            Around::Object(object, ..) => Some(object),
            _ => None,
        }
    }

    pub fn kind(&self) -> NodeKind {
        match self {
            Around::Object(object, kind, _) => kind.unwrap_or_else(|| NodeKind::of(object)),
            Around::Plain(value) if resource_include_of(value).is_some() => NodeKind::Include,
            Around::Plain(value) if rc_of::<StyleInclude>(value).is_some() || value.is::<ResourceHostRef>() => NodeKind::Plain,
            _ => NodeKind::NoNode,
        }
    }

    /// The handle that others get of it, if it is a resource node.
    fn node(&self) -> Option<XamlResourceNode> {
        let object = match self {
            Around::Object(object, ..) => object,
            Around::Plain(value) => {
                if let Some(include) = resource_include_of(value) {
                    return Some(XamlResourceNode::Node(include));
                }
                if let Some(include) = rc_of::<StyleInclude>(value) {
                    return Some(XamlResourceNode::Node(include));
                }
                return Some(match value.downcast_ref::<ResourceHostRef>()? {
                    ResourceHostRef::Element(element) => XamlResourceNode::Element(element.clone()),
                    ResourceHostRef::Other(host) => XamlResourceNode::Node(host.clone()),
                });
            }
            Around::DeclaredVariant(_) => return None,
        };
        Some(match self.kind() {
            NodeKind::Element => XamlResourceNode::Element(object.cast()?),
            NodeKind::Application => XamlResourceNode::Node(object.cast::<Application>()?.as_resource_host()),
            NodeKind::Dictionary | NodeKind::Provider => {
                let provider: Rc<dyn IResourceProvider> = object.cast::<ResourceProvider>()?.into();
                XamlResourceNode::Node(provider)
            }
            NodeKind::Style | NodeKind::Styles => XamlResourceNode::Node(style_of_object(object)?),
            NodeKind::NoNode | NodeKind::Include | NodeKind::Plain => return None,
        })
    }

    /// The resource `key`, if it is a resource node that has it.
    pub fn try_get_resource(&self, key: &ResourceKey, theme: Option<&ThemeVariant>) -> Option<ResourceValue> {
        match self.object() {
            // The candidate of a document that is loaded again is known by the handle.
            Some(object) if !resource_preview::is_active() => match self.kind() {
                NodeKind::Element => object.downcast_ref::<StyledElement>()?.try_get_resource(key, theme),
                NodeKind::Application => object.downcast_ref::<Application>()?.try_get_resource(key, theme),
                NodeKind::Dictionary | NodeKind::Provider => object.downcast_ref::<ResourceProvider>()?.try_get_resource(key, theme),
                NodeKind::Style => object.downcast_ref::<StyleBase>()?.try_get_resource(key, theme),
                NodeKind::Styles => object.downcast_ref::<Styles>()?.try_get_resource(key, theme),
                NodeKind::NoNode | NodeKind::Include | NodeKind::Plain => None,
            },
            _ => self.node()?.try_get_resource(key, theme),
        }
    }

    /// It as deferred content captures it, if it is a resource node.
    pub fn captured(&self) -> Option<WeakValue> {
        if self.kind() == NodeKind::NoNode {
            return None;
        }
        match self {
            // An object that is in no box is captured as in the one of its class.
            Around::Object(object, _, of_box) => {
                let handle = of_box.or_else(|| object.get_type().handle()).unwrap_or_else(TypeId::of::<Ref<FerroObject>>);
                Some(WeakValue::Object(object.downgrade(), handle))
            }
            Around::Plain(value) => Some(WeakValue::new(value)),
            Around::DeclaredVariant(_) => None,
        }
    }

    /// `(obj as IThemeVariantHost)?.ActualThemeVariant`.
    pub fn actual_theme_variant(&self) -> Option<ThemeVariant> {
        let object = self.object()?;
        match object.downcast_ref::<StyledElement>() {
            Some(element) => element.actual_theme_variant(),
            None => object.downcast_ref::<Application>()?.actual_theme_variant(),
        }
    }

    /// The theme variant that it gives the resources declared in it: the key of a dictionary.
    pub fn dictionary_variant(&self) -> Option<ThemeVariant> {
        match self {
            Around::Object(object, ..) => object.downcast_ref::<ResourceDictionary>()?.key(),
            Around::Plain(value) => resource_include_of(value)?.key(),
            Around::DeclaredVariant(_) => None,
        }
    }

    /// `obj as IThemeVariantProvider`.
    pub fn theme_variant_provider(&self) -> Option<Rc<dyn IThemeVariantProvider>> {
        match self {
            Around::Object(object, ..) => object.cast::<ResourceDictionary>().map(Into::into),
            Around::Plain(value) => {
                let include: Rc<dyn IThemeVariantProvider> = resource_include_of(value)?;
                Some(include)
            }
            Around::DeclaredVariant(_) => None,
        }
    }

    /// `obj as IResourceProvider`.
    pub fn resource_provider(&self) -> Option<Rc<dyn IResourceProvider>> {
        if let Some(object) = self.object() {
            if let Some(provider) = object.cast::<ResourceProvider>() {
                return Some(provider.into());
            }
            let style = style_of_object(object)?;
            style.as_resource_provider()?;
            return Some(Rc::new(StyleResourceProvider(style)));
        }
        let Around::Plain(value) = self else { return None };
        if let Some(include) = resource_include_of(value) {
            return Some(include);
        }
        let include: Rc<dyn IResourceProvider> = rc_of::<StyleInclude>(value)?;
        Some(include)
    }

    /// `obj as IResourceHost`.
    pub fn resource_host(&self) -> Option<ResourceHostRef> {
        if let Some(object) = self.object() {
            if let Some(element) = object.cast::<StyledElement>() {
                return Some(ResourceHostRef::Element(element));
            }
            let application = object.cast::<Application>()?;
            let host: Rc<dyn IResourceHost> = application.as_resource_host();
            return Some(ResourceHostRef::Other(host));
        }
        let Around::Plain(value) = self else { return None };
        value.downcast_ref::<ResourceHostRef>().cloned()
    }

    /// The property it sets, if it is a setter.
    pub fn setter_property(&self) -> Option<&'static FerroProperty> {
        let Around::Plain(value) = self else { return None };
        rc_of::<Setter>(value)?.property()
    }
}

fn style_of_object(object: &Ref<FerroObject>) -> Option<Rc<dyn IStyle>> {
    if let Some(style) = object.cast::<StyleBase>() {
        return Some(style.into());
    }
    object.cast::<Styles>().map(Into::into)
}

impl FromXamlObject for XamlResourceNode {
    fn from_xaml_object(value: &BoxedValue) -> Option<Self> {
        Around::of(value.clone()).node()
    }
}

impl FromXamlObject for Rc<dyn IResourceNode> {
    fn from_xaml_object(value: &BoxedValue) -> Option<Self> {
        match XamlResourceNode::from_xaml_object(value)? {
            XamlResourceNode::Element(element) => Some(Rc::new(ElementResourceNode(element))),
            XamlResourceNode::Node(node) => Some(node),
        }
    }
}

/// The resource node contract of an element, as a shared handle.
struct ElementResourceNode(Ref<StyledElement>);

impl IResourceNode for ElementResourceNode {
    fn has_resources(&self) -> bool {
        IResourceNode::has_resources(&*self.0)
    }

    fn try_get_resource(&self, key: &ResourceKey, theme: Option<&ThemeVariant>) -> Option<ResourceValue> {
        IResourceNode::try_get_resource(&*self.0, key, theme)
    }
}

impl FromXamlObject for ResourceHostRef {
    fn from_xaml_object(value: &BoxedValue) -> Option<Self> {
        Around::of(value.clone()).resource_host()
    }
}

impl FromXamlObject for Rc<dyn IStyle> {
    fn from_xaml_object(value: &BoxedValue) -> Option<Self> {
        if let Some(object) = as_object(value) {
            return style_of_object(&object);
        }
        let include: Rc<dyn IStyle> = rc_of::<StyleInclude>(value)?;
        Some(include)
    }
}

impl FromXamlObject for Rc<dyn IResourceProvider> {
    fn from_xaml_object(value: &BoxedValue) -> Option<Self> {
        Around::of(value.clone()).resource_provider()
    }
}

impl FromXamlObject for Rc<dyn IThemeVariantProvider> {
    fn from_xaml_object(value: &BoxedValue) -> Option<Self> {
        Around::of(value.clone()).theme_variant_provider()
    }
}

/// The resource provider contract of a style object, as a shared handle.
/// (Style handles expose the contract by reference only.)
struct StyleResourceProvider(Rc<dyn IStyle>);

impl StyleResourceProvider {
    fn provider(&self) -> &dyn IResourceProvider {
        self.0.as_resource_provider().expect("checked when the adapter was created")
    }
}

impl IResourceNode for StyleResourceProvider {
    fn has_resources(&self) -> bool {
        self.0.has_resources()
    }

    fn try_get_resource(&self, key: &ResourceKey, theme: Option<&ThemeVariant>) -> Option<ResourceValue> {
        self.0.try_get_resource(key, theme)
    }
}

impl IResourceProvider for StyleResourceProvider {
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }

    fn owner(&self) -> Option<ResourceHostRef> {
        self.provider().owner()
    }

    fn owner_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.provider().owner_changed(handler)
    }

    fn add_owner(&self, owner: &ResourceHostRef) {
        self.provider().add_owner(owner)
    }

    fn remove_owner(&self, owner: &ResourceHostRef) {
        self.provider().remove_owner(owner)
    }

    fn as_object(&self) -> Option<&FerroObject> {
        self.provider().as_object()
    }
}

/// Boxes an object as the handle of its own class (`Ref<Button>` for a
/// button), the canonical untyped form of a class instance.
pub(crate) fn box_object(object: Ref<FerroObject>) -> BoxedValue {
    let class = object.get_type();
    let root: BoxedValue = Rc::new(object);
    match class.handle() {
        Some(handle) => match ValueTypes::try_convert(Some(&root), ValueType::new(handle, class.name())) {
            Some(Some(typed)) => typed,
            _ => root,
        },
        None => root,
    }
}

/// Whether the object provides a data context: an element or the
/// application object (the implementers of the data context provider
/// contract of the managed original).
pub(crate) fn is_data_context_provider(object: &Ref<FerroObject>) -> bool {
    object.is::<StyledElement>() || object.is::<Application>()
}

/// A resource key that is an arbitrary untyped value: equal to another one
/// if the values are equal.
struct ObjectKey(BoxedValue);

impl PartialEq for ObjectKey {
    fn eq(&self, other: &Self) -> bool {
        ValueTypes::identity_equals(Some(&self.0), Some(&other.0))
    }
}

impl Eq for ObjectKey {}

impl Hash for ObjectKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // Equal values hold the same type.
        self.0.value_type_id().hash(state)
    }
}

/// The resource key an untyped value stands for: text, a type, a key or any
/// other value.
pub fn resource_key_of(value: &BoxedValue) -> ResourceKey {
    if let Some(key) = value.downcast_ref::<ResourceKey>() {
        return key.clone();
    }
    if let Some(text) = value.downcast_ref::<String>() {
        return ResourceKey::from(text.as_str());
    }
    if let Some(text) = value.downcast_ref::<&'static str>() {
        return ResourceKey::from(*text);
    }
    if let Some(type_) = value.downcast_ref::<&'static TypeInfo>() {
        return ResourceKey::Type(type_);
    }
    if let Some(type_) = value.downcast_ref::<ValueType>() {
        // A type given by its handle: classes are keyed by their class.
        if let Some((class, _)) = TypeInfo::find_by_handle(type_.id()) {
            return ResourceKey::Type(class);
        }
    }
    ResourceKey::object(ObjectKey(value.clone()))
}

/// The target property of a provide-value target, as the markup runtime
/// distinguishes it.
pub(crate) enum TargetProperty {
    /// A registered property.
    Ferro(&'static FerroProperty),
    /// A plain property.
    Info(Rc<dyn IPropertyInfo>),
}

impl TargetProperty {
    /// `TargetProperty switch { FerroProperty .., IPropertyInfo .. }`.
    pub(crate) fn of(value: Option<&BoxedValue>) -> Option<TargetProperty> {
        let value = value?;
        if let Some(property) = value.downcast_ref::<&'static FerroProperty>() {
            return Some(TargetProperty::Ferro(property));
        }
        let info = value.downcast_ref::<Rc<dyn IPropertyInfo>>()?;
        match info.as_ferro_property() {
            Some(property) => Some(TargetProperty::Ferro(property)),
            None => Some(TargetProperty::Info(info.clone())),
        }
    }

    pub(crate) fn property_type(&self) -> ValueType {
        match self {
            TargetProperty::Ferro(property) => ferroui_base::type_names::value_type_of(property),
            TargetProperty::Info(info) => info.property_type(),
        }
    }

    /// The property as a provide-value target has it.
    pub(crate) fn into_value(self) -> BoxedValue {
        match self {
            TargetProperty::Ferro(property) => Rc::new(property),
            TargetProperty::Info(info) => Rc::new(info),
        }
    }

    /// The property through the plain property contract.
    pub(crate) fn into_property_info(self) -> Rc<dyn IPropertyInfo> {
        match self {
            TargetProperty::Ferro(property) => property.as_property_info(),
            TargetProperty::Info(info) => info,
        }
    }
}

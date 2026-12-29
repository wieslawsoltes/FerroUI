//! Port of `Data/DynamicResourceExpression.cs`.

use crate::converters::ColorToBrushConverter;
use ferroui_base::controls::{IResourceProvider, ResourceHostRef, ResourceKey, ResourcesChangedEventArgs, WeakResourceHost};
use ferroui_base::data::core::{Publish, UntypedBindingExpression, UntypedBindingExpressionBase, ValueType, ValueTypes};
use ferroui_base::data::BindingPriority;
use ferroui_base::logging::LogEventLevel;
use ferroui_base::media::IBrush;
use ferroui_base::reactive::Subscription;
use ferroui_base::styling::ThemeVariant;
use ferroui_base::{BoxedValue, DoNothingType, FerroProperty, Ref, StyledElement, UnsetValueType, WeakRef};
use ferroui_controls::Application;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// What a dynamic resource is looked up from when its target does not host
/// resources itself: the nearest element, resource provider or resource
/// host above the place the resource is used.
#[derive(Clone)]
pub(crate) enum DynamicResourceAnchor {
    Element(Ref<StyledElement>),
    Provider(Rc<dyn IResourceProvider>),
    Host(ResourceHostRef),
}

/// The anchor as the expression keeps it, and as the extension the
/// expression is created from keeps it. The managed original holds the
/// element and the host themselves, which the collector makes harmless; here
/// an element owns the expressions of its values, and an expression that held
/// the element (or an element above it) would keep both alive, so they are
/// held weakly. The extension is the value of a setter of a style declared
/// under the element it is anchored to (`<TextBox.Styles>` in a template),
/// which the element owns the same way. A resource provider is no element
/// and stays held.
#[derive(Clone)]
pub(crate) enum HeldAnchor {
    Element(WeakRef<StyledElement>),
    Provider(Rc<dyn IResourceProvider>),
    Host(WeakResourceHost),
}

impl From<DynamicResourceAnchor> for HeldAnchor {
    fn from(anchor: DynamicResourceAnchor) -> Self {
        match anchor {
            DynamicResourceAnchor::Element(element) => HeldAnchor::Element(element.downgrade()),
            DynamicResourceAnchor::Provider(provider) => HeldAnchor::Provider(provider),
            DynamicResourceAnchor::Host(host) => HeldAnchor::Host(host.downgrade()),
        }
    }
}

/// The binding expression of a dynamic resource: publishes the resource and
/// follows the resources and the theme variant of its host.
/// Makes a resource a value of a property.
pub type ResourceAdapter = Rc<dyn Fn(&'static FerroProperty, Option<BoxedValue>) -> Option<BoxedValue>>;

pub(crate) struct DynamicResourceExpression {
    this: Weak<DynamicResourceExpression>,
    base: UntypedBindingExpressionBase,
    adapter: Option<ResourceAdapter>,
    resource_key: ResourceKey,
    anchor: Option<HeldAnchor>,
    #[cfg(all(feature = "hot-reload", debug_assertions))]
    reload_anchor: RefCell<Option<Option<HeldAnchor>>>,
    /// Held weakly, as the anchor is: the host is most often the element
    /// that owns this expression.
    host: RefCell<Option<WeakResourceHost>>,
    provider: RefCell<Option<Rc<dyn IResourceProvider>>>,
    override_theme_variant: Cell<bool>,
    target_type_is_brush: Cell<bool>,
    /// True when the last lookup resolved a theme-invariant entry with no closer ancestor holding
    /// theme dictionaries; pure `ActualThemeVariant` changes can then skip re-lookup completely.
    skip_theme_variant_changes: Cell<bool>,
    /// The host that resolved the resource when no closer ancestor holds theme dictionaries,
    /// letting theme switches jump straight to that host (typically `ApplicationHost`) in O(1).
    fast_host: RefCell<Option<WeakResourceHost>>,
    theme_variant: RefCell<Option<ThemeVariant>>,
    /// The last sequence number of the notifications of changed resources
    /// when the resource was last looked up: a notification that is not newer
    /// describes a change that lookup already saw.
    looked_up_at: Cell<i32>,
    owner_changed_subscription: RefCell<Option<Subscription>>,
    host_subscriptions: RefCell<HostSubscriptions>,
}

/// What an expression follows of its host, and how it stops following it.
enum HostSubscriptions {
    None,
    /// The handlers the expression added to a styled element, by their tokens
    /// (`0` for none). The element is the host of the expression until the
    /// handlers are removed. An expression is started for every dynamic
    /// resource of a control theme, tens for a control, and a subscription
    /// object for each handler was three allocations of a started expression.
    Element { resources_changed: u64, theme_variant_changed: u64 },
    /// The subscriptions of a host that is no styled element (the application).
    Other { resources_changed: Subscription, theme_variant_changed: Option<Subscription> },
}

impl DynamicResourceExpression {
    // The extension makes the held anchor itself (`with_held_anchor`); only the tests call this.
    #[cfg(test)]
    pub(crate) fn new(
        resource_key: ResourceKey,
        anchor: Option<DynamicResourceAnchor>,
        theme_variant: Option<ThemeVariant>,
        priority: BindingPriority,
    ) -> Rc<Self> {
        Self::with_held_anchor(resource_key, anchor.map(HeldAnchor::from), theme_variant, priority, None)
    }

    /// [`new`](Self::new) with the anchor as it is kept.
    pub(crate) fn with_held_anchor(
        resource_key: ResourceKey,
        anchor: Option<HeldAnchor>,
        theme_variant: Option<ThemeVariant>,
        priority: BindingPriority,
        adapter: Option<ResourceAdapter>,
    ) -> Rc<Self> {
        ferroui_base::perf_count!(DynamicResourceExpressionsCreated);
        let expression = Rc::new_cyclic(|this: &Weak<DynamicResourceExpression>| Self {
            this: this.clone(),
            base: UntypedBindingExpressionBase::new(this.clone(), priority, None, false),
            resource_key,
            anchor,
            adapter,
            #[cfg(all(feature = "hot-reload", debug_assertions))]
            reload_anchor: RefCell::new(None),
            host: RefCell::new(None),
            provider: RefCell::new(None),
            override_theme_variant: Cell::new(false),
            target_type_is_brush: Cell::new(false),
            skip_theme_variant_changes: Cell::new(false),
            fast_host: RefCell::new(None),
            theme_variant: RefCell::new(theme_variant),
            looked_up_at: Cell::new(0),
            owner_changed_subscription: RefCell::new(None),
            host_subscriptions: RefCell::new(HostSubscriptions::None),
        });
        #[cfg(all(feature = "hot-reload", debug_assertions))]
        crate::reload_resources::record(expression.clone());
        expression
    }

    // Read by diagnostics in the managed original; here by the tests.
    #[allow(dead_code)]
    pub(crate) fn resource_key(&self) -> &ResourceKey {
        &self.resource_key
    }

    fn effective_anchor(&self) -> Option<HeldAnchor> {
        #[cfg(all(feature = "hot-reload", debug_assertions))]
        if let Some(anchor) = &*self.reload_anchor.borrow() {
            return anchor.clone();
        }
        self.anchor.clone()
    }

    fn on_start(&self) {
        ferroui_base::perf_count!(DynamicResourceExpressionsStarted);
        let host = self.try_get_resource_host();
        if host.is_none() {
            // The target is not an IResourceHost, so we need to find one from the anchor.
            if let Some(HeldAnchor::Provider(provider)) = self.effective_anchor() {
                self.set_host(provider.owner());
                *self.provider.borrow_mut() = Some(provider.clone());
                self.override_theme_variant.set(self.theme_variant.borrow().is_some());
            }
        } else {
            self.set_host(host);
        }

        // If we wouldn't find a host or provider then log an error: we can't do anything.
        if self.host().is_none() && self.provider.borrow().is_none() {
            self.log_error(
                &format!(
                    "Unable to find IResourceHost or IResourceProvider from which to lookup DynamicResource {}.",
                    self.resource_key
                ),
                LogEventLevel::Error,
            );
            return;
        }

        // Hook up events.
        let provider = self.provider.borrow().clone();
        if let Some(provider) = provider {
            let weak = self.this.clone();
            let subscription = provider.owner_changed(Rc::new(move || {
                if let Some(this) = weak.upgrade() {
                    this.on_resource_provider_owner_changed();
                }
            }));
            *self.owner_changed_subscription.borrow_mut() = Some(Subscription::new(subscription));
        }
        let host = self.host();
        self.subscribe(host.as_ref());

        // And publish the initial value.
        let target_type = self.base.target_type();
        self.target_type_is_brush
            .set(target_type.is::<Rc<dyn IBrush>>() || target_type.is::<Option<Rc<dyn IBrush>>>());
        self.publish_value();
    }

    fn on_stop(&self) {
        let subscription = self.owner_changed_subscription.borrow_mut().take();
        if let Some(subscription) = subscription {
            subscription.dispose();
        }
        self.unsubscribe();
        self.clear_resolution_cache();
        *self.host.borrow_mut() = None;
        *self.provider.borrow_mut() = None;
    }

    fn clear_resolution_cache(&self) {
        self.skip_theme_variant_changes.set(false);
        *self.fast_host.borrow_mut() = None;
    }

    fn on_resource_provider_owner_changed(&self) {
        self.unsubscribe();
        self.clear_resolution_cache();
        let host = self.provider.borrow().as_ref().and_then(|provider| provider.owner());
        self.set_host(host.clone());
        self.subscribe(host.as_ref());
        self.publish_value();
    }

    fn actual_theme_variant_changed(&self) {
        if !self.base.is_running() {
            return;
        }
        if self.skip_theme_variant_changes.get() {
            return;
        }

        let theme_variant =
            self.host().as_ref().and_then(|host| host.as_theme_variant_host().and_then(|host| host.actual_theme_variant()));
        *self.theme_variant.borrow_mut() = theme_variant;
        self.publish_value();
    }

    /// The resources of the host changed: the resource is looked up again
    /// unless it was looked up after the change was made (the attachment of
    /// an element to a tree is notified to it after the styles it applies on
    /// the way, and after the theme variant it inherits there, have started
    /// or updated its dynamic resources).
    fn resources_changed(&self, e: &ResourcesChangedEventArgs) {
        if e.is_newer_than(self.looked_up_at.get()) {
            self.clear_resolution_cache();
            if !self.override_theme_variant.get() {
                let theme_variant = self
                    .host()
                    .as_ref()
                    .and_then(|host| host.as_theme_variant_host().and_then(|host| host.actual_theme_variant()));
                *self.theme_variant.borrow_mut() = theme_variant;
            }
            self.publish_value();
        } else {
            ferroui_base::perf_count!(DynamicResourceNotificationsSeen);
        }
    }

    fn convert_color_if_brush(value: Option<BoxedValue>) -> Option<BoxedValue> {
        ColorToBrushConverter::convert_to(value, Some(ValueType::of::<Rc<dyn IBrush>>()))
    }

    fn identity_value(value: Option<BoxedValue>) -> Option<BoxedValue> {
        value
    }

    fn publish_value(&self) {
        ferroui_base::perf_count!(DynamicResourceLookups);
        // Taken before the lookup: a change notified while it runs is newer.
        self.looked_up_at.set(ResourcesChangedEventArgs::last_sequence_number());
        let target_property_some = self.base.target_property().is_some();
        let is_converted_there = self.adapter.is_none();
        let target_type = self.base.target_type();
        let color_conv: fn(Option<BoxedValue>) -> Option<BoxedValue> =
            if self.target_type_is_brush.get() { Self::convert_color_if_brush } else { Self::identity_value };

        let value = match self.host() {
            Some(host) => {
                let theme = self.theme_variant.borrow().clone();
                // Fast path on pure theme switches: jump straight to the previously resolved host
                // (typically `ApplicationHost`) when no closer ancestor has theme dictionaries.
                // Drop the `RefCell` borrow before entering the branch because publishing or
                // fallback may clear or re-enter `fast_host`.
                let fast = self.fast_host.borrow().as_ref().and_then(WeakResourceHost::upgrade);
                if let Some(fast) = fast {
                    if target_property_some && is_converted_there {
                        if let Some((converted, inv)) = fast.try_get_cached_resource_for_target(
                            &self.resource_key,
                            theme.as_ref(),
                            target_type,
                            color_conv,
                        ) {
                            self.skip_theme_variant_changes.set(inv);
                            self.sync_theme_variant_subscription();
                            self.base.publish_value(Publish::Value(converted), None, false);
                            return;
                        }
                    }
                    if let Some((raw, inv)) = fast.try_get_resource_with_variance(&self.resource_key, theme.as_ref()) {
                        self.skip_theme_variant_changes.set(inv);
                        self.sync_theme_variant_subscription();
                        let value = color_conv(raw);
                        let value = self.convert_for_target(value);
                        self.base.publish_value(Publish::Value(value), None, false);
                        return;
                    }
                    // Resource disappeared in the new theme variant on the fast host: fall back
                    // to the full ancestor search.
                    self.clear_resolution_cache();
                }

                if target_property_some {
                    let (found, resolved_host, no_closer_theme_dicts, theme_invariant, already_converted) = host
                        .try_find_resource_for_target(
                            &host,
                            &self.resource_key,
                            theme.as_ref(),
                            is_converted_there.then_some((target_type, color_conv)),
                        );
                    if found.is_some() && no_closer_theme_dicts {
                        if let Some(resolved) = resolved_host {
                            *self.fast_host.borrow_mut() = Some(resolved.downgrade());
                            self.skip_theme_variant_changes.set(theme_invariant);
                        }
                    } else {
                        self.clear_resolution_cache();
                    }
                    self.sync_theme_variant_subscription();
                    match found {
                        Some(v) if already_converted => {
                            self.base.publish_value(Publish::Value(v), None, false);
                            return;
                        }
                        Some(raw) => color_conv(raw),
                        None => Some(FerroProperty::unset_value()),
                    }
                } else {
                    self.sync_theme_variant_subscription();
                    let raw = host
                        .find_resource_for_theme(theme.as_ref(), &self.resource_key)
                        .or_else(|| Some(FerroProperty::unset_value()));
                    color_conv(raw)
                }
            }
            None => Some(FerroProperty::unset_value()),
        };
        let value = self.convert_for_target(value);
        self.base.publish_value(Publish::Value(value), None, false);
    }

    /// An untyped value published to a property must hold exactly the value
    /// type of the property (where the managed runtime assigns any
    /// compatible object): the value is cast or wrapped to it here. A value
    /// that cannot be converted is published as it is, and rejected by the
    /// property like any other invalid value.
    fn convert_for_target(&self, value: Option<BoxedValue>) -> Option<BoxedValue> {
        if self.base.target_property().is_none() {
            return value;
        }
        if value.as_ref().is_some_and(|v| v.is::<UnsetValueType>() || v.is::<DoNothingType>()) {
            return value;
        }
        if let (Some(adapter), Some(property)) = (&self.adapter, self.base.target_property()) {
            return adapter(property, value);
        }
        convert_to(value, self.base.target_type())
    }

    fn try_get_resource_host(&self) -> Option<ResourceHostRef> {
        if let Some(target) = self.base.try_get_target() {
            if let Some(element) = target.cast::<StyledElement>() {
                return Some(ResourceHostRef::Element(element));
            }
            if let Some(application) = target.cast::<Application>() {
                return Some(ResourceHostRef::Other(application.as_resource_host()));
            }
        }

        match self.effective_anchor() {
            Some(HeldAnchor::Element(element)) => element.upgrade().map(ResourceHostRef::Element),
            Some(HeldAnchor::Host(host)) => host.upgrade(),
            _ => None,
        }
    }

    /// The host the resource is looked up from, while it is alive.
    fn host(&self) -> Option<ResourceHostRef> {
        self.host.borrow().as_ref().and_then(WeakResourceHost::upgrade)
    }

    fn set_host(&self, host: Option<ResourceHostRef>) {
        *self.host.borrow_mut() = host.as_ref().map(ResourceHostRef::downgrade);
    }

    fn subscribe(&self, host: Option<&ResourceHostRef>) {
        let Some(host) = host else { return };

        let weak = self.this.clone();
        let resources_changed: Rc<dyn Fn(&ResourcesChangedEventArgs)> = Rc::new(move |e: &ResourcesChangedEventArgs| {
            if let Some(this) = weak.upgrade() {
                this.resources_changed(e);
            }
        });
        let follows_theme_variant = !self.override_theme_variant.get();

        // Defer `actual_theme_variant_changed` subscription until `publish_value` determines
        // whether this key actually varies by theme; theme-invariant resources never register a
        // handler, avoiding startup allocation and pruning them from theme-switch fan-out.
        let subscriptions = match host {
            ResourceHostRef::Element(element) => {
                let resources_changed = element.add_resources_changed_handler(resources_changed);
                if follows_theme_variant {
                    *self.theme_variant.borrow_mut() = element.actual_theme_variant();
                }
                HostSubscriptions::Element { resources_changed, theme_variant_changed: 0 }
            }
            ResourceHostRef::Other(_) => {
                let resources_changed = Subscription::new(host.resources_changed(resources_changed));
                if follows_theme_variant {
                    if let Some(theme_variant_host) = host.as_theme_variant_host() {
                        *self.theme_variant.borrow_mut() = theme_variant_host.actual_theme_variant();
                    }
                }
                HostSubscriptions::Other { resources_changed, theme_variant_changed: None }
            }
        };
        *self.host_subscriptions.borrow_mut() = subscriptions;
    }

    /// Attaches or detaches the `actual_theme_variant_changed` subscription to match
    /// `self.skip_theme_variant_changes`.
    fn sync_theme_variant_subscription(&self) {
        if !self.base.is_running() || self.override_theme_variant.get() {
            return;
        }
        if self.skip_theme_variant_changes.get() {
            // Detach while keeping `resources_changed` active.
            let removed_token = match &mut *self.host_subscriptions.borrow_mut() {
                HostSubscriptions::Element { theme_variant_changed, .. } if *theme_variant_changed != 0 => {
                    Some(std::mem::replace(theme_variant_changed, 0))
                }
                _ => None,
            };
            if let Some(token) = removed_token {
                if let Some(ResourceHostRef::Element(element)) = self.host() {
                    element.remove_actual_theme_variant_changed_handler(token);
                }
                return;
            }
            let removed_sub = match &mut *self.host_subscriptions.borrow_mut() {
                HostSubscriptions::Other { theme_variant_changed, .. } => theme_variant_changed.take(),
                _ => None,
            };
            drop(removed_sub);
        } else {
            // Ensure subscribed if not already.
            let needs_subscribe = match &*self.host_subscriptions.borrow() {
                HostSubscriptions::Element { theme_variant_changed, .. } => *theme_variant_changed == 0,
                HostSubscriptions::Other { theme_variant_changed, .. } => theme_variant_changed.is_none(),
                HostSubscriptions::None => false,
            };
            if !needs_subscribe {
                return;
            }
            let Some(host) = self.host() else { return };
            let weak = self.this.clone();
            let handler: Rc<dyn Fn()> = Rc::new(move || {
                if let Some(this) = weak.upgrade() {
                    this.actual_theme_variant_changed();
                }
            });
            match host {
                ResourceHostRef::Element(element) => {
                    let token = element.add_actual_theme_variant_changed_handler(handler);
                    if let HostSubscriptions::Element { theme_variant_changed, .. } =
                        &mut *self.host_subscriptions.borrow_mut()
                    {
                        *theme_variant_changed = token;
                    } else {
                        element.remove_actual_theme_variant_changed_handler(token);
                    }
                }
                ResourceHostRef::Other(_) => {
                    if let Some(theme_variant_host) = host.as_theme_variant_host() {
                        let sub = Subscription::new(theme_variant_host.actual_theme_variant_changed(handler));
                        if let HostSubscriptions::Other { theme_variant_changed, .. } =
                            &mut *self.host_subscriptions.borrow_mut()
                        {
                            *theme_variant_changed = Some(sub);
                        }
                    }
                }
            }
        }
    }

    /// Stops following the host. Called while the host of the expression is
    /// still the one [`subscribe`](Self::subscribe) was called with.
    fn unsubscribe(&self) {
        let subscriptions = self.host_subscriptions.replace(HostSubscriptions::None);
        match subscriptions {
            HostSubscriptions::None => {}
            HostSubscriptions::Element { resources_changed, theme_variant_changed } => {
                // An element that is gone has released its handlers.
                if let Some(ResourceHostRef::Element(element)) = self.host() {
                    element.remove_resources_changed_handler(resources_changed);
                    if theme_variant_changed != 0 {
                        element.remove_actual_theme_variant_changed_handler(theme_variant_changed);
                    }
                }
            }
            HostSubscriptions::Other { resources_changed, theme_variant_changed } => {
                drop(theme_variant_changed);
                drop(resources_changed);
            }
        }
    }
}

/// An untyped value published to a property must hold exactly the value type of the property (where the managed
/// runtime assigns any compatible object): the value is cast or wrapped to it here. A value that cannot be converted is
/// published as it is, and rejected by the property like any other invalid value.
fn convert_to(value: Option<BoxedValue>, target_type: ValueType) -> Option<BoxedValue> {
    // What is assignable to the type of the property is cast to it (a handle of a class to a contract it implements, a
    // value to its nullable form, and the two together), before the conversions.
    if let Some(cast) = value.as_ref().and_then(|v| ValueTypes::try_cast(v, target_type)) {
        return Some(cast);
    }
    // Formatting a value as text is not an implicit conversion: a resource of another type is no value for a text
    // property.
    if target_type.is::<String>() || target_type.is::<Option<String>>() {
        return value;
    }
    match ValueTypes::try_convert(value.as_ref(), target_type) {
        Some(converted) => converted,
        None => value,
    }
}

/// What an expression of a dynamic resource publishes at `element` for `property` (`publish_value`, with the element as
/// its host): the resource looked up for the theme variant of the element, first at the host where it was found last
/// (`found`, kept as the expression keeps it), converted for the property (a color for a brush), the unset value where
/// there is none. With an `adapter` that makes the value of what was found, as it does for the expression. A style engine
/// keeps this value itself (`BindingBase::resolve_resource`).
pub(crate) fn resolve_for_element(
    key: &ResourceKey,
    element: &StyledElement,
    property: &'static FerroProperty,
    adapter: Option<&ResourceAdapter>,
    found: &mut ferroui_base::data::ResourceFound,
) -> Option<BoxedValue> {
    ferroui_base::perf_count!(DynamicResourceLookups);
    let read = if found.theme.is_none() { element.actual_theme_variant() } else { None };
    let theme = found.theme.or(read.as_ref());
    let target_type = ferroui_base::type_names::value_type_of(property);
    let is_brush = target_type.is::<Rc<dyn IBrush>>() || target_type.is::<Option<Rc<dyn IBrush>>>();
    let color_conv: fn(Option<BoxedValue>) -> Option<BoxedValue> =
        if is_brush { DynamicResourceExpression::convert_color_if_brush } else { DynamicResourceExpression::identity_value };
    let finish = |value: Option<BoxedValue>| {
        if value.as_ref().is_some_and(|v| v.is::<UnsetValueType>() || v.is::<DoNothingType>()) {
            return value;
        }
        match adapter {
            Some(adapter) => adapter(property, value),
            None => convert_to(value, target_type),
        }
    };
    let converted_there = adapter.is_none().then_some((target_type, color_conv));
    if let Some(fast) = found.host.as_ref().and_then(WeakResourceHost::upgrade) {
        let known = converted_there
            .and_then(|(target_type, convert)| fast.try_get_cached_resource_for_target(key, theme, target_type, convert));
        if let Some((converted, invariant)) = known {
            found.theme_invariant = invariant;
            return converted;
        }
        if let Some((raw, invariant)) = fast.try_get_resource_with_variance(key, theme) {
            found.theme_invariant = invariant;
            return finish(color_conv(raw));
        }
        *found = ferroui_base::data::ResourceFound::default();
    }
    let host = ResourceHostRef::Element(element.to_ref());
    let (value, resolved, no_closer_theme_dictionaries, invariant, already_converted) =
        host.try_find_resource_for_target(&host, key, theme, converted_there);
    match resolved.filter(|_| value.is_some() && no_closer_theme_dictionaries) {
        Some(resolved) => (found.host, found.theme_invariant) = (Some(resolved.downgrade()), invariant),
        None => (found.host, found.theme_invariant) = (None, false),
    }
    match value {
        Some(value) if already_converted => value,
        Some(raw) => finish(color_conv(raw)),
        None => Some(FerroProperty::unset_value()),
    }
}

/// An expression released while it runs takes its handlers out of its host,
/// as the subscriptions it used to hold did when they were released with it.
impl Drop for DynamicResourceExpression {
    fn drop(&mut self) {
        self.unsubscribe();
    }
}

#[cfg(all(feature = "hot-reload", debug_assertions))]
impl crate::reload_resources::AnchorOwner for DynamicResourceExpression {
    fn anchor(&self) -> Option<HeldAnchor> {
        self.effective_anchor()
    }
    fn replace_anchor(&self, anchor: Option<HeldAnchor>) {
        let running = self.base.is_running();
        if running {
            self.on_stop();
        }
        *self.reload_anchor.borrow_mut() = Some(anchor);
        if running {
            self.on_start();
        }
    }
}

impl UntypedBindingExpression for DynamicResourceExpression {
    fn base(&self) -> &UntypedBindingExpressionBase {
        &self.base
    }

    fn description(&self) -> String {
        format!("DynamicResource {}", self.resource_key)
    }

    fn start_core(&self) {
        self.on_start();
    }

    fn stop_core(&self) {
        self.on_stop();
    }
}

ferroui_base::impl_untyped_binding_expression!(DynamicResourceExpression);

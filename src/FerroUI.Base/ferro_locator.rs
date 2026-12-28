use rustc_hash::FxHashMap;
use std::any::{type_name, Any, TypeId};
use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::rc::{Rc, Weak};

use crate::reactive::IDisposable;

/// A type-erased service handle: an `Rc<dyn Any>` whose content is the
/// `Rc<TService>` handle of the service. Boxing the handle rather than the
/// service is what lets trait objects (`Rc<dyn IFoo>`) be stored and
/// recovered with their exact type.
pub type ServiceHandle = Rc<dyn Any>;

type Factory = Rc<dyn Fn() -> Option<ServiceHandle>>;

/// Resolves services by type.
pub trait IFerroDependencyResolver {
    /// Returns the service registered for `service_type`, as a handle whose
    /// content is `Rc<TService>`. Use
    /// [`LocatorExtensions::get_service`] for the typed form.
    fn get_service_untyped(&self, service_type: TypeId) -> Option<ServiceHandle>;

    /// The service of `service_type` if every lookup gives the same one until a service of this
    /// type is registered in a [`FerroLocator`] or another resolver is the current one
    /// ([`FrequentService`]). A resolver that does not know says `None`, the default.
    #[doc(hidden)]
    fn get_constant_untyped(&self, _service_type: TypeId) -> Option<ServiceHandle> {
        None
    }
}

/// What a service type is registered with.
#[derive(Clone)]
enum Registration {
    /// The service itself, as most are.
    Constant(ServiceHandle),
    /// What is asked at each lookup.
    Factory(Factory),
}

/// A scoped service registry.
///
/// Services are keyed by the `TypeId` of the service type, which can be a
/// concrete type (`Foo`, fetched as `Rc<Foo>`) or a trait object type
/// (`dyn IFoo`, fetched as `Rc<dyn IFoo>`):
///
/// ```ignore
/// FerroLocator::current_mutable().bind::<dyn IFoo>().to_constant(Rc::new(Foo::new()));
/// let foo: Option<Rc<dyn IFoo>> = FerroLocator::current().get_service::<dyn IFoo>();
/// ```
///
/// Like the rest of the object model the locator is per-thread: the current
/// locator and its registrations are only visible on the thread that made
/// them.
pub struct FerroLocator {
    parent_scope: Option<Rc<dyn IFerroDependencyResolver>>,
    registry: RefCell<FxHashMap<TypeId, Registration>>,
}

crate::ferro_thread_local! {
    static CURRENT: RefCell<Option<(Rc<dyn IFerroDependencyResolver>, Rc<FerroLocator>)>> =
        const { RefCell::new(None) };
    /// Counts what can change the answer of a [`FrequentService`] on this thread: registrations of
    /// such a service, and another current resolver.
    static CHANGES: Cell<u32> = const { Cell::new(0) };
}

/// A service of the type was registered, or is not any more.
fn registration_changed(service_type: TypeId) {
    if is_frequent(service_type) {
        services_changed();
    }
}

/// Services kept until now ([`FrequentService`]) are looked up again.
fn services_changed() {
    // A scope can be dropped while its thread ends.
    let _ = CHANGES.try_with(|changes| changes.set(changes.get().wrapping_add(1)));
}

fn with_current<R>(f: impl FnOnce(&mut (Rc<dyn IFerroDependencyResolver>, Rc<FerroLocator>)) -> R) -> R {
    CURRENT.with(|current| {
        let mut current = current.borrow_mut();
        let current = current.get_or_insert_with(|| {
            let locator = Rc::new(FerroLocator::new());
            (locator.clone() as Rc<dyn IFerroDependencyResolver>, locator)
        });
        f(current)
    })
}

impl Default for FerroLocator {
    fn default() -> Self {
        Self::new()
    }
}

impl FerroLocator {
    /// The resolver services are looked up in.
    pub fn current() -> Rc<dyn IFerroDependencyResolver> {
        with_current(|current| current.0.clone())
    }

    pub fn set_current(value: Rc<dyn IFerroDependencyResolver>) {
        let previous = with_current(|current| std::mem::replace(&mut current.0, value));
        services_changed();
        drop(previous);
    }

    /// The locator services are registered in.
    pub fn current_mutable() -> Rc<FerroLocator> {
        with_current(|current| current.1.clone())
    }

    pub fn set_current_mutable(value: Rc<FerroLocator>) {
        let previous = with_current(|current| std::mem::replace(&mut current.1, value));
        drop(previous);
    }

    pub fn new() -> Self {
        Self { parent_scope: None, registry: RefCell::new(FxHashMap::default()) }
    }

    /// Creates a locator that falls back to `parent_scope` for services it
    /// has no registration for.
    pub fn with_parent_scope(parent_scope: Rc<dyn IFerroDependencyResolver>) -> Self {
        Self { parent_scope: Some(parent_scope), registry: RefCell::new(FxHashMap::default()) }
    }

    fn register(&self, service_type: TypeId, registration: Registration) {
        let previous = self.registry.borrow_mut().insert(service_type, registration);
        registration_changed(service_type);
        drop(previous);
    }

    /// Starts the registration of the service type `T`, which may be a trait
    /// object type.
    pub fn bind<T: ?Sized + 'static>(&self) -> RegistrationHelper<'_, T> {
        RegistrationHelper { locator: self, _service: PhantomData }
    }

    /// Removes the local registration for `T`, revealing any inherited service.
    pub fn unbind<T: ?Sized + 'static>(&self) -> bool {
        let removed = self.registry.borrow_mut().remove(&TypeId::of::<T>());
        registration_changed(TypeId::of::<T>());
        removed.is_some()
    }

    /// Registers `constant` as the service of its own type.
    pub fn bind_to_self<T: 'static>(&self, constant: Rc<T>) -> &FerroLocator {
        self.bind::<T>().to_constant(constant)
    }

    /// Registers a lazily created instance of `T` as the service of its own
    /// type.
    pub fn bind_to_self_singleton<T: Default + 'static>(&self) -> &FerroLocator {
        self.bind::<T>().to_singleton::<T>(|instance| instance)
    }

    /// Makes a new locator, whose parent is the current resolver, the
    /// current one. Disposing the returned value, or dropping its last
    /// handle, restores the previous resolver and locator (once).
    pub fn enter_scope() -> Rc<dyn IDisposable> {
        let (resolver, mutable) = with_current(|current| current.clone());
        let scope = Rc::new(FerroLocator::with_parent_scope(resolver.clone()));
        Self::set_current(scope.clone());
        Self::set_current_mutable(scope);
        Rc::new(ResolverDisposable { previous: Cell::new(Some((resolver, mutable))) })
    }
}

impl IFerroDependencyResolver for FerroLocator {
    fn get_service_untyped(&self, service_type: TypeId) -> Option<ServiceHandle> {
        // The registration is cloned out so that a factory can use the locator itself.
        let registration = self.registry.borrow().get(&service_type).cloned();
        match registration {
            Some(Registration::Constant(service)) => Some(service),
            Some(Registration::Factory(factory)) => factory(),
            None => self.parent_scope.as_ref().and_then(|parent| parent.get_service_untyped(service_type)),
        }
    }

    fn get_constant_untyped(&self, service_type: TypeId) -> Option<ServiceHandle> {
        match self.registry.borrow().get(&service_type) {
            Some(Registration::Constant(service)) => Some(service.clone()),
            Some(Registration::Factory(_)) => None,
            None => self.parent_scope.as_ref().and_then(|parent| parent.get_constant_untyped(service_type)),
        }
    }
}

/// Binds the service type `T` to an implementation; see
/// [`FerroLocator::bind`].
pub struct RegistrationHelper<'a, T: ?Sized + 'static> {
    locator: &'a FerroLocator,
    _service: PhantomData<fn() -> Rc<T>>,
}

impl<'a, T: ?Sized + 'static> RegistrationHelper<'a, T> {
    /// Every lookup returns `constant`.
    pub fn to_constant(self, constant: Rc<T>) -> &'a FerroLocator {
        let handle: ServiceHandle = Rc::new(constant);
        self.locator.register(TypeId::of::<T>(), Registration::Constant(handle));
        self.locator
    }

    /// Every lookup calls `func`.
    pub fn to_func(self, func: impl Fn() -> Option<Rc<T>> + 'static) -> &'a FerroLocator {
        self.locator.register(
            TypeId::of::<T>(),
            Registration::Factory(Rc::new(move || func().map(|instance| Rc::new(instance) as ServiceHandle))),
        );
        self.locator
    }

    /// The first lookup calls `func`; later lookups return what it produced.
    pub fn to_lazy(self, func: impl Fn() -> Option<Rc<T>> + 'static) -> &'a FerroLocator {
        let constructed = Cell::new(false);
        let instance: RefCell<Option<ServiceHandle>> = RefCell::new(None);
        self.locator.register(
            TypeId::of::<T>(),
            Registration::Factory(Rc::new(move || {
                if !constructed.get() {
                    let created = func().map(|instance| Rc::new(instance) as ServiceHandle);
                    *instance.borrow_mut() = created;
                    constructed.set(true);
                }

                instance.borrow().clone()
            })),
        );
        self.locator
    }

    /// The first lookup creates a `TImpl`, which every lookup then returns.
    ///
    /// `upcast` converts the implementation handle to the service handle;
    /// for a trait object service it is the identity closure
    /// `|instance| instance`, which performs the unsizing coercion.
    pub fn to_singleton<TImpl: Default + 'static>(self, upcast: fn(Rc<TImpl>) -> Rc<T>) -> &'a FerroLocator {
        let instance: RefCell<Option<Rc<T>>> = RefCell::new(None);
        self.to_func(move || {
            let existing = instance.borrow().clone();
            Some(match existing {
                Some(existing) => existing,
                None => {
                    let created = upcast(Rc::new(TImpl::default()));
                    *instance.borrow_mut() = Some(created.clone());
                    created
                }
            })
        })
    }

    /// Every lookup creates a new `TImpl`. See
    /// [`to_singleton`](Self::to_singleton) for `upcast`.
    pub fn to_transient<TImpl: Default + 'static>(self, upcast: fn(Rc<TImpl>) -> Rc<T>) -> &'a FerroLocator {
        self.to_func(move || Some(upcast(Rc::new(TImpl::default()))))
    }
}

/// The scope of [`FerroLocator::enter_scope`]: restores the previous
/// resolver and locator when it is disposed or dropped, whichever comes
/// first.
struct ResolverDisposable {
    /// `Some` while the previous resolver and locator still have to be
    /// restored.
    previous: Cell<Option<(Rc<dyn IFerroDependencyResolver>, Rc<FerroLocator>)>>,
}

impl IDisposable for ResolverDisposable {
    fn dispose(&self) {
        if let Some((resolver, mutable)) = self.previous.take() {
            FerroLocator::set_current(resolver);
            FerroLocator::set_current_mutable(mutable);
        }
    }
}

impl Drop for ResolverDisposable {
    fn drop(&mut self) {
        let Some(previous) = self.previous.get_mut().take() else { return };
        // A scope can be dropped while its thread ends, after the current
        // locator of the thread is gone: then there is nothing to restore.
        // The replaced pair is dropped after the borrow ends, as in
        // `set_current`.
        let replaced =
            CURRENT.try_with(|current| current.try_borrow_mut().ok().map(|mut current| current.replace(previous)));
        services_changed();
        drop(replaced);
    }
}

/// A service that is asked for very often, for every text of a frame: it is looked up once, and
/// again when such a service was registered or another resolver is the current one (a FerroUI addition,
/// docs/porting/desktop-performance.md, section 9.142). A service that is not a constant is looked
/// up each time. The service is not held: what lets it go lets it go.
pub(crate) struct FrequentService<T: ?Sized + 'static> {
    /// The service, and the count of [`CHANGES`] it was found at.
    found: RefCell<Option<(u32, Weak<T>)>>,
}

impl<T: ?Sized + 'static> FrequentService<T> {
    pub const fn new() -> Self {
        Self { found: RefCell::new(None) }
    }

    /// What `FerroLocator::current().get_service::<T>()` gives.
    #[inline]
    pub fn get(&self) -> Option<Rc<T>> {
        let changes = CHANGES.with(Cell::get);
        if let Some((found_at, service)) = &*self.found.borrow() {
            if *found_at == changes {
                if let Some(service) = service.upgrade() {
                    return Some(service);
                }
            }
        }
        self.look_up(changes)
    }

    #[cold]
    #[inline(never)]
    fn look_up(&self, changes: u32) -> Option<Rc<T>> {
        debug_assert!(is_frequent(TypeId::of::<T>()), "a registration of this service has to be heard");
        let (service, is_constant) = current_service(TypeId::of::<T>())?;
        let service = service.downcast_ref::<Rc<T>>()?.clone();
        if is_constant {
            *self.found.borrow_mut() = Some((changes, Rc::downgrade(&service)));
        }
        Some(service)
    }
}

/// What the current resolver gives for a type, and whether it is a constant.
#[inline(never)]
fn current_service(service_type: TypeId) -> Option<(ServiceHandle, bool)> {
    let current = FerroLocator::current();
    match current.get_constant_untyped(service_type) {
        Some(constant) => Some((constant, true)),
        None => Some((current.get_service_untyped(service_type)?, false)),
    }
}

/// Whether a [`FrequentService`] keeps services of this type, of which every such type is here: a registration of another one leaves what is kept.
fn is_frequent(service_type: TypeId) -> bool {
    use crate::media::text_formatting::{TextFormatter, TextShaper};
    #[cfg(test)]
    if service_type == TypeId::of::<dyn tests::IGreeter>() {
        return true;
    }
    service_type == TypeId::of::<dyn crate::platform::IPlatformRenderInterface>()
        || service_type == TypeId::of::<crate::media::FontManager>()
        || service_type == TypeId::of::<dyn TextFormatter>()
        || service_type == TypeId::of::<TextShaper>()
}

/// What a call goes on with that needs a service nobody registered ([`set_stand_ins`]).
#[cfg(feature = "language-binding")]
static STAND_INS: std::sync::OnceLock<fn(TypeId) -> Option<ServiceHandle>> = std::sync::OnceLock::new();

/// For a binding of another language, whose library does not unwind: a call that needs a service nobody registered is refused, and goes on until
/// it returns with what `stand_ins` gives for the type of the service. What was made with that is for the call alone: nobody keeps it. The first
/// one that is given stays; a service it has nothing for ends the process.
#[cfg(feature = "language-binding")]
#[doc(hidden)]
pub fn set_stand_ins(stand_ins: fn(TypeId) -> Option<ServiceHandle>) {
    let _ = STAND_INS.set(stand_ins);
}

/// The answer for a service that has to be there and is not.
#[cold]
fn missing_service<T: ?Sized + 'static>() -> Rc<T> {
    #[cfg(feature = "language-binding")]
    {
        let stand_in = STAND_INS.get().and_then(|stand_ins| stand_ins(TypeId::of::<T>()));
        if let Some(service) = stand_in.and_then(|handle| handle.downcast_ref::<Rc<T>>().cloned()) {
            crate::refuse!(State, return service, "Unable to locate '{}'.", type_name::<T>());
        }
    }
    unable_to_locate(type_name::<T>())
}

#[cold]
#[inline(never)]
fn unable_to_locate(service: &str) -> ! {
    panic!("Unable to locate '{service}'.")
}

/// Typed lookups for every [`IFerroDependencyResolver`].
pub trait LocatorExtensions: IFerroDependencyResolver {
    /// Returns the service registered for `T`, which may be a trait object
    /// type (`get_service::<dyn IFoo>()` returns `Option<Rc<dyn IFoo>>`).
    fn get_service<T: ?Sized + 'static>(&self) -> Option<Rc<T>> {
        self.get_service_untyped(TypeId::of::<T>()).and_then(|handle| handle.downcast_ref::<Rc<T>>().cloned())
    }

    /// Returns the service registered for `service_type`.
    ///
    /// # Panics
    /// Panics when the service is not registered.
    fn get_required_service_untyped(&self, service_type: TypeId) -> ServiceHandle {
        match self.get_service_untyped(service_type) {
            Some(service) => service,
            None => panic!("Unable to locate '{service_type:?}'."),
        }
    }

    /// Returns the service registered for `T`.
    ///
    /// # Panics
    /// Panics when the service is not registered.
    fn get_required_service<T: ?Sized + 'static>(&self) -> Rc<T> {
        match self.get_service::<T>() {
            Some(service) => service,
            None => missing_service(),
        }
    }
}

impl<R: IFerroDependencyResolver + ?Sized> LocatorExtensions for R {}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) trait IGreeter {
        fn greet(&self) -> String;
    }

    #[derive(Default)]
    struct English;

    impl IGreeter for English {
        fn greet(&self) -> String {
            "hello".to_string()
        }
    }

    struct Named(&'static str);

    impl IGreeter for Named {
        fn greet(&self) -> String {
            self.0.to_string()
        }
    }

    #[derive(Default)]
    struct Counter {
        value: Cell<i32>,
    }

    #[test]
    fn missing_service_is_none() {
        let locator = FerroLocator::new();
        assert!(locator.get_service::<dyn IGreeter>().is_none());
        assert!(locator.get_service::<Counter>().is_none());
    }

    #[test]
    fn to_constant_works_for_trait_objects_and_concrete_types() {
        let locator = FerroLocator::new();
        let greeter: Rc<dyn IGreeter> = Rc::new(English);
        locator.bind::<dyn IGreeter>().to_constant(greeter.clone()).bind_to_self(Rc::new(Counter::default()));

        let resolved = locator.get_service::<dyn IGreeter>().unwrap();
        assert!(Rc::ptr_eq(&resolved, &greeter));
        assert_eq!(resolved.greet(), "hello");

        let counter = locator.get_required_service::<Counter>();
        counter.value.set(3);
        assert_eq!(locator.get_service::<Counter>().unwrap().value.get(), 3);

        // The trait object registration does not register the implementation type.
        assert!(locator.get_service::<English>().is_none());
    }

    #[test]
    fn rebinding_replaces_the_registration() {
        let locator = FerroLocator::new();
        locator.bind::<dyn IGreeter>().to_constant(Rc::new(Named("first")));
        locator.bind::<dyn IGreeter>().to_constant(Rc::new(Named("second")));
        assert_eq!(locator.get_required_service::<dyn IGreeter>().greet(), "second");
    }

    #[test]
    fn to_func_is_called_for_every_lookup() {
        let locator = FerroLocator::new();
        let calls = Rc::new(Cell::new(0));
        let c = calls.clone();
        locator.bind::<dyn IGreeter>().to_func(move || {
            c.set(c.get() + 1);
            Some(Rc::new(English) as Rc<dyn IGreeter>)
        });
        let a = locator.get_service::<dyn IGreeter>().unwrap();
        let b = locator.get_service::<dyn IGreeter>().unwrap();
        assert!(!Rc::ptr_eq(&a, &b));
        assert_eq!(calls.get(), 2);
    }

    #[test]
    fn to_lazy_constructs_once() {
        let locator = FerroLocator::new();
        let calls = Rc::new(Cell::new(0));
        let c = calls.clone();
        locator.bind::<dyn IGreeter>().to_lazy(move || {
            c.set(c.get() + 1);
            Some(Rc::new(English) as Rc<dyn IGreeter>)
        });
        assert_eq!(calls.get(), 0);
        let a = locator.get_service::<dyn IGreeter>().unwrap();
        let b = locator.get_service::<dyn IGreeter>().unwrap();
        assert!(Rc::ptr_eq(&a, &b));
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn to_singleton_and_to_transient() {
        let locator = FerroLocator::new();
        locator.bind::<dyn IGreeter>().to_singleton::<English>(|instance| instance);
        let a = locator.get_service::<dyn IGreeter>().unwrap();
        let b = locator.get_service::<dyn IGreeter>().unwrap();
        assert!(Rc::ptr_eq(&a, &b));

        locator.bind::<dyn IGreeter>().to_transient::<English>(|instance| instance);
        let a = locator.get_service::<dyn IGreeter>().unwrap();
        let b = locator.get_service::<dyn IGreeter>().unwrap();
        assert!(!Rc::ptr_eq(&a, &b));

        locator.bind_to_self_singleton::<Counter>();
        let a = locator.get_service::<Counter>().unwrap();
        a.value.set(7);
        assert_eq!(locator.get_service::<Counter>().unwrap().value.get(), 7);
    }

    crate::ferro_thread_local! {
        static FREQUENT: FrequentService<dyn IGreeter> = const { FrequentService::new() };
    }

    /// What a frequent lookup gives, which is what the current resolver gives.
    fn frequent() -> Option<String> {
        let service = FREQUENT.with(FrequentService::get);
        let expected = FerroLocator::current().get_service::<dyn IGreeter>();
        assert_eq!(service.as_ref().map(|service| service.greet()), expected.as_ref().map(|service| service.greet()));
        service.map(|service| service.greet())
    }

    #[test]
    fn a_frequent_service_follows_registrations_scopes_and_resolvers() {
        let greets = |text: &str| Some(text.to_string());
        let outer_scope = FerroLocator::enter_scope();
        assert_eq!(frequent(), None);
        let outer = FerroLocator::current_mutable();
        outer.bind::<dyn IGreeter>().to_constant(Rc::new(Named("first")));
        assert_eq!(frequent(), greets("first"));
        assert_eq!(frequent(), greets("first"));
        outer.bind::<dyn IGreeter>().to_constant(Rc::new(Named("second")));
        assert_eq!(frequent(), greets("second"));

        // A scope inherits it, has its own, and gives it back; so does the outer locator while the
        // scope is the current one.
        let scope = FerroLocator::enter_scope();
        assert_eq!(frequent(), greets("second"));
        outer.bind::<dyn IGreeter>().to_constant(Rc::new(Named("third")));
        assert_eq!(frequent(), greets("third"));
        let inner = FerroLocator::current_mutable();
        inner.bind::<dyn IGreeter>().to_constant(Rc::new(Named("inner")));
        assert_eq!(frequent(), greets("inner"));
        assert!(inner.unbind::<dyn IGreeter>());
        assert_eq!(frequent(), greets("third"));
        inner.bind::<dyn IGreeter>().to_constant(Rc::new(Named("inner")));
        assert_eq!(frequent(), greets("inner"));
        drop(scope);
        assert_eq!(frequent(), greets("third"));

        // A factory answers each time.
        let calls = Rc::new(Cell::new(0));
        let asked = calls.clone();
        outer.bind::<dyn IGreeter>().to_func(move || {
            asked.set(asked.get() + 1);
            Some(Rc::new(Named(if asked.get() < 5 { "early" } else { "late" })) as Rc<dyn IGreeter>)
        });
        assert_eq!(frequent(), greets("early"));
        assert_eq!(frequent(), greets("early"));
        assert_eq!(frequent(), greets("late"));
        assert_eq!(calls.get(), 6);

        // So does a resolver that does not say its services are constants.
        struct Counting(Cell<i32>);
        impl IFerroDependencyResolver for Counting {
            fn get_service_untyped(&self, _service_type: TypeId) -> Option<ServiceHandle> {
                self.0.set(self.0.get() + 1);
                let service: Rc<dyn IGreeter> = Rc::new(English);
                Some(Rc::new(service))
            }
        }
        let counting = Rc::new(Counting(Cell::new(0)));
        let previous = FerroLocator::current();
        FerroLocator::set_current(counting.clone());
        assert_eq!(frequent(), greets("hello"));
        assert_eq!(frequent(), greets("hello"));
        assert_eq!(counting.0.get(), 4);
        FerroLocator::set_current(previous);
        outer_scope.dispose();
    }

    /// A constant, and how often it was asked for.
    struct Asked(ServiceHandle, Cell<i32>);

    impl IFerroDependencyResolver for Asked {
        fn get_service_untyped(&self, service_type: TypeId) -> Option<ServiceHandle> {
            self.get_constant_untyped(service_type)
        }
        fn get_constant_untyped(&self, _service_type: TypeId) -> Option<ServiceHandle> {
            self.1.set(self.1.get() + 1);
            Some(self.0.clone())
        }
    }

    #[test]
    fn a_registration_of_another_service_leaves_a_frequent_one() {
        let scope = FerroLocator::enter_scope();
        let service: Rc<dyn IGreeter> = Rc::new(English);
        let asked = Rc::new(Asked(Rc::new(service), Cell::new(0)));
        FerroLocator::set_current(asked.clone());
        let look_ups = || {
            assert!(FREQUENT.with(FrequentService::get).is_some());
            asked.1.get()
        };
        assert_eq!(look_ups(), 1);
        let locator = FerroLocator::new();
        locator.bind_to_self(Rc::new(Counter::default()));
        assert_eq!(look_ups(), 1);
        assert!(locator.unbind::<Counter>());
        assert_eq!(look_ups(), 1);
        locator.bind::<dyn IGreeter>().to_constant(Rc::new(English));
        assert_eq!(look_ups(), 2);
        assert!(locator.unbind::<dyn IGreeter>());
        assert_eq!(look_ups(), 3);
        scope.dispose();
    }

    #[test]
    fn a_frequent_constant_is_looked_up_once() {
        let scope = FerroLocator::enter_scope();
        let service: Rc<dyn IGreeter> = Rc::new(English);
        let asked = Rc::new(Asked(Rc::new(service), Cell::new(0)));
        FerroLocator::set_current(asked.clone());
        for _ in 0..100 {
            let service = FREQUENT.with(FrequentService::get).expect("the constant is there");
            assert_eq!(service.greet(), "hello");
        }
        assert_eq!(asked.1.get(), 1);
        scope.dispose();
    }

    #[test]
    fn a_frequent_service_is_the_one_of_its_thread() {
        let here = FerroLocator::enter_scope();
        FerroLocator::current_mutable().bind::<dyn IGreeter>().to_constant(Rc::new(Named("here")));
        assert_eq!(frequent().as_deref(), Some("here"));

        let other = std::thread::spawn(|| {
            assert_eq!(frequent(), None);
            let there = FerroLocator::enter_scope();
            FerroLocator::current_mutable().bind::<dyn IGreeter>().to_constant(Rc::new(Named("there")));
            assert_eq!(frequent().as_deref(), Some("there"));
            assert_eq!(frequent().as_deref(), Some("there"));
            there.dispose();
            assert_eq!(frequent(), None);
        });
        other.join().expect("the other thread has its own services");

        assert_eq!(frequent().as_deref(), Some("here"));
        here.dispose();
        assert_eq!(frequent(), None);
    }

    #[test]
    fn a_frequent_service_is_not_held() {
        let scope = FerroLocator::enter_scope();
        let service: Rc<dyn IGreeter> = Rc::new(English);
        FerroLocator::current_mutable().bind::<dyn IGreeter>().to_constant(service.clone());
        assert_eq!(frequent().as_deref(), Some("hello"));
        scope.dispose();
        drop(scope);
        assert_eq!(Rc::strong_count(&service), 1);
        assert_eq!(FREQUENT.with(FrequentService::get).map(|service| service.greet()), None);
    }

    #[test]
    fn enter_scope_inherits_and_restores() {
        // The current locator is per-thread, so this test cannot interfere
        // with tests running on other threads.
        FerroLocator::current_mutable().bind::<dyn IGreeter>().to_constant(Rc::new(Named("outer")));
        let outer = FerroLocator::current_mutable();

        let scope = FerroLocator::enter_scope();
        assert!(!Rc::ptr_eq(&outer, &FerroLocator::current_mutable()));
        // Inherited from the parent scope.
        assert_eq!(FerroLocator::current().get_required_service::<dyn IGreeter>().greet(), "outer");

        FerroLocator::current_mutable().bind::<dyn IGreeter>().to_constant(Rc::new(Named("inner")));
        FerroLocator::current_mutable().bind_to_self(Rc::new(Counter::default()));
        assert_eq!(FerroLocator::current().get_required_service::<dyn IGreeter>().greet(), "inner");

        scope.dispose();
        assert!(Rc::ptr_eq(&outer, &FerroLocator::current_mutable()));
        assert_eq!(FerroLocator::current().get_required_service::<dyn IGreeter>().greet(), "outer");
        assert!(FerroLocator::current().get_service::<Counter>().is_none());
    }

    #[test]
    fn a_scope_is_left_when_dropped_and_restored_once() {
        let outer = FerroLocator::current_mutable();

        let scope = FerroLocator::enter_scope();
        assert!(!Rc::ptr_eq(&outer, &FerroLocator::current_mutable()));
        drop(scope);
        assert!(Rc::ptr_eq(&outer, &FerroLocator::current_mutable()));

        // Disposed, then dropped after another scope was entered: the drop
        // leaves the newer scope alone.
        let first = FerroLocator::enter_scope();
        first.dispose();
        let second = FerroLocator::enter_scope();
        let inner = FerroLocator::current_mutable();
        first.dispose();
        drop(first);
        assert!(Rc::ptr_eq(&inner, &FerroLocator::current_mutable()));
        drop(second);
        assert!(Rc::ptr_eq(&outer, &FerroLocator::current_mutable()));
    }

    #[test]
    #[should_panic(expected = "Unable to locate")]
    fn get_required_service_panics_when_missing() {
        FerroLocator::new().get_required_service::<dyn IGreeter>();
    }
}

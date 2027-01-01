use crate::application_lifetimes::IApplicationLifetime;
use crate::testing::{TestServices, UnitTestApplication, UnitTestApplicationScope};
use crate::{Application, ApplicationImpl, ApplicationImplExt, IGlobalDataTemplates};
use ferroui_base::animation::IGlobalClock;
use ferroui_base::controls::{IDeferredContent, ResourceDictionary, ResourceKey};
use ferroui_base::data::core::ValueType;
use ferroui_base::input::{IAccessKeyHandler, IInputManager, IKeyboardNavigationHandler};
use ferroui_base::input::platform::PlatformHotkeyConfiguration;
use ferroui_base::input::PointerType;
use ferroui_base::platform::{DefaultPlatformSettings, IPlatformSettings, PlatformColorValues, PlatformThemeVariant};
use ferroui_base::reactive::IDisposable;
use ferroui_base::Size;
use std::time::Duration;
use ferroui_base::styling::{ControlTheme, IGlobalStyles, IStyle, IThemeVariantHost, Style, Styles, ThemeVariant};
use ferroui_base::threading::Dispatcher;
use ferroui_base::metadata::IServiceProvider;
use ferroui_base::{BoxedValue, FerroLocator, LocatorExtensions, Ref};
use std::any::{Any, TypeId};
use std::cell::Cell;
use std::rc::Rc;

#[test]
fn can_bind_to_data_context() {
    let _app = UnitTestApplication::start(TestServices::default());
    let application = Application::current().unwrap();

    application.set_data_context(Some(Rc::new("Test".to_string())));

    application.bind_binding(Application::name_property().as_property(), &ferroui_base::data::ReflectionBinding::new("."));

    assert_eq!(Some("Test"), application.name().as_deref());
}

#[test]
fn application_is_a_data_context_provider() {
    use ferroui_base::IDataContextProvider;

    let application = Application::new();
    assert!(<dyn IDataContextProvider>::is_implemented_by(&application));
    assert!(<dyn IDataContextProvider>::is_implemented_by(&crate::Border::new()));
    assert!(!<dyn IDataContextProvider>::is_implemented_by(&ferroui_base::input::KeyBinding::new()));

    let provider = application.as_data_context_provider();
    provider.set_data_context(Some(Rc::new(5_i32)));
    let value = application.data_context().unwrap();
    assert_eq!((*value).as_any().downcast_ref::<i32>(), Some(&5));
    assert!(provider.data_context().is_some());
}

#[test]
#[should_panic(expected = "Value cannot be null. (Parameter 'main_window')")]
fn throws_argument_null_exception_on_run_if_main_window_is_null() {
    let _app = UnitTestApplication::start(TestServices::styled_window());

    Application::current().unwrap().run_window(None::<ferroui_base::Ref<crate::Window>>);
}

#[test]
fn raises_resources_changed_when_event_handler_added_after_resources_has_been_accessed() {
    // Test for #1765.
    let _app = UnitTestApplication::start(TestServices::default());

    let application = Application::current().unwrap();
    let resources = application.resources();
    let raised = Rc::new(Cell::new(false));

    let r = raised.clone();
    application.resources_changed(move |_| r.set(true)).detach();
    resources.add_value("foo", "bar".to_string());

    assert!(raised.get());
}

// --- theme variant (ThemeVariantTests) -------------------------------------

/// Platform settings whose theme variant is set by the test.
pub(crate) struct TestPlatformSettings {
    base: DefaultPlatformSettings,
    theme_variant: Cell<PlatformThemeVariant>,
}

impl TestPlatformSettings {
    pub(crate) fn new(theme_variant: PlatformThemeVariant) -> Rc<Self> {
        Rc::new(Self { base: DefaultPlatformSettings::new(), theme_variant: Cell::new(theme_variant) })
    }

    pub(crate) fn set_theme_variant(&self, value: PlatformThemeVariant) {
        if self.theme_variant.get() == value {
            return;
        }

        self.theme_variant.set(value);
        self.base.on_color_values_changed(self.get_color_values());
    }
}

impl IPlatformSettings for TestPlatformSettings {
    fn get_tap_size(&self, type_: PointerType) -> Size {
        self.base.get_tap_size(type_)
    }

    fn get_double_tap_size(&self, type_: PointerType) -> Size {
        self.base.get_double_tap_size(type_)
    }

    fn get_double_tap_time(&self, type_: PointerType) -> Duration {
        self.base.get_double_tap_time(type_)
    }

    fn hold_wait_duration(&self) -> Duration {
        self.base.hold_wait_duration()
    }

    fn hotkey_configuration(&self) -> Rc<PlatformHotkeyConfiguration> {
        self.base.hotkey_configuration()
    }

    fn preferred_application_language(&self) -> String {
        self.base.preferred_application_language()
    }

    fn get_color_values(&self) -> PlatformColorValues {
        PlatformColorValues::new().with_theme_variant(self.theme_variant.get())
    }

    fn color_values_changed(&self, handler: Rc<dyn Fn(&PlatformColorValues)>) -> Rc<dyn IDisposable> {
        self.base.color_values_changed(handler)
    }

    fn preferred_application_language_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.base.preferred_application_language_changed(handler)
    }
}

fn start_application(platform_settings: &Rc<TestPlatformSettings>) -> UnitTestApplicationScope {
    UnitTestApplication::start(TestServices::default().with_platform_settings(platform_settings.clone()))
}

fn theme_variant_of(platform_theme_variant: PlatformThemeVariant) -> ThemeVariant {
    match platform_theme_variant {
        PlatformThemeVariant::Light => ThemeVariant::light(),
        PlatformThemeVariant::Dark => ThemeVariant::dark(),
    }
}

#[test]
fn application_actual_theme_variant_falls_back_to_light_without_platform_settings() {
    let application = Application::new();
    application.initialize_theme_variant();

    assert_eq!(application.actual_theme_variant(), Some(ThemeVariant::light()));
}

#[test]
fn application_actual_theme_variant_is_initialized_from_platform_settings() {
    for platform_theme_variant in [PlatformThemeVariant::Light, PlatformThemeVariant::Dark] {
        let _app = start_application(&TestPlatformSettings::new(platform_theme_variant));

        assert_eq!(
            Application::current().unwrap().actual_theme_variant(),
            Some(theme_variant_of(platform_theme_variant))
        );
    }
}

#[test]
fn application_actual_theme_variant_follows_platform_settings_changes() {
    let platform_settings = TestPlatformSettings::new(PlatformThemeVariant::Light);
    let _app = start_application(&platform_settings);
    let application = Application::current().unwrap();

    let raised = Rc::new(Cell::new(0));
    let r = raised.clone();
    application.actual_theme_variant_changed(move || r.set(r.get() + 1)).detach();

    platform_settings.set_theme_variant(PlatformThemeVariant::Dark);

    assert_eq!(application.actual_theme_variant(), Some(ThemeVariant::dark()));
    assert_eq!(raised.get(), 1);
}

#[test]
fn application_requested_theme_variant_overrides_platform_settings() {
    let platform_settings = TestPlatformSettings::new(PlatformThemeVariant::Light);
    let _app = start_application(&platform_settings);
    let application = Application::current().unwrap();

    application.set_requested_theme_variant(Some(ThemeVariant::dark()));

    assert_eq!(application.actual_theme_variant(), Some(ThemeVariant::dark()));

    platform_settings.set_theme_variant(PlatformThemeVariant::Light);
    assert_eq!(application.actual_theme_variant(), Some(ThemeVariant::dark()));
}

#[test]
fn application_actual_theme_variant_reverts_to_platform_settings_when_requesting_default() {
    let platform_settings = TestPlatformSettings::new(PlatformThemeVariant::Dark);
    let _app = start_application(&platform_settings);
    let application = Application::current().unwrap();

    application.set_requested_theme_variant(Some(ThemeVariant::light()));
    assert_eq!(application.actual_theme_variant(), Some(ThemeVariant::light()));

    application.set_requested_theme_variant(Some(ThemeVariant::default()));
    assert_eq!(application.actual_theme_variant(), Some(ThemeVariant::dark()));
}

#[test]
fn application_actual_theme_variant_reverts_to_platform_settings_when_requesting_null() {
    let platform_settings = TestPlatformSettings::new(PlatformThemeVariant::Dark);
    let _app = start_application(&platform_settings);
    let application = Application::current().unwrap();

    application.set_requested_theme_variant(Some(ThemeVariant::light()));
    assert_eq!(application.actual_theme_variant(), Some(ThemeVariant::light()));

    application.set_requested_theme_variant(None);
    assert_eq!(application.actual_theme_variant(), Some(ThemeVariant::dark()));
}

#[test]
fn application_custom_theme_variant_is_used_as_is() {
    let custom = ThemeVariant::new("Custom", Some(ThemeVariant::dark()));
    let _app = start_application(&TestPlatformSettings::new(PlatformThemeVariant::Light));
    let application = Application::current().unwrap();

    application.set_requested_theme_variant(Some(custom.clone()));

    assert_eq!(application.actual_theme_variant(), Some(custom));
}

// --- tests of this port ----------------------------------------------------

#[test]
fn actual_theme_variant_changed_is_raised_on_the_application_and_its_host() {
    let _app = UnitTestApplication::start(TestServices::default());
    let application = Application::current().unwrap();
    let raised = Rc::new(Cell::new(0));
    let host_raised = Rc::new(Cell::new(0));

    let r = raised.clone();
    let subscription = application.actual_theme_variant_changed(move || r.set(r.get() + 1));
    let r = host_raised.clone();
    let host = application.as_theme_variant_host();
    host.actual_theme_variant_changed(Rc::new(move || r.set(r.get() + 1)));

    application.set_requested_theme_variant(Some(ThemeVariant::dark()));

    assert_eq!(raised.get(), 1);
    assert_eq!(host_raised.get(), 1);
    assert_eq!(host.actual_theme_variant(), Some(ThemeVariant::dark()));

    subscription.dispose();
    application.set_requested_theme_variant(Some(ThemeVariant::light()));

    assert_eq!(raised.get(), 1);
    assert_eq!(host_raised.get(), 2);
}

#[test]
fn switching_back_to_the_default_theme_variant_raises_actual_theme_variant_changed_once() {
    let _app = UnitTestApplication::start(TestServices::default());
    let application = Application::current().unwrap();
    application.set_requested_theme_variant(Some(ThemeVariant::dark()));

    let raised = Rc::new(Cell::new(0));
    let r = raised.clone();
    application.actual_theme_variant_changed(move || r.set(r.get() + 1)).detach();

    // The application is a theme variant root: the default variant resolves
    // to the variant of the platform (light) in one step.
    application.set_requested_theme_variant(Some(ThemeVariant::default()));

    assert_eq!(raised.get(), 1);
    assert_eq!(application.actual_theme_variant(), Some(ThemeVariant::light()));
}

#[test]
fn current_is_the_application_of_the_scope() {
    assert!(Application::current().is_none());

    {
        let _app = UnitTestApplication::start(TestServices::default());
        let application = Application::current().unwrap();

        assert!(application.is::<UnitTestApplication>());
        assert!(UnitTestApplication::current().is_some());
        assert_eq!(application.name().as_deref(), Some("FerroUI Application"));
    }

    assert!(Application::current().is_none());
}

#[test]
fn name_property_reads_and_writes_the_name() {
    let application = Application::new();
    let changes = Rc::new(Cell::new(0));

    let c = changes.clone();
    let id = Application::name_property().id();
    application.property_changed(move |e| {
        if e.property().id() == id {
            c.set(c.get() + 1);
        }
    }).detach();
    application.set_name(Some("Test".to_string()));

    assert_eq!(application.name().as_deref(), Some("Test"));
    assert_eq!(application.get_direct_value(Application::name_property()).as_deref(), Some("Test"));
    assert_eq!(changes.get(), 1);
}

#[test]
fn data_context_can_be_set() {
    let application = Application::new();
    assert!(application.data_context().is_none());

    application.set_data_context(Some(Rc::new("Test".to_string())));

    let value = application.data_context().unwrap();
    assert_eq!((*value).as_any().downcast_ref::<String>().map(String::as_str), Some("Test"));
}

#[test]
fn resources_are_found_in_the_dictionary_and_then_in_the_styles() {
    let application = Application::new();
    let key = ResourceKey::from("foo");
    assert!(!application.has_resources());
    assert!(application.try_get_resource(&key, None).is_none());

    application.styles().resources().add_value("foo", 1_i32);
    assert!(application.has_resources());
    assert!(application.try_get_resource(&key, None).is_some());

    application.resources().add_value("foo", 2_i32);
    let value = application.try_get_resource(&key, None).unwrap().unwrap();
    assert_eq!((*value).as_any().downcast_ref::<i32>(), Some(&2));

    // The interface handle sees the same resources.
    assert!(application.as_resource_host().try_get_resource(&key, None).is_some());
}

#[test]
fn replacing_resources_moves_the_owner() {
    let application = Application::new();
    let old = application.resources();
    assert!(old.owner().is_some());

    let new = ferroui_base::controls::ResourceDictionary::new();
    application.set_resources(new.clone());

    assert!(old.owner().is_none());
    assert!(new.owner().is_some());
    assert!(application.resources().ptr_eq(&new));
}

#[test]
fn global_styles_added_and_removed_are_raised() {
    let application = Application::new();
    let global = application.as_global_styles();
    let added = Rc::new(Cell::new(0));
    let removed = Rc::new(Cell::new(0));

    let a = added.clone();
    let subscription = global.global_styles_added(Rc::new(move |styles: &[Rc<dyn IStyle>]| a.set(a.get() + styles.len())));
    let r = removed.clone();
    global.global_styles_removed(Rc::new(move |styles: &[Rc<dyn IStyle>]| r.set(r.get() + styles.len())));

    assert!(!application.is_styles_initialized());
    assert!(!global.is_styles_initialized());

    let style = Style::new();
    application.styles().add(style.clone());

    assert!(global.is_styles_initialized());
    assert!(global.styling_parent().is_none());
    assert_eq!(added.get(), 1);
    assert_eq!(removed.get(), 0);

    application.styles().remove(style.clone());
    assert_eq!(removed.get(), 1);

    subscription.dispose();
    application.styles().add(style);
    assert_eq!(added.get(), 1);
}

#[test]
fn data_templates_are_created_lazily() {
    let application = Application::new();
    let host = application.as_global_data_templates();

    assert!(!application.is_data_templates_initialized());
    assert!(!host.is_data_templates_initialized());

    assert_eq!(application.data_templates().count(), 0);

    assert!(application.is_data_templates_initialized());
    assert!(host.is_data_templates_initialized());
    assert!(host.data_templates() == application.data_templates());
}

struct TestLifetime;

impl IApplicationLifetime for TestLifetime {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[test]
fn register_services_binds_the_application_services() {
    let _dispatcher = Dispatcher::unit_test_scope();
    let scope = FerroLocator::enter_scope();
    let application = Application::new();
    application.set_application_lifetime(Some(Rc::new(TestLifetime)));

    application.register_services();

    let locator = FerroLocator::current();
    assert!(locator.get_service::<dyn IAccessKeyHandler>().is_some());
    assert!(locator.get_service::<dyn IKeyboardNavigationHandler>().is_some());
    assert!(locator.get_service::<dyn ferroui_base::input::raw::IDragDropDevice>().is_some());
    assert!(locator.get_service::<dyn IInputManager>().is_some());
    assert!(locator.get_service::<dyn IGlobalClock>().is_some());
    assert!(locator.get_service::<dyn IGlobalDataTemplates>().is_some());
    assert!(application.input_manager().is_some());
    assert_eq!(application.actual_theme_variant(), Some(ThemeVariant::light()));

    // Every interface handle of the application is the same object.
    let global_styles = locator.get_service::<dyn IGlobalStyles>().unwrap();
    assert!(std::ptr::addr_eq(Rc::as_ptr(&global_styles), Rc::as_ptr(&application.as_global_styles())));
    let theme_variant_host = locator.get_service::<dyn IThemeVariantHost>().unwrap();
    assert!(std::ptr::addr_eq(Rc::as_ptr(&theme_variant_host), Rc::as_ptr(&application.as_resource_host())));

    // Access key handlers and keyboard navigation handlers are transient.
    let a = locator.get_service::<dyn IAccessKeyHandler>().unwrap();
    let b = locator.get_service::<dyn IAccessKeyHandler>().unwrap();
    assert!(!Rc::ptr_eq(&a, &b));

    assert!(application.application_lifetime().is_some());
    scope.dispose();
}

#[test]
#[should_panic(expected = "It's not possible to change ApplicationLifetime after Application was initialized.")]
fn application_lifetime_cannot_be_changed_after_the_services_are_registered() {
    let _dispatcher = Dispatcher::unit_test_scope();
    let _scope = FerroLocator::enter_scope();
    let application = Application::new();
    application.register_services();

    application.set_application_lifetime(Some(Rc::new(TestLifetime)));
}

#[test]
fn try_get_feature_returns_the_supported_features_only() {
    let _app = UnitTestApplication::start(TestServices::default());
    let application = Application::current().unwrap();

    assert!(application.platform_settings().is_some());
    assert!(application.try_get::<dyn IPlatformSettings>().is_some());
    assert!(application.as_optional_feature_provider().try_get::<dyn IPlatformSettings>().is_some());
    // Registered with the locator, but not a feature of the application.
    assert!(FerroLocator::current().get_service::<dyn IGlobalStyles>().is_some());
    assert!(application.try_get_feature(TypeId::of::<dyn IGlobalStyles>()).is_none());
}

#[test]
fn unit_test_application_registers_the_test_services() {
    let outer = FerroLocator::current_mutable();
    {
        let app = UnitTestApplication::start(TestServices::real_focus());
        let locator = FerroLocator::current();

        assert!(locator.get_service::<dyn IInputManager>().is_some());
        assert!(locator.get_service::<dyn IKeyboardNavigationHandler>().is_some());
        assert!(locator.get_service::<dyn ferroui_base::input::IKeyboardDevice>().is_some());
        assert!(locator.get_service::<dyn ferroui_base::platform::IAssetLoader>().is_some());
        assert!(locator.get_service::<dyn IAccessKeyHandler>().is_none());
        assert!(locator.get_service::<dyn IGlobalClock>().is_none());
        assert!(UnitTestApplication::current().unwrap().services().input_manager.is_some());

        app.dispose();
        assert!(Application::current().is_none());
        // Disposing twice (and dropping afterwards) does nothing.
        app.dispose();
    }
    assert!(Rc::ptr_eq(&outer, &FerroLocator::current_mutable()));
}

#[test]
fn unit_test_application_adds_the_theme_to_the_styles() {
    let theme = || -> Rc<dyn IStyle> {
        let theme = Style::new();
        theme.children().add(Style::new());
        theme.children().add(Style::new());
        theme.into()
    };
    let _app = UnitTestApplication::start(TestServices::default().with_theme(theme));

    // The children of a style theme are added, not the theme itself.
    assert_eq!(Application::current().unwrap().styles().count(), 2);
}

/// Variants with one key are equal, and each finds what the variant has that it inherits from: what the application remembers for one is no answer for the other.
#[test]
fn what_one_theme_variant_finds_is_no_answer_for_another_one_with_its_key() {
    let _app = UnitTestApplication::start(TestServices::default());
    let application = Application::current().unwrap();
    let keys = [ResourceKey::from("Accent"), ResourceKey::Type(crate::Border::TYPE)];
    for (variant, value) in [(ThemeVariant::light(), 1), (ThemeVariant::dark(), 2)] {
        let themed = ResourceDictionary::new();
        keys.iter().for_each(|key| themed.add(key.clone(), Some(Rc::new(value) as BoxedValue)));
        application.resources().theme_dictionaries().add(variant, themed.into());
    }
    let named = |parent: ThemeVariant| ThemeVariant::new("Contrast", Some(parent));
    let (light, dark) = (named(ThemeVariant::light()), named(ThemeVariant::dark()));
    assert!(light == dark);
    let host = application.as_resource_host();
    let number = |value: Option<BoxedValue>| value.and_then(|value| value.downcast_ref::<i32>().copied());
    for _ in 0..2 {
        for (variant, expected) in [(&light, Some(1)), (&dark, Some(2))] {
            for key in &keys {
                assert_eq!(number(host.try_get_resource(key, Some(variant)).flatten()), expected, "{key}");
            }
            let converted = host.try_get_cached_resource_for_target(&keys[0], Some(variant), ValueType::of::<i32>(), |value| value);
            assert_eq!(number(converted.and_then(|(value, _)| value)), expected);
        }
    }
}

/// An application that defines a resource of its theme again finds the one of the theme while its own is built. That is the answer of this moment alone:
/// its own resource is found from then on. A resource that is made for each question is another one each time.
#[test]
fn a_resource_of_the_theme_that_the_application_defines_again_is_its_own() {
    fn find(key: impl Into<ResourceKey>) -> Option<BoxedValue> {
        Application::current()?.as_resource_host().try_get_resource(&key.into(), None).flatten()
    }
    fn number(value: Option<BoxedValue>) -> Option<i32> {
        value.and_then(|value| value.downcast_ref::<i32>().copied())
    }
    struct ForEach;
    impl IDeferredContent for ForEach {
        fn build(&self, _: Option<&Rc<dyn IServiceProvider>>) -> Option<BoxedValue> {
            Some(Rc::new(7))
        }
    }

    let _app = UnitTestApplication::start(TestServices::default());
    let application = Application::current().unwrap();
    let theme = Styles::new();
    theme.resources().add(crate::Border::TYPE, Some(Rc::new(ControlTheme::for_type::<crate::Border>()) as BoxedValue));
    ["Accent", "Typed"].into_iter().for_each(|key| theme.resources().add(key, Some(Rc::new(1) as BoxedValue)));
    application.styles().add(theme);
    application.resources().add_deferred_fn(crate::Border::TYPE, |_| {
        let again = ControlTheme::for_type::<crate::Border>();
        again.set_based_on(find(crate::Border::TYPE)?.downcast_ref::<Ref<ControlTheme>>().cloned());
        Some(Rc::new(again))
    });
    for key in ["Accent", "Typed"] {
        application.resources().add_deferred_fn(key, move |_| Some(Rc::new(number(find(key))? + 1)));
    }
    application.resources().add_not_shared_deferred("ForEach", Rc::new(ForEach));
    let host = application.as_resource_host();
    let mut last: Option<BoxedValue> = None;
    for _ in 0..3 {
        let theme = find(crate::Border::TYPE).and_then(|found| found.downcast_ref::<Ref<ControlTheme>>().cloned());
        assert!(theme.is_some_and(|theme| theme.based_on().is_some()));
        assert_eq!(number(find("Accent")), Some(2));
        let typed = host.try_get_cached_resource_for_target(&"Typed".into(), None, ValueType::of::<i32>(), |value| value);
        assert_eq!(number(typed.and_then(|(value, _)| value)), Some(2));
        let made = find("ForEach").expect("made");
        assert!(!last.replace(made.clone()).is_some_and(|last| Rc::ptr_eq(&last, &made)));
    }
}

#[test]
fn unit_test_application_runs_pending_jobs_when_disposed() {
    let ran = Rc::new(Cell::new(false));
    {
        let _app = UnitTestApplication::start(TestServices::default());
        let r = ran.clone();
        Dispatcher::ui_thread().post_local(move || r.set(true), ferroui_base::threading::DispatcherPriority::DEFAULT);
        assert!(!ran.get());
    }
    assert!(ran.get());
}

/// A user-defined application class overrides the virtual members.
#[repr(C)]
struct CountingApplication {
    base: Application,
    initialized: Cell<u32>,
}

ferroui_base::ferro_class!(CountingApplication: Application);
ferroui_base::ferro_impl_classes!(CountingApplication: ferroui_base::FerroObjectImpl);

#[ferroui_base::ferro_override]
impl ApplicationImpl for CountingApplication {
    fn initialize(this: &Self) {
        Self::parent_initialize(this);
        this.initialized.set(this.initialized.get() + 1);
    }
}

#[test]
fn virtual_members_can_be_overridden() {
    let application =
        ferroui_base::instantiate(CountingApplication { base: Application::construct(), initialized: Cell::new(0) });
    let base: ferroui_base::Ref<Application> = application.clone().upcast();

    base.initialize();
    base.on_framework_initialization_completed();

    assert_eq!(application.initialized.get(), 1);
}

#[test]
fn type_key_lookups_follow_changes_of_the_application_resources() {
    // The application keeps the results of its type-key lookups (control themes): a lookup that
    // found nothing must find what is added later, and stop finding what is removed.
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let application = Application::current().expect("the application");
    let key = ResourceKey::Type(crate::StackPanel::TYPE);
    assert!(application.try_get_resource(&key, None).is_none());
    let value: ferroui_base::BoxedValue = std::rc::Rc::new(42_i32);
    application.resources().add_value(key.clone(), value);
    assert!(application.try_get_resource(&key, None).flatten().is_some(), "the added resource");
    application.resources().remove(&key);
    assert!(application.try_get_resource(&key, None).is_none());
}

// System high contrast (#560, docs/porting/winui-calculator-gaps.md, section 7.2): not from
// upstream, which has no high contrast variant.

fn high_contrast_values(variant: PlatformThemeVariant) -> PlatformColorValues {
    PlatformColorValues::new()
        .with_theme_variant(variant)
        .with_contrast_preference(ferroui_base::platform::ColorContrastPreference::High)
}

fn start_with_simulated_settings(
) -> (UnitTestApplicationScope, Rc<DefaultPlatformSettings>, ferroui_base::Ref<Application>) {
    let settings = Rc::new(DefaultPlatformSettings::new());
    let scope = UnitTestApplication::start(TestServices::default().with_platform_settings(settings.clone()));
    let application = Application::current().expect("an application");
    (scope, settings, application)
}

#[test]
fn system_high_contrast_selects_nothing_without_a_high_contrast_variant() {
    let (_app, settings, application) = start_with_simulated_settings();
    ThemeVariant::set_high_contrast_variant(None);

    settings.set_color_values(high_contrast_values(PlatformThemeVariant::Dark));
    assert_eq!(application.actual_theme_variant(), Some(ThemeVariant::dark()));
}

#[test]
fn system_high_contrast_selects_the_high_contrast_variant_of_the_theme_and_follows_it_live() {
    let (_app, settings, application) = start_with_simulated_settings();
    let high_contrast = ThemeVariant::new("TestHighContrast", Some(ThemeVariant::dark()));
    ThemeVariant::set_high_contrast_variant(Some(high_contrast.clone()));
    assert_eq!(application.actual_theme_variant(), Some(ThemeVariant::light()));

    settings.set_color_values(high_contrast_values(PlatformThemeVariant::Light));
    assert_eq!(application.actual_theme_variant(), Some(high_contrast.clone()));

    // Decision D10: system high contrast overrides a requested light or dark variant, as WinUI.
    application.set_requested_theme_variant(Some(ThemeVariant::dark()));
    assert_eq!(application.actual_theme_variant(), Some(high_contrast.clone()));
    // A variant of the application's own is kept.
    let custom = ThemeVariant::new("Custom", None);
    application.set_requested_theme_variant(Some(custom.clone()));
    assert_eq!(application.actual_theme_variant(), Some(custom));
    application.set_requested_theme_variant(Some(ThemeVariant::default()));
    assert_eq!(application.actual_theme_variant(), Some(high_contrast.clone()));

    // High contrast turned off: the platform's variant again.
    settings.set_color_values(PlatformColorValues::new().with_theme_variant(PlatformThemeVariant::Dark));
    assert_eq!(application.actual_theme_variant(), Some(ThemeVariant::dark()));

    ThemeVariant::set_high_contrast_variant(None);
}

#[test]
fn system_high_contrast_overrides_a_local_window_theme_choice() {
    let settings = Rc::new(DefaultPlatformSettings::new());
    let _app = UnitTestApplication::start(TestServices::styled_window().with_platform_settings(settings.clone()));
    let application = Application::current().expect("the application");
    FerroLocator::current_mutable()
        .bind::<dyn IThemeVariantHost>()
        .to_constant(application.as_theme_variant_host());
    let high_contrast = Some(ThemeVariant::new("TestHighContrast", Some(ThemeVariant::dark())));
    ThemeVariant::set_high_contrast_variant(high_contrast.clone());

    let window = crate::Window::new();
    let following_window = crate::Window::new();
    window.show();
    following_window.show();
    let light = Some(ThemeVariant::light());
    let dark = Some(ThemeVariant::dark());
    window.set_requested_theme_variant(dark.clone());
    assert_eq!(window.actual_theme_variant(), dark);
    assert_eq!(following_window.actual_theme_variant(), light);

    settings.set_color_values(high_contrast_values(PlatformThemeVariant::Dark));
    assert_eq!(window.actual_theme_variant(), high_contrast);
    assert_eq!(following_window.actual_theme_variant(), high_contrast);
    window.set_requested_theme_variant(light.clone());
    assert_eq!(window.actual_theme_variant(), high_contrast);
    assert_eq!(window.requested_theme_variant(), light);
    settings.set_color_values(PlatformColorValues::new().with_theme_variant(PlatformThemeVariant::Dark));
    assert_eq!(window.actual_theme_variant(), light);
    assert_eq!(following_window.actual_theme_variant(), dark);

    let custom = ThemeVariant::new("Custom", None);
    window.set_requested_theme_variant(Some(custom.clone()));
    settings.set_color_values(high_contrast_values(PlatformThemeVariant::Dark));
    assert_eq!(window.actual_theme_variant(), Some(custom));
    window.set_requested_theme_variant(Some(ThemeVariant::default()));
    assert_eq!(window.actual_theme_variant(), high_contrast);
    settings.set_color_values(PlatformColorValues::new());
    application.set_requested_theme_variant(dark.clone());
    assert_eq!(window.actual_theme_variant(), dark);
    assert_eq!(following_window.actual_theme_variant(), dark);

    window.close();
    following_window.close();
    ThemeVariant::set_high_contrast_variant(None);
}

#[test]
fn a_high_contrast_variant_set_while_high_contrast_is_on_applies_at_once() {
    let (_app, settings, application) = start_with_simulated_settings();
    settings.set_color_values(high_contrast_values(PlatformThemeVariant::Dark));
    assert_eq!(application.actual_theme_variant(), Some(ThemeVariant::dark()));

    let high_contrast = ThemeVariant::new("TestHighContrast", Some(ThemeVariant::dark()));
    ThemeVariant::set_high_contrast_variant(Some(high_contrast.clone()));
    assert_eq!(application.actual_theme_variant(), Some(high_contrast));

    ThemeVariant::set_high_contrast_variant(None);
    assert_eq!(application.actual_theme_variant(), Some(ThemeVariant::dark()));
}

#[test]
fn the_frame_of_the_high_contrast_variant_follows_the_system_colors() {
    use ferroui_base::platform::SystemColors;
    let (_app, settings, _application) = start_with_simulated_settings();
    let high_contrast = ThemeVariant::new("TestHighContrast", Some(ThemeVariant::dark()));
    ThemeVariant::set_high_contrast_variant(Some(high_contrast.clone()));

    // Without system colours: the platform's variant.
    settings.set_color_values(high_contrast_values(PlatformThemeVariant::Light));
    assert_eq!(ThemeVariant::frame_theme_variant(Some(&high_contrast)), Some(PlatformThemeVariant::Light));
    // With them: the brightness of the window colour ("High Contrast White" is light).
    let white =
        high_contrast_values(PlatformThemeVariant::Dark).with_system_colors(Some(SystemColors::high_contrast_white()));
    settings.set_color_values(white);
    assert_eq!(ThemeVariant::frame_theme_variant(Some(&high_contrast)), Some(PlatformThemeVariant::Light));
    let black = white.with_system_colors(Some(SystemColors::high_contrast_black()));
    settings.set_color_values(black);
    assert_eq!(ThemeVariant::frame_theme_variant(Some(&high_contrast)), Some(PlatformThemeVariant::Dark));
    // Other variants as before.
    assert_eq!(ThemeVariant::frame_theme_variant(Some(&ThemeVariant::light())), Some(PlatformThemeVariant::Light));
    assert_eq!(ThemeVariant::frame_theme_variant(None), None);

    ThemeVariant::set_high_contrast_variant(None);
}

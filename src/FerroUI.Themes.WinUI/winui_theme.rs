//! The class of the document `WinUITheme.xaml`: the WinUI theme
//! (docs/porting/winui-theme.md, section 3).
//!
//! The class has the public surface of `FluentTheme` of `ferroui-themes-fluent` where it applies:
//! it is a styles collection constructed from its compiled document, with a density style whose
//! compact resources are looked up first. It has no colour palettes (WinUI has none); it adds the
//! high contrast theme variant of WinUI, which the theme dictionaries of its documents are keyed
//! by.

use crate::register_types::register_types;
use ferroui_base::controls::{
    IResourceNode, IResourceProvider, ResourceDictionary, ResourceHostRef, ResourceKey, ResourceValue,
    ResourcesChangedEventArgs,
};
use ferroui_base::metadata::{from_markup_value, IServiceProvider};
use ferroui_base::reactive::IDisposable;
use ferroui_base::styling::{IStyle, Styles, ThemeVariant};
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_markup_enum, ferro_properties, instantiate, BoxedValue, DirectProperty,
    FerroObject, FerroObjectImpl, FerroObjectImplExt, FerroProperty, FerroPropertyChangedEventArgs, Ref,
};
use ferroui_markup_xaml::xaml_il::runtime::compiled as rt;
use ferroui_markup_xaml::XamlLoadError;
use std::cell::{Cell, OnceCell};
use std::rc::Rc;

ferroui_base::ferro_thread_local! {
    /// The high contrast variant: the theme dictionaries `HighContrast` of WinUI.
    static HIGH_CONTRAST: ThemeVariant = ThemeVariant::new("HighContrast", Some(ThemeVariant::dark()));
    /// The number of themes of the UI thread that are in use (they have an owner) and follow
    /// the contrast setting of the system: the high contrast variant of the theme is the high
    /// contrast variant of the UI thread while it is not zero.
    static SYSTEM_HIGH_CONTRAST_USERS: Cell<usize> = const { Cell::new(0) };
}

/// How much space the controls of the WinUI theme take: the normal density, or the compact one of
/// WinUI (`compact_themeresources.xaml`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum DensityStyle {
    #[default]
    Normal,
    Compact,
}

ferro_markup_enum!(DensityStyle { Normal, Compact }, { namespace: "FerroUI.Themes.WinUI" });

/// Includes the WinUI theme in an application.
#[repr(C)]
pub struct WinUITheme {
    base: Styles,
    compact_styles: OnceCell<Ref<ResourceDictionary>>,
    density_style: Cell<DensityStyle>,
    use_system_high_contrast: Cell<bool>,
    /// Whether the theme counts in `SYSTEM_HIGH_CONTRAST_USERS`.
    follows_system_high_contrast: Cell<bool>,
    /// The type keys of the control themes the units of the theme leave out, for the diagnostic of
    /// a lookup that misses one (#568, step 3). Debug builds only.
    #[cfg(debug_assertions)]
    trimmed: std::cell::RefCell<Vec<&'static str>>,
}

ferro_class!(WinUITheme: Styles);
// The constructors of the type information (and of a load by URI) apply the units the application
// registered, never the table of all units by name: the type information is reachable from every
// construction, and naming the table there would keep every unit (#568, step 3). Compiled markup
// constructs the class with `new()` (`T::new()` by convention), or with `with_parts` when the
// application trims its themes.
ferro_class_info!(WinUITheme {
    new: WinUITheme::with_registered_parts_default,
    interfaces: [
        Rc<dyn IStyle> => WinUITheme::style_of,
        Rc<dyn IResourceProvider> => WinUITheme::resource_provider_of,
    ],
    markup: {
        constructors: [(Option<Rc<dyn IServiceProvider>>) => WinUITheme::with_registered_parts],
        fields: [HighContrast: ThemeVariant => WinUITheme::high_contrast],
    },
});

impl FerroObjectImpl for WinUITheme {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);

        if change.property() == Self::density_style_property().as_property() {
            if let Some(owner) = this.owner() {
                owner.notify_hosted_resources_changed(ResourcesChangedEventArgs::create());
            }
        } else if change.property() == Self::use_system_high_contrast_property().as_property() {
            this.update_system_high_contrast();
        }
    }
}

ferro_properties! {
    impl WinUITheme {
        /// Defines the `DensityStyle` property.
        pub fn density_style_property() -> DirectProperty<WinUITheme, DensityStyle> {
            FerroProperty::register_direct::<WinUITheme, _>(
                "DensityStyle",
                |o| o.density_style(),
                Some(|o, v| o.set_density_style(v)),
                DensityStyle::Normal,
            )
        }

        /// Defines the `UseSystemHighContrast` property.
        pub fn use_system_high_contrast_property() -> DirectProperty<WinUITheme, bool> {
            FerroProperty::register_direct::<WinUITheme, _>(
                "UseSystemHighContrast",
                |o| o.use_system_high_contrast(),
                Some(|o, v| o.set_use_system_high_contrast(v)),
                true,
            )
        }
    }
}

impl WinUITheme {
    /// The URI of the document of the class.
    pub const DOCUMENT_URI: &'static str = "ferres://FerroUI.Themes.WinUI/WinUITheme.xaml";

    /// The high contrast theme variant of the theme: the `HighContrast` theme dictionaries of
    /// WinUI. Request it like the light and dark variants
    /// (`window.set_requested_theme_variant(Some(WinUITheme::high_contrast()))`, or
    /// `RequestedThemeVariant="{x:Static winui:WinUITheme.HighContrast}"` in markup). It inherits
    /// the dark variant, which the platform is told of (the colours of its dictionaries are the
    /// ones of the "High Contrast Black" theme of Windows).
    pub fn high_contrast() -> ThemeVariant {
        HIGH_CONTRAST.with(Clone::clone)
    }

    /// Field initialisation; see [`Styles::construct`]. Registers the
    /// acrylic of the theme for the prewarm of the GPU programs, made after
    /// the first frame of a window rather than when a pane, a flyout or a
    /// menu first shows the material (#437).
    pub fn construct() -> Self {
        ferroui_base::media::AcrylicBrush::register_effect_prewarm();
        Self {
            base: Styles::construct(),
            compact_styles: OnceCell::new(),
            density_style: Cell::new(DensityStyle::Normal),
            use_system_high_contrast: Cell::new(true),
            follows_system_high_contrast: Cell::new(false),
            #[cfg(debug_assertions)]
            trimmed: std::cell::RefCell::new(Vec::new()),
        }
    }

    /// Creates the theme.
    ///
    /// # Panics
    /// Panics if the documents of the theme fail to load.
    pub fn new() -> Ref<Self> {
        Self::with_service_provider(None)
    }

    /// Creates the theme; `sp` is the parent's service provider.
    ///
    /// The full theme: every unit of its compiled markup. A later load of the theme by URI gets the
    /// full theme too, unless the application registered the units it keeps.
    ///
    /// # Panics
    /// Panics if the documents of the theme fail to load, or if the loaded
    /// document lacks the compact styles.
    pub fn with_service_provider(sp: Option<Rc<dyn IServiceProvider>>) -> Ref<Self> {
        let parts = crate::compiled_xaml::THEME_UNITS;
        rt::register_theme_parts_if_absent(crate::compiled_xaml::THEME_CLASS, parts);
        Self::with_parts(sp, parts)
    }

    /// Creates the theme from some of the units of its compiled markup (#568, step 3 of
    /// docs/porting/theme-trimming.md); `sp` is the parent's service provider.
    ///
    /// `parts` are units of `crate::compiled_xaml::THEME_UNITS`, in canonical order (ascending
    /// indices), with the ambient unit (index 0) first: the table an application's build writes
    /// when it trims its themes (the default; `[package.metadata.ferroui] theme-trimming = false`
    /// turns it off). The theme
    /// applies those units, at the places of the full theme and in its order; a unit that `parts`
    /// leaves out adds nothing. Only the units named are linked into the application. In debug
    /// builds a lookup of a control theme that `parts` left out logs once that it was trimmed.
    ///
    /// # Panics
    /// Panics if the documents of the theme fail to load, or if the loaded
    /// document lacks the compact styles (`parts` without the ambient unit).
    pub fn with_parts(sp: Option<Rc<dyn IServiceProvider>>, parts: rt::ThemeParts) -> Ref<Self> {
        let this = instantiate(Self::construct());
        if let Err(error) = Self::load(sp, &this, parts) {
            panic!("{error}");
        }
        #[cfg(debug_assertions)]
        {
            *this.trimmed.borrow_mut() = rt::trimmed_type_keys(crate::compiled_xaml::THEME_UNIT_TYPE_KEYS, parts);
        }

        let compact_styles = this.get_and_remove("CompactStyles");
        let compact_styles = from_markup_value::<Ref<ResourceDictionary>>(&Some(compact_styles.clone()))
            .unwrap_or_else(|| {
                panic!("Unable to cast object of type '{}' to type 'ResourceDictionary'.", (*compact_styles).type_name())
            });
        let _ = this.compact_styles.set(compact_styles);

        // The theme follows the contrast setting of the system while it is in use.
        let weak = this.downgrade();
        let _ = this.owner_changed(move || {
            if let Some(this) = weak.upgrade() {
                this.update_system_high_contrast();
            }
        });

        this
    }

    /// Creates the theme with the units the application registered (#568, step 3): the
    /// constructor of a load by URI and of the type information. Every unit when the build has
    /// `ferroui-base/full-themes`, else the parts the application registered
    /// (`rt::register_theme_parts`), else the full theme if one was constructed before, else the
    /// ambient unit alone.
    #[doc(hidden)]
    pub fn with_registered_parts(sp: Option<Rc<dyn IServiceProvider>>) -> Ref<Self> {
        Self::with_parts(sp, crate::compiled_xaml::registered_theme_units())
    }

    /// [`with_registered_parts`](Self::with_registered_parts) without a service provider: the
    /// default constructor of the type information.
    #[doc(hidden)]
    pub fn with_registered_parts_default() -> Ref<Self> {
        Self::with_registered_parts(None)
    }

    fn get_and_remove(&self, key: &str) -> BoxedValue {
        let resources = self.resources();
        let key = ResourceKey::from(key);
        let value = resources
            .try_get_value(&key)
            .flatten()
            .unwrap_or_else(|| panic!("Key {} was not found in the resources", key.as_str().unwrap_or_default()));
        resources.remove(&key);
        value
    }

    /// The density style of the theme (normal, compact).
    pub fn density_style(&self) -> DensityStyle {
        self.density_style.get()
    }

    pub fn set_density_style(&self, value: DensityStyle) {
        self.set_and_raise_cell(Self::density_style_property(), &self.density_style, value);
    }

    /// Whether the theme follows the contrast setting of the system (WinUI's behaviour, the
    /// default): while the theme is in use (in the styles of the application or of an element)
    /// and the platform asks for high contrast, the application and the top levels resolve to
    /// the [high contrast variant](Self::high_contrast), whatever variant they request, and the
    /// system colours come from the platform (`Accents/SystemColors`). With `false` the variant
    /// applies only where an application requests it. A FerroUI addition (WinUI always follows
    /// the system).
    pub fn use_system_high_contrast(&self) -> bool {
        self.use_system_high_contrast.get()
    }

    pub fn set_use_system_high_contrast(&self, value: bool) {
        self.set_and_raise_cell(Self::use_system_high_contrast_property(), &self.use_system_high_contrast, value);
    }

    /// Counts the theme in, or out of, the themes that follow the contrast setting of the
    /// system, and sets the high contrast variant of the UI thread when the first one comes and
    /// removes it when the last one goes.
    fn update_system_high_contrast(&self) {
        let follows = self.use_system_high_contrast.get() && self.owner().is_some();
        if follows == self.follows_system_high_contrast.replace(follows) {
            return;
        }
        let users = SYSTEM_HIGH_CONTRAST_USERS.with(|users| {
            let count = if follows { users.get() + 1 } else { users.get().saturating_sub(1) };
            users.set(count);
            count
        });
        if follows && users == 1 {
            ThemeVariant::set_high_contrast_variant(Some(Self::high_contrast()));
        } else if !follows && users == 0 && ThemeVariant::high_contrast_variant() == Some(Self::high_contrast()) {
            ThemeVariant::set_high_contrast_variant(None);
        }
    }

    /// Tries to find a resource within the theme: the compact resources are
    /// checked first when the density style is compact.
    pub fn try_get_resource(&self, key: &ResourceKey, theme: Option<&ThemeVariant>) -> Option<ResourceValue> {
        if self.density_style.get() == DensityStyle::Compact {
            if let Some(value) = self.compact_styles.get().and_then(|styles| styles.try_get_resource(key, theme)) {
                return Some(value);
            }
        }

        let styles: &Styles = self;
        let found = styles.try_get_resource(key, theme);
        #[cfg(debug_assertions)]
        if found.is_none() {
            rt::report_trimmed_theme("WinUI", key, &self.trimmed.borrow());
        }
        found
    }

    #[doc(hidden)]
    pub fn resource_key_variance(&self, key: &ResourceKey) -> (bool, bool) {
        if self.density_style.get() == DensityStyle::Compact {
            if let Some(styles) = self.compact_styles.get() {
                let (contains, varies) = styles.resource_key_variance(key);
                if varies {
                    return (true, true);
                }
                if contains {
                    return (true, false);
                }
            }
        }
        let styles: &Styles = self;
        styles.resource_key_variance(key)
    }

    #[doc(hidden)]
    pub fn may_vary_by_theme(&self, key: &ResourceKey) -> bool {
        self.resource_key_variance(key).1
    }

    #[doc(hidden)]
    pub fn try_get_resource_with_variance(
        &self,
        key: &ResourceKey,
        theme: Option<&ThemeVariant>,
    ) -> Option<(ResourceValue, bool)> {
        let mut saw_theme_dicts = false;
        if self.density_style.get() == DensityStyle::Compact {
            if let Some(styles) = self.compact_styles.get() {
                if let Some((value, inv)) = styles.try_get_resource_with_variance(key, theme) {
                    return Some((value, inv));
                }
                saw_theme_dicts = styles.resource_key_variance(key).1;
            }
        }

        let styles: &Styles = self;
        let found = styles
            .try_get_resource_with_variance(key, theme)
            .map(|(value, inv)| (value, inv && !saw_theme_dicts));
        #[cfg(debug_assertions)]
        if found.is_none() {
            rt::report_trimmed_theme("WinUI", key, &self.trimmed.borrow());
        }
        found
    }

    /// The theme as a style, for the style collections of applications and
    /// elements (`application.styles().add(theme.as_style())`).
    pub fn as_style(&self) -> Rc<dyn IStyle> {
        Rc::new(WinUIThemeHandle(self.to_ref()))
    }

    /// The theme as a resource provider.
    pub fn as_resource_provider(&self) -> Rc<dyn IResourceProvider> {
        Rc::new(WinUIThemeHandle(self.to_ref()))
    }

    fn style_of(this: Ref<Self>) -> Rc<dyn IStyle> {
        Rc::new(WinUIThemeHandle(this))
    }

    fn resource_provider_of(this: Ref<Self>) -> Rc<dyn IResourceProvider> {
        Rc::new(WinUIThemeHandle(this))
    }

    /// Populates `this` from the document of the class with the compiled
    /// markup (`compiled_xaml.rs`): the document compiled with every document
    /// it includes as one group, exactly as the run-time loader loads it, with
    /// the units `parts`.
    fn load(sp: Option<Rc<dyn IServiceProvider>>, this: &Ref<Self>, parts: rt::ThemeParts) -> Result<(), XamlLoadError> {
        register_types();
        crate::compiled_xaml::populate_with_parts(sp, this, parts)
    }
}

/// The style and resource provider interfaces of the theme: those of a
/// styles collection, with the resource lookup of the theme.
struct WinUIThemeHandle(Ref<WinUITheme>);

impl IResourceNode for WinUIThemeHandle {
    fn reference_id(&self) -> *const () {
        let object: &FerroObject = &self.0;
        object as *const FerroObject as *const ()
    }

    fn has_resources(&self) -> bool {
        self.0.has_resources()
    }

    fn try_get_resource(&self, key: &ResourceKey, theme: Option<&ThemeVariant>) -> Option<ResourceValue> {
        self.0.try_get_resource(key, theme)
    }

    fn resource_key_variance(&self, key: (&ResourceKey,)) -> (bool, bool) {
        self.0.resource_key_variance(key.0)
    }

    fn try_get_resource_with_variance(
        &self,
        key: &ResourceKey,
        theme: Option<&ThemeVariant>,
    ) -> Option<(ResourceValue, bool)> {
        self.0.try_get_resource_with_variance(key, theme)
    }
}

impl IResourceProvider for WinUIThemeHandle {
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }

    fn owner(&self) -> Option<ResourceHostRef> {
        self.0.owner()
    }

    fn owner_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.0.owner_changed(move || handler())
    }

    fn add_owner(&self, owner: &ResourceHostRef) {
        self.0.add_owner(owner)
    }

    fn remove_owner(&self, owner: &ResourceHostRef) {
        self.0.remove_owner(owner)
    }

    fn as_object(&self) -> Option<&FerroObject> {
        Some(&self.0)
    }
}

impl IStyle for WinUIThemeHandle {
    fn children(&self) -> Rc<Vec<Rc<dyn IStyle>>> {
        self.0.snapshot()
    }

    fn as_object(&self) -> Option<&FerroObject> {
        Some(&self.0)
    }

    fn as_resource_provider(&self) -> Option<&dyn IResourceProvider> {
        Some(self)
    }
}

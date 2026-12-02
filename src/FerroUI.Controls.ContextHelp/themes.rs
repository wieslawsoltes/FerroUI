//! The styles of the crate for each theme as classes an application constructs in code, as the
//! other control libraries have them (#1549, item 3).
//!
//! `<StyleInclude Source="ferres://FerroUI.Controls.ContextHelp/Themes/WinUI/WinUI.xaml" />` in compiled markup
//! links the build function of that document alone. An application that builds its interface in
//! code would otherwise load the document by its URI after [`register_types`] registered the loader
//! table of the crate, which names the build function of every public document and so links the
//! styles of every theme. Each class builds its document directly and registers no loader table.
//!
//! [`register_types`]: crate::register_types

use ferroui_base::metadata::IServiceProvider;
use ferroui_base::styling::{styles_as_style, IStyle, Styles};
use ferroui_base::{ferro_class, ferro_class_info, ferro_impl_classes, instantiate, FerroObjectImpl, Ref};
use ferroui_markup_xaml::xaml_il::runtime::XamlIlRuntimeHelpers;
use std::rc::Rc;

/// The styles of [`HelpCard`](crate::HelpCard) and [`HelpOverlay`](crate::HelpOverlay) for an application in the Fluent theme:
/// `application.styles().add(ContextHelpFluentTheme::new().as_style())`.
///
/// The same styles as `ferres://FerroUI.Controls.ContextHelp/Themes/Fluent/Fluent.xaml`, held as the one child of
/// the collection.
#[repr(C)]
pub struct ContextHelpFluentTheme {
    base: Styles,
}

ferro_class!(ContextHelpFluentTheme: Styles);
ferro_impl_classes!(ContextHelpFluentTheme: FerroObjectImpl);
ferro_class_info!(ContextHelpFluentTheme {
    new: ContextHelpFluentTheme::new,
    markup: {
        constructors: [(Option<Rc<dyn IServiceProvider>>) => ContextHelpFluentTheme::with_service_provider],
    },
});

impl ContextHelpFluentTheme {
    /// The URI of the document the class builds.
    pub const DOCUMENT_URI: &'static str = "ferres://FerroUI.Controls.ContextHelp/Themes/Fluent/Fluent.xaml";

    /// Field initialisation; see [`Styles::construct`].
    pub fn construct() -> Self {
        Self { base: Styles::construct() }
    }

    /// Creates the styles.
    ///
    /// # Panics
    /// Panics if the document fails to build.
    pub fn new() -> Ref<Self> {
        Self::with_service_provider(None)
    }

    /// Creates the styles; `sp` is the parent's service provider.
    ///
    /// # Panics
    /// Panics if the document fails to build.
    pub fn with_service_provider(sp: Option<Rc<dyn IServiceProvider>>) -> Ref<Self> {
        crate::register_types::register_classes();
        let this = instantiate(Self::construct());
        let provider = XamlIlRuntimeHelpers::create_root_service_provider_v3(sp);
        let styles = crate::compiled_xaml::build_themes_fluent_fluent_xaml(Some(provider)).unwrap_or_else(|error| panic!("{error}"));
        // A child, not a copy: the deferred resources of the document resolve their static
        // resources through the collection the document built, once it has an owner.
        this.add(styles);
        this
    }

    /// The styles as a style, for the style collections of applications and elements.
    pub fn as_style(&self) -> Rc<dyn IStyle> {
        styles_as_style(&self.to_ref())
    }
}

/// The styles of [`HelpCard`](crate::HelpCard) and [`HelpOverlay`](crate::HelpOverlay) for an application in the Simple theme:
/// `application.styles().add(ContextHelpSimpleTheme::new().as_style())`.
///
/// The same styles as `ferres://FerroUI.Controls.ContextHelp/Themes/Simple/Simple.xaml`, held as the one child of
/// the collection.
#[repr(C)]
pub struct ContextHelpSimpleTheme {
    base: Styles,
}

ferro_class!(ContextHelpSimpleTheme: Styles);
ferro_impl_classes!(ContextHelpSimpleTheme: FerroObjectImpl);
ferro_class_info!(ContextHelpSimpleTheme {
    new: ContextHelpSimpleTheme::new,
    markup: {
        constructors: [(Option<Rc<dyn IServiceProvider>>) => ContextHelpSimpleTheme::with_service_provider],
    },
});

impl ContextHelpSimpleTheme {
    /// The URI of the document the class builds.
    pub const DOCUMENT_URI: &'static str = "ferres://FerroUI.Controls.ContextHelp/Themes/Simple/Simple.xaml";

    /// Field initialisation; see [`Styles::construct`].
    pub fn construct() -> Self {
        Self { base: Styles::construct() }
    }

    /// Creates the styles.
    ///
    /// # Panics
    /// Panics if the document fails to build.
    pub fn new() -> Ref<Self> {
        Self::with_service_provider(None)
    }

    /// Creates the styles; `sp` is the parent's service provider.
    ///
    /// # Panics
    /// Panics if the document fails to build.
    pub fn with_service_provider(sp: Option<Rc<dyn IServiceProvider>>) -> Ref<Self> {
        crate::register_types::register_classes();
        let this = instantiate(Self::construct());
        let provider = XamlIlRuntimeHelpers::create_root_service_provider_v3(sp);
        let styles = crate::compiled_xaml::build_themes_simple_simple_xaml(Some(provider)).unwrap_or_else(|error| panic!("{error}"));
        // A child, not a copy: the deferred resources of the document resolve their static
        // resources through the collection the document built, once it has an owner.
        this.add(styles);
        this
    }

    /// The styles as a style, for the style collections of applications and elements.
    pub fn as_style(&self) -> Rc<dyn IStyle> {
        styles_as_style(&self.to_ref())
    }
}

/// The styles of [`HelpCard`](crate::HelpCard) and [`HelpOverlay`](crate::HelpOverlay) for an application in the WinUI theme:
/// `application.styles().add(ContextHelpWinUITheme::new().as_style())`.
///
/// The same styles as `ferres://FerroUI.Controls.ContextHelp/Themes/WinUI/WinUI.xaml`, held as the one child of
/// the collection.
#[repr(C)]
pub struct ContextHelpWinUITheme {
    base: Styles,
}

ferro_class!(ContextHelpWinUITheme: Styles);
ferro_impl_classes!(ContextHelpWinUITheme: FerroObjectImpl);
ferro_class_info!(ContextHelpWinUITheme {
    new: ContextHelpWinUITheme::new,
    markup: {
        constructors: [(Option<Rc<dyn IServiceProvider>>) => ContextHelpWinUITheme::with_service_provider],
    },
});

impl ContextHelpWinUITheme {
    /// The URI of the document the class builds.
    pub const DOCUMENT_URI: &'static str = "ferres://FerroUI.Controls.ContextHelp/Themes/WinUI/WinUI.xaml";

    /// Field initialisation; see [`Styles::construct`].
    pub fn construct() -> Self {
        Self { base: Styles::construct() }
    }

    /// Creates the styles.
    ///
    /// # Panics
    /// Panics if the document fails to build.
    pub fn new() -> Ref<Self> {
        Self::with_service_provider(None)
    }

    /// Creates the styles; `sp` is the parent's service provider.
    ///
    /// # Panics
    /// Panics if the document fails to build.
    pub fn with_service_provider(sp: Option<Rc<dyn IServiceProvider>>) -> Ref<Self> {
        crate::register_types::register_classes();
        let this = instantiate(Self::construct());
        let provider = XamlIlRuntimeHelpers::create_root_service_provider_v3(sp);
        let styles = crate::compiled_xaml::build_themes_winui_winui_xaml(Some(provider)).unwrap_or_else(|error| panic!("{error}"));
        // A child, not a copy: the deferred resources of the document resolve their static
        // resources through the collection the document built, once it has an owner.
        this.add(styles);
        this
    }

    /// The styles as a style, for the style collections of applications and elements.
    pub fn as_style(&self) -> Rc<dyn IStyle> {
        styles_as_style(&self.to_ref())
    }
}

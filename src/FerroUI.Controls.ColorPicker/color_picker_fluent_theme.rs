//! The Fluent styles of the colour picker as a class an application constructs in code (#1549,
//! item 3).
//!
//! `<StyleInclude Source="ferres://FerroUI.Controls.ColorPicker/Themes/Fluent/Fluent.xaml" />` in
//! compiled markup links the build function of that document alone. An application that builds
//! its interface in code loaded the document by its URI instead, after [`register_types`]
//! registered the loader table of the crate: the table names the build function of every public
//! document, so it linked the Simple styles too (`Themes/Simple/Simple.xaml`, about 0.14 MB of
//! WebAssembly code). The class builds the Fluent document directly and registers no loader
//! table.
//!
//! [`register_types`]: crate::register_types

use ferroui_base::metadata::IServiceProvider;
use ferroui_base::styling::{styles_as_style, IStyle, Styles};
use ferroui_base::{ferro_class, ferro_class_info, ferro_impl_classes, instantiate, FerroObjectImpl, Ref};
use ferroui_markup_xaml::xaml_il::runtime::XamlIlRuntimeHelpers;
use std::rc::Rc;

/// The Fluent styles of [`ColorPicker`](crate::ColorPicker), [`ColorView`](crate::ColorView) and
/// their primitives, for an application in the Fluent or the WinUI theme:
/// `application.styles().add(ColorPickerFluentTheme::new().as_style())`.
///
/// The same styles as `ferres://FerroUI.Controls.ColorPicker/Themes/Fluent/Fluent.xaml`, held as
/// the one child of the collection.
#[repr(C)]
pub struct ColorPickerFluentTheme {
    base: Styles,
}

ferro_class!(ColorPickerFluentTheme: Styles);
ferro_impl_classes!(ColorPickerFluentTheme: FerroObjectImpl);
ferro_class_info!(ColorPickerFluentTheme {
    new: ColorPickerFluentTheme::new,
    markup: {
        constructors: [(Option<Rc<dyn IServiceProvider>>) => ColorPickerFluentTheme::with_service_provider],
    },
});

impl ColorPickerFluentTheme {
    /// The URI of the document the class builds.
    pub const DOCUMENT_URI: &'static str = "ferres://FerroUI.Controls.ColorPicker/Themes/Fluent/Fluent.xaml";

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
        // As a load by URI builds it: under a root service provider of its own.
        let provider = XamlIlRuntimeHelpers::create_root_service_provider_v3(sp);
        let styles = crate::compiled_xaml::build_themes_fluent_fluent_xaml(Some(provider))
            .unwrap_or_else(|error| panic!("{error}"));
        // A child, not a copy: the deferred resources of the document resolve their static
        // resources through the collection the document built, once it has an owner.
        this.add(styles);
        this
    }

    /// The styles as a style, for the style collections of applications and elements
    /// (`application.styles().add(theme.as_style())`).
    pub fn as_style(&self) -> Rc<dyn IStyle> {
        styles_as_style(&self.to_ref())
    }
}

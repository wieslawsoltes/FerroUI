//! The control themes of the crate as classes an application constructs in code, one for each
//! theme of FerroUI.
//!
//! `<StyleInclude Source="ferres://FerroUI.Controls.Markdown/Themes/Fluent/Fluent.xaml" />` in
//! compiled markup links the build function of that document alone. An application that builds
//! its interface in code would load the document by its URI after [`register_types`], whose
//! loader table names every document of the crate and so links all five; each class here builds
//! its own document directly and registers no loader table (docs/xaml-themes.md, section 4.7).
//!
//! [`register_types`]: crate::register_types

use ferroui_base::metadata::IServiceProvider;
use ferroui_base::styling::{styles_as_style, IStyle, Styles};
use ferroui_base::{ferro_class, ferro_class_info, ferro_impl_classes, instantiate, FerroObjectImpl, Ref};
use ferroui_markup_xaml::xaml_il::runtime::XamlIlRuntimeHelpers;
use std::rc::Rc;

macro_rules! markdown_theme {
    ($(#[$doc:meta])* $name:ident, $uri:literal, $build:ident) => {
        $(#[$doc])*
        ///
        #[doc = concat!("The same styles as `", $uri, "`, held as the one child of the collection: `application.styles().add(", stringify!($name), "::new().as_style())`.")]
        #[repr(C)]
        pub struct $name {
            base: Styles,
        }

        ferro_class!($name: Styles);
        ferro_impl_classes!($name: FerroObjectImpl);
        ferro_class_info!($name {
            new: $name::new,
            markup: {
                constructors: [(Option<Rc<dyn IServiceProvider>>) => $name::with_service_provider],
            },
        });

        impl $name {
            /// The URI of the document the class builds.
            pub const DOCUMENT_URI: &'static str = $uri;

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
                let styles = crate::compiled_xaml::$build(Some(provider)).unwrap_or_else(|error| panic!("{error}"));
                // A child, not a copy: the resources of the document resolve through the
                // collection the document built, once it has an owner.
                this.add(styles);
                this
            }

            /// The styles as a style, for the style collections of applications and elements.
            pub fn as_style(&self) -> Rc<dyn IStyle> {
                styles_as_style(&self.to_ref())
            }
        }
    };
}

markdown_theme!(
    /// The control theme of [`MarkdownTextBlock`](crate::MarkdownTextBlock) for an application in
    /// the Fluent theme.
    MarkdownTextBlockFluentTheme, "ferres://FerroUI.Controls.Markdown/Themes/Fluent/Fluent.xaml",
    build_themes_fluent_fluent_xaml
);
markdown_theme!(
    /// The control theme of [`MarkdownTextBlock`](crate::MarkdownTextBlock) for an application in
    /// the Simple theme.
    MarkdownTextBlockSimpleTheme, "ferres://FerroUI.Controls.Markdown/Themes/Simple/Simple.xaml",
    build_themes_simple_simple_xaml
);
markdown_theme!(
    /// The control theme of [`MarkdownTextBlock`](crate::MarkdownTextBlock) for an application in
    /// the WinUI theme.
    MarkdownTextBlockWinUITheme, "ferres://FerroUI.Controls.Markdown/Themes/WinUI/WinUI.xaml",
    build_themes_winui_winui_xaml
);
markdown_theme!(
    /// The control theme of [`MarkdownTextBlock`](crate::MarkdownTextBlock) for an application in
    /// the macOS theme.
    MarkdownTextBlockMacOSTheme, "ferres://FerroUI.Controls.Markdown/Themes/MacOS/MacOS.xaml",
    build_themes_macos_macos_xaml
);
markdown_theme!(
    /// The control theme of [`MarkdownTextBlock`](crate::MarkdownTextBlock) for an application in
    /// the Material theme.
    MarkdownTextBlockMaterialTheme, "ferres://FerroUI.Controls.Markdown/Themes/Material/Material.xaml",
    build_themes_material_material_xaml
);

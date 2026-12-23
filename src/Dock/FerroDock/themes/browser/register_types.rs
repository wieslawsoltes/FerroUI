//! Theme assembly and compiled markup registration.
use crate::themes::browser::BrowserTabTheme;
use ferroui_base::metadata::MarkupAssembly;
use ferroui_base::TypeInfo;
const NAMESPACES: &[(&str, &str)] = &[(
    "ferrodock::themes::browser::browser_tab_theme",
    "FerroDock.Ferro.Themes.Browser",
)];
ferroui_base::ferro_rust_paths! {classes:[crate::themes::browser::BrowserTabTheme],types:[crate::themes::browser::OnPlatformThicknessMetadata,crate::themes::browser::OnPlatformDoubleMetadata],contracts:[],generics:[],generic_contracts:[]}
/// Registers native docking types, this theme and its compiled resources.
pub fn register_types() {
    ferroui_markup_xaml::register_types();
    crate::register_types::register_controls();
    crate::themes::fluent::register_types();
    TypeInfo::register_namespaces(NAMESPACES);
    TypeInfo::register_table(&[BrowserTabTheme::TYPE]);
    register_rust_paths();
    use ferroui_base::{
        data::core::ValueTypes,
        metadata::{MarkupType, MarkupTyped},
    };
    type NativePlatform =
        ferroui_markup_xaml::markup_extensions::OnPlatformExtensionOf<ferroui_base::Thickness>;
    // The type written out, as the build scan reads it (it does not read the alias of a
    // function).
    ValueTypes::register_reference::<
        ferroui_markup_xaml::markup_extensions::OnPlatformExtensionOf<ferroui_base::Thickness>,
    >();
    MarkupType::register_table(&[
        crate::themes::browser::OnPlatformThicknessMetadata::MARKUP,
        crate::themes::browser::OnPlatformDoubleMetadata::MARKUP,
    ]);
    ValueTypes::register_reference::<
        ferroui_markup_xaml::markup_extensions::OnPlatformExtensionOf<f64>,
    >();
    ferroui_base::__ferro_compiler_metadata! {
        ferroui_base::metadata::register_type_rust_paths(&[(||std::any::TypeId::of::<std::rc::Rc<NativePlatform>>(),"::std::rc::Rc<::ferroui_markup_xaml::markup_extensions::OnPlatformExtensionOf<::ferroui_base::Thickness>>"),(||std::any::TypeId::of::<std::rc::Rc<ferroui_markup_xaml::markup_extensions::OnPlatformExtensionOf<f64>>>(),"::std::rc::Rc<::ferroui_markup_xaml::markup_extensions::OnPlatformExtensionOf<f64>>")]);
    }

    MarkupAssembly::register_table(&crate::ASSEMBLY);
    crate::compiled_markup::register();
}

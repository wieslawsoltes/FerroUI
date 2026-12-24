//! The type table of this crate: its namespaces, its classes, what it
//! states about itself for markup, its embedded assets and its compiled
//! markup.

use crate::internal::{
    ChildFitter, FileSizeStringConverter, ManagedFileChooserFilterViewModel, ManagedFileChooserItemType,
    ManagedFileChooserItemViewModel, ManagedFileChooserViewModel, ManagedStorageFallback,
    ResourceSelectorConverter,
};
use crate::{AboutFerroDialog, ManagedFileChooser, ManagedFileChooserOverwritePrompt};
use ferroui_base::data::converters::IValueConverter;
use ferroui_base::data::core::ValueTypes;
use ferroui_base::metadata::{MarkupAssembly, MarkupType, MarkupTyped, XmlnsDefinition, FERRO_XML_NAMESPACE};
use ferroui_base::TypeInfo;
use ferroui_controls::primitives::SelectedItemsList;
use std::rc::Rc;

/// The dotted namespaces of the modules of this crate.
const NAMESPACES: &[(&str, &str)] = &[
    ("ferroui_dialogs", "FerroUI.Dialogs"),
    ("ferroui_dialogs::internal", "FerroUI.Dialogs.Internal"),
];

/// What this crate states about itself for markup: its assembly name and the
/// namespace the XML namespace of the framework maps to, so documents name the
/// dialogs with no prefix (ground rule 7 of `docs/porting/PORTING-GUIDE.md`).
/// `FerroUI.Dialogs.Internal` stays out: it holds the parts of the dialogs'
/// own documents.
pub static ASSEMBLY: MarkupAssembly = MarkupAssembly {
    name: "FerroUI.Dialogs",
    crate_name: "ferroui_dialogs",
    xmlns_definitions: &[
        XmlnsDefinition { xml_namespace: FERRO_XML_NAMESPACE, namespace: "FerroUI.Dialogs" },
    ],
    xmlns_prefixes: &[],
    metadata: &[],
};

const TYPES: &[&TypeInfo] = &[
    AboutFerroDialog::TYPE,
    ManagedFileChooser::TYPE,
    ManagedFileChooserOverwritePrompt::TYPE,
    // FerroUI.Dialogs.Internal
    ChildFitter::TYPE,
    ResourceSelectorConverter::TYPE,
];

const MARKUP_TYPES: &[&MarkupType] = &[
    <FileSizeStringConverter as MarkupTyped>::MARKUP,
    <ManagedFileChooserFilterViewModel as MarkupTyped>::MARKUP,
    <ManagedFileChooserItemType as MarkupTyped>::MARKUP,
    <ManagedFileChooserItemViewModel as MarkupTyped>::MARKUP,
    <ManagedFileChooserViewModel as MarkupTyped>::MARKUP,
    <ManagedStorageFallback as MarkupTyped>::MARKUP,
];

// The lists of the view models that are delivered to items source properties.
ferroui_controls::ferro_markup_list!(ItemViewModelList: Rc<ManagedFileChooserItemViewModel>);
ferroui_controls::ferro_markup_list!(FilterViewModelList: Rc<ManagedFileChooserFilterViewModel>);

/// Registers the namespaces, the types, the assembly, the embedded assets
/// and the compiled markup of this crate (and of the crates it is built
/// on). Cheap and idempotent.
pub fn register_types() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        ferroui_markup_xaml::register_types();
        TypeInfo::register_namespaces(NAMESPACES);
        TypeInfo::register_table(TYPES);
        crate::rust_paths::register_rust_paths();
        MarkupType::register_table(MARKUP_TYPES);
        MarkupAssembly::register_table(&ASSEMBLY);
        // The assets (`Assets/`) and the loader table of the compiled markup, which the build
        // of the crate generates: a load of the document of a class by its URI creates an
        // instance of the class, whose constructor populates it. Up front only with the tables
        // of types, where a document is loaded by a URI nothing in the code names (the run-time
        // loader, the designer, hot reload). Without them the constructor of the dialog
        // registers them (`register_compiled_markup` / `register_file_chooser_types`): every theme
        // registers the types of this crate, and registered here the dialog, its document, its
        // font, and the file chooser's list/value-type metadata were linked into every application
        // with a theme (docs/binary-size.md, section 4.18).
        if ValueTypes::TYPE_TABLES {
            register_compiled_markup();
            register_file_chooser_types();
        }
    });
}

/// Registers the file chooser's list metadata and value-type conversions on demand when a
/// [`ManagedFileChooser`] or [`ManagedFileChooserViewModel`] is constructed (or up front when
/// full type tables are enabled).
pub(crate) fn register_file_chooser_types() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        ItemViewModelList::register();
        FilterViewModelList::register();
        ValueTypes::register_global(register_value_types);
    });
}

/// Registers the assets and the loader table of the compiled markup of this crate. Cheap and
/// idempotent; called by what needs them: the constructor of [`AboutFerroDialog`], whose document
/// names the font of the assets.
pub(crate) fn register_compiled_markup() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(crate::compiled_markup::register);
}

/// What the untyped value conversions must know about the types of this
/// crate: the view models and converters are reference types, the
/// converter is assignable to its contract.
fn register_value_types() {
    ValueTypes::register_reference::<FileSizeStringConverter>();
    ValueTypes::register_reference::<ManagedFileChooserFilterViewModel>();
    ValueTypes::register_reference::<ManagedFileChooserItemViewModel>();
    ValueTypes::register_reference::<ManagedFileChooserViewModel>();
    ValueTypes::register_cast::<Rc<FileSizeStringConverter>, Rc<dyn IValueConverter>>(|c| c.clone());
    ValueTypes::register_display::<ManagedFileChooserFilterViewModel>();
    ValueTypes::register_nullable_enum::<ManagedFileChooserItemType>();
    ValueTypes::register_nullable::<SelectedItemsList>();
}

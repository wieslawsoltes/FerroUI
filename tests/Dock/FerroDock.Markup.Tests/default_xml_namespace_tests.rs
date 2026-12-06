//! The Dock namespaces mapped by #1280 resolve with no XML prefix, in the run-time loader and in
//! the markup compiler (ground rule 7 of `docs/porting/PORTING-GUIDE.md`). The model core uses the
//! framework's `Orientation` and split view enumerations, so those names stay one type each
//! (decision 5 of `docs/porting/default-xml-namespace.md`).
use crate::markup_extension_tests::run;
use ferroui_base::{BoxedValue, Ref};
use ferroui_controls::{Border, StackPanel};
use ferroui_markup_xaml::{RuntimeXamlLoaderConfiguration, RuntimeXamlLoaderDocument};
use ferroui_markup_xaml_loader::rust_emitter::compile_documents;
use ferroui_markup_xaml_loader::FerroRuntimeXamlLoader;

/// A type of each Dock namespace that is mapped to the default XML namespace here, with the
/// namespace it is in.
const TYPES: &[(&str, &str)] = &[
    ("FerroDock.Ferro.CommandBars", "DockCommandBarManager"),
    ("FerroDock.Ferro.Commands", "ScrollViewerLineCommand"),
    ("FerroDock.Ferro.Contract", "IExternalDockSurface"),
    ("FerroDock.Ferro.Mdi", "ClassicMdiLayoutManager"),
    ("FerroDock.Ferro.Selectors", "DockSelectorItem"),
    ("FerroDock.Model", "FactoryBase"),
    ("FerroDock.Model.CommandBars", "DockCommandBarDefinition"),
    ("FerroDock.Model.CommandBars", "DockCommandBarKind"),
    ("FerroDock.Model.Controls", "IDocumentDock"),
    ("FerroDock.Model.Core", "IDockable"),
    ("FerroDock.Model.Core", "DockOperation"),
    ("FerroDock.Model.Core", "DockGridResizeDirection"),
    ("FerroDock.Model.Core.Events", "DockWindowClosingEventArgs"),
    ("FerroDock.Model.Services", "DialogRequest"),
    ("FerroDock.Model.ReactiveUI", "Factory"),
    ("FerroDock.Model.ReactiveUI.Controls", "Document"),
    ("FerroDock.Model.ReactiveUI.Core", "DockWindow"),
];

fn document(name: &str) -> String {
    format!(
        r#"<Border xmlns="https://github.com/ferroui" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
            Tag="{{x:Type {name}}}" />"#
    )
}

fn load(xaml: &str) -> Result<BoxedValue, String> {
    FerroRuntimeXamlLoader::load_document(
        RuntimeXamlLoaderDocument::new(xaml),
        Some(RuntimeXamlLoaderConfiguration::default()),
    )
    .map_err(|error| format!("{error:?}"))
}

#[test]
fn each_mapped_dock_namespace_resolves_in_the_run_time_loader() {
    run(|| {
        for (namespace, name) in TYPES {
            let loaded = load(&document(name)).unwrap_or_else(|error| panic!("{namespace}.{name}: {error}"));
            let border = loaded.downcast_ref::<Ref<Border>>().expect("a Border");
            assert!(border.tag().is_some(), "{namespace}.{name}: no type");
        }
    });
}

#[test]
fn each_mapped_dock_namespace_resolves_in_the_markup_compiler() {
    run(|| {
        for (namespace, name) in TYPES {
            let xaml = document(name);
            let compiled = compile_documents(
                &[("Types.xaml", xaml.as_str())],
                Some("ferres://ferrodock_markup_tests/"),
                &RuntimeXamlLoaderConfiguration::default(),
                &[],
            );
            let source = compiled[0]
                .source
                .as_ref()
                .unwrap_or_else(|reason| panic!("{namespace}.{name}: {reason}"));
            assert!(source.contains(name), "{namespace}.{name}: {source}");
        }
    });
}

/// The model core is in the default XML namespace and has no `Orientation` of its own: the name
/// is the framework's type, which is also the type of the model's properties. A prefix for the
/// model core still resolves its own types.
#[test]
fn the_model_core_shares_the_framework_orientation_and_keeps_its_prefix_form() {
    run(|| {
        let xaml = r#"<StackPanel xmlns="https://github.com/ferroui" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
            xmlns:core="using:FerroDock.Model.Core">
            <Border Tag="{x:Static Orientation.Vertical}" />
            <Border Tag="{x:Static core:DockGridResizeDirection.Rows}" />
            <Border Tag="{x:Static DockGridResizeDirection.Rows}" />
        </StackPanel>"#;
        let panel = load(xaml).unwrap();
        let panel = panel.downcast_ref::<Ref<StackPanel>>().expect("a StackPanel");
        let tag = |index| panel.children().get(index).cast::<Border>().unwrap().tag().expect("a tag");
        assert_eq!(
            tag(0).downcast_ref::<ferroui_base::layout::Orientation>(),
            Some(&ferroui_base::layout::Orientation::Vertical),
            "the framework's Orientation"
        );
        assert_eq!(
            std::any::TypeId::of::<ferrodock_model::core::Orientation>(),
            std::any::TypeId::of::<ferroui_base::layout::Orientation>(),
            "the model's Orientation is the framework's"
        );
        for index in [1, 2] {
            assert_eq!(
                tag(index).downcast_ref::<ferrodock_model::core::DockGridResizeDirection>(),
                Some(&ferrodock_model::core::DockGridResizeDirection::Rows),
                "Dock's resize direction, child {index}"
            );
        }
    });
}

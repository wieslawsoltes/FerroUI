//! The build of the crate: the type model of its sources with the markup descriptors of the
//! enumerations of `ferrodock-model` (module `model`), and its compiled markup. The splitter of the
//! proportional stack panel is always compiled; the themes (`fluent`, `simple`, `browser`) and the
//! inspector views (`diagnostics`) with their features.
//!
//! Every document is named by its path below the crate directory, which is its URI below
//! `ferres://FerroDock/` (the assembly of the crate).
use std::path::{Path, PathBuf};

#[path = "build/foreign_enum_build.rs"]
mod foreign_enum_build;
#[path = "build/foreign_flag_build.rs"]
mod foreign_flag_build;

/// The `.xaml` documents below `directory`, by their paths below `root`, in the order of the paths.
fn documents(root: &Path, directory: &Path, result: &mut Vec<(String, String)>) {
    println!("cargo::rerun-if-changed={}", directory.display());
    let mut entries: Vec<PathBuf> = std::fs::read_dir(directory)
        .expect("markup directory")
        .map(|entry| entry.expect("markup directory entry").path())
        .collect();
    entries.sort();
    for entry in entries {
        if entry.is_dir() {
            documents(root, &entry, result);
        } else if entry
            .extension()
            .is_some_and(|extension| extension == "xaml")
        {
            println!("cargo::rerun-if-changed={}", entry.display());
            result.push((
                entry
                    .strip_prefix(root)
                    .expect("markup path")
                    .components()
                    .map(|component| component.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/"),
                std::fs::read_to_string(entry).expect("markup document"),
            ));
        }
    }
}

/// Whether the feature `name` of the crate is enabled.
fn feature(name: &str) -> bool {
    std::env::var_os(format!("CARGO_FEATURE_{}", name.to_uppercase())).is_some()
}

/// The groups of a theme of the crate (`themes/<name>`): the theme class document with every
/// document of the theme, and its presets.
fn theme(
    build: ferroui_build::Build,
    root: &Path,
    name: &str,
    class_document: &str,
) -> ferroui_build::Build {
    let directory = format!("themes/{name}");
    let mut source = Vec::new();
    documents(root, &root.join(&directory), &mut source);
    let source: Vec<(&str, &str)> = source
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    let presets_prefix = format!("{directory}/Presets/");
    let presets: Vec<(&str, &str)> = source
        .iter()
        .copied()
        .filter(|(name, _)| name.starts_with(&presets_prefix))
        .collect();
    let mut build = build.compile_group(
        ferroui_build::XamlGroup::new(&format!("compiled_{name}_theme"))
            .documents(&source)
            .class_document(&format!("{directory}/{class_document}"))
            .constructor(ferroui_build::ClassConstructor::ServiceProvider(
                "with_service_provider",
            )),
    );
    if !presets.is_empty() {
        build = build.compile_group(
            ferroui_build::XamlGroup::new(&format!("compiled_{name}_presets")).documents(&presets),
        );
    }
    build
}

/// The inspector views of the diagnostics, each the class document of its own group.
const INSPECTOR_VIEWS: &[(&str, &str)] = &[
    ("compiled_root_dock_debug", "RootDockDebug"),
    ("compiled_dockable_debug_view", "DockableDebugView"),
    ("compiled_dock_debug_view", "DockDebugView"),
    ("compiled_dock_window_debug_view", "DockWindowDebugView"),
    ("compiled_root_dock_info_debug_view", "RootDockInfoDebugView"),
    ("compiled_dock_dock_debug_view", "DockDockDebugView"),
    ("compiled_grid_dock_debug_view", "GridDockDebugView"),
    ("compiled_grid_dock_splitter_debug_view", "GridDockSplitterDebugView"),
    ("compiled_proportional_dock_debug_view", "ProportionalDockDebugView"),
    ("compiled_proportional_dock_splitter_debug_view", "ProportionalDockSplitterDebugView"),
    ("compiled_stack_dock_debug_view", "StackDockDebugView"),
    ("compiled_wrap_dock_debug_view", "WrapDockDebugView"),
    ("compiled_uniform_grid_dock_debug_view", "UniformGridDockDebugView"),
    ("compiled_document_dock_debug_view", "DocumentDockDebugView"),
    ("compiled_tool_dock_debug_view", "ToolDockDebugView"),
    ("compiled_document_content_debug_view", "DocumentContentDebugView"),
    ("compiled_tool_content_debug_view", "ToolContentDebugView"),
    ("compiled_document_template_debug_view", "DocumentTemplateDebugView"),
    ("compiled_document_dock_content_debug_view", "DocumentDockContentDebugView"),
];

fn main() {
    let root = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("manifest directory"));
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("build output directory"));
    for helper in ["build/foreign_enum_build.rs", "build/foreign_flag_build.rs"] {
        println!("cargo::rerun-if-changed={}", root.join(helper).display());
    }

    // The markup descriptors of the enumerations and flags of the model, which Rust's orphan rule
    // keeps the declaration macros off: written to `$OUT_DIR/foreign_enums.rs` (included by the
    // module `model`) and added to the type model of the crate.
    let mut descriptors = ferroui_build_scan::model::AssemblyModel::new("FerroDock", "ferrodock");
    foreign_enum_build::dock_operation(&out, &mut descriptors);

    let mut build = ferroui_build::Build::from_env()
        .type_system(ferroui_build::TypeSystem::Model)
        .export_metadata()
        .model_types(descriptors.types);

    // The splitter of the proportional stack panel, before the themes: the Fluent and the Simple
    // theme include it, and an include reaches the documents of the earlier groups of the crate.
    let splitter = "controls/proportional_stack_panel/ProportionalStackPanelSplitter.xaml";
    let splitter_text = std::fs::read_to_string(root.join(splitter)).expect("splitter document");
    build = build
        .input(splitter)
        .compile_group(
            ferroui_build::XamlGroup::new("compiled_proportional_stack_panel")
                .documents(&[(splitter, splitter_text.as_str())]),
        );

    // The themes.
    let mut assets = Vec::new();
    if feature("fluent") {
        build = theme(build, &root, "fluent", "DockFluentTheme.xaml");
        assets.push("themes/fluent/Assets");
    }
    if feature("simple") {
        build = theme(build, &root, "simple", "DockSimpleTheme.xaml");
        assets.push("themes/simple/Assets");
    }
    if feature("browser") {
        let mut source = Vec::new();
        documents(&root, &root.join("themes/browser"), &mut source);
        let source: Vec<(&str, &str)> = source
            .iter()
            .map(|(name, text)| (name.as_str(), text.as_str()))
            .collect();
        build = build.compile_group(
            ferroui_build::XamlGroup::new("compiled_browser_theme")
                .documents(&source)
                .class_document("themes/browser/Styles/BrowserTabTheme.xaml")
                .constructor(ferroui_build::ClassConstructor::ServiceProvider(
                    "with_service_provider",
                )),
        );
    }
    if !assets.is_empty() {
        build = build.embed_assets(&assets);
    }

    // The inspector views of the diagnostics.
    if feature("diagnostics") {
        let views: Vec<(String, String)> = INSPECTOR_VIEWS
            .iter()
            .map(|(_, view)| {
                let path = format!("diagnostics/controls/{view}.xaml");
                let text = std::fs::read_to_string(root.join(&path)).expect("inspector view");
                (path, text)
            })
            .collect();
        let views: Vec<(&str, &str)> = views
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_str()))
            .collect();
        for ((module, _), (path, _)) in INSPECTOR_VIEWS.iter().zip(views.iter()) {
            build = build.input(path).compile_group(
                ferroui_build::XamlGroup::new(module)
                    .documents(&views)
                    .class_document(path)
                    // The crate constructs its views itself (the inspector of
                    // `root_dock_debug_extensions` and the views it shows): what their documents
                    // name roots the themes of every application that links the crate (#1002).
                    .constructed_by_its_crate(),
            );
        }
    }
    build.run();
}

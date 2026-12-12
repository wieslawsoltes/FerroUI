// Copyright (c) Wiesław Šoltés. All rights reserved.
// Licensed under the MIT license. See LICENSE.TXT in the workspace root.
//! Compile real SDK property callbacks across its declared base-view hierarchy.
use ferrodock_serializer_system_text_json_generators_rust::{
    bind_declared_properties, metadata_instance_type, project_property_bindings,
    RustAccessorErrorMapping, RustPropertyMetadataOptions,
};
use ferroui_build_scan::{
    model::{RustType, TypeModel},
    model_set::ModelSet,
    scanner::{scan_crate, Scan, ScanOptions, Severity},
};
use std::{fmt::Write, path::PathBuf};

pub(super) fn inherited(
    declaration: &TypeModel,
    scan: &Scan,
    models: &ModelSet,
    out: &mut String,
) -> Vec<ferrodock_serializer_system_text_json_generators::RustPropertyBinding> {
    writeln!(out, "{:?},", declaration.name).unwrap();
    let error_map = RustAccessorErrorMapping::Map(
        "::ferrodock_model::core::DockSerializationError::new".into(),
    );
    let mut properties = bind_declared_properties(
        declaration,
        &RustPropertyMetadataOptions {
            emitting_crate: "ferrodock_markup_tests",
            declaring_crate: &scan.model.crate_name,
            object_types: &[],
            converters: &[],
            accessor_error_mapper: Some(&error_map),
        },
    )
    .unwrap();
    if let Some(base) = &declaration.base {
        let base = scan
            .model
            .types
            .iter()
            .find(|t| models.canonical(&t.rust_path.text) == models.canonical(&base.text))
            .expect("declared base metadata");
        let source = &metadata_instance_type(declaration).unwrap();
        let target = &metadata_instance_type(base).unwrap();
        assert!(
            scan.model.casts.iter().any(|cast| {
                models.canonical(&cast.from.text) == models.canonical(&source.text)
                    && models.canonical(&cast.to.text) == models.canonical(&target.text)
            }),
            "missing actual registered base cast"
        );
        // Find the real public callable by its owner and exact return type, never by name.
        let functions: Vec<_> = scan
            .functions
            .iter()
            .filter(|f| {
                f.visibility == "pub"
                    && f.receiver
                    && f.parameters.is_empty()
                    && models.canonical(&f.owner) == models.canonical(&declaration.rust_path.text)
                    && f.return_type
                        .as_ref()
                        .and_then(|ty| scan.normalise(&f.module, ty))
                        .is_some_and(|ty| {
                            ty.is_resolved()
                                && models.canonical(&ty.text) == models.canonical(&target.text)
                        })
            })
            .collect();
        assert_eq!(
            functions.len(),
            1,
            "unique typed base conversion for {}",
            declaration.name
        );
        let call = format!(
            "{}::{}",
            declaration.public_path.as_ref().unwrap(),
            functions[0].name
        );
        let base_properties = inherited(base, scan, models, out);
        properties
            .extend(project_property_bindings(&base_properties, target, source, &call).unwrap());
    }
    properties
}

/// The module `reactiveui` of `ferrodock` is behind its feature `reactiveui`, which this crate
/// turns on (Cargo.toml): the declarations of the module carry that cfg, and the bindings refuse a
/// conditional declaration without the selection of the target. The feature is selected for this
/// target, so exactly that condition is dropped; any other condition still reaches the bindings
/// and fails there.
/// The scan records a condition as `feature = "reactiveui"`; the source declarations record the
/// whole attribute, `cfg (feature = "reactiveui")`: both forms are the selected feature.
pub(super) fn select_reactiveui_feature(cfg: &mut Vec<String>) {
    cfg.retain(|condition| {
        let condition: String = condition.split_whitespace().collect();
        let condition = condition
            .strip_prefix("cfg(")
            .and_then(|inner| inner.strip_suffix(')'))
            .unwrap_or(&condition);
        condition != "feature=\"reactiveui\""
    });
}

pub(super) fn emit() {
    let here = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    // The ReactiveUI metadata is the module `reactiveui` of `ferrodock` (#1578): the scan of the
    // crate has it, with the model metadata it is built on.
    let crate_root = here.join("../../../src/Dock/FerroDock");
    let mut options = ScanOptions::new("ferrodock", crate_root.join("lib.rs"));
    options.extern_crates = [
        "ferrodock_model",
        "ferrodock_model_reactiveui",
        "ferroui_base",
        "ferroui_controls",
        "ferroui_markup_xaml",
        "ferroui_reactiveui",
        "ferroui_system",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    let mut scan = scan_crate(&options);
    for declaration in &mut scan.model.types {
        select_reactiveui_feature(&mut declaration.cfg);
    }
    let reactiveui = crate_root.join("reactiveui");
    let errors: Vec<_> = scan
        .diagnostics_of(Severity::Error)
        .filter(|diagnostic| diagnostic.file.starts_with(&reactiveui))
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    for file in &scan.files {
        println!("cargo::rerun-if-changed={}", file.path.display());
    }
    let (dependencies, files) =
        ModelSet::read(&ferroui_build_scan::export::dependencies_from_env()).unwrap();
    for file in files {
        println!("cargo::rerun-if-changed={}", file.display());
    }
    let mut assemblies = vec![scan.model.clone()];
    assemblies.extend(
        dependencies
            .into_iter()
            .filter(|m| m.crate_name != scan.model.crate_name),
    );
    let models = ModelSet::new(assemblies);
    let root = scan
        .model
        .types
        .iter()
        .find(|t| t.name == "RootDock")
        .unwrap();
    let mut hierarchy = String::new();
    let properties = inherited(root, &scan, &models, &mut hierarchy);
    let mut out = format!("const HIERARCHY: &[&str] = &[{hierarchy}];\n");
    // This probe deliberately selects only scalar properties, not a complete JSON schema.
    // Selection is in original source serializer order (the supplied C# model wire fixture).
    let names = [
        "PinnedDockDisplayMode",
        "FloatingWindowHostMode",
        "Id",
        "Title",
        "Proportion",
        "Dock",
        "DockingState",
        "CanClose",
        "CanPin",
        "PinnedDockDisplayModeOverride",
        "CanFloat",
        "CanDrag",
        "CanDrop",
        "CanDockAsDocument",
    ];
    let mut selected = Vec::new();
    for name in names {
        let matches: Vec<_> = properties.iter().filter(|p| p.name == name).collect();
        assert_eq!(
            matches.len(),
            1,
            "selected scalar {name} must have one declared owner"
        );
        selected.push(matches[0].clone());
    }
    let owner = "::std::rc::Rc<::ferrodock_model_reactiveui::controls::RootDock>";
    let projected = project_property_bindings(&selected, &metadata_instance_type(root).unwrap(), &RustType::resolved(owner), "|model: &::std::rc::Rc<::ferrodock_model_reactiveui::controls::RootDock>| ::ferrodock::reactiveui::reactive_metadata::RootDockReference::new(model.clone())").unwrap();
    writeln!(out, "fn properties() -> Vec<::ferrodock_serializer_json::JsonPropertyInfo<{owner}>> {{vec![").unwrap();
    for p in projected {
        assert!(p.converter.is_none() && !p.object_payload);
        let mut get = p.getter.unwrap();
        let mut set = p.setter.unwrap();
        if !p.getter_fallible {
            get = format!("{{let original={get};move|v: &{owner}|Ok(original(v))}}");
        }
        if !p.setter_fallible {
            set = format!(
                "{{let original={set};move|v: &{owner},item: {}|{{original(v,item);Ok(())}}}}",
                p.value_type
            );
        }
        writeln!(out, "::ferrodock_serializer_json::JsonPropertyInfo::try_new::<{}>({:?},{get},{set}),", p.value_type, p.name).unwrap();
    }
    out.push_str("]}\n");
    let target = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(target.join("native_json_properties.rs"), out).unwrap();
    super::native_json_models::emit(&here, &target, &scan, &models);
}

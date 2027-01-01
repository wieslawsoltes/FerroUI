//! From documents to a generated file: parse + transform (the sequence of
//! the run-time loader) + emit, and the file that holds the build functions
//! of the eligible documents with the table that registers them as the
//! compiled markup of an assembly (docs/porting/xaml.md, 9.7).
//!
//! # Hosts of the emitter
//!
//! A host of the emitter states the type system the documents are transformed
//! and emitted against ([`EmitterHost`]). With the run-time type system
//! ([`EmitterHost::runtime`]) the host links the framework, and the types the
//! documents name are the types the host registered. Two such hosts exist
//! (docs/porting/xaml.md, 9.6):
//!
//! - a build script (`ferroui-build`, `src/FerroUI.Build.Tasks`), which takes
//!   the crates of those types as build dependencies and writes the file to
//!   `OUT_DIR`. A build script cannot link the crate it builds, so this host
//!   compiles the documents that name types of other crates only;
//! - a test of the crate, which calls [`generate_file`] or
//!   [`generate_class_file`] and compares the result with the CHECKED-IN
//!   file (an ignored test rewrites it). It links the crate, so it compiles
//!   the documents of the classes of the crate (`x:Class`) and the documents
//!   that name its types.
//!
//! With the build-time type system over the models of the crates (section 9.5;
//! `ferroui-build` with `TypeSystem::Model`) the host links no crate for its
//! types, the crate it builds included: [`generate_file_with`] and
//! [`generate_class_file_with`] compile against the type system the host
//! states, and [`class_document_group`] and [`class_of_document`] read the
//! group and the class of a class document from the documents themselves,
//! where a host with the run-time type system asks the run-time loader.

use std::rc::Rc;

use xamlx::type_system::IXamlTypeSystem;

use crate::compiler_extensions::IXamlCompileTimeValueParser;

use super::emit_types::{EmitClass, EmitTypes, Known};
use super::emitter::theme_units::{UnitEmission, TABLE as THEME_UNITS_TABLE};
use super::emitter::{emit_function, reflection_path_types, reflection_path_types_by_unit, root_value_handle_of, DocumentFunctions};
use super::theme_unit_graph;
use super::transform::{transform_group, DocumentSource, TransformOptions};
use super::source::rust_string_literal;
use ferroui_build_scan::compiled_names::{CompiledGroupKind, same_document_uri, untyped_function_name};
use crate::compiler_extensions::group_transformers::MergedEntryOrigins;
use ferroui_build_scan::xaml_metadata::{DocumentModel, ThemeUnitsModel, XamlMetadata};

/// How the reason of a document of a group that did not transform starts
/// ([`CompiledDocument::source`], [`GeneratedFile::documents`]): the error of the transform
/// follows. A host tells it from the reason of a document the emitter refuses by it.
pub const GROUP_NOT_TRANSFORMED: &str = "the group of documents does not transform: ";

/// How the reason of a class whose group did not transform starts
/// ([`generate_class_file_with`]).
pub const CLASS_GROUP_NOT_TRANSFORMED: &str = "the group does not transform: ";

/// The result of compiling one document.
pub struct CompiledDocument {
    /// The name of the document (its path below the root URI of the assembly).
    pub name: String,
    /// The name of the generated build function.
    pub function_name: String,
    /// The Rust source of the build function, or why the document is not eligible.
    pub source: Result<String, String>,
    /// The constant the build function reads the namespace information of
    /// the document from, and its value (`rt::XmlNamespaceTable`); documents
    /// with the same information share the constant.
    pub namespaces: Option<(String, String)>,
    /// The full name of the type of the root of the transformed document.
    pub root_type: Option<String>,
    /// Whether the document is public (`x:ClassModifier`; a document without the
    /// directive is public): only a public document has an entry in the loader table
    /// and a build function other crates can call.
    pub public: bool,
}

/// A generated file and what it holds.
pub struct GeneratedFile {
    /// The complete text of the file.
    pub source: String,
    /// The position map of the file (docs/porting/xaml.md, 9.3.6), JSON: for
    /// every range of generated lines that a position marker heads, the
    /// document and the line and position of the node the lines emit
    /// ([`position_map`]).
    pub position_map: String,
    /// For every document, in order: its name and, when it is not eligible, why.
    pub documents: Vec<(String, Option<String>)>,
    /// The assembly and the root URI of the documents.
    assembly_name: String,
    root_uri: String,
    /// For every eligible document, in order: its name, the full name of its root type,
    /// its build function and whether it is public.
    compiled: Vec<(String, String, String, bool)>,
}

impl GeneratedFile {
    /// The `.xamlmeta` of the file (docs/porting/xaml.md, 9.7.3): its compiled documents,
    /// for crates that include them. `module_path` is the absolute path of the module the
    /// file is the body of (`::my_crate::compiled_xaml`); `dependencies` are the
    /// `.xamlmeta` files of the crates the documents include documents of, relative to
    /// the file the metadata is written to.
    pub fn metadata(&self, crate_name: &str, module_path: &str, dependencies: &[&str]) -> XamlMetadata {
        XamlMetadata {
            name: self.assembly_name.clone(),
            crate_name: crate_name.to_string(),
            documents: self
                .compiled
                .iter()
                .map(|(name, root_type, function, public)| DocumentModel {
                    uri: format!("{}{name}", self.root_uri),
                    root_type: root_type.clone(),
                    class_rust_path: None,
                    build_path: Some(format!("{module_path}::{function}")),
                    populate_path: None,
                    public: *public,
                })
                .collect(),
            dependencies: dependencies.iter().map(|path| path.to_string()).collect(),
            theme_units: Vec::new(),
            references: Default::default(),
        }
    }
}

/// What a group of documents is compiled against: the type system of the transform, what
/// that type system states for the emitter, and the compile-time value parsers of the
/// host.
pub struct EmitterHost<'a> {
    pub type_system: Rc<dyn IXamlTypeSystem>,
    pub types: &'a dyn EmitTypes,
    pub parsers: Vec<Rc<dyn IXamlCompileTimeValueParser>>,
}

/// A document compiled in another group of the same crate, supplied only so compile-time
/// resource merges (`MergeResourceInclude`) can inline its entries without emitting a duplicate
/// copy of the document in the consuming group (#2310).
pub struct AuxiliaryDocument<'a> {
    /// The name of the document (its path below the root URI of the assembly).
    pub name: &'a str,
    pub xaml: &'a str,
    /// The URI the document is loaded by.
    pub uri: Option<String>,
    /// The Rust path of the document's build function in its owning group
    /// (`crate::<module>::<fn>`), used if the consuming group also references the document
    /// through `ResourceInclude` or `StyleInclude`.
    pub build_path: Option<&'a str>,
}

/// [`compile_documents`] against the type system of `host`: the documents are
/// transformed against it ([`transform_group`]) and emitted from what it states for the
/// emitter. The compiled markup of other crates is part of the type system of the host.
pub fn compile_documents_with(
    host: &EmitterHost<'_>,
    documents: &[(&str, &str)],
    root_uri: Option<&str>,
    options: &TransformOptions,
) -> Vec<CompiledDocument> {
    compile_documents_with_auxiliary(host, documents, &[], root_uri, options)
}

/// [`compile_documents_with`] with auxiliary documents from other groups of the same crate
/// supplied for compile-time `MergeResourceInclude` resolution (#2310). Only `documents` are
/// emitted; `auxiliary` documents are transformed alongside them and never emitted into this
/// module.
pub fn compile_documents_with_auxiliary(
    host: &EmitterHost<'_>,
    documents: &[(&str, &str)],
    auxiliary: &[AuxiliaryDocument<'_>],
    root_uri: Option<&str>,
    options: &TransformOptions,
) -> Vec<CompiledDocument> {
    let mut compiled: Vec<CompiledDocument> = Vec::with_capacity(documents.len());
    // Whether each document is public (`x:ClassModifier`), or why the directive is refused.
    let modifiers: Vec<Result<bool, String>> =
        documents.iter().map(|(_, xaml)| class_modifier_public(xaml).map(|public| public.unwrap_or(true))).collect();
    let function_names = CompiledGroupKind::Documents.function_names(documents.iter().map(|(name, _)| *name));
    let mut group: Vec<(usize, &str, &str, Option<String>)> = Vec::with_capacity(documents.len());
    for (index, ((name, xaml), function_name)) in documents.iter().zip(function_names).enumerate() {
        let public = match &modifiers[index] {
            Ok(public) => *public,
            Err(reason) => {
                compiled.push(CompiledDocument {
                    name: name.to_string(),
                    function_name,
                    source: Err(reason.clone()),
                    namespaces: None,
                    root_type: None,
                    public: true,
                });
                continue;
            }
        };
        // Two public documents the loader table cannot tell apart: an error that names both.
        let ambiguous = public.then(|| {
            documents[..index]
                .iter()
                .zip(&modifiers)
                .find(|((other, _), modifier)| *modifier == &Ok(true) && same_document_uri(other, name))
                .map(|((other, _), _)| *other)
        });
        if let Some(Some(other)) = ambiguous {
            compiled.push(CompiledDocument {
                name: name.to_string(),
                function_name,
                source: Err(ambiguous_uri(other)),
                namespaces: None,
                root_type: None,
                public: true,
            });
            continue;
        }
        group.push((compiled.len(), name, xaml, root_uri.map(|root| format!("{root}{name}"))));
        compiled.push(CompiledDocument {
            name: name.to_string(),
            function_name,
            source: Err(String::new()),
            namespaces: None,
            root_type: None,
            public,
        });
    }
    let aux_count = auxiliary.len();
    let owned_count = group.len();
    if owned_count == 0 {
        return compiled;
    }
    let mut sources: Vec<DocumentSource<'_>> = Vec::with_capacity(aux_count + owned_count);
    // Transform auxiliary merge targets BEFORE owned documents so chained `MergeResourceInclude`
    // dictionaries have already inlined their own merged entries before an owned document merges
    // them (#2310).
    sources.extend(auxiliary.iter().map(|document| DocumentSource {
        name: document.name,
        xaml: document.xaml,
        base_uri: document.uri.clone().or_else(|| root_uri.map(|root| format!("{root}{}", document.name))),
        root_type: None,
    }));
    sources.extend(group.iter().map(|(_, name, xaml, base_uri)| DocumentSource {
        name,
        xaml,
        base_uri: base_uri.clone(),
        root_type: None,
    }));
    let types = host.types;
    match transform_group(host.type_system.clone(), &sources, options, &host.parsers) {
        Ok(transformed) => {
            let (aux_transformed, owned_transformed) = transformed.split_at(aux_count);
            // The build methods of the documents of the group, by their functions: what
            // an include the group transformers linked calls.
            let names: Vec<String> = group.iter().map(|(index, _, _, _)| compiled[*index].function_name.clone()).collect();
            let functions_of_group = || {
                let mut functions = DocumentFunctions::default();
                (functions.backend, functions.bytecode_image) = super::transform::selected_xaml_backend();
                for (name, transformed) in names.iter().zip(owned_transformed) {
                    if let (Some(build), Some(root_class)) = (&transformed.build, root_value_handle_of(types, &transformed.root)) {
                        functions.insert_value(build, name, root_class);
                    }
                }
                for (aux, transformed) in auxiliary.iter().zip(aux_transformed) {
                    if let (Some(build_path), Some(build), Some(root_class)) =
                        (aux.build_path, &transformed.build, root_value_handle_of(types, &transformed.root))
                    {
                        functions.insert_value(build, build_path, root_class);
                    }
                }
                functions
            };
            // The functions each document calls.
            let mut calls: Vec<(usize, Vec<String>)> = Vec::with_capacity(group.len());
            // The namespace information of the documents, one constant per distinct table.
            let mut tables: Vec<String> = Vec::new();
            for ((index, name, _, _), transformed) in group.iter().zip(owned_transformed) {
                let functions = functions_of_group();
                let document = &mut compiled[*index];
                let Some(namespaces) = &transformed.namespaces else {
                    document.source = Err("the document has no namespace information".to_string());
                    continue;
                };
                let table = namespaces.source(&reflection_path_types(types, &transformed.configuration, &transformed.root));
                let table_index = match tables.iter().position(|known| *known == table) {
                    Some(known) => known,
                    None => {
                        tables.push(table.clone());
                        tables.len() - 1
                    }
                };
                let constant = format!("XML_NAMESPACES_{table_index}");
                document.root_type = root_type_name(&transformed.root);
                let _ = types.take_unanswered();
                document.source = emit_function(
                    types,
                    &transformed.root,
                    &transformed.configuration,
                    transformed.base_uri.as_deref(),
                    &constant,
                    &document.function_name,
                    name,
                    &functions,
                    None,
                )
                .map(|source| if document.public { source } else { source.replacen("pub fn ", "pub(crate) fn ", 1) })
                .map_err(|e| e.to_string());
                // A question the type system of the host could not answer: the document is
                // refused with it, whatever was emitted from the answer it gave instead.
                let unanswered = types.take_unanswered();
                if !unanswered.is_empty() {
                    document.source = Err(format!("the type system of the host cannot answer: {}", unanswered.join("; ")));
                }
                document.namespaces = Some((constant, table));
                calls.push((*index, functions.called()));
            }
            // A document that calls the function of a document that is not eligible is not
            // eligible either.
            loop {
                let failed: Vec<(usize, String)> = calls
                    .iter()
                    .filter(|(index, _)| compiled[*index].source.is_ok())
                    .filter_map(|(index, called)| {
                        called
                            .iter()
                            .find(|function| compiled.iter().any(|d| d.function_name == **function && d.source.is_err()))
                            .map(|function| (*index, function.clone()))
                    })
                    .collect();
                if failed.is_empty() {
                    break;
                }
                for (index, function) in failed {
                    compiled[index].source = Err(format!("it calls `{function}`, whose document is not eligible"));
                }
            }
        }
        Err(error) => {
            for (index, _, _, _) in &group {
                compiled[*index].source = Err(format!("{GROUP_NOT_TRANSFORMED}{}", error.message()));
            }
        }
    }
    compiled
}

/// [`generate_file`] against the type system of `host` ([`compile_documents_with`]).
pub fn generate_file_with(
    host: &EmitterHost<'_>,
    assembly_name: &str,
    root_uri: &str,
    documents: &[(&str, &str)],
    options: &TransformOptions,
) -> GeneratedFile {
    generate_file_with_auxiliary(host, assembly_name, root_uri, documents, &[], options)
}

/// [`generate_file_with`] with auxiliary documents from other groups of the same crate
/// supplied for compile-time `MergeResourceInclude` resolution (#2310).
pub fn generate_file_with_auxiliary(
    host: &EmitterHost<'_>,
    assembly_name: &str,
    root_uri: &str,
    documents: &[(&str, &str)],
    auxiliary: &[AuxiliaryDocument<'_>],
    options: &TransformOptions,
) -> GeneratedFile {
    file_of(assembly_name, root_uri, compile_documents_with_auxiliary(host, documents, auxiliary, Some(root_uri), options))
}

/// The generated file of the compiled documents of an assembly.
pub(super) fn file_of(assembly_name: &str, root_uri: &str, compiled: Vec<CompiledDocument>) -> GeneratedFile {
    let mut source = String::new();
    source.push_str("// @generated by the Rust emitter of ferroui-markup-xaml-loader (rust_emitter::generate_file).\n");
    source.push_str("// Do not edit: regenerate it (see the header of the module that includes this file).\n");
    source.push('\n');
    source.push_str("#[allow(unused_imports)]\n");
    source.push_str("use ::ferroui_markup_xaml::xaml_il::runtime::compiled as rt;\n");
    source.push('\n');
    source.push_str("/// The assembly the documents of this file belong to.\n");
    source.push_str(&format!("pub const ASSEMBLY_NAME: &str = {};\n", rust_string_literal(assembly_name)));
    source.push('\n');
    source.push_str("/// The URI of a document is this followed by its name.\n");
    source.push_str(&format!("pub const ROOT_URI: &str = {};\n", rust_string_literal(root_uri)));
    source.push('\n');
    source.push_str("/// An untyped build function: the root object as the loader returns it.\n");
    source.push_str("pub type BuildDocument = fn(\n");
    source.push_str("    ::core::option::Option<::std::rc::Rc<dyn ::ferroui_base::metadata::IServiceProvider>>,\n");
    source.push_str(") -> ::core::result::Result<::ferroui_base::BoxedValue, ::ferroui_markup_xaml::XamlLoadError>;\n");

    let mut constants: Vec<&(String, String)> = Vec::new();
    for document in &compiled {
        if let (Ok(_), Some(namespaces)) = (&document.source, &document.namespaces) {
            if !constants.iter().any(|known| known.0 == namespaces.0) {
                constants.push(namespaces);
            }
        }
    }
    for (constant, value) in constants {
        source.push('\n');
        source.push_str("/// The XML namespaces of documents of this file, as the compiler resolved them.\n");
        source.push_str(&format!("const {constant}: rt::XmlNamespaceTable = {value};\n"));
    }

    let mut report = Vec::with_capacity(compiled.len());
    let mut table = Vec::new();
    let mut exported = Vec::new();
    for document in &compiled {
        match &document.source {
            Ok(function) => {
                exported.push((
                    document.name.clone(),
                    document.root_type.clone().unwrap_or_default(),
                    document.function_name.clone(),
                    document.public,
                ));
                source.push('\n');
                source.push_str(function);
                if document.public {
                    source.push('\n');
                    source.push_str("#[optimize(size)]\n");
                    source.push_str(&format!("fn {}(\n", untyped_function_name(&document.function_name)));
                    source.push_str("    service_provider: ::core::option::Option<::std::rc::Rc<dyn ::ferroui_base::metadata::IServiceProvider>>,\n");
                    source.push_str(") -> ::core::result::Result<::ferroui_base::BoxedValue, ::ferroui_markup_xaml::XamlLoadError> {\n");
                    source.push_str(&format!("    let root = {}(service_provider)?;\n", document.function_name));
                    source.push_str("    ::core::result::Result::Ok(::std::rc::Rc::new(root) as ::ferroui_base::BoxedValue)\n");
                    source.push_str("}\n");
                    table.push(format!(
                        "    ({}, {} as BuildDocument),\n",
                        rust_string_literal(&document.name),
                        untyped_function_name(&document.function_name)
                    ));
                }
                report.push((document.name.clone(), None));
            }
            Err(reason) => report.push((document.name.clone(), Some(reason.clone()))),
        }
    }

    source.push('\n');
    source.push_str("/// The build function of every eligible public document, by document name.\n");
    source.push_str("pub const DOCUMENTS: &[(&str, BuildDocument)] = &[\n");
    for entry in &table {
        source.push_str(entry);
    }
    source.push_str("];\n");
    source.push('\n');
    source.push_str("/// The loader of the compiled markup of the assembly: builds the document with the URI\n");
    source.push_str("/// `uri` (compared as upstream's `OrdinalIgnoreCase`, `rt::uri_equals`); `Ok(None)` if this\n");
    source.push_str("/// file has no such document,\n");
    source.push_str("/// the load error of the build if it fails.\n");
    source.push_str("#[optimize(size)]\n");
    source.push_str("pub fn try_load(\n");
    source.push_str("    service_provider: ::core::option::Option<&::std::rc::Rc<dyn ::ferroui_base::metadata::IServiceProvider>>,\n");
    source.push_str("    uri: &str,\n");
    source.push_str(") -> ::core::result::Result<::core::option::Option<::ferroui_base::BoxedValue>, ::ferroui_markup_xaml::XamlLoadError> {\n");
    // A request may spell the URI of a document with characters a URI escapes escaped: those
    // documents take the comparison that unescapes, which no other application links.
    let compare = match exported.iter().any(|(name, ..)| {
        uri_needs_unescaping(&format!("{root_uri}{name}"))
    }) {
        true => "uri_equals_escaped",
        false => "uri_equals",
    };
    source.push_str(&format!("    let ::core::option::Option::Some((_, build)) = ::core::iter::Iterator::find(&mut DOCUMENTS.iter(), |(document, _)| rt::{compare}(uri, ROOT_URI, document)) else {{\n"));
    source.push_str("        return ::core::result::Result::Ok(::core::option::Option::None);\n");
    source.push_str("    };\n");
    source.push_str("    let provider = ::ferroui_markup_xaml::xaml_il::runtime::XamlIlRuntimeHelpers::create_root_service_provider_v3(\n");
    source.push_str("        service_provider.cloned(),\n");
    source.push_str("    );\n");
    source.push_str("    build(::core::option::Option::Some(provider)).map(::core::option::Option::Some)\n");
    source.push_str("}\n");
    source.push('\n');
    source.push_str("/// Registers the documents of this file as the compiled markup of the assembly.\n");
    source.push_str("#[optimize(size)]\n");
    source.push_str("pub fn register_compiled_xaml() {\n");
    source.push_str("    ::ferroui_markup_xaml::FerroXamlLoader::register_compiled_xaml(ASSEMBLY_NAME, try_load);\n");
    source.push_str("}\n");
    let names: Vec<(String, String)> = compiled
        .iter()
        .filter(|document| document.source.is_ok())
        .map(|document| (document.function_name.clone(), document.name.clone()))
        .collect();
    let position_map = position_map(&source, &names);
    GeneratedFile {
        source,
        position_map,
        documents: report,
        assembly_name: assembly_name.to_string(),
        root_uri: root_uri.to_string(),
        compiled: exported,
    }
}

/// The full name (`Namespace.Name`) of the type of the root of a transformed document.
fn root_type_name(root: &std::rc::Rc<dyn xamlx::ast::IXamlAstNode>) -> Option<String> {
    use xamlx::ast::{XamlAstExtensions, XamlAstNodeExtensions};
    let value = root.cast::<dyn xamlx::ast::IXamlAstValueNode>()?;
    value.type_().get_clr_type().ok().map(|type_| type_.full_name())
}

/// The position map of a generated file (docs/porting/xaml.md, 9.3.6): the
/// link from a line of generated Rust (where rustc reports an error) back to
/// the XAML node it was emitted for. `functions` are the build functions of
/// the file with their documents; the build functions of their deferred
/// content (`<function>_deferred_<n>`), those of the content that waits for its first reader
/// (`<function>_content_<n>`) and the parts of a split function
/// (`<function>_part_<n>`) belong to the same documents. Inside
/// a build function every position
/// marker the emitter writes (`// <document>(<line>,<position>) <what>`)
/// heads the lines up to the next marker or the end of the function; each
/// such range is one entry:
///
/// ```text
/// {"file_lines": [first, last], "document": "name.xaml", "line": 3, "position": 7}
/// ```
///
/// Generated lines are counted from 1. The text is deterministic.
pub fn position_map(source: &str, functions: &[(String, String)]) -> String {
    let mut entries: Vec<String> = Vec::new();
    let mut document: Option<&str> = None;
    // (first line, document line, document position) of the open range.
    let mut open: Option<(usize, i32, i32)> = None;
    let close = |entries: &mut Vec<String>, open: &mut Option<(usize, i32, i32)>, document: &str, last: usize| {
        if let Some((first, line, position)) = open.take() {
            entries.push(format!(
                "    {{\"file_lines\": [{first}, {last}], \"document\": {}, \"line\": {line}, \"position\": {position}}}",
                json_string(document)
            ));
        }
    };
    for (index, text) in source.lines().enumerate() {
        let number = index + 1;
        if let Some(name) = functions.iter().find_map(|(function, name)| {
            let build = text
                .strip_prefix("pub fn ")
                .or_else(|| text.strip_prefix("pub(crate) fn "))
                .and_then(|rest| rest.strip_prefix(function.as_str()));
            let deferred = || {
                let rest = text.strip_prefix("fn ")?.strip_prefix(function.as_str())?;
                let rest = rest
                    .strip_prefix("_deferred_")
                    .or_else(|| rest.strip_prefix("_content_"))
                    .or_else(|| rest.strip_prefix("_part_"))
                    .or_else(|| rest.strip_prefix("_unit_"))?;
                rest.trim_start_matches(|c: char| c.is_ascii_digit()).starts_with('(').then_some(rest)
            };
            build.filter(|rest| rest.starts_with('(')).or_else(deferred).map(|_| name)
        }) {
            document = Some(name);
            continue;
        }
        let Some(current) = document else { continue };
        if text == "}" {
            close(&mut entries, &mut open, current, number - 1);
            document = None;
            continue;
        }
        let marker = current.replace(['\r', '\n'], " ");
        if let Some(rest) = text.trim_start().strip_prefix("// ").and_then(|rest| rest.strip_prefix(marker.as_str())) {
            let position = rest
                .strip_prefix('(')
                .and_then(|rest| rest.split_once(')'))
                .and_then(|(numbers, _)| numbers.split_once(','))
                .and_then(|(line, position)| Some((line.parse::<i32>().ok()?, position.parse::<i32>().ok()?)));
            if let Some((line, position)) = position {
                close(&mut entries, &mut open, current, number - 1);
                open = Some((number, line, position));
            }
        }
    }
    let mut map = String::from("{\n  \"entries\": [\n");
    map.push_str(&entries.join(",\n"));
    if !entries.is_empty() {
        map.push('\n');
    }
    map.push_str("  ]\n}\n");
    map
}

/// `text` as a JSON string literal.
fn json_string(text: &str) -> String {
    let mut literal = String::with_capacity(text.len() + 2);
    literal.push('"');
    for character in text.chars() {
        match character {
            '"' => literal.push_str("\\\""),
            '\\' => literal.push_str("\\\\"),
            '\n' => literal.push_str("\\n"),
            '\r' => literal.push_str("\\r"),
            '\t' => literal.push_str("\\t"),
            c if (c as u32) < 0x20 => literal.push_str(&format!("\\u{:04x}", c as u32)),
            c => literal.push(c),
        }
    }
    literal.push('"');
    literal
}

/// Why a public document is refused when the loader table cannot tell it from the public document
/// `other` (#849): their URIs are equal without regard to case.
fn ambiguous_uri(other: &str) -> String {
    format!(
        "the document is public and its URI is the URI of the public document `{other}` for the loader table, which \
         compares URIs without regard to case: rename one of them, or make one of them internal (`x:ClassModifier`)"
    )
}

/// The public constructor of a class that the loader table of its document
/// creates the class with (`XamlCompilerTaskExecutor`: a public parameterless
/// constructor, else a public constructor whose single parameter is the
/// service provider). The name is the associated function of the class.
///
/// [`generate_class_file`] picks it as upstream's compiler does unless its
/// caller states it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassConstructor {
    /// `new T()`: a function without parameters.
    Parameterless(&'static str),
    /// `new T(CreateRootServiceProviderV3(serviceProvider))`: a function that takes
    /// `Option<Rc<dyn IServiceProvider>>`.
    ServiceProvider(&'static str),
}

/// [`ClassConstructor`] with the function as owned text: the typed function of a constructor
/// a type system over the models declares is not a text of the program.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Constructor {
    Parameterless(String),
    ServiceProvider(String),
}

impl From<ClassConstructor> for Constructor {
    fn from(constructor: ClassConstructor) -> Self {
        match constructor {
            ClassConstructor::Parameterless(function) => Constructor::Parameterless(function.to_string()),
            ClassConstructor::ServiceProvider(function) => Constructor::ServiceProvider(function.to_string()),
        }
    }
}

impl Constructor {
    /// The constructor upstream's compiler creates the class with in the loader table
    /// (`XamlCompilerTaskExecutor`), read from the constructors the type system projects
    /// for the class: a public parameterless constructor (the default constructor of
    /// the class, `T::new()`), else a public constructor whose single parameter is the
    /// service provider (the typed function of the declared constructor,
    /// `T::__markup_new_<n>`). `Ok(None)` when the class has neither: upstream reports
    /// the document as not reachable through the loader and writes no entry for it.
    ///
    /// `Err` when the constructor exists and cannot be called from generated code: it
    /// has no typed function, the function is fallible, or its parameter is not
    /// `Option<Rc<dyn IServiceProvider>>`.
    fn of(
        types: &dyn EmitTypes,
        class_type: &Rc<dyn xamlx::type_system::IXamlType>,
        class: &dyn EmitClass,
        configuration: &xamlx::transform::TransformerConfiguration,
    ) -> Result<Option<Self>, String> {
        let constructors = class_type.constructors();
        if constructors.iter().any(|c| c.is_public() && !c.is_static() && c.parameters().is_empty()) {
            if !class.has_default_constructor() {
                return Err(format!("the parameterless constructor of {} is not its default constructor", class.full_name()));
            }
            return Ok(Some(Constructor::Parameterless("new".to_string())));
        }
        let service_provider = configuration.type_mappings.service_provider().map_err(|e| e.message())?;
        let Some(constructor) = constructors.iter().find(|c| {
            let parameters = c.parameters();
            c.is_public() && !c.is_static() && parameters.len() == 1 && parameters[0].equals(&*service_provider)
        }) else {
            return Ok(None);
        };
        let optional = types.known(Known::OptionServiceProvider);
        let emit = types
            .constructor(&**constructor)
            .filter(|constructor| constructor.parameter_handles.first().copied().flatten().is_some_and(|handle| handle.id() == optional))
            .and_then(|constructor| constructor.declared.flatten())
            .filter(|emit| !emit.fallible)
            .ok_or_else(|| {
                format!(
                    "the constructor of {} that takes the service provider has no typed function \
                     `fn(Option<Rc<dyn IServiceProvider>>) -> Ref<Self>`",
                    class.full_name()
                )
            })?;
        Ok(Some(Constructor::ServiceProvider(emit.function)))
    }
}

/// The text of the directive `x:<name>` of the root of the document `xaml`: `Ok(None)`
/// when the root has no such directive, `Ok(Some(None))` when its value is not text.
fn root_directive(xaml: &str, name: &str) -> Result<Option<Option<String>>, String> {
    use xamlx::ast::{XamlAstNodeExtensions, XamlAstObjectNode, XamlAstTextNode, XamlAstXmlDirective};
    let parsed = xamlx::parsers::XDocumentXamlParser::parse(xaml, None).map_err(|e| e.message())?;
    let root = parsed.root().map_err(|e| e.message())?;
    let Some(root) = root.cast::<XamlAstObjectNode>() else {
        return Ok(None);
    };
    let children = root.children.borrow();
    let directive = children.iter().filter_map(|child| child.cast::<XamlAstXmlDirective>()).find(|directive| {
        directive.namespace.borrow().as_deref() == Some(xamlx::xaml_namespaces::XamlNamespaces::XAML2006)
            && *directive.name.borrow() == name
    });
    let Some(directive) = directive else {
        return Ok(None);
    };
    let text = directive.values.borrow().first().and_then(|value| value.cast::<XamlAstTextNode>()).map(|text| text.text());
    Ok(Some(text))
}

/// Whether the document `xaml` is public, from the `x:ClassModifier` directive of
/// its root (`XamlCompilerTaskExecutor`): `Public` is public, `NotPublic` and
/// `Internal` are not (compared without regard to case), a document without the
/// directive is public. `Ok(None)` when the directive is absent.
fn class_modifier_public(xaml: &str) -> Result<Option<bool>, String> {
    let Some(text) = root_directive(xaml, "ClassModifier")? else {
        return Ok(None);
    };
    match text.map(|text| text.trim().to_lowercase()).as_deref() {
        Some("public") => Ok(Some(true)),
        // The XAML specification uses "Public" and "NotPublic", the WPF documentation "public" and "internal".
        Some("notpublic") | Some("internal") => Ok(Some(false)),
        _ => Err("Invalid value for x:ClassModifier. Expected value are: Public, NotPublic (internal).".to_string()),
    }
}

/// The full name of the class of the document `xaml` (the `x:Class` directive of its
/// root, as the parser of the compiler reads it), or nothing for a document without one:
/// what a host that does not ask the run-time loader finds the class of a document by.
pub fn class_of_document(xaml: &str) -> Result<Option<String>, String> {
    Ok(root_directive(xaml, "Class")?.flatten().map(|class| class.trim().to_string()))
}

/// The group the document of a class is compiled as, read from the documents of its
/// crate instead of from the run-time loader: the document `class_document` and every
/// document of `documents` (`(name, xaml)`, by their path below `root_uri`) it includes,
/// directly or not, in the order the includes are met. It is the group
/// [`generate_class_file`] gets from `FerroRuntimeXamlLoader::document_group_without`,
/// with `documents` in the place of the assets of the crate: a document of another
/// crate is not among them, so an include of one is left to the compiled markup of that
/// crate. Each document is `(name, xaml, URI)` as [`ClassGroup::documents`] takes it.
pub fn class_document_group(
    root_uri: &str,
    documents: &[(&str, &str)],
    class_document: &str,
) -> Result<Vec<(String, String, Option<String>)>, String> {
    use ferroui_base::utilities::UriRef;
    // The URL of each document, and the documents its includes resolve to, as the run-time
    // loader finds them (`FerroRuntimeXamlLoader::document_group_without`).
    let mut uris: Vec<url::Url> = Vec::with_capacity(documents.len());
    for (name, _) in documents {
        let text = format!("{root_uri}{name}");
        uris.push(UriRef::parse_absolute(&text).map_err(|e| format!("The URI '{text}' of the XAML document {name} is invalid: {e}"))?);
    }
    let start = documents
        .iter()
        .position(|(name, _)| *name == class_document)
        .ok_or_else(|| format!("the document `{class_document}` of the class is not a document of the group"))?;
    // The documents in the order they are found; a document is found once.
    fn collect(documents: &[(&str, &str)], uris: &[url::Url], index: usize, found: &mut Vec<usize>) {
        for source in crate::back_end::include_sources(documents[index].1) {
            let Ok(reference) = UriRef::parse(&source) else { continue };
            let Ok(included) = reference.resolve(&uris[index]) else { continue };
            let Some(next) = uris.iter().position(|uri| uri.as_str() == included.as_str()) else { continue };
            if found.contains(&next) {
                continue;
            }
            found.push(next);
            collect(documents, uris, next, found);
        }
    }
    let mut found = vec![start];
    collect(documents, &uris, start, &mut found);
    Ok(found
        .into_iter()
        .map(|index| (uris[index].path().trim_start_matches('/').to_string(), documents[index].1.to_string(), Some(uris[index].to_string())))
        .collect())
}

/// The documents of a class, for [`generate_class_file_with`].
pub struct ClassGroup<'a> {
    /// The type of the class in the type system of the host.
    pub class: Rc<dyn xamlx::type_system::IXamlType>,
    /// The documents `(name, xaml, URI)`: the document of the class, then the documents it
    /// includes, directly or not ([`class_document_group`]).
    pub documents: &'a [(String, String, Option<String>)],
    /// The constructor of the class, or nothing to let the compiler pick it
    /// ([`generate_class_file`]).
    pub constructor: Option<ClassConstructor>,
    /// The absolute path of the module the file is the body of.
    pub module_path: &'a str,
}

/// [`generate_class_file`] against the type system of `host`, for the documents `group`
/// states: the document of the class is transformed to populate an instance of
/// [`ClassGroup::class`], and the class, its public Rust path and its constructor are the
/// ones the type system of the host states for that type. A question the type system
/// cannot answer for a document makes the class not eligible, with the question.
pub fn generate_class_file_with(host: &EmitterHost<'_>, group: &ClassGroup<'_>, options: &TransformOptions) -> Result<ClassFile, String> {
    generate_class_file_with_auxiliary(host, group, &[], options)
}

/// [`generate_class_file_with`] with auxiliary documents from other groups of the same crate
/// supplied for compile-time `MergeResourceInclude` resolution (#2310). Only `group.documents`
/// are emitted into the class file and its loader table.
pub fn generate_class_file_with_auxiliary(
    host: &EmitterHost<'_>,
    group: &ClassGroup<'_>,
    auxiliary: &[AuxiliaryDocument<'_>],
    options: &TransformOptions,
) -> Result<ClassFile, String> {
    let types = host.types;
    let (documents, module_path) = (group.documents, group.module_path);
    if documents.is_empty() {
        return Err("the group of the class has no document".to_string());
    }
    let class = types
        .class_of(&*group.class)
        .ok_or_else(|| format!("{} is not a class of the object model", group.class.full_name()))?;
    let aux_count = auxiliary.len();
    let owned_count = documents.len();
    let mut sources: Vec<DocumentSource<'_>> = Vec::with_capacity(aux_count + owned_count);
    // Transform auxiliary merge targets BEFORE owned documents so chained `MergeResourceInclude`
    // dictionaries have already inlined their own merged entries before the class document merges
    // them (#2310).
    sources.extend(auxiliary.iter().map(|document| DocumentSource {
        name: document.name,
        xaml: document.xaml,
        base_uri: document.uri.clone(),
        root_type: None,
    }));
    sources.extend(documents.iter().enumerate().map(|(index, (name, xaml, base_uri))| DocumentSource {
        name,
        xaml,
        base_uri: base_uri.clone(),
        root_type: (index == 0).then(|| group.class.clone()),
    }));
    let all_transformed = transform_group(host.type_system.clone(), &sources, options, &host.parsers)
        .map_err(|error| format!("{CLASS_GROUP_NOT_TRANSFORMED}{}", error.message()))?;
    let (aux_transformed, transformed) = all_transformed.split_at(aux_count);
    let constructor = match group.constructor {
        Some(constructor) => Some(Constructor::from(constructor)),
        None => Constructor::of(types, &group.class, class, &transformed[0].configuration)?,
    };
    let mut warnings = Vec::new();
    if constructor.is_none() {
        warnings.push(format!(
            "XAML resource \"{}\" won't be reachable via runtime loader, as no public constructor was found",
            documents[0].2.clone().unwrap_or_default()
        ));
    }

    // Whether each document is public. A class document follows its class, which has a
    // public Rust path; the directive, if present, must agree, as upstream validates it.
    let mut public = Vec::with_capacity(documents.len());
    for (index, document) in documents.iter().enumerate() {
        let modifier = class_modifier_public(&document.1).map_err(|reason| format!("{}: {reason}", document.0))?;
        if index == 0 && modifier == Some(false) {
            return Err(format!("{}: XAML file x:ClassModifier doesn't match the x:Class type modifiers.", document.0));
        }
        public.push(modifier.unwrap_or(true));
    }
    // Two public documents the loader table cannot tell apart: an error that names both (#849).
    for index in 1..documents.len() {
        let ambiguous = |&other: &usize| public[other] && same_document_uri(&documents[other].0, &documents[index].0);
        if let Some(other) = (0..index).find(ambiguous).filter(|_| public[index]) {
            return Err(format!("{}: {}", documents[index].0, ambiguous_uri(&documents[other].0)));
        }
    }

    let allocated = CompiledGroupKind::Class.function_names(documents.iter().map(|(name, _, _)| name.as_str()));

    // The functions of the documents, by their build methods.
    let mut functions = DocumentFunctions::default();
    (functions.backend, functions.bytecode_image) = super::transform::selected_xaml_backend();
    let mut names = Vec::with_capacity(documents.len());
    let mut has_build = vec![false; documents.len()];
    for (index, (document, function_name)) in transformed.iter().zip(allocated).enumerate() {
        if index > 0 {
            if let (Some(build), Some(root_class)) = (&document.build, root_value_handle_of(types, &document.root)) {
                functions.insert_value(build, &function_name, root_class);
                has_build[index] = true;
            }
        }
        names.push(function_name);
    }
    for (aux, document) in auxiliary.iter().zip(aux_transformed) {
        if let (Some(build_path), Some(build), Some(root_class)) =
            (aux.build_path, &document.build, root_value_handle_of(types, &document.root))
        {
            functions.insert_value(build, build_path, root_class);
        }
    }

    // The units the compiled markup is partitioned into (#568, step 2 of
    // docs/porting/theme-trimming.md): every document a merge inlined into another one is a unit
    // of its own unless it is ambient. Planned from the documents and from where the merges took
    // the entries from.
    let origins = transformed[0].configuration.get_extra::<MergedEntryOrigins>().ok();
    let plan = origins.as_ref().and_then(|origins| {
        if auxiliary.is_empty() {
            theme_unit_graph::plan(documents, &origins.documents())
        } else {
            let mut all_documents = Vec::with_capacity(owned_count + auxiliary.len());
            all_documents.extend_from_slice(documents);
            all_documents.extend(auxiliary.iter().map(|document| {
                (document.name.to_string(), document.xaml.to_string(), document.uri.clone())
            }));
            theme_unit_graph::plan(&all_documents, &origins.documents())
        }
    });
    if let (Some(origins), Some(plan)) = (&origins, &plan) {
        let unit_names = plan.units.iter().map(|unit| unit.name.clone()).collect();
        functions.set_units(UnitEmission::new(origins.clone(), plan.unit_of_uri.clone(), unit_names));
    }

    // The document of the class, then the documents its calls reach and the public
    // documents with a build function (the entries of the loader table). A document the
    // group merged into another one that is not public is not called and not emitted, as
    // upstream removes it without compiling it.
    let mut tables: Vec<String> = Vec::new();
    let mut sources = Vec::with_capacity(documents.len());
    let mut not_eligible = Vec::new();
    let mut emitted: Vec<usize> = Vec::new();
    // Whether the document of the class uses `{x:Bind}`: the class then gets the accessor of the
    // bindings of its root (`bindings()`, docs/porting/x-bind.md, section 6).
    let mut class_uses_x_bind = false;
    let loadable: Vec<usize> =
        (1..documents.len()).filter(|index| public[*index] && has_build[*index]).collect();
    let mut pending: Vec<usize> = loadable.iter().rev().copied().collect();
    pending.push(0);
    while let Some(index) = pending.pop() {
        if emitted.contains(&index) {
            continue;
        }
        emitted.push(index);
        let (document, transformed, function_name) = (&documents[index], &transformed[index], &names[index]);
        let namespaces = transformed.namespaces.as_ref().ok_or_else(|| format!("{}: no namespace information", document.0))?;
        // The paths of the units of a theme go into the units' tables (#612, root D).
        let table = namespaces.source(
            &reflection_path_types_by_unit(types, &transformed.configuration, &transformed.root, functions.units()).0,
        );
        let table_index = match tables.iter().position(|known| *known == table) {
            Some(known) => known,
            None => {
                tables.push(table);
                tables.len() - 1
            }
        };
        let populate = (index == 0).then_some(class);
        let _ = types.take_unanswered();
        match emit_function(
            types,
            &transformed.root,
            &transformed.configuration,
            transformed.base_uri.as_deref(),
            &format!("XML_NAMESPACES_{table_index}"),
            function_name,
            &document.0,
            &functions,
            populate,
        ) {
            Ok(source) => {
                if index == 0 && source.contains(X_BIND_EXTENSION_PATH) {
                    class_uses_x_bind = true;
                }
                sources.push(source)
            }
            Err(reason) => not_eligible.push(format!("{}: {reason}", document.0)),
        }
        // A question the type system of the host could not answer: the document is
        // refused with it, whatever was emitted from the answer it gave instead.
        let unanswered = types.take_unanswered();
        if !unanswered.is_empty() {
            not_eligible.push(format!("{}: the type system of the host cannot answer: {}", document.0, unanswered.join("; ")));
        }
        for called in functions.called() {
            if let Some(next) = names.iter().position(|name| *name == called) {
                if !emitted.contains(&next) && !pending.contains(&next) {
                    pending.push(next);
                }
            }
        }
    }
    if !not_eligible.is_empty() {
        return Err(not_eligible.join("\n"));
    }

    let class_path = class.rust_path().ok_or_else(|| format!("no public Rust path is recorded for {}", class.full_name()))?;
    let mut source = String::new();
    source.push_str("// @generated by the Rust emitter of ferroui-markup-xaml-loader (rust_emitter::generate_class_file).\n");
    source.push_str("// Do not edit: regenerate it (see the header of the module that includes this file).\n");
    source.push_str(&format!(
        "// The document of `{}` and the {} it calls, of a group of {} documents.\n",
        class.full_name(),
        sources.len() - 1,
        documents.len()
    ));
    source.push('\n');
    // Literal values of documents (such as 3.14 in a geometry) are not the constants clippy
    // thinks they approximate.
    source.push_str("#![allow(dead_code, unused_imports, clippy::approx_constant)]\n");
    source.push('\n');
    source.push_str("use ::ferroui_markup_xaml::xaml_il::runtime::compiled as rt;\n");
    for (index, table) in tables.iter().enumerate() {
        source.push('\n');
        source.push_str("/// The XML namespaces of documents of this file, as the compiler resolved them.\n");
        source.push_str(&format!("const XML_NAMESPACES_{index}: rt::XmlNamespaceTable = {table};\n"));
    }
    // The units and the table of all units, when an entry of a unit was taken out of the
    // functions of the documents (#568).
    let units = functions.units().filter(|units| units.runs().iter().any(|runs| !runs.is_empty()));
    let partitioned = units.is_some() && plan.is_some();
    source.push('\n');
    if partitioned {
        // The full theme populates through the table of all units; an application that keeps
        // some units populates through `populate_with_parts` (#568, step 3).
        source.push_str(&format!(
            "/// Populates `root` from the document of the class (`{}`) with every unit of the theme\n",
            names[0]
        ));
        source.push_str("/// (`populate_with_parts` with the table of all units).\n");
        source.push_str("#[optimize(size)]\n");
        source.push_str("pub fn populate(\n");
        source.push_str("    service_provider: ::core::option::Option<::std::rc::Rc<dyn ::ferroui_base::metadata::IServiceProvider>>,\n");
        source.push_str(&format!("    root: &::ferroui_base::Ref<::{}>,\n", class_path.trim_start_matches("::")));
        source.push_str(") -> ::core::result::Result<(), ::ferroui_markup_xaml::XamlLoadError> {\n");
        source.push_str(&format!("    populate_with_parts(service_provider, root, {THEME_UNITS_TABLE})\n"));
        source.push_str("}\n");
        source.push('\n');
        source.push_str(&format!(
            "/// Populates `root` from the document of the class (`{}`) with the units `parts` of the\n",
            names[0]
        ));
        source.push_str("/// theme, in canonical order (#568, step 3): the builds of its dictionaries apply those units\n");
        source.push_str("/// and leave the others out. With a root service provider over `service_provider`\n");
        source.push_str("/// (`XamlIlRuntimeHelpers.CreateRootServiceProviderV3`), as the run-time loader populates it.\n");
        source.push_str("#[optimize(size)]\n");
        source.push_str("pub fn populate_with_parts(\n");
        source.push_str("    service_provider: ::core::option::Option<::std::rc::Rc<dyn ::ferroui_base::metadata::IServiceProvider>>,\n");
        source.push_str(&format!("    root: &::ferroui_base::Ref<::{}>,\n", class_path.trim_start_matches("::")));
        source.push_str("    parts: rt::ThemeParts,\n");
        source.push_str(") -> ::core::result::Result<(), ::ferroui_markup_xaml::XamlLoadError> {\n");
        source.push_str("    rt::set_active_theme_units(THEME_CLASS, parts);\n");
    } else {
        source.push_str(&format!(
            "/// Populates `root` from the document of the class (`{}`), with a root service provider\n",
            names[0]
        ));
        source.push_str("/// over `service_provider` (`XamlIlRuntimeHelpers.CreateRootServiceProviderV3`), as the\n");
        source.push_str("/// run-time loader populates it.\n");
        source.push_str("#[optimize(size)]\n");
        source.push_str("pub fn populate(\n");
        source.push_str("    service_provider: ::core::option::Option<::std::rc::Rc<dyn ::ferroui_base::metadata::IServiceProvider>>,\n");
        source.push_str(&format!("    root: &::ferroui_base::Ref<::{}>,\n", class_path.trim_start_matches("::")));
        source.push_str(") -> ::core::result::Result<(), ::ferroui_markup_xaml::XamlLoadError> {\n");
    }
    source.push_str(&format!("    ::ferroui_markup_xaml::FerroXamlLoader::track_instance(<::{} as ::ferroui_base::StaticType>::TYPE, root);\n", class_path.trim_start_matches("::")));
    source.push_str(&format!("    if let Some(populate) = ::ferroui_markup_xaml::FerroXamlLoader::populate_override(<::{} as ::ferroui_base::StaticType>::TYPE) {{\n", class_path.trim_start_matches("::")));
    source.push_str("        return populate(service_provider.as_ref(), &(::std::rc::Rc::new(root.clone()) as ::ferroui_base::BoxedValue));\n    }\n");
    source.push_str("    let service_provider =\n");
    source.push_str("        ::ferroui_markup_xaml::xaml_il::runtime::XamlIlRuntimeHelpers::create_root_service_provider_v3(service_provider);\n");
    source.push_str(&format!("    {}(::core::option::Option::Some(service_provider), root)\n", names[0]));
    source.push_str("}\n");
    if class_uses_x_bind {
        source.push('\n');
        source.push_str(&x_bind_accessor(class_path));
    }
    for function in &sources {
        source.push('\n');
        source.push_str(function);
    }
    let theme_units = match (units, plan) {
        (Some(units), Some(plan)) => {
            source.push('\n');
            let type_keys: Vec<Vec<String>> = plan.units.iter().map(|unit| unit.type_keys.clone()).collect();
            source.push_str(&units.table(&class.full_name(), &type_keys));
            Some(ThemeUnitsModel {
                class: class.full_name(),
                table_path: format!("{module_path}::{THEME_UNITS_TABLE}"),
                units: plan.units,
            })
        }
        _ => None,
    };
    source.push('\n');
    source.push_str(&loader_table(documents, &names, &loadable, class_path, constructor.as_ref()));
    // The file is a module of the crate of the class: that crate is `crate` in it.
    let own_crate = class_path.trim_start_matches("::").split("::").next().unwrap_or_default();
    let source = source.replace(&format!("::{own_crate}::"), "crate::");

    // The emitted documents, as other crates see them: the class, and every other
    // document with its build function.
    let mut exported = Vec::with_capacity(emitted.len());
    for index in std::iter::once(0).chain((1..documents.len()).filter(|index| emitted.contains(index))) {
        let root_type = root_type_name(&transformed[index].root).unwrap_or_default();
        let uri = documents[index].2.clone().unwrap_or_default();
        exported.push(match index {
            0 => DocumentModel {
                uri,
                root_type,
                class_rust_path: Some(format!("::{}", class_path.trim_start_matches("::"))),
                build_path: None,
                populate_path: Some(format!("{module_path}::populate")),
                public: true,
            },
            _ => DocumentModel {
                uri,
                root_type,
                class_rust_path: None,
                build_path: Some(format!("{module_path}::{}", names[index])),
                populate_path: None,
                public: public[index],
            },
        });
    }
    Ok(ClassFile {
        source,
        warnings,
        assembly_name: options.local_assembly.clone().unwrap_or_default(),
        crate_name: own_crate.to_string(),
        documents: exported,
        theme_units,
        loadable_documents: constructor.iter().map(|_| 0).chain(loadable.iter().copied())
            .filter_map(|index| documents[index].2.clone()).collect(),
    })
}

/// The path generated code creates an `{x:Bind}` with: a document whose code names it uses
/// `x:Bind`.
const X_BIND_EXTENSION_PATH: &str = "::ferroui_markup_xaml::markup_extensions::XBindExtension::";

/// The accessor of the `{x:Bind}` bindings of a class whose document uses `x:Bind` (step X7 of
/// #525, docs/porting/x-bind.md, section 6): `MyPage::bindings()`, WinUI's `this.Bindings`, over
/// `XBindings::get_for_root`. It is an inherent method of the class, in the crate of the class,
/// as the file is a module of that crate.
fn x_bind_accessor(class_path: &str) -> String {
    let mut source = String::new();
    source.push_str(&format!("impl ::{} {{\n", class_path.trim_start_matches("::")));
    source.push_str("    /// The `{x:Bind}` bindings of the root of the document of this class (WinUI's\n");
    source.push_str("    /// `this.Bindings`): `initialize`, `update` and `stop_tracking`. `None` until the document\n");
    source.push_str("    /// has populated the instance, or when it has no `x:Bind` of its root.\n");
    source.push_str("    pub fn bindings(&self) -> ::core::option::Option<::std::rc::Rc<::ferroui_markup_xaml::markup_extensions::XBindings>> {\n");
    source.push_str("        ::ferroui_markup_xaml::markup_extensions::XBindings::get_for_root(self)\n");
    source.push_str("    }\n");
    source.push_str("}\n");
    source
}

/// The generated file of the documents of a class ([`generate_class_file`]).
pub struct ClassFile {
    /// The complete text of the file.
    pub source: String,
    /// The warnings of the compilation, with upstream's texts (`XamlLoaderUnreachable`).
    pub warnings: Vec<String>,
    assembly_name: String,
    crate_name: String,
    documents: Vec<DocumentModel>,
    /// The unit graph of the theme of the class (#568), when its markup is partitioned into units.
    theme_units: Option<ThemeUnitsModel>,
    loadable_documents: Vec<String>,
}

impl ClassFile {
    /// The units the markup of the class is partitioned into (#568), when it is.
    pub fn theme_units(&self) -> Option<&ThemeUnitsModel> {
        self.theme_units.as_ref()
    }

    /// Exact public URI entries of this class file's loader, including the class
    /// only when it has a callable constructor. Reading this list never constructs it.
    pub fn loadable_documents(&self) -> &[String] {
        &self.loadable_documents
    }
    /// The `.xamlmeta` of the file (docs/porting/xaml.md, 9.7.3): its compiled documents,
    /// for crates that include them. `dependencies` are the `.xamlmeta` files of the
    /// crates the documents include documents of, relative to the file the metadata is
    /// written to.
    pub fn metadata(&self, dependencies: &[&str]) -> XamlMetadata {
        XamlMetadata {
            name: self.assembly_name.clone(),
            crate_name: self.crate_name.clone(),
            documents: self.documents.clone(),
            dependencies: dependencies.iter().map(|path| path.to_string()).collect(),
            theme_units: self.theme_units.iter().cloned().collect(),
            references: Default::default(),
        }
    }
}

/// `try_load` of a class file: one entry per public document, in the order of the
/// group, as `XamlCompilerTaskExecutor` writes `!XamlLoader.TryLoad`.
fn loader_table(
    documents: &[(String, String, Option<String>)],
    names: &[String],
    loadable: &[usize],
    class_path: &str,
    constructor: Option<&Constructor>,
) -> String {
    let provider = "::ferroui_markup_xaml::xaml_il::runtime::XamlIlRuntimeHelpers::create_root_service_provider_v3(service_provider.cloned())";
    let class_path = class_path.trim_start_matches("::");
    let mut source = String::new();
    source.push_str("/// The loader of the compiled documents of this file (`!XamlLoader.TryLoad`): the object of the\n");
    source.push_str("/// public document with the URI `uri` (compared as upstream's `OrdinalIgnoreCase`,\n");
    source.push_str("/// `rt::uri_equals`); `Ok(None)` if this file has no such document, the load error of the build\n");
    source.push_str("/// if it fails.\n");
    source.push_str("#[optimize(size)]\n");
    source.push_str("pub fn try_load(\n");
    // A table whose only entry creates the class with its parameterless constructor does not
    // use the service provider.
    let uses_service_provider = !loadable.is_empty() || matches!(constructor, Some(Constructor::ServiceProvider(_)));
    let parameter = if uses_service_provider { "service_provider" } else { "_service_provider" };
    source.push_str(&format!(
        "    {parameter}: ::core::option::Option<&::std::rc::Rc<dyn ::ferroui_base::metadata::IServiceProvider>>,\n"
    ));
    // A table without entries (a class without a constructor the table can call, and no
    // loadable document) compares no URI.
    let uri = if constructor.is_some() || !loadable.is_empty() {
        "uri"
    } else {
        "_uri"
    };
    source.push_str(&format!("    {uri}: &str,\n"));
    source.push_str(") -> ::core::result::Result<::core::option::Option<::ferroui_base::BoxedValue>, ::ferroui_markup_xaml::XamlLoadError> {\n");
    // The class has an entry when it has a constructor the table can call.
    for index in constructor.iter().map(|_| 0).chain(loadable.iter().copied()) {
        let uri = documents[index].2.clone().unwrap_or_default();
        let compare = match uri_needs_unescaping(&uri) {
            true => "uri_equals_escaped",
            false => "uri_equals",
        };
        source.push_str(&format!("    if rt::{compare}(uri, {}, \"\") {{\n", rust_string_literal(&uri)));
        let value = match (index, constructor) {
            (0, Some(Constructor::Parameterless(function))) => format!("::{class_path}::{function}()"),
            (0, Some(Constructor::ServiceProvider(function))) => {
                format!("::{class_path}::{function}(::core::option::Option::Some({provider}))")
            }
            _ => format!("{}(::core::option::Option::Some({provider}))?", names[index]),
        };
        source.push_str(&format!(
            "        return ::core::result::Result::Ok(::ferroui_base::metadata::into_markup_value({value}));\n"
        ));
        source.push_str("    }\n");
    }
    source.push_str("    ::core::result::Result::Ok(::core::option::Option::None)\n");
    source.push_str("}\n");
    source
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Not from upstream (#2046): the loader table of a class file names only the parameters it
    /// uses, so that a class without an entry is no `unused_variables` warning of its crate.
    #[test]
    fn loader_table_without_entries_uses_no_parameter() {
        let empty = loader_table(&[], &[], &[], "crate::Fixture", None);
        assert!(empty.contains("    _service_provider: "), "{empty}");
        assert!(empty.contains("    _uri: &str,\n"), "{empty}");
        assert!(!empty.contains("#[allow("), "{empty}");

        let constructor = Constructor::Parameterless("new".to_string());
        let documents = [(
            "Fixture.xaml".to_string(),
            "Fixture".to_string(),
            Some("ferres://app/Fixture.xaml".to_string()),
        )];
        let table = loader_table(
            &documents,
            &["build_fixture".to_string()],
            &[],
            "crate::Fixture",
            Some(&constructor),
        );
        assert!(table.contains("    _service_provider: "), "{table}");
        assert!(table.contains("    uri: &str,\n"), "{table}");
        assert!(
            table.contains("    if rt::uri_equals(uri, \"ferres://app/Fixture.xaml\", \"\") {\n"),
            "{table}"
        );
    }

    /// Not from upstream: `x:ClassModifier` as `XamlCompilerTaskExecutor` reads it.
    #[test]
    fn class_modifier_decides_whether_a_document_is_public() {
        let document = |modifier: &str| {
            format!("<ResourceDictionary xmlns='https://github.com/ferroui' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'{modifier}/>")
        };
        assert_eq!(class_modifier_public(&document("")), Ok(None));
        assert_eq!(class_modifier_public(&document(" x:ClassModifier='Public'")), Ok(Some(true)));
        assert_eq!(class_modifier_public(&document(" x:ClassModifier=' public '")), Ok(Some(true)));
        assert_eq!(class_modifier_public(&document(" x:ClassModifier='NotPublic'")), Ok(Some(false)));
        assert_eq!(class_modifier_public(&document(" x:ClassModifier='internal'")), Ok(Some(false)));
        assert_eq!(
            class_modifier_public(&document(" x:ClassModifier='private'")),
            Err("Invalid value for x:ClassModifier. Expected value are: Public, NotPublic (internal).".to_string())
        );
    }

    /// Not from upstream: the class and the group of a class document are read from the
    /// documents of its crate as the run-time loader finds them among the assets: the
    /// document with the documents it includes, directly or not, each once, in the order
    /// the includes are met; a relative source is resolved against the including document,
    /// and a document of another assembly is not of the group.
    #[test]
    fn class_and_group_of_a_class_document_are_read_from_the_documents() {
        let namespaces = "xmlns='https://github.com/ferroui' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'";
        let theme = format!(
            "<Styles {namespaces} x:Class=' Fixture.Theme '>\
             <StyleInclude Source='/Controls/A.xaml'/>\
             <StyleInclude Source='ferres://Other/Unused.xaml'/>\
             <StyleInclude Source='Controls/B.xaml'/>\
             </Styles>"
        );
        let a = format!("<Styles {namespaces}><StyleInclude Source='B.xaml'/><StyleInclude Source='/Theme.xaml'/></Styles>");
        let plain = format!("<Styles {namespaces}/>");
        assert_eq!(class_of_document(&theme), Ok(Some("Fixture.Theme".to_string())));
        assert_eq!(class_of_document(&plain), Ok(None));

        let documents = [("Unused.xaml", plain.as_str()), ("Controls/B.xaml", plain.as_str()), ("Theme.xaml", theme.as_str()), ("Controls/A.xaml", a.as_str())];
        let group = class_document_group("ferres://Fixture/", &documents, "Theme.xaml").expect("the group");
        let found: Vec<(&str, Option<&str>)> = group.iter().map(|(name, _, uri)| (name.as_str(), uri.as_deref())).collect();
        assert_eq!(
            found,
            [
                ("Theme.xaml", Some("ferres://fixture/Theme.xaml")),
                ("Controls/A.xaml", Some("ferres://fixture/Controls/A.xaml")),
                ("Controls/B.xaml", Some("ferres://fixture/Controls/B.xaml")),
            ]
        );
        assert_eq!(group[0].1, theme);
        assert_eq!(
            class_document_group("ferres://Fixture/", &documents, "Missing.xaml"),
            Err("the document `Missing.xaml` of the class is not a document of the group".to_string())
        );
    }

    /// Not from upstream (#850): the group of a class is found from its includes as the parser of
    /// the documents reads them: a `Source` with an entity names the decoded file, a `>` in a key
    /// does not hide an include, and an include written in CDATA is text.
    #[test]
    fn the_group_of_a_class_follows_its_includes_as_parsed() {
        let namespaces = "xmlns='https://github.com/ferroui' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'";
        let theme = format!(
            "<Styles {namespaces} x:Class='Fixture.Theme'>\
             <Styles.Resources><ResourceDictionary><ResourceDictionary.MergedDictionaries>\
             <MergeResourceInclude Source='/A&amp;B.xaml'/>\
             <ResourceInclude x:Key='a>b' Source='/Keyed.xaml'/>\
             </ResourceDictionary.MergedDictionaries>\
             <x:String x:Key='Text'><![CDATA[<StyleInclude Source='/Text.xaml'/>]]></x:String>\
             </ResourceDictionary></Styles.Resources></Styles>"
        );
        let dictionary = format!("<ResourceDictionary {namespaces}/>");
        let styles = format!("<Styles {namespaces}/>");
        let documents = [
            ("Theme.xaml", theme.as_str()),
            ("A&B.xaml", dictionary.as_str()),
            ("Keyed.xaml", dictionary.as_str()),
            ("Text.xaml", styles.as_str()),
        ];
        let group = class_document_group("ferres://Fixture/", &documents, "Theme.xaml").expect("the group");
        let names: Vec<&str> = group.iter().map(|(name, _, _)| name.as_str()).collect();
        assert_eq!(names, ["Theme.xaml", "A&B.xaml", "Keyed.xaml"]);
    }
}

/// Whether the URI of a document may be requested escaped: it has a character that a URI escapes, or
/// an escape (as `rt::uri_needs_unescaping`, which the emitter does not link). Such a document is
/// compared with a request by `rt::uri_equals_escaped`, any other by `rt::uri_equals`.
fn uri_needs_unescaping(uri: &str) -> bool {
    uri.chars().any(|c| !c.is_ascii() || c.is_ascii_control() || " %\"<>`{}#?^|\\".contains(c))
}

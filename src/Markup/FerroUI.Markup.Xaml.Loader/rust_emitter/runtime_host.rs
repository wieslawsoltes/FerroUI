//! The run-time host of the emitter: the documents are transformed against the run-time
//! type system of the calling thread ([`EmitterHost::runtime`]: the types the process
//! registered, with [`RuntimeEmitTypes`]) and the group and the class of a class document
//! are the ones the run-time loader finds. A host of this kind links the framework
//! (docs/porting/xaml.md, 9.6): a test of a crate that compares the result with a
//! checked-in file, and the run-time host of a build script.

use std::rc::Rc;

use ferroui_markup_xaml::RuntimeXamlLoaderConfiguration;
use xamlx::exceptions::XamlResult;
use xamlx::type_system::IXamlTypeSystem;

use crate::FerroXamlIlRuntimeCompiler;

use super::compiled::{CLASS_GROUP_NOT_TRANSFORMED, GROUP_NOT_TRANSFORMED};
use super::compiled::{
    compile_documents_with_auxiliary, file_of, generate_class_file_with, AuxiliaryDocument, ClassConstructor,
    ClassFile, ClassGroup, CompiledDocument, EmitterHost, GeneratedFile,
};
use super::compiled_resources::CompiledMarkupTypeSystem;
use super::runtime_types::RuntimeEmitTypes;
use ferroui_build_scan::compiled_names::function_name_of;
use super::transform::TransformOptions;
#[cfg(any(test, feature = "testing"))]
use super::transform::{transform_group, DocumentSource, TransformedDocument};
use ferroui_build_scan::xaml_metadata::XamlMetadata;

impl EmitterHost<'static> {
    /// The run-time type system of the calling thread (the types the process registered),
    /// with the compiled markup of `dependencies`.
    pub fn runtime(dependencies: &[XamlMetadata]) -> XamlResult<Self> {
        let runtime = FerroXamlIlRuntimeCompiler::type_system();
        let type_system: Rc<dyn IXamlTypeSystem> = match dependencies.is_empty() {
            true => runtime.as_type_system(),
            false => CompiledMarkupTypeSystem::new(runtime.as_type_system(), dependencies)?,
        };
        Ok(Self { type_system, types: &RuntimeEmitTypes, parsers: vec![Rc::new(crate::runtime::RuntimeCompileTimeValueParser)] })
    }
}

/// The documents `(name, xaml, base URI, class of the root instance)` transformed as one
/// group against the run-time type system, with the compiled markup of `dependencies`. A
/// document with the class of its root instance (`x:Class`) is transformed to populate an
/// instance of that class.
#[cfg(any(test, feature = "testing"))]
#[allow(clippy::type_complexity)]
fn transform_with_runtime_types(
    documents: &[(&str, &str, Option<String>, Option<&'static ferroui_base::TypeInfo>)],
    configuration: &RuntimeXamlLoaderConfiguration,
    dependencies: &[XamlMetadata],
) -> XamlResult<Vec<TransformedDocument>> {
    let host = EmitterHost::runtime(dependencies)?;
    let runtime = FerroXamlIlRuntimeCompiler::type_system();
    let sources: Vec<DocumentSource<'_>> = documents
        .iter()
        .map(|(name, xaml, base_uri, class)| DocumentSource {
            name,
            xaml,
            base_uri: base_uri.clone(),
            root_type: class.map(|class| runtime.type_of_class(class)),
        })
        .collect();
    transform_group(host.type_system, &sources, &TransformOptions::of(configuration), &host.parsers)
}

/// Parses, transforms and emits the documents (`(name, xaml)`) of an assembly
/// with the configuration of the run-time loader, against the run-time type system
/// ([`compile_documents_with`] and [`EmitterHost::runtime`]). The documents are
/// transformed as ONE group, as upstream's build transforms the documents of
/// an assembly and the run-time loader a group of documents: the group
/// transformers see every document, so includes between them are resolved.
/// With `root_uri` (`ferres://MyApp/`) the base URI of a document is the
/// root URI followed by its name, the URI it is loaded by.
///
/// Documents whose generated functions would have one name (names that differ
/// only in case or in characters that are not letters or digits, or a name
/// that ends in `_untyped`, `_deferred_<n>` or `_part_<n>`, the names of the
/// functions of an untyped build, of deferred content and of the parts of a
/// split function) get names disambiguated from their paths
/// ([`super::allocate_names`], #849); a document whose name is unique keeps
/// the established one. A public document whose URI the loader table cannot
/// tell from the URI of an earlier public document (they differ only in case)
/// is reported with that document and left out of the group. A group that does not transform
/// makes every document of it not eligible, with the error; a document with
/// an unsupported node is reported with the node, and the others are not
/// affected.
///
/// `dependencies` are the compiled markup of the crates the documents may include
/// documents of (their `.xamlmeta`, [`XamlMetadata::read`]): such an include calls the
/// build function of the included document in its crate, or creates its class, as
/// upstream links an include of a document of a referenced assembly (docs/porting/xaml.md,
/// 9.7.3).
pub fn compile_documents(
    documents: &[(&str, &str)],
    root_uri: Option<&str>,
    configuration: &RuntimeXamlLoaderConfiguration,
    dependencies: &[XamlMetadata],
) -> Vec<CompiledDocument> {
    compile_with_options(documents, &[], root_uri, &TransformOptions::of(configuration), dependencies)
}

fn compile_with_options(
    documents: &[(&str, &str)],
    auxiliary: &[AuxiliaryDocument<'_>],
    root_uri: Option<&str>,
    options: &TransformOptions,
    dependencies: &[XamlMetadata],
) -> Vec<CompiledDocument> {
    match EmitterHost::runtime(dependencies) {
        Ok(host) => compile_documents_with_auxiliary(&host, documents, auxiliary, root_uri, options),
        Err(error) => documents
            .iter()
            .map(|(name, _)| CompiledDocument {
                name: name.to_string(),
                function_name: function_name_of(name),
                source: Err(format!("{GROUP_NOT_TRANSFORMED}{}", error.message())),
                namespaces: None,
                root_type: None,
                public: true,
            })
            .collect(),
    }
}

/// The generated file of an assembly: the build function of every eligible
/// document, the table `DOCUMENTS` (document name, untyped build function) of
/// the public ones (`x:ClassModifier`; the build function of a document that
/// is not public is `pub(crate)`, upstream's `XamlVisibility.Assembly`),
/// `try_load` (the `CompiledXamlLoader` of the assembly: the document whose
/// URI is `<root_uri><name>`, compared without regard to case as upstream's
/// `string.Equals(.., StringComparison.OrdinalIgnoreCase)` compares it; a failed build
/// is its error, as it is the error of the run-time loader) and
/// `register_compiled_xaml()`.
///
/// `root_uri` ends with `/` (`ferres://MyApp/`). The text is deterministic:
/// the same documents give the same file.
///
/// `dependencies` as for [`compile_documents`].
pub fn generate_file(
    assembly_name: &str,
    root_uri: &str,
    documents: &[(&str, &str)],
    configuration: &RuntimeXamlLoaderConfiguration,
    dependencies: &[XamlMetadata],
) -> GeneratedFile {
    generate_file_with_runtime_types(assembly_name, root_uri, documents, &TransformOptions::of(configuration), dependencies)
}

/// Compiles against the registered runtime types with explicitly selected emitter options.
pub fn generate_file_with_runtime_types(
    assembly_name: &str,
    root_uri: &str,
    documents: &[(&str, &str)],
    options: &TransformOptions,
    dependencies: &[XamlMetadata],
) -> GeneratedFile {
    generate_file_with_runtime_types_auxiliary(assembly_name, root_uri, documents, &[], options, dependencies)
}

/// [`generate_file_with_runtime_types`] with auxiliary documents from other groups of the same
/// crate supplied for compile-time `MergeResourceInclude` resolution (#2310).
pub fn generate_file_with_runtime_types_auxiliary(
    assembly_name: &str,
    root_uri: &str,
    documents: &[(&str, &str)],
    auxiliary: &[AuxiliaryDocument<'_>],
    options: &TransformOptions,
    dependencies: &[XamlMetadata],
) -> GeneratedFile {
    file_of(assembly_name, root_uri, compile_with_options(documents, auxiliary, Some(root_uri), options, dependencies))
}

/// A group of documents with owned texts as the borrowed form
/// [`transform_with_runtime_types`] takes.
#[cfg(any(test, feature = "testing"))]
#[allow(clippy::type_complexity)]
fn borrowed<'a>(
    documents: &'a [(String, String, Option<String>, Option<&'static ferroui_base::TypeInfo>)],
) -> Vec<(&'a str, &'a str, Option<String>, Option<&'static ferroui_base::TypeInfo>)> {
    documents.iter().map(|(name, xaml, base_uri, class)| (name.as_str(), xaml.as_str(), base_uri.clone(), *class)).collect()
}

/// The transformed tree of one document as text (the AST dump of
/// [`crate::testing::objects::dump_tree`]): what the emitter walks, for diagnosing
/// why a document is not eligible. With the `testing` feature.
#[cfg(any(test, feature = "testing"))]
pub fn transformed_tree(name: &str, xaml: &str, configuration: &RuntimeXamlLoaderConfiguration) -> Result<String, String> {
    let transformed = transform_with_runtime_types(&[(name, xaml, None, None)], configuration, &[]).map_err(|error| error.message())?;
    transformed.first().map(|transformed| crate::testing::objects::dump_tree(&transformed.root)).ok_or_else(|| "The document was not transformed".to_string())
}

/// The namespace table of a document as the compiler resolves it. With the `testing` feature.
#[cfg(any(test, feature = "testing"))]
pub fn transformed_namespace_table(
    name: &str,
    xaml: &str,
    configuration: &RuntimeXamlLoaderConfiguration,
) -> Option<super::NamespaceTable> {
    let transformed = transform_with_runtime_types(&[(name, xaml, None, None)], configuration, &[]).ok()?;
    transformed.into_iter().next()?.namespaces
}

/// The transformed trees of the group of the document registered for
/// `class` (the document with every document it includes), as text, by
/// document name: what the emitter walks for a group. With the `testing`
/// feature.
#[cfg(any(test, feature = "testing"))]
pub fn transformed_class_group(class: &'static ferroui_base::TypeInfo) -> Result<Vec<(String, String)>, String> {
    let uri = crate::FerroRuntimeXamlLoader::class_document(class)
        .ok_or_else(|| format!("no document is registered for {}", class.full_name()))?;
    let group = crate::FerroRuntimeXamlLoader::document_group(&uri, &class.full_name()).map_err(|e| e.message().to_string())?;
    let mut documents = vec![(group.uri.path().trim_start_matches('/').to_string(), group.text, Some(group.uri.to_string()), Some(class))];
    for (uri, text) in group.included {
        documents.push((uri.path().trim_start_matches('/').to_string(), text, Some(uri.to_string()), None));
    }
    let mut configuration = RuntimeXamlLoaderConfiguration::new();
    configuration.local_assembly = group.assembly;
    let transformed = transform_with_runtime_types(&borrowed(&documents), &configuration, &[]).map_err(|error| error.message())?;
    Ok(documents
        .iter()
        .zip(transformed)
        .map(|(document, transformed)| (document.0.clone(), crate::testing::objects::dump_tree(&transformed.root)))
        .collect())
}

/// The generated file of the documents of a class: the document registered
/// for `class` (with `x:Class`) and every document it includes, transformed
/// as one group exactly as the run-time loader loads them
/// (`FerroRuntimeXamlLoader::load_object`), each emitted as a function: the
/// document of the class as `populate`, which populates an existing
/// instance, the others as build functions the include calls of the group
/// call, and every public document (`x:ClassModifier`) with a build function
/// even when the group merged it into another one. The file is a module of
/// the crate of the class (that crate is named `crate` in it).
///
/// The file ends with `try_load`, the `CompiledXamlLoader` of the documents
/// (upstream's `!XamlLoader.TryLoad`): a load by URI of
/// the document of the class creates the class with its constructor, a load of
/// another public document calls its build function with a root service
/// provider; a document that is not public has no entry, as upstream.
///
/// `constructor`: `None` lets the compiler pick the constructor of the class as
/// upstream's does ([`ClassConstructor`]); a class without one has no entry, and
/// [`ClassFile::warnings`] holds upstream's warning. `Some` states it, for a class
/// whose markup metadata declares constructors the class of upstream does not have
/// (the two themes: `new()` next to the constructor that takes the service provider,
/// where upstream has the one constructor with an optional parameter).
///
/// `module_path` is the absolute path of the module the file is the body of
/// (`::my_crate::compiled_xaml`), for the `.xamlmeta` of the file
/// ([`ClassFile::metadata`]). `dependencies` are the compiled markup of the
/// crates the documents may include documents of, as for
/// [`compile_documents`]: their documents are not part of the group.
///
/// `Err` lists the documents that are not eligible, with the reasons: a class
/// is compiled whole or not at all.
pub fn generate_class_file(
    class: &'static ferroui_base::TypeInfo,
    constructor: Option<ClassConstructor>,
    module_path: &str,
    dependencies: &[XamlMetadata],
) -> Result<ClassFile, String> {
    let uri = crate::FerroRuntimeXamlLoader::class_document(class)
        .ok_or_else(|| format!("no document is registered for {}", class.full_name()))?;
    // A document of a crate with compiled markup is that crate's: the include calls it there.
    let compiled_elsewhere = |uri: &url::Url| {
        let assembly = uri.as_str().split_once("://").and_then(|(_, rest)| rest.split('/').next()).unwrap_or_default();
        dependencies.iter().any(|metadata| metadata.name.to_lowercase() == assembly.to_lowercase())
    };
    let group = crate::FerroRuntimeXamlLoader::document_group_without(&uri, &class.full_name(), &compiled_elsewhere)
        .map_err(|e| e.message().to_string())?;
    let name_of = |uri: &url::Url| uri.path().trim_start_matches('/').to_string();
    let mut documents = vec![(name_of(&group.uri), group.text.clone(), Some(group.uri.to_string()))];
    for (uri, text) in &group.included {
        documents.push((name_of(uri), text.clone(), Some(uri.to_string())));
    }
    let mut configuration = RuntimeXamlLoaderConfiguration::new();
    configuration.local_assembly = group.assembly;
    // `{Binding}` compiles as the build compiles it (#603): compiled bindings, the default of
    // the build, unless the assembly states otherwise (`FerroUseCompiledBindingsByDefault`).
    configuration.use_compiled_bindings_by_default = compiles_bindings_by_default(group.assembly);
    let host = EmitterHost::runtime(dependencies).map_err(|error| format!("{CLASS_GROUP_NOT_TRANSFORMED}{}", error.message()))?;
    let class = ClassGroup {
        class: FerroXamlIlRuntimeCompiler::type_system().type_of_class(class),
        documents: &documents,
        constructor,
        module_path,
    };
    generate_class_file_with(&host, &class, &TransformOptions::of(&configuration))
}

/// Whether `{Binding}` is a compiled binding in the documents of `assembly` by default: the
/// value of its metadata entry `FerroUseCompiledBindingsByDefault` (`"True"` or `"False"`), and
/// compiled bindings, the default of the build (#603), when it states none.
fn compiles_bindings_by_default(assembly: Option<&'static ferroui_base::metadata::MarkupAssembly>) -> bool {
    assembly.is_none_or(ferroui_base::metadata::MarkupAssembly::compiles_bindings_by_default)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_build_scan::xaml_metadata::DocumentModel;

    /// Not from upstream (#603): the class file of an assembly compiles its bindings unless the
    /// assembly states otherwise, as the build does.
    #[test]
    fn a_class_file_compiles_bindings_unless_the_assembly_says_otherwise() {
        use ferroui_base::metadata::MarkupAssembly;
        static STATED_OFF: MarkupAssembly = MarkupAssembly {
            name: "Off",
            crate_name: "off",
            xmlns_definitions: &[],
            xmlns_prefixes: &[],
            metadata: &[(MarkupAssembly::USE_COMPILED_BINDINGS_BY_DEFAULT, "False")],
        };
        static STATED_ON: MarkupAssembly = MarkupAssembly {
            name: "On",
            crate_name: "on",
            xmlns_definitions: &[],
            xmlns_prefixes: &[],
            metadata: &[(MarkupAssembly::USE_COMPILED_BINDINGS_BY_DEFAULT, "True")],
        };
        static SILENT: MarkupAssembly = MarkupAssembly { name: "Silent", crate_name: "silent", xmlns_definitions: &[], xmlns_prefixes: &[], metadata: &[] };
        assert!(compiles_bindings_by_default(None));
        assert!(compiles_bindings_by_default(Some(&SILENT)));
        assert!(compiles_bindings_by_default(Some(&STATED_ON)));
        assert!(!compiles_bindings_by_default(Some(&STATED_OFF)));
    }

    #[test]
    fn metadata_value_constructor_is_emitted_for_root_and_resource() {
        ferroui_markup_xaml::register_types();
        for xaml in [
            "<Thickness xmlns='https://github.com/ferroui' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'><x:Arguments><x:Double>2.5</x:Double></x:Arguments></Thickness>",
            "<ResourceDictionary xmlns='https://github.com/ferroui' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'><Thickness x:Key='value'><x:Arguments><x:Double>1</x:Double><x:Double>2</x:Double><x:Double>3</x:Double><x:Double>4</x:Double></x:Arguments></Thickness></ResourceDictionary>",
        ] {
            let docs = compile_documents(
                &[("ValueConstructor.xaml", xaml)],
                Some("ferres://ValueConstructorTests/"),
                &RuntimeXamlLoaderConfiguration::new(),
                &[],
            );
            assert!(docs[0].source.is_ok(), "{:?}", docs[0].source);
        }
    }

    #[test]
    fn object_valued_constructor_resource_emits_checked_typed_argument() {
        ferroui_markup_xaml::register_types();
        let xaml="<ResourceDictionary xmlns='https://github.com/ferroui' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'><x:String x:Key='path'>Name</x:String><ReflectionBinding x:Key='binding'><x:Arguments><StaticResource ResourceKey='path'/></x:Arguments></ReflectionBinding></ResourceDictionary>";
        let documents=compile_documents(&[("Constructor.xaml",xaml)],Some("ferres://ConstructorTests/"),&RuntimeXamlLoaderConfiguration::new(),&[]);
        let source=documents[0].source.as_ref().unwrap();
        assert!(source.contains("rt::cast_checked("),"{source}");
        assert!(source.contains("rt::exact(cast_"),"{source}");
    }

    #[test]
    fn class_file_availability_uses_actual_constructor_and_public_loader_entries() {
        use ferroui_base::{StaticType, controls::{ResourceDictionary,ResourceProvider}};
        ferroui_markup_xaml::register_types();
        let host=EmitterHost::runtime(&[]).unwrap();
        for (class,tag,loadable) in [
            (<ResourceDictionary as StaticType>::TYPE,"ResourceDictionary",true),
            (<ResourceProvider as StaticType>::TYPE,"ResourceProvider",false),
        ] {
            let class_type=crate::FerroXamlIlRuntimeCompiler::type_system().type_of_class(class);
            let full_name=class_type.full_name();
            let document=format!("<{tag} xmlns=\"https://github.com/ferroui\" xmlns:x=\"http://schemas.microsoft.com/winfx/2006/xaml\" x:Class=\"{full_name}\" />");
            let uri=format!("ferres://Availability/{tag}.xaml");
            let documents=vec![(format!("{tag}.xaml"),document,Some(uri.clone()))];
            let group=ClassGroup{class:class_type,documents:&documents,constructor:None,module_path:"::availability::compiled"};
            let file=generate_class_file_with(&host,&group,&TransformOptions::of(&RuntimeXamlLoaderConfiguration::new())).unwrap();
            assert_eq!(file.loadable_documents(),if loadable {vec![uri]}else{vec![]});
            assert_eq!(file.warnings.is_empty(),loadable);
        }
    }

    fn reason(compiled: &[CompiledDocument], name: &str) -> Option<String> {
        compiled.iter().find(|document| document.name == name).and_then(|document| document.source.clone().err())
    }

    /// The compiled markup of a crate `Library` (assembly `Library`): a public style and
    /// a style that is not public.
    fn library() -> XamlMetadata {
        let document = |name: &str, public: bool| DocumentModel {
            uri: format!("ferres://library/{name}"),
            root_type: "FerroUI.Styling.Style".to_string(),
            class_rust_path: None,
            build_path: Some(format!("::library::compiled_xaml::{}", function_name_of(name))),
            populate_path: None,
            public,
        };
        XamlMetadata {
            name: "Library".to_string(),
            crate_name: "library".to_string(),
            documents: vec![document("Style.xaml", true), document("Internal/Style.xaml", false)],
            dependencies: Vec::new(),
            theme_units: Vec::new(),
            references: Default::default(),
        }
    }

    fn including(include: &str) -> String {
        format!(
            "<ContentControl xmlns='https://github.com/ferroui' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'>\n\
             <ContentControl.Resources>{include}</ContentControl.Resources>\n\
             </ContentControl>"
        )
    }

    /// Not from upstream: an include of a public document of another crate calls its
    /// build function there (`FromMethod` over `Build:<path>` of `!FerroResources`).
    #[test]
    fn include_of_a_document_of_another_crate_calls_its_build_function() {
        let xaml = including("<StyleInclude x:Key='Include' Source='ferres://Library/Style.xaml'/>");
        let compiled = compile_documents(&[("Root.xaml", &xaml)], Some("ferres://App/"), &RuntimeXamlLoaderConfiguration::new(), &[library()]);
        let source = compiled[0].source.clone().unwrap_or_else(|reason| panic!("not eligible: {reason}"));
        assert!(source.contains("= ::library::compiled_xaml::build_style_xaml("), "{source}");
        assert!(!source.contains("StyleInclude"), "{source}");
    }

    /// Not from upstream: the diagnostics of `XamlIncludeGroupTransformer` and
    /// `XamlMergeResourceGroupTransformer` for documents of another crate.
    #[test]
    fn include_of_another_crate_reports_upstream_diagnostics() {
        let reason = |xaml: &str| {
            let compiled = compile_documents(&[("Root.xaml", xaml)], Some("ferres://App/"), &RuntimeXamlLoaderConfiguration::new(), &[library()]);
            compiled[0].source.clone().expect_err("the include is an error")
        };
        // A document that is not public, and a document the crate does not have.
        for path in ["Internal/Style.xaml", "Missing.xaml"] {
            let error = reason(&including(&format!("<StyleInclude x:Key='Include' Source='ferres://Library/{path}'/>")));
            assert!(
                error.contains(&format!(
                    "Unable to resolve XAML resource \"ferres://library/{path}\" in the \"library\" assembly. Make sure this file exists and is public."
                )),
                "{error}"
            );
        }
        // Merging works within one compilation only.
        let error = reason(
            "<ResourceDictionary xmlns='https://github.com/ferroui' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'>\
             <ResourceDictionary.MergedDictionaries><MergeResourceInclude Source='ferres://Library/Style.xaml'/></ResourceDictionary.MergedDictionaries>\
             <x:String x:Key='own'>1</x:String>\
             </ResourceDictionary>",
        );
        assert!(error.contains("Node MergeResourceInclude is unable to resolve \"ferres://library/Style.xaml\" path."), "{error}");
    }

    /// Not from upstream: documents whose build functions would have the same name are
    /// reported as a diagnostic of the later document, not left to rustc.
    /// Not from upstream (#633): a `MergeResourceInclude` in the merged dictionaries of an
    /// inline dictionary is compiled into that dictionary: the document compiles (the include
    /// is not left as an object that needs a service provider at run time) with the entries of
    /// the included document.
    #[test]
    fn merge_resource_include_in_an_inline_dictionary_is_compiled_into_it() {
        let namespaces = "xmlns='https://github.com/ferroui' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'";
        let root = format!(
            "<ResourceDictionary {namespaces}>\
             <ResourceDictionary.MergedDictionaries>\
             <ResourceDictionary><ResourceDictionary.MergedDictionaries><MergeResourceInclude Source='/Included.xaml'/></ResourceDictionary.MergedDictionaries></ResourceDictionary>\
             </ResourceDictionary.MergedDictionaries>\
             <x:String x:Key='OwnEntry'>own</x:String>\
             </ResourceDictionary>"
        );
        let included = format!(
            "<ResourceDictionary {namespaces} x:ClassModifier='internal'>\
             <x:String x:Key='IncludedEntry1'>1</x:String><x:String x:Key='IncludedEntry2'>2</x:String>\
             </ResourceDictionary>"
        );
        let compiled = compile_documents(
            &[("Root.xaml", &root), ("Included.xaml", &included)],
            Some("ferres://App/"),
            &RuntimeXamlLoaderConfiguration::new(),
            &[],
        );
        let source = compiled[0].source.clone().unwrap_or_else(|reason| panic!("Root.xaml is not eligible: {reason}"));
        assert!(!source.contains("MergeResourceInclude"), "{source}");
        for key in ["OwnEntry", "IncludedEntry1", "IncludedEntry2"] {
            assert!(source.contains(key), "{key} is not compiled: {source}");
        }
    }

    /// Not from upstream (#849): documents whose build functions would have one name (names that
    /// differ only in case or in characters that are not letters or digits, or a name that ends in
    /// `_untyped` or `_deferred_<n>`) are compiled with names disambiguated from their paths, and
    /// a document whose name is unique keeps its established name. Two public documents whose
    /// URIs differ only in case are an error that names both; a document that is not public is
    /// not in the loader table, so its URI is not ambiguous.
    #[test]
    fn colliding_function_names_are_disambiguated() {
        let xaml = "<Border xmlns='https://github.com/ferroui'/>";
        let internal = "<Border xmlns='https://github.com/ferroui' \
                        xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml' x:ClassModifier='Internal'/>";
        let documents = [
            ("a-b.xaml", xaml),
            ("a_b.xaml", xaml),
            ("Case.xaml", xaml),
            ("case.xaml", xaml),
            ("Lower.xaml", xaml),
            ("lower.xaml", internal),
            ("x.xaml", xaml),
            ("x.xaml_untyped", xaml),
            ("y.xaml_deferred_0", xaml),
            ("y.xaml", xaml),
            ("unique.xaml", xaml),
        ];
        let configuration = RuntimeXamlLoaderConfiguration::new();
        let compiled = compile_documents(&documents, Some("ferres://App/"), &configuration, &[]);
        let function = |name: &str| {
            let document = compiled.iter().find(|document| document.name == name);
            document.map(|document| document.function_name.clone()).unwrap_or_default()
        };
        let disambiguated =
            ["a-b.xaml", "a_b.xaml", "Lower.xaml", "lower.xaml", "x.xaml", "x.xaml_untyped", "y.xaml_deferred_0", "y.xaml"];
        for name in disambiguated {
            assert_eq!(reason(&compiled, name), None, "{name}");
            let (established, function) = (function_name_of(name), function(name));
            assert!(function.starts_with(&format!("{established}_")), "{name}: {function}");
            assert_eq!(function.len(), established.len() + 9, "{name}: {function}");
        }
        assert_ne!(function("a-b.xaml"), function("a_b.xaml"));
        assert_eq!(function("unique.xaml"), "build_unique_xaml");
        assert_eq!(reason(&compiled, "Case.xaml"), None);
        let ambiguous = reason(&compiled, "case.xaml").expect("case.xaml is reported");
        assert!(ambiguous.contains("the URI of the public document `Case.xaml`"), "{ambiguous}");

        // The file of the group defines every name once.
        let file = generate_file("App", "ferres://App/", &documents, &configuration, &[]);
        for document in compiled.iter().filter(|document| document.source.is_ok()) {
            let public = format!("pub fn {}(", document.function_name);
            let internal = format!("pub(crate) fn {}(", document.function_name);
            let count = file.source.matches(&public).count() + file.source.matches(&internal).count();
            assert_eq!(count, 1, "{}: {}", document.name, document.function_name);
        }
    }

    /// Not from upstream (#603): with the option of compile-time declared properties on, a plain
    /// property of a compiled binding path is written with the position of the property in its
    /// declaration (`rt::declared_path_property`); off, the default, it is found by name at run
    /// time (`rt::path_property`), so the checked-in files do not change.
    #[test]
    fn declared_properties_are_resolved_at_compile_time_with_the_option() {
        let xaml = "<StackPanel xmlns='https://github.com/ferroui' \
                    xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'>\
                    <TextBlock x:DataType='ResourceDictionary' Text='{CompiledBinding Count}'/></StackPanel>";
        // The by-name forms, which the typed functions of the declaration replace by default (#1492).
        let compile = |on: bool| {
            let typed = super::super::set_typed_path_properties(false);
            let before = super::super::set_compile_time_declared_properties(on);
            let configuration = RuntimeXamlLoaderConfiguration::new();
            let compiled = compile_documents(&[("Paths.xaml", xaml)], None, &configuration, &[]);
            super::super::set_compile_time_declared_properties(before);
            super::super::set_typed_path_properties(typed);
            compiled[0].source.clone().unwrap_or_else(|reason| panic!("not eligible: {reason}"))
        };
        let by_name = compile(false);
        assert!(by_name.contains("rt::path_property(&builder, ") && by_name.contains("\"Count\""), "{by_name}");
        assert!(!by_name.contains("rt::declared_path_property("), "{by_name}");
        let resolved = compile(true);
        let markup = <ferroui_base::controls::ResourceDictionary as ferroui_base::StaticType>::TYPE;
        let index = ferroui_base::metadata::MarkupType::find_by_type_info(markup)
            .and_then(|markup| markup.properties.iter().position(|property| property.name == "Count"))
            .expect("Count is declared");
        assert!(resolved.contains(&format!("::TYPE), {index}, \"Count\", false, ")), "{resolved}");
        assert!(resolved.contains("rt::declared_path_property(&builder, "), "{resolved}");
    }

    /// Not from upstream (#1492): by default a plain property of a compiled binding path whose
    /// declaration has typed accessor functions is written through them, with neither the metadata
    /// of the declaring type nor a search of the property by name; a path that is this single
    /// property selects the typed element first with the probe of the declaration's hook.
    #[test]
    fn plain_path_properties_are_written_through_the_typed_functions_of_their_declaration() {
        let compile = |xaml: &str| {
            let configuration = RuntimeXamlLoaderConfiguration::new();
            let compiled = compile_documents(&[("Paths.xaml", xaml)], None, &configuration, &[]);
            compiled[0].source.clone().unwrap_or_else(|reason| panic!("not eligible: {reason}"))
        };
        // A path through a property of the object model to a plain property of a value type.
        let width = compile(
            "<StackPanel xmlns='https://github.com/ferroui' \
             xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml' x:Name='Root'>\
             <TextBlock x:DataType='StackPanel' Text='{CompiledBinding #Root.Bounds.Width}'/></StackPanel>",
        );
        assert!(width.contains("rt::typed_path_property(&builder, \"Width\", "), "{width}");
        assert!(width.contains("::Rect::__markup_get_Width, ::core::option::Option::None)"), "{width}");
        assert!(!width.contains("rt::path_property("), "{width}");
        assert!(!width.contains("::Rect as ::ferroui_base::metadata::MarkupTyped>::MARKUP"), "{width}");
        // A path that is one plain property: the probe of the typed element, then the element.
        let count = compile(
            "<StackPanel xmlns='https://github.com/ferroui' \
             xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'>\
             <TextBlock x:DataType='ResourceDictionary' Text='{CompiledBinding Count}'/></StackPanel>",
        );
        assert!(count.contains("::__markup_get_Count"), "{count}");
        assert!(!count.contains("rt::path_property("), "{count}");
    }
}

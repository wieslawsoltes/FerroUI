//! The transform of a group of documents for the emitter of Rust source:
//! parse, the transformer pipeline and the group transformers, exactly the
//! sequence of the run-time loader (`FerroXamlIlRuntimeCompiler::load_group`,
//! upstream's `LoadGroup`) up to the back end, against ANY type system.
//!
//! Nothing is interpreted and nothing of the process is asked: the types are
//! the ones `type_system` has, so the same function transforms against the
//! run-time type system (a host that links the framework) and against the
//! build-time type system over the models of the crates (`ferroui-build`,
//! `ModelTypeSystem`; docs/porting/xaml.md, 9.5).
//!
//! What the run-time loader adds to a configuration for its back end and the
//! emitter does not take over: the include of a document of an assembly
//! without compiled markup never stays a run-time include (xaml.md decision
//! 22), so that the output does not depend on what the process that
//! generates it can load.

use std::cell::RefCell;
use std::rc::Rc;

use ferroui_base::metadata::FERRO_XML_NAMESPACE;
use ferroui_base::utilities::UriRef;
use xamlx::ast::XamlAstExtensions as _;
use xamlx::ast::XamlAstNodeExtensions as _;
use xamlx::ast::{IXamlAstNode, IXamlAstValueNode, XamlDocument};
use xamlx::diagnostics::{throw_exception_if_any_error, XamlDiagnostic, XamlDiagnosticSeverity};
use xamlx::exceptions::{XamlError, XamlResult};
use xamlx::transform::{TransformerConfiguration, XamlDiagnosticsHandler};
use xamlx::type_system::{IXamlAssembly, IXamlMethod, IXamlType, IXamlTypeSystem};

use crate::compiler_extensions::group_transformers::{MergedEntryOrigins, XamlRuntimeIncludeFallback};
use crate::compiler_extensions::{
    FerroXamlDiagnosticCodes, FerroXamlIlCompiler, FerroXamlIlCompilerConfiguration, FerroXamlIlLanguage, IXamlCompileTimeValueParser,
    IXamlDocumentResource, IXamlDocumentTypeBuilderProvider, XamlCompileTimeValueParsers, XamlDocumentResource,
};
use crate::back_end::{adapt_type_mappings, DocumentTypeBuilderProvider, XmlNamespaceInfoProvider};

use super::source::rust_string_literal;

/// A document of a group to transform.
pub struct DocumentSource<'s> {
    /// The name of the document: its path below the root URI of the assembly, and its
    /// name in diagnostics.
    pub name: &'s str,
    pub xaml: &'s str,
    /// The URI the document is loaded by.
    pub base_uri: Option<String>,
    /// The type of the root instance the document populates (`x:Class`); a document
    /// without one builds its root object.
    pub root_type: Option<Rc<dyn IXamlType>>,
}

/// Receives a diagnostic of a transform and returns the severity it has from then on.
pub type DiagnosticHandler = Rc<dyn Fn(&XamlDiagnostic) -> XamlDiagnosticSeverity>;

/// Representation used for the operations that the build-time host resolves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum XamlBackend {
    /// Existing typed Rust factories and resource tables.
    #[default]
    Native,
    /// Bytecode for resource runs and recognized control styles. Keep native template and page construction.
    ThemeBytecode,
    /// Also lower construction, resolved calls and compiled binding paths in pages and templates.
    Bytecode,
}

impl XamlBackend {
    pub fn uses_theme_programs(self) -> bool {
        self != Self::Native
    }

    pub(super) fn uses_construction_programs(self) -> bool {
        self == Self::Bytecode
    }
}

ferroui_base::ferro_thread_local! {
    /// The representation the emitter writes on this thread and where its instruction streams
    /// go: what [`with_xaml_backend`] selects, [`XamlBackend::Native`] outside it.
    static BACKEND: RefCell<(XamlBackend, super::BytecodeImage)> = RefCell::new(Default::default());
}

/// Runs `compile` with the operations the XAML compiler resolves emitted as `backend`, their
/// instruction streams packed into `image` ([`BytecodeImage::default`](super::BytecodeImage)
/// writes them as byte literals of the generated source), and restores the previous selection
/// afterwards. Outside it the emitter writes [`XamlBackend::Native`]. The selection is scoped
/// rather than a field of [`TransformOptions`], whose public fields stay as they are within 0.5.
pub fn with_xaml_backend<R>(backend: XamlBackend, image: &super::BytecodeImage, compile: impl FnOnce() -> R) -> R {
    struct Restore(Option<(XamlBackend, super::BytecodeImage)>);
    impl Drop for Restore {
        fn drop(&mut self) {
            if let Some(previous) = self.0.take() {
                BACKEND.with(|selected| *selected.borrow_mut() = previous);
            }
        }
    }
    let previous = BACKEND.with(|selected| selected.replace((backend, image.clone())));
    let _restore = Restore(Some(previous));
    compile()
}

/// The representation [`with_xaml_backend`] selected on this thread, and its image.
pub(super) fn selected_xaml_backend() -> (XamlBackend, super::BytecodeImage) {
    BACKEND.with(|selected| selected.borrow().clone())
}

/// What a transform depends on beside the documents and the type system.
#[derive(Clone, Default)]
pub struct TransformOptions {
    /// The name of the assembly the documents belong to: names without an assembly
    /// resolve against it first.
    pub local_assembly: Option<String>,
    /// Whether `{Binding}` is a compiled binding unless the document says otherwise.
    pub use_compiled_bindings_by_default: bool,
    pub design_mode: bool,
    /// Whether source information is attached to the objects the documents create.
    pub create_source_info: bool,
    /// Receives the diagnostics of the transform and may change their severity.
    pub diagnostic_handler: Option<DiagnosticHandler>,
    /// The parts tables of the themes the application trims (#568, step 3): a construction of
    /// one of their classes is written as `with_parts` over the table. Nothing without trimming.
    pub theme_parts: Option<Rc<ThemePartsTables>>,
}

/// The associated function a class is constructed from selected units of its compiled markup with
/// (#568, #849): `fn with_parts(Option<Rc<dyn IServiceProvider>>, rt::ThemeParts) -> Ref<Self>`.
/// A class whose markup is partitioned into units has the capability only when it has a public
/// function of that name and signature (the themes of the framework); any other class is
/// constructed with `new()`, however its markup is partitioned.
pub const PARTS_CONSTRUCTOR: &str = "with_parts";

/// The parts tables of the themes an application trims (#568, step 3 of
/// docs/porting/theme-trimming.md): for each class that can be constructed from selected units of
/// its compiled markup ([`PARTS_CONSTRUCTOR`]; the build states which, #849), the expression of
/// the static table of the units the application keeps (`crate::compiled_markup::THEME_PARTS_<CLASS>`,
/// the name the build allocated). The emitter writes a construction of such a class in the
/// documents (`<WinUITheme />`) as `Class::with_parts(None, <table>)` instead of `Class::new()`,
/// and records the class; the build writes the tables, after every group is compiled, from the
/// roots of all of them. A class that is not in the tables is constructed with `new()`.
#[derive(Debug, Default)]
pub struct ThemePartsTables {
    /// The expression of the table of each class, by the full name of the class.
    tables: Vec<(String, String)>,
    /// The classes a construction was written for, by full name.
    used: RefCell<Vec<String>>,
}

impl ThemePartsTables {
    /// The tables `(full name of the class, expression of its table)`.
    pub fn new(tables: Vec<(String, String)>) -> Self {
        Self { tables, used: RefCell::new(Vec::new()) }
    }

    /// The expression of the table of the class `class` (its full name), if it is trimmed;
    /// records the class as constructed.
    pub fn table_of(&self, class: &str) -> Option<&str> {
        let (_, table) = self.tables.iter().find(|(known, _)| known == class)?;
        let mut used = self.used.borrow_mut();
        if !used.iter().any(|known| known == class) {
            used.push(class.to_string());
        }
        Some(table)
    }

    /// The classes a construction was written for, in the order they were first met.
    pub fn used(&self) -> Vec<String> {
        self.used.borrow().clone()
    }
}

#[cfg(any(feature = "emitter", all(test, feature = "runtime")))]
impl TransformOptions {
    /// The options of the configuration of the run-time loader. The diagnostic handler of
    /// the configuration sees a diagnostic as the run-time loader gives it to the handler.
    pub fn of(configuration: &ferroui_markup_xaml::RuntimeXamlLoaderConfiguration) -> Self {
        use ferroui_markup_xaml::{RuntimeXamlDiagnostic, RuntimeXamlDiagnosticSeverity};
        let diagnostic_handler = configuration.diagnostic_handler.clone().map(|handler| {
            Rc::new(move |diagnostic: &XamlDiagnostic| {
                let mut runtime_diagnostic = RuntimeXamlDiagnostic::new(
                    diagnostic.code.clone(),
                    match diagnostic.severity {
                        XamlDiagnosticSeverity::None => RuntimeXamlDiagnosticSeverity::Info,
                        XamlDiagnosticSeverity::Warning => RuntimeXamlDiagnosticSeverity::Warning,
                        XamlDiagnosticSeverity::Error => RuntimeXamlDiagnosticSeverity::Error,
                        XamlDiagnosticSeverity::Fatal => RuntimeXamlDiagnosticSeverity::Fatal,
                    },
                    diagnostic.title.clone(),
                    diagnostic.line_number,
                    diagnostic.line_position,
                );
                runtime_diagnostic.document = diagnostic.document.clone();
                match handler(&runtime_diagnostic) {
                    RuntimeXamlDiagnosticSeverity::Info => XamlDiagnosticSeverity::None,
                    RuntimeXamlDiagnosticSeverity::Warning => XamlDiagnosticSeverity::Warning,
                    RuntimeXamlDiagnosticSeverity::Error => XamlDiagnosticSeverity::Error,
                    RuntimeXamlDiagnosticSeverity::Fatal => XamlDiagnosticSeverity::Fatal,
                }
            }) as DiagnosticHandler
        });
        Self {
            local_assembly: configuration.local_assembly.map(|assembly| assembly.name.to_string()),
            use_compiled_bindings_by_default: configuration.use_compiled_bindings_by_default,
            design_mode: configuration.design_mode,
            create_source_info: configuration.create_source_info(),
            diagnostic_handler,
            theme_parts: None,
        }
    }
}

/// A transformed document: the input of the emitter.
pub struct TransformedDocument {
    /// The transformed root node.
    pub root: Rc<dyn IXamlAstNode>,
    /// The configuration the document was transformed with.
    pub configuration: Rc<TransformerConfiguration>,
    /// The base URI the contexts of the document get, as it was given.
    pub base_uri: Option<String>,
    /// The namespace information the contexts of the document get, which the emitter writes
    /// as the value of an `rt::XmlNamespaceTable` with the types the reflection-binding paths
    /// of the document name; nothing when the language maps no namespace information
    /// provider.
    pub namespaces: Option<NamespaceTable>,
    /// The build method of the document in its group (what a call from another
    /// document of the group calls).
    pub build: Option<Rc<dyn IXamlMethod>>,
}

/// Parses and transforms `sources` as ONE group against `type_system` (the group
/// transformers see every document: the includes between them are resolved as upstream's
/// build resolves the documents of an assembly) and returns each transformed document, in
/// order. `parsers` are the compile-time value parsers of the host.
pub fn transform_group(
    type_system: Rc<dyn IXamlTypeSystem>,
    sources: &[DocumentSource<'_>],
    options: &TransformOptions,
    parsers: &[Rc<dyn IXamlCompileTimeValueParser>],
) -> XamlResult<Vec<TransformedDocument>> {
    let (mut mappings, emit_mappings) = FerroXamlIlLanguage::configure(&type_system)?;
    adapt_type_mappings(&mut mappings);
    // At build time a name of the default XML namespace is one type. The loader of markup at run
    // time keeps its first match, so this costs a running application nothing.
    mappings.unambiguous_xml_namespaces.push(FERRO_XML_NAMESPACE.to_owned());
    mappings.unresolved_type_hint = Some(Rc::new(crate::built_in_types::unresolved_type_hint));

    let assembly: Option<Rc<dyn IXamlAssembly>> = match &options.local_assembly {
        Some(local) => type_system.assemblies().into_iter().find(|a| a.name() == *local),
        None => None,
    };

    let diagnostics: Rc<RefCell<Vec<XamlDiagnostic>>> = Rc::new(RefCell::new(Vec::new()));
    let diagnostics_handler = {
        let diagnostics = diagnostics.clone();
        let handler = options.diagnostic_handler.clone();
        let type_system = type_system.clone();
        // The documents, for the diagnostic of a method name no method answers to.
        let documents: Vec<(String, String, Option<String>)> = sources
            .iter()
            .map(|source| (source.name.to_string(), source.xaml.to_string(), source.root_type.as_ref().map(|class| class.full_name())))
            .collect();
        XamlDiagnosticsHandler {
            handle_diagnostic: Some(Box::new(move |diagnostic: &XamlDiagnostic| {
                let described = method_not_found(&type_system, &documents, diagnostic);
                let diagnostic = described.as_ref().unwrap_or(diagnostic);
                let new_severity = handler.as_ref().map_or(diagnostic.severity, |handler| handler(diagnostic));
                let mut diagnostic = diagnostic.clone();
                diagnostic.severity = new_severity;
                diagnostics.borrow_mut().push(diagnostic);
                new_severity
            })),
            code_mappings: Box::new(FerroXamlDiagnosticCodes::xaml_x_diagnostic_code_to_ferro),
            ..XamlDiagnosticsHandler::default()
        }
    };

    let compiler_configuration = FerroXamlIlCompilerConfiguration::new(
        type_system.clone(),
        assembly,
        mappings,
        None,
        Some(FerroXamlIlLanguage::value_converter()),
        None,
        Some(diagnostics_handler),
    )?;
    let transformer_configuration = compiler_configuration.as_transformer_configuration().clone();
    let value_parsers = transformer_configuration.get_or_create_extra::<XamlCompileTimeValueParsers>();
    for parser in parsers {
        value_parsers.add(parser.clone());
    }
    transformer_configuration.get_or_create_extra::<XamlRuntimeIncludeFallback>().set(None);
    // The documents the merged entries come from, which the units of a compiled theme are made
    // of (#568, `MergedEntryOrigins`).
    transformer_configuration.add_extra(Rc::new(MergedEntryOrigins::default()));
    // The parts tables of the themes the application trims (#568, step 3), for the emitter.
    if let Some(theme_parts) = &options.theme_parts {
        transformer_configuration.add_extra(theme_parts.clone());
    }

    let compiler = FerroXamlIlCompiler::new(transformer_configuration.clone())?;
    compiler.set_default_compile_bindings(options.use_compiled_bindings_by_default);
    compiler.set_is_design_mode(options.design_mode);
    compiler.set_create_source_info(options.create_source_info);

    // The members the language adds to the context must be describable, as for the back
    // end that defines them.
    emit_mappings.context_type_builder_callback(&transformer_configuration.type_mappings)?;
    let service_provider_type = transformer_configuration.type_mappings.service_provider()?;
    let void = transformer_configuration.well_known_types().void.clone();

    let mut parsed_documents: Vec<Rc<dyn IXamlDocumentResource>> = Vec::with_capacity(sources.len());
    let mut providers: Vec<Rc<DocumentTypeBuilderProvider>> = Vec::with_capacity(sources.len());
    for document in sources {
        let source = document.xaml.strip_prefix('\u{feff}').unwrap_or(document.xaml);
        let mut parsed: XamlDocument = compiler.parse(source, document.root_type.clone())?;
        parsed.document = Some(document.name.to_string());
        let source_revision = compiler.create_source_info()
            .then(|| ferroui_reload_protocol::fingerprint(source.as_bytes()));
        compiler.transform_source(&mut parsed, source_revision, None, document.base_uri.as_deref())
            .map_err(|error| described_error(&diagnostics, error))?;

        let root = parsed.root()?;
        let root_type = root
            .cast::<dyn IXamlAstValueNode>()
            .ok_or_else(|| {
                XamlError::invalid_cast(format!("Unable to cast object of type '{}' to type 'IXamlAstValueNode'.", root.type_name()))
            })?
            .type_()
            .get_clr_type()?;
        let xaml_name = document.base_uri.as_ref().map(|uri| uri.replace([':', '/', '?', '=', '.'], "_")).unwrap_or_else(|| root_type.name());
        let provider = DocumentTypeBuilderProvider::new(
            &format!("Builder_{xaml_name}"),
            root_type,
            service_provider_type.clone(),
            void.clone(),
            document.root_type.is_none(),
        );
        let factory_provider = provider.clone();
        parsed_documents.push(XamlDocumentResource::new(
            Rc::new(RefCell::new(parsed)),
            document.base_uri.clone(),
            None,
            None,
            true,
            Box::new(move || Ok(factory_provider.clone() as Rc<dyn IXamlDocumentTypeBuilderProvider>)),
        ));
        providers.push(provider);
    }

    compiler.transform_group(&parsed_documents)?;
    throw_exception_if_any_error(&diagnostics.borrow())?;

    let has_namespace_information = transformer_configuration.type_mappings.xml_namespace_info_provider.is_some();
    let mut transformed = Vec::with_capacity(sources.len());
    for (resource, provider) in parsed_documents.iter().zip(&providers) {
        let xaml_document = resource.xaml_document();
        let xaml_document = xaml_document.borrow();
        let base_uri = resource.uri();
        if let Some(base_uri) = base_uri.as_deref() {
            // The base URI the context of the document is created with (`rt::create_context`).
            UriRef::parse_absolute(base_uri)
                .map_err(|e| XamlError::internal("UriFormatException", format!("Invalid base URI '{base_uri}': {e}")))?;
        }
        transformed.push(TransformedDocument {
            root: xaml_document.root()?,
            configuration: transformer_configuration.clone(),
            base_uri,
            namespaces: has_namespace_information.then(|| namespace_table(&transformer_configuration, &xaml_document)),
            build: provider.build_method(),
        });
    }
    Ok(transformed)
}

/// The error of a transform as the diagnostic that describes it, when the handler of the
/// diagnostics described the diagnostic of the error ([`method_not_found`]).
fn described_error(diagnostics: &RefCell<Vec<XamlDiagnostic>>, error: XamlError) -> XamlError {
    let described = diagnostics
        .borrow()
        .iter()
        .rev()
        .find(|diagnostic| {
            diagnostic.title.starts_with(METHOD_NOT_FOUND)
                && diagnostic.line_number == error.line_number()
                && diagnostic.line_position == error.line_position()
        })
        .map(|diagnostic| diagnostic.to_exception());
    described.unwrap_or(error)
}

/// How the diagnostic of a method name that no method of the root object answers to starts
/// ([`method_not_found`]); the name of the method, the member it is named for and the
/// diagnostic of the compiler follow.
pub const METHOD_NOT_FOUND: &str = "No method `";

/// The diagnostic of the compiler for a method name assigned to an event or to a property
/// of a delegate type when no method of the root object fits, with what a build needs to
/// name: the method and the member it is named for (the document and the position are the
/// ones of the diagnostic).
///
/// The compiler reports such an assignment as any assignment no setter takes (`Unable to
/// find suitable setter or adder for property Click ... for argument System.String`,
/// upstream's text, which the run-time loader gives unchanged): the name of the method is
/// a text to it. Here the text is read back from the document at the position of the
/// diagnostic, and the diagnostic is described as the missing method when a setter of the
/// member takes a delegate. `None` for any other diagnostic.
fn method_not_found(
    type_system: &Rc<dyn IXamlTypeSystem>,
    documents: &[(String, String, Option<String>)],
    diagnostic: &XamlDiagnostic,
) -> Option<XamlDiagnostic> {
    use xamlx::ast::{IXamlAstVisitor, IXamlLineInfo, XamlAstNamePropertyReference, XamlAstTextNode, XamlAstXamlPropertyValueNode};

    let rest = diagnostic.title.strip_prefix("Unable to find suitable setter or adder for property ")?;
    let (member, rest) = rest.split_once(" of type ")?;
    let (_, rest) = rest.split_once(" for argument ")?;
    let (argument, lists) = rest.split_once(", available setter parameter lists are:\n")?;
    if !argument.ends_with("System.String") {
        return None;
    }
    // A setter of the member takes one delegate: an event, or a property of a delegate type
    // (a registered one also has the setters of every registered property, which take a
    // binding and the unset value).
    let delegate = type_system.find_type("System.Delegate")?;
    let is_delegate = |name: &str| {
        let definition = name.split('[').next().unwrap_or(name);
        type_system.find_type(definition).is_some_and(|found| delegate.is_assignable_from(&*found))
    };
    let lists: Vec<&str> = lists
        .lines()
        .map(|list| list.split(" Line ").next().unwrap_or(list).trim())
        .filter(|list| !list.is_empty() && !list.contains(", ") && is_delegate(list))
        .collect();
    if lists.is_empty() {
        return None;
    }

    let name = diagnostic.document.as_deref()?;
    let (_, xaml, class) = documents.iter().find(|(document, _, _)| document == name)?;
    let (line, position) = (diagnostic.line_number?, diagnostic.line_position?);

    /// Finds the text assigned to the member at a position.
    struct Assigned<'m> {
        member: &'m str,
        line: i32,
        position: i32,
        found: Option<String>,
    }
    impl IXamlAstVisitor for Assigned<'_> {
        fn visit(&mut self, node: Rc<dyn IXamlAstNode>) -> XamlResult<Rc<dyn IXamlAstNode>> {
            if let Some(assignment) = node.cast::<XamlAstXamlPropertyValueNode>() {
                let named = assignment.property.borrow().cast::<XamlAstNamePropertyReference>().is_some_and(|property| property.name() == self.member);
                if let ([value], true) = (assignment.values.borrow().as_slice(), named) {
                    if let Some(text) = value.cast::<XamlAstTextNode>() {
                        if text.line() == self.line && text.position() == self.position {
                            self.found = Some(text.text());
                        }
                    }
                }
            }
            Ok(node)
        }
        fn push(&mut self, _node: Rc<dyn IXamlAstNode>) {}
        fn pop(&mut self) {}
    }
    let parsed = xamlx::parsers::XDocumentXamlParser::parse(xaml, None).ok()?;
    let mut assigned = Assigned { member, line, position, found: None };
    xamlx::ast::visit_node(&parsed.root().ok()?, &mut assigned).ok()?;
    let method = assigned.found?;

    let owner = match class {
        Some(class) => format!(
            "the class `{class}` of the document has no method of that name that the delegate can call (a method the markup metadata \
             of the class declares, `methods: [fn {method}(..) => ..]`, with the parameters of the delegate or wider ones)"
        ),
        None => "the document has no class (`x:Class`), and the type of its root object has no method of that name that the delegate can call"
            .to_string(),
    };
    // The text of the compiler follows, without the place it ends with: the diagnostic has it.
    let place = format!(" Line {line}, position {position}.");
    let original = diagnostic.title.replace(['\r', '\n'], " ");
    let mut described = diagnostic.clone();
    described.title = format!(
        "{METHOD_NOT_FOUND}{method}` for `{member}` ({}): {owner}. {}",
        lists.join(" or "),
        original.strip_suffix(&place).unwrap_or(&original)
    );
    // The error of the diagnostic is the described one, not the error it was made from.
    described.inner_exception = None;
    Some(described)
}

/// A type that a reflection-binding path of a document names, as the compiler resolved it
/// (`emitter::reflection_path_types`): the CLR namespace and the assembly of the entry of
/// a namespace table it is found through, the name the path gives it, and the expression of
/// the `fn() -> CastTarget` that yields it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PathType {
    pub clr_namespace: String,
    pub assembly: String,
    pub name: String,
    pub target: String,
}

/// The namespace information of a document as the compiler resolved it: for each prefix, in
/// order, the namespaces and the assemblies it maps to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamespaceTable {
    /// For each prefix: the XML namespace, when the assemblies map it, and what it resolves to.
    entries: Vec<(String, Option<String>, Vec<(String, String)>)>,
}

impl NamespaceTable {
    /// The table as the value of an `rt::XmlNamespaceTable` (the argument of
    /// `rt::create_context`), one prefix per line, each entry with the types of
    /// `path_types` found through it ([`namespace_entry`]).
    pub(crate) fn source(&self, path_types: &[PathType]) -> String {
        let entries: Vec<String> = self
            .entries
            .iter()
            .map(|(prefix, xml_namespace, infos)| {
                let infos: Vec<String> = table_entries(xml_namespace.as_deref(), infos, path_types)
                    .into_iter()
                    .map(|(clr_namespace, assembly)| namespace_entry(clr_namespace, assembly, path_types))
                    .collect();
                format!("    ({}, &[{}]),\n", rust_string_literal(prefix), infos.join(", "))
            })
            .collect();
        format!("&[\n{}]", entries.concat())
    }

    /// For each prefix, what the compiler resolved it to: the namespaces and assemblies the
    /// run-time loader gives the same document.
    pub fn resolved(&self) -> Vec<(String, Vec<(String, String)>)> {
        self.entries.iter().map(|(prefix, _, infos)| (prefix.clone(), infos.clone())).collect()
    }

    /// For each prefix, the entries the table is written with when no entry has types.
    pub fn written(&self) -> Vec<(String, Vec<(String, String)>)> {
        self.entries
            .iter()
            .map(|(prefix, xml_namespace, infos)| {
                let entries = table_entries(xml_namespace.as_deref(), infos, &[]);
                (prefix.clone(), entries.into_iter().map(|(a, b)| (a.to_owned(), b.to_owned())).collect())
            })
            .collect()
    }
}

/// The XML namespace of a prefix when the entries of the table can refer to it: the assemblies
/// map it, and its name cannot be taken for a dotted namespace.
fn referable_xml_namespace<'a>(configuration: &TransformerConfiguration, xmlns: &'a str) -> Option<&'a str> {
    (xmlns.contains(':') && configuration.xmlns_mappings.namespaces.contains_key(xmlns)).then_some(xmlns)
}

/// What a table holds for a prefix. An XML namespace that assemblies map is written as one
/// reference per assembly, `(XML namespace, assembly)`, followed by only the entries of that
/// assembly that carry types of reflection-binding paths; `rt::expand_xml_namespace_entries`
/// gives the full list, in the same order, to whatever asks for it at run time. So the table of
/// a document does not grow with the namespaces an assembly maps.
fn table_entries<'a>(
    xml_namespace: Option<&'a str>,
    infos: &'a [(String, String)],
    path_types: &[PathType],
) -> Vec<(&'a str, &'a str)> {
    let Some(xml_namespace) = xml_namespace else {
        return infos.iter().map(|(clr_namespace, assembly)| (clr_namespace.as_str(), assembly.as_str())).collect();
    };
    let mut entries = Vec::new();
    let mut current: Option<&str> = None;
    for (clr_namespace, assembly) in infos {
        if current != Some(assembly.as_str()) {
            entries.push((xml_namespace, assembly.as_str()));
            current = Some(assembly.as_str());
        }
        if path_types.iter().any(|path| path.clr_namespace == *clr_namespace && path.assembly == *assembly) {
            entries.push((clr_namespace.as_str(), assembly.as_str()));
        }
    }
    entries
}

/// One entry of a namespace table: the namespace, the assembly and the types of
/// `path_types` that were resolved through an entry of the same namespace and assembly, by
/// name.
fn namespace_entry(clr_namespace: &str, assembly: &str, path_types: &[PathType]) -> String {
    let types: Vec<String> = path_types
        .iter()
        .filter(|path_type| path_type.clr_namespace == clr_namespace && path_type.assembly == assembly)
        .map(|path_type| format!("({}, {})", rust_string_literal(&path_type.name), path_type.target))
        .collect();
    format!("({}, {}, &[{}])", rust_string_literal(clr_namespace), rust_string_literal(assembly), types.join(", "))
}

/// The namespace information of a document: what the namespace information provider of the
/// document gives the contexts of the run-time loader, prefixes in order.
pub fn namespace_table(configuration: &Rc<TransformerConfiguration>, document: &XamlDocument) -> NamespaceTable {
    let namespaces = XmlNamespaceInfoProvider::new(configuration.clone(), document).xml_namespaces();
    let mut prefixes: Vec<&String> = namespaces.keys().collect();
    prefixes.sort();
    let entries = prefixes
        .into_iter()
        .map(|prefix| {
            let infos = namespaces[prefix]
                .iter()
                .map(|info| (info.clr_namespace.clone(), info.clr_assembly_name.clone().unwrap_or_default()))
                .collect();
            let xml_namespace = document
                .namespace_aliases
                .get(prefix)
                .and_then(|xmlns| referable_xml_namespace(configuration, xmlns))
                .map(str::to_owned);
            (prefix.clone(), xml_namespace, infos)
        })
        .collect();
    NamespaceTable { entries }
}

/// The same static table for a lexical element scope, as the value of an
/// `rt::XmlNamespaceTable`. Prefix meanings are resolved by the compiler's namespace
/// helper, exactly as the runtime namespace information provider does; each entry has the
/// types of `path_types` found through it.
pub(crate) fn namespace_table_for_aliases(
    configuration: &TransformerConfiguration,
    aliases: &std::collections::HashMap<String, String>,
    path_types: &[PathType],
) -> String {
    let mut prefixes: Vec<_> = aliases.keys().collect();
    prefixes.sort();
    let entries: Vec<_> = prefixes.into_iter().map(|prefix| {
        let resolved = xamlx::transform::NamespaceInfoHelper::try_resolve(configuration, Some(&aliases[prefix]))
            .unwrap_or_default();
        let resolved: Vec<(String, String)> = resolved.into_iter().map(|info| {
            let assembly = info.assembly_name.or_else(|| info.assembly.map(|assembly| assembly.name())).unwrap_or_default();
            (info.clr_namespace, assembly)
        }).collect();
        let xml_namespace = referable_xml_namespace(configuration, &aliases[prefix]);
        let infos: Vec<_> = table_entries(xml_namespace, &resolved, path_types)
            .into_iter()
            .map(|(clr_namespace, assembly)| namespace_entry(clr_namespace, assembly, path_types))
            .collect();
        format!("    ({}, &[{}]),\n", rust_string_literal(prefix), infos.join(", "))
    }).collect();
    format!("&[\n{}]", entries.concat())
}

//! Port of `FerroXamlIlRuntimeCompiler.cs`: loads documents at run time.
//!
//! The managed original compiles the transformed documents to IL with
//! `System.Reflection.Emit` and runs the generated `Build` / `Populate`
//! methods. Here the same transformed documents are interpreted
//! ([`crate::runtime::interpreter`]) over the run-time type system
//! ([`crate::runtime::type_system`]); everything up to the back end
//! (parsing, root type substitution, the transformer pipeline, the group
//! transformers, the handling of diagnostics) is the upstream sequence.

use std::cell::RefCell;
use std::rc::Rc;

use ferroui_base::metadata::{IServiceProvider, MarkupValue};
use ferroui_base::BoxedValue;
use ferroui_markup_xaml::xaml_il::runtime::XamlIlRuntimeHelpers;
use ferroui_markup_xaml::{
    RuntimeXamlDiagnostic, RuntimeXamlDiagnosticSeverity, RuntimeXamlLoaderConfiguration, RuntimeXamlLoaderDocument,
};
use xamlx::ast::XamlAstExtensions as _;
use xamlx::ast::XamlAstNodeExtensions as _;
use xamlx::ast::{IXamlAstValueNode, XamlDocument};
use xamlx::diagnostics::{throw_exception_if_any_error, XamlDiagnostic, XamlDiagnosticSeverity};
use xamlx::exceptions::{XamlError, XamlResult};
use xamlx::transform::{TransformerConfiguration, XamlDiagnosticsHandler, XamlLanguageTypeMappings};
use xamlx::type_system::{IXamlAssembly, IXamlType, IXamlTypeSystem};

use crate::compiler_extensions::{
    CustomConditions,
    FerroXamlDiagnosticCodes, FerroXamlIlCompiler, FerroXamlIlCompilerConfiguration, FerroXamlIlLanguage,
    FerroXamlIlLanguageEmitMappings,
    IXamlDocumentResource, IXamlDocumentTypeBuilderProvider, XamlDocumentResource,
};
use crate::runtime::framework::{self, DocumentBody, RuntimeDocumentTypeBuilderProvider};
use crate::runtime::interpreter::Interpreter;
use crate::runtime::type_system::RuntimeTypeSystem;

ferroui_base::ferro_thread_local! {
    static TYPE_SYSTEM: RefCell<Option<Rc<RuntimeTypeSystem>>> = const { RefCell::new(None) };
}

/// What a document is transformed from.
pub(crate) struct DocumentSource {
    pub(crate) xaml: String,
    /// The type of the root instance the document populates.
    pub(crate) override_type: Option<Rc<dyn IXamlType>>,
    /// The name of the document in diagnostics.
    pub(crate) name: String,
    pub(crate) base_uri: Option<String>,
    pub(crate) origin: Option<SourceOrigin>,
}

pub(crate) struct SourceOrigin {
    file_path: Option<String>,
    revision: u64,
}

/// The transformed documents of a group, ready to be built or populated: the counterpart
/// of the builder types the managed original compiles a group into. Interpreting a
/// document does not change it (templates and deferred resources are built from the same
/// nodes any number of times), so a group is interpreted as often as it is loaded.
pub(crate) struct TransformedGroup {
    pub(crate) providers: Vec<Rc<RuntimeDocumentTypeBuilderProvider>>,
    pub(crate) root_types: Vec<Rc<dyn IXamlType>>,
}

/// What the language takes from the back end of its run time: the one of the framework, or of the types of
/// another runtime (`runtime::foreign`).
pub(crate) trait RuntimeBackEnd {
    fn is_framework(&self) -> bool {
        false
    }
    fn adapt_type_mappings(&self, mappings: &mut XamlLanguageTypeMappings);
    fn configure(&self, configuration: &TransformerConfiguration);
    fn interpreter(
        &self,
        configuration: Rc<TransformerConfiguration>,
        types: Rc<RuntimeTypeSystem>,
        emit_mappings: &FerroXamlIlLanguageEmitMappings,
    ) -> XamlResult<Rc<Interpreter>>;
}

struct FrameworkBackEnd;

impl RuntimeBackEnd for FrameworkBackEnd {
    fn is_framework(&self) -> bool {
        true
    }
    fn adapt_type_mappings(&self, mappings: &mut XamlLanguageTypeMappings) {
        framework::adapt_type_mappings(mappings);
    }
    fn configure(&self, configuration: &TransformerConfiguration) {
        framework::configure_configuration(configuration);
    }
    fn interpreter(
        &self,
        configuration: Rc<TransformerConfiguration>,
        types: Rc<RuntimeTypeSystem>,
        emit_mappings: &FerroXamlIlLanguageEmitMappings,
    ) -> XamlResult<Rc<Interpreter>> {
        framework::create_interpreter(configuration, types, emit_mappings)
    }
}

/// The environment variable that makes the loader print, for every load, the time it
/// spent preparing the compiler, parsing, transforming, group-transforming and interpreting (standard error).
const TIMINGS_VARIABLE: &str = "FERROUI_XAML_TIMINGS";

/// Bound edit history without flushing frequently used documents. Source bytes
/// are an admission budget, not a measurement of the transformed AST's heap size.
const MAX_CACHED_GROUPS: usize = 64;
const MAX_CACHED_SOURCE_BYTES: usize = 4 * 1024 * 1024;
const MAX_CACHED_COMPILERS: usize = 8;

#[derive(Clone, PartialEq, Eq, Hash)]
struct CompilerCacheKey {
    assemblies_fingerprint: u64,
    local_assembly: Option<String>,
    compile_bindings: bool,
    design_mode: bool,
    create_source_info: bool,
}

struct CachedFrameworkCompiler {
    compiler: FerroXamlIlCompiler,
    interpreter: Rc<Interpreter>,
    diagnostics: Rc<RefCell<Vec<XamlDiagnostic>>>,
    service_provider_type: Rc<dyn IXamlType>,
    void: Rc<dyn IXamlType>,
}

struct CompilerPoolGuard {
    key: Option<CompilerCacheKey>,
    entry: Option<CachedFrameworkCompiler>,
}

impl CompilerPoolGuard {
    fn get(&self) -> &CachedFrameworkCompiler {
        self.entry.as_ref().expect("compiler pool guard holds entry")
    }
}

impl Drop for CompilerPoolGuard {
    fn drop(&mut self) {
        if let Some(entry) = self.entry.take() {
            entry.compiler.reset_per_compile_state();
            entry.diagnostics.borrow_mut().clear();
            if std::thread::panicking() {
                return;
            }
            if let Some(key) = self.key.take() {
                FRAMEWORK_COMPILERS.with(|pool| {
                    let mut pool = pool.borrow_mut();
                    if pool.len() >= MAX_CACHED_COMPILERS {
                        pool.pop_front();
                    }
                    pool.push_back((key, entry));
                });
            }
        }
    }
}

fn assemblies_fingerprint(
    type_system: &Rc<dyn IXamlTypeSystem>,
    runtime_type_system: &Rc<RuntimeTypeSystem>,
) -> u64 {
    use std::hash::{Hash as _, Hasher as _};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    let assemblies = type_system.assemblies();
    assemblies.len().hash(&mut hasher);
    for assembly in &assemblies {
        assembly.name().hash(&mut hasher);
        assembly.custom_attributes().len().hash(&mut hasher);
        assembly.xmlns_type_aliases().len().hash(&mut hasher);
    }
    runtime_type_system.registration_counts().hash(&mut hasher);
    hasher.finish()
}

#[derive(Default)]
struct GroupCache {
    entries: std::collections::VecDeque<(String, usize, Rc<TransformedGroup>)>,
    source_bytes: usize,
}
impl GroupCache {
    fn get(&mut self, key: &str) -> Option<Rc<TransformedGroup>> {
        let index = self.entries.iter().position(|entry| entry.0 == key)?;
        let entry = self.entries.remove(index)?;
        let group = entry.2.clone();
        self.entries.push_back(entry);
        Some(group)
    }

    fn insert(&mut self, key: String, source_bytes: usize, group: Rc<TransformedGroup>) {
        if source_bytes > MAX_CACHED_SOURCE_BYTES {
            return;
        }
        if let Some(index) = self.entries.iter().position(|entry| entry.0 == key) {
            self.source_bytes -= self.entries.remove(index).unwrap().1;
        }
        while self.entries.len() >= MAX_CACHED_GROUPS
            || self.source_bytes + source_bytes > MAX_CACHED_SOURCE_BYTES
        {
            let (_, bytes, _) = self.entries.pop_front().unwrap();
            self.source_bytes -= bytes;
        }
        self.source_bytes += source_bytes;
        self.entries.push_back((key, source_bytes, group));
    }
}

ferroui_base::ferro_thread_local! {
    /// The transformed groups of this thread by [`group_key`].
    static GROUPS: RefCell<GroupCache> = RefCell::new(GroupCache::default());
    /// Configured framework compilers cached across edits on this thread.
    static FRAMEWORK_COMPILERS: RefCell<std::collections::VecDeque<(CompilerCacheKey, CachedFrameworkCompiler)>> =
        const { RefCell::new(std::collections::VecDeque::new()) };
}

/// Identifies the result of transforming a group: the parts of the configuration the
/// transform depends on (design mode, the default of compiled bindings, source info, the
/// local assembly) and, for each document in order, its name, base URI, the type of its
/// root instance, source origin and text. The documents of a group are linked to each other by the
/// group transformers, so the key is the key of the whole group. A changed text is
/// another key.
fn group_key(sources: &[DocumentSource], configuration: &RuntimeXamlLoaderConfiguration) -> String {
    use std::fmt::Write as _;
    use std::hash::{Hash as _, Hasher as _};
    // The loader answers custom conditions while it parses: a condition registered since then
    // can change what a document reads as.
    let mut key = format!(
        "{}|{}|{}|{}|{}",
        ferroui_markup_xaml::xaml_conditions_generation(),
        configuration.design_mode,
        configuration.use_compiled_bindings_by_default,
        configuration.create_source_info(),
        configuration.local_assembly.map_or("", |assembly| assembly.name),
    );
    for source in sources {
        // Two independent hashes of the text and its length stand for the text.
        let mut first = std::collections::hash_map::DefaultHasher::new();
        source.xaml.hash(&mut first);
        let mut second = std::collections::hash_map::DefaultHasher::new();
        (source.xaml.len(), "ferro-xaml").hash(&mut second);
        source.xaml.bytes().rev().for_each(|byte| byte.hash(&mut second));
        let _ = write!(
            key,
            "\n{}|{}|{}|{:?}|{}|{:016x}{:016x}",
            source.name,
            source.base_uri.as_deref().unwrap_or(""),
            source.override_type.as_ref().map(|type_| type_.get_full_name()).unwrap_or_default(),
            source.origin.as_ref().map(|origin| (origin.file_path.as_deref(), origin.revision)),
            source.xaml.len(),
            first.finish(),
            second.finish(),
        );
    }
    key
}

/// Loads documents at run time.
pub struct FerroXamlIlRuntimeCompiler;

impl FerroXamlIlRuntimeCompiler {
    /// The run-time type system of the calling thread: created on first use,
    /// after the type tables of the framework crates have been registered.
    /// Types registered later are found too.
    pub fn type_system() -> Rc<RuntimeTypeSystem> {
        TYPE_SYSTEM.with(|slot| {
            if let Some(system) = &*slot.borrow() {
                return system.clone();
            }
            // The type system only sees what is registered: make sure the framework is.
            ferroui_markup_xaml::register_types();
            let system = RuntimeTypeSystem::new();
            *slot.borrow_mut() = Some(system.clone());
            system
        })
    }

    /// `Load(document, configuration)`.
    pub fn load(
        document: RuntimeXamlLoaderDocument,
        configuration: &RuntimeXamlLoaderConfiguration,
    ) -> XamlResult<BoxedValue> {
        let mut loaded = Self::load_group(vec![document], configuration)?;
        match loaded.pop() {
            Some(Some(object)) if loaded.is_empty() => Ok(object),
            Some(None) if loaded.is_empty() => {
                Err(XamlError::internal("NullReferenceException", "The document built a null root object"))
            }
            _ => Err(XamlError::invalid_operation("Sequence contains more than one element")),
        }
    }

    /// `LoadGroup(documents, configuration)`: the objects the documents
    /// build, in the order of the documents.
    pub fn load_group(
        documents: Vec<RuntimeXamlLoaderDocument>,
        configuration: &RuntimeXamlLoaderConfiguration,
    ) -> XamlResult<Vec<Option<BoxedValue>>> {
        let runtime_type_system = Self::type_system();

        // The text of the documents and the types of their root instances: what, with the
        // configuration, determines the transformed documents.
        let mut sources: Vec<DocumentSource> = Vec::with_capacity(documents.len());
        for (index, document) in documents.iter().enumerate() {
            let xaml = document.read_to_string().map_err(|e| {
                XamlError::internal("IOException", format!("Unable to read the XAML document: {e}"))
            })?;
            let override_type: Option<Rc<dyn IXamlType>> =
                document.root_instance.as_ref().map(|root| runtime_type_system.runtime_type_of(root));
            #[cfg(all(feature = "hot-reload", debug_assertions))]
            let override_type = document.service_provider.as_ref()
                .and_then(|provider| ferroui_markup_xaml::reload_events::code_behind(&**provider, &document.root_instance))
                .map(|root| runtime_type_system.runtime_type_of(&root)).or(override_type);
            let base_uri = document.base_uri.as_ref().map(|uri| uri.to_string());
            let origin = configuration.create_source_info().then(|| {
                let authored = document.authored_source().unwrap_or(&xaml);
                let authored = authored.strip_prefix('\u{feff}').unwrap_or(authored);
                SourceOrigin {
                    file_path: base_uri.as_deref().and_then(|uri| authored_file_path(uri, authored)),
                    revision: ferroui_reload_protocol::fingerprint(authored.as_bytes()),
                }
            });
            sources.push(DocumentSource {
                xaml,
                override_type,
                name: document.document.clone().unwrap_or_else(|| format!("runtimexaml{index}")),
                base_uri,
                origin,
            });
        }

        // A group whose documents were transformed before on this thread is only
        // interpreted again. A diagnostic handler sees the diagnostics of the transform,
        // so a load with one always transforms.
        let cache_key = configuration.diagnostic_handler.is_none().then(|| group_key(&sources, configuration));
        let cached = cache_key.as_ref().and_then(|key| GROUPS.with(|groups| groups.borrow_mut().get(key)));
        let timings = std::env::var_os(TIMINGS_VARIABLE).is_some();
        let was_cached = cached.is_some();
        let interpret_start = std::time::Instant::now();
        let group = match cached {
            Some(group) => group,
            None => {
                let type_system = runtime_type_system.as_type_system();
                let group =
                    Rc::new(Self::transform_group(
                        &FrameworkBackEnd,
                        &runtime_type_system,
                        type_system,
                        &sources,
                        configuration,
                        configuration.local_assembly.map(|assembly| assembly.name),
                    )?);
                if let Some(key) = cache_key {
                    GROUPS.with(|groups| {
                        let source_bytes = sources.iter().map(|source| source.xaml.len()).sum();
                        groups.borrow_mut().insert(key, source_bytes, group.clone());
                    });
                }
                group
            }
        };

        let mut loaded = Vec::with_capacity(documents.len());
        for ((document, provider), root_type) in documents.iter().zip(&group.providers).zip(&group.root_types) {
            let name = document.document.clone();
            let result = Self::load_or_populate(
                provider,
                root_type,
                document.root_instance.clone(),
                document.service_provider.clone(),
            );
            loaded.push(result.map_err(|error| match error.document() {
                Some(_) => error,
                None => error.with_document(name),
            })?);
        }
        if timings {
            eprintln!(
                "[xaml] {} document(s), first '{}': {} + interpret, {:?} in all",
                sources.len(),
                sources.first().map_or("", |source| source.name.as_str()),
                if was_cached { "cached" } else { "transformed (see above)" },
                interpret_start.elapsed(),
            );
        }
        Ok(loaded)
    }

    /// Removes the transformed documents this thread keeps (see [`Self::load_group`]).
    pub fn clear_cache() {
        GROUPS.with(|groups| *groups.borrow_mut() = GroupCache::default());
        FRAMEWORK_COMPILERS.with(|pool| pool.borrow_mut().clear());
    }

    /// Parses and transforms the documents of a group and prepares their build and
    /// populate methods: everything of `LoadGroup` up to running them. The transformers
    /// see `type_system`, the run-time type system.
    ///
    /// An include of a document of an assembly without compiled markup may stay a
    /// run-time include (`XamlRuntimeIncludeFallback`, xaml.md decision 22). The emitter
    /// of Rust source transforms with the same sequence and without that fallback
    /// (`rust_emitter::transform_group`).
    pub(crate) fn transform_group(
        back_end: &dyn RuntimeBackEnd,
        runtime_type_system: &Rc<RuntimeTypeSystem>,
        type_system: Rc<dyn IXamlTypeSystem>,
        sources: &[DocumentSource],
        configuration: &RuntimeXamlLoaderConfiguration,
        local_assembly: Option<&str>,
    ) -> XamlResult<TransformedGroup> {
        let runtime_type_system = runtime_type_system.clone();
        let prepare_start = std::time::Instant::now();

        let cache_key = (back_end.is_framework() && configuration.diagnostic_handler.is_none()).then(|| {
            CompilerCacheKey {
                assemblies_fingerprint: assemblies_fingerprint(&type_system, &runtime_type_system),
                local_assembly: local_assembly.map(str::to_owned),
                compile_bindings: configuration.use_compiled_bindings_by_default,
                design_mode: configuration.design_mode,
                create_source_info: configuration.create_source_info(),
            }
        });

        let cached_entry = cache_key.as_ref().and_then(|key| {
            FRAMEWORK_COMPILERS.with(|pool| {
                let mut pool = pool.borrow_mut();
                let index = pool.iter().position(|(k, _)| k == key)?;
                pool.remove(index).map(|(_, entry)| entry)
            })
        });

        let compiler_guard = match cached_entry {
            Some(entry) => {
                entry.diagnostics.borrow_mut().clear();
                CompilerPoolGuard {
                    key: cache_key,
                    entry: Some(entry),
                }
            }
            None => {
                let (mut mappings, emit_mappings) = FerroXamlIlLanguage::configure(&type_system)?;
                back_end.adapt_type_mappings(&mut mappings);
                // The crate to add for an unknown built-in type, only for the tools that ask for it: the
                // table is not linked otherwise (#1285).
                #[cfg(feature = "built-in-type-hints")]
                {
                    mappings.unresolved_type_hint = Some(Rc::new(crate::built_in_types::unresolved_type_hint));
                }

                let assembly: Option<Rc<dyn IXamlAssembly>> = match local_assembly {
                    Some(local) => type_system.assemblies().into_iter().find(|a| a.name() == local),
                    None => None,
                };
                // Only cache if a requested local assembly was actually present in the type system.
                let cache_key = cache_key.filter(|_| local_assembly.is_none() || assembly.is_some());

                let diagnostics: Rc<RefCell<Vec<XamlDiagnostic>>> = Rc::new(RefCell::new(Vec::new()));
                let diagnostics_handler = {
                    let diagnostics = diagnostics.clone();
                    let handler = configuration.diagnostic_handler.clone();
                    XamlDiagnosticsHandler {
                        handle_diagnostic: Some(Box::new(move |diagnostic: &XamlDiagnostic| {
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
                            let new_severity = match handler.as_ref().map(|handler| handler(&runtime_diagnostic)) {
                                Some(RuntimeXamlDiagnosticSeverity::Info) => XamlDiagnosticSeverity::None,
                                Some(RuntimeXamlDiagnosticSeverity::Warning) => XamlDiagnosticSeverity::Warning,
                                Some(RuntimeXamlDiagnosticSeverity::Error) => XamlDiagnosticSeverity::Error,
                                Some(RuntimeXamlDiagnosticSeverity::Fatal) => XamlDiagnosticSeverity::Fatal,
                                None => diagnostic.severity,
                            };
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
                back_end.configure(&transformer_configuration);

                let compiler = FerroXamlIlCompiler::new(transformer_configuration.clone())?;
                compiler.set_default_compile_bindings(configuration.use_compiled_bindings_by_default);
                compiler.set_is_design_mode(configuration.design_mode);
                compiler.set_create_source_info(configuration.create_source_info());
                compiler.set_custom_conditions(CustomConditions::Evaluate(ferroui_markup_xaml::evaluate_xaml_condition));

                let interpreter = back_end.interpreter(
                    transformer_configuration.clone(),
                    runtime_type_system.clone(),
                    &emit_mappings,
                )?;
                let service_provider_type = transformer_configuration.type_mappings.service_provider()?;
                let void = transformer_configuration.well_known_types().void.clone();

                CompilerPoolGuard {
                    key: cache_key,
                    entry: Some(CachedFrameworkCompiler {
                        compiler,
                        interpreter,
                        diagnostics,
                        service_provider_type,
                        void,
                    }),
                }
            }
        };

        let cached = compiler_guard.get();
        let compiler = &cached.compiler;
        let interpreter = &cached.interpreter;
        let diagnostics = &cached.diagnostics;
        let service_provider_type = &cached.service_provider_type;
        let void = &cached.void;

        let mut parsed_documents: Vec<Rc<dyn IXamlDocumentResource>> = Vec::with_capacity(sources.len());
        let mut providers: Vec<Rc<RuntimeDocumentTypeBuilderProvider>> = Vec::with_capacity(sources.len());
        let mut root_types: Vec<Rc<dyn IXamlType>> = Vec::with_capacity(sources.len());

        let prepare_time = prepare_start.elapsed();
        let timings = std::env::var_os(TIMINGS_VARIABLE).is_some();
        let (mut parse_time, mut transform_time) = (std::time::Duration::ZERO, std::time::Duration::ZERO);
        for document in sources {
            let start = std::time::Instant::now();
            let source = document.xaml.strip_prefix('\u{feff}').unwrap_or(&document.xaml);
            let mut parsed: XamlDocument = compiler.parse(source, document.override_type.clone())?;
            parse_time += start.elapsed();
            parsed.document = Some(document.name.clone());
            let start = std::time::Instant::now();
            let origin = document.origin.as_ref();
            compiler.transform_source(
                &mut parsed,
                origin.map(|origin| origin.revision),
                origin.and_then(|origin| origin.file_path.clone()),
                document.base_uri.as_deref(),
            )?;
            transform_time += start.elapsed();

            let root = parsed.root()?;
            let root_type = root
                .cast::<dyn IXamlAstValueNode>()
                .ok_or_else(|| {
                    XamlError::invalid_cast(format!(
                        "Unable to cast object of type '{}' to type 'IXamlAstValueNode'.",
                        root.type_name()
                    ))
                })?
                .type_()
                .get_clr_type()?;
            let xaml_name =
                Self::get_safe_uri_identifier(document.base_uri.clone()).unwrap_or_else(|| root_type.name());

            root_types.push(root_type.clone());
            let provider = RuntimeDocumentTypeBuilderProvider::new(
                &format!("Builder_{xaml_name}"),
                root_type,
                service_provider_type.clone(),
                void.clone(),
                document.override_type.is_none(),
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

        let start = std::time::Instant::now();
        compiler.transform_group(&parsed_documents)?;
        let group_transform_time = start.elapsed();

        throw_exception_if_any_error(&diagnostics.borrow())?;

        // The counterpart of compiling each document into its builder type.
        for ((resource, provider), source) in parsed_documents.iter().zip(&providers).zip(sources) {
            let xaml_document = resource.xaml_document();
            let xaml_document = xaml_document.borrow();
            let runtime_document = interpreter.document(&xaml_document, resource.uri().as_deref())?;
            #[cfg(all(feature = "hot-reload", debug_assertions))]
            { *runtime_document.source_text.borrow_mut() = Some(Rc::from(source.xaml.as_str())); }
            #[cfg(not(all(feature = "hot-reload", debug_assertions)))]
            let _ = source;
            provider.set_body(DocumentBody {
                interpreter: interpreter.clone(),
                root: xaml_document.root()?,
                document: runtime_document,
            });
        }

        if timings {
            eprintln!(
                "[xaml] {} document(s): prepare {prepare_time:?}, parse {parse_time:?}, transform {transform_time:?}, group transform {group_transform_time:?}",
                sources.len(),
            );
        }
        Ok(TransformedGroup { providers, root_types })
    }

    /// `LoadOrPopulate(created, rootInstance, parentServiceProvider)`.
    ///
    /// A document without a root instance whose root type is a class with markup of its
    /// own (upstream: a type with the populate override field of compiled markup; here:
    /// a class with a registered class document, see [`crate::FerroRuntimeXamlLoader`])
    /// is not built by its `Build` method: the instance is created by the constructor of
    /// the class, with the populate of this document in place of the markup of the class.
    fn load_or_populate(
        provider: &Rc<RuntimeDocumentTypeBuilderProvider>,
        root_type: &Rc<dyn IXamlType>,
        root_instance: Option<BoxedValue>,
        parent_service_provider: Option<Rc<dyn IServiceProvider>>,
    ) -> XamlResult<MarkupValue> {
        let service_provider = XamlIlRuntimeHelpers::create_root_service_provider_v3(parent_service_provider);
        match root_instance {
            None => {
                let class = root_type
                    .as_any()
                    .downcast_ref::<crate::runtime::type_system::RuntimeType>()
                    .and_then(crate::runtime::type_system::RuntimeType::type_info)
                    .filter(|class| crate::FerroRuntimeXamlLoader::has_class_document(class));
                if let Some((class, constructor)) = class.and_then(|class| Some((class, class.default_constructor()?))) {
                    let populate = {
                        let provider = provider.clone();
                        let service_provider = service_provider.clone();
                        Rc::new(move |target: &BoxedValue| {
                            let target = Some(crate::runtime::type_system::normalize_object(target.clone()));
                            provider.populate(Some(service_provider.clone()), &target)
                        })
                    };
                    let (created, populated) =
                        crate::FerroRuntimeXamlLoader::with_populate_override(class, populate, constructor);
                    if let Some(Err(error)) = populated {
                        return Err(error);
                    }
                    return Ok(crate::runtime::type_system::box_object(created));
                }
                provider.build(Some(service_provider))
            }
            Some(root_instance) => {
                let root_instance = Some(crate::runtime::type_system::normalize_object(root_instance));
                provider.populate(Some(service_provider), &root_instance)?;
                // A root populated again, or one that is already live (hot reload, a designer):
                // its `{x:Bind}` bindings read the markup just populated (`Update`), or are
                // initialized when no attach to a visual tree is coming (#525, X7). A binding
                // that cannot be read is a diagnostic of the bindings, not a load error, as at
                // the attach.
                if let Some(object) =
                    root_instance.as_ref().and_then(|root| ferroui_base::data::core::ValueTypes::as_object(&**root))
                {
                    let _ = ferroui_markup_xaml::markup_extensions::XBindings::update_populated(&object);
                }
                Ok(root_instance)
            }
        }
    }

    /// `GetSafeUriIdentifier(uri)`.
    fn get_safe_uri_identifier(uri: Option<String>) -> Option<String> {
        uri.map(|uri| uri.replace([':', '/', '?', '=', '.'], "_"))
    }
}

fn source_file_path(uri: &str) -> Option<String> {
    #[cfg(any(unix, windows, target_os = "redox", target_os = "wasi", target_os = "hermit"))]
    {
        let uri = url::Url::parse(uri).ok()?;
        if uri.scheme() != "file" {
            return None;
        }
        uri.to_file_path().ok()?.into_os_string().into_string().ok()
    }
    #[cfg(not(any(unix, windows, target_os = "redox", target_os = "wasi", target_os = "hermit")))]
    {
        let _ = uri;
        None
    }
}

fn authored_file_path(uri: &str, _authored: &str) -> Option<String> {
    #[cfg(all(feature = "hot-reload", debug_assertions))]
    if let Some(path) = ferroui_markup_xaml::source_overlay::reload_source_file(uri, _authored)
        .filter(|path| path.is_absolute())
    {
        return path.into_os_string().into_string().ok();
    }
    source_file_path(uri)
}

#[cfg(test)]
mod cache_tests {
    use super::*;
    use ferroui_base::{media::SolidColorBrush, Ref};

    fn group() -> Rc<TransformedGroup> {
        Rc::new(TransformedGroup { providers: Vec::new(), root_types: Vec::new() })
    }

    #[test]
    #[cfg(any(unix, windows))]
    fn runtime_source_info_keeps_the_document_path_and_revision() {
        use ferroui_markup_xaml::diagnostics::XamlSourceInfo;

        let file = std::env::temp_dir().join("Preview #1.xaml");
        let uri = url::Url::from_file_path(file).unwrap();
        let source = "<SolidColorBrush xmlns='https://github.com/ferroui'\r\n Color='Blue'/>";
        let with_bom = format!("\u{feff}{source}");
        let mut configuration = RuntimeXamlLoaderConfiguration::new();
        configuration.set_create_source_info(true);
        let object = FerroXamlIlRuntimeCompiler::load(
            RuntimeXamlLoaderDocument::with_base_uri(Some(uri.clone()), &with_bom),
            &configuration,
        ).unwrap();
        let info = XamlSourceInfo::get_xaml_source_info(&object).unwrap();
        assert_eq!(info.source_uri(), Some(&uri));
        assert_eq!(info.line_number(), 1);
        assert_eq!(info.line_position(), 2);
        assert_eq!(info.source_revision(), Some(ferroui_reload_protocol::fingerprint(source.as_bytes())));
    }

    #[test]
    fn runtime_source_info_distinguishes_packaged_addresses_with_identical_text() {
        use ferroui_markup_xaml::diagnostics::XamlSourceInfo;

        let source = "<SolidColorBrush xmlns='https://github.com/ferroui' Color='Blue'/>";
        let revision = ferroui_reload_protocol::fingerprint(source.as_bytes());
        let mut configuration = RuntimeXamlLoaderConfiguration::new();
        configuration.set_create_source_info(true);
        for (address, canonical) in [
            ("ferres://Sample/Themes/Primary.xaml", "ferres://sample/Themes/Primary.xaml"),
            ("ferres://SAMPLE/Other/Primary.xaml", "ferres://sample/Other/Primary.xaml"),
        ] {
            let uri = url::Url::parse(address).unwrap();
            let object = FerroXamlIlRuntimeCompiler::load(
                RuntimeXamlLoaderDocument::with_base_uri(Some(uri.clone()), source),
                &configuration,
            ).unwrap();
            let info = XamlSourceInfo::get_xaml_source_info(&object).unwrap();
            assert_eq!(info.loader_uri(), Some(canonical));
            assert_eq!(info.source_revision(), Some(revision));
        }
    }

    #[test]
    fn cache_evicts_old_revisions_but_keeps_recently_used_groups() {
        let mut cache = GroupCache::default();
        let old = group();
        let old_weak = Rc::downgrade(&old);
        cache.insert("old".into(), MAX_CACHED_SOURCE_BYTES / 2, old);
        let recent = group();
        cache.insert("recent".into(), MAX_CACHED_SOURCE_BYTES / 2, recent.clone());
        assert!(Rc::ptr_eq(&cache.get("recent").unwrap(), &recent));
        cache.insert("new".into(), 1, group());
        assert!(old_weak.upgrade().is_none());
        assert!(cache.get("recent").is_some());
        assert!(cache.get("new").is_some());
        let oversized = group();
        let oversized_weak = Rc::downgrade(&oversized);
        cache.insert("oversized".into(), MAX_CACHED_SOURCE_BYTES + 1, oversized);
        assert!(oversized_weak.upgrade().is_none());
        assert_eq!(cache.entries.len(), 2);

        let mut cache = GroupCache::default();
        for index in 0..MAX_CACHED_GROUPS {
            cache.insert(index.to_string(), 1, group());
        }
        cache.get("0").unwrap();
        cache.insert("next".into(), 1, group());
        assert_eq!(cache.entries.len(), MAX_CACHED_GROUPS);
        assert!(cache.get("0").is_some());
        assert!(cache.get("1").is_none());
    }

    #[test]
    fn cached_documents_build_fresh_objects_and_invalidate_the_whole_group() {
        FerroXamlIlRuntimeCompiler::clear_cache();
        let load = |color: &str| {
            let documents = ["Red", color].into_iter().map(|color| {
                RuntimeXamlLoaderDocument::from_stream_with_base_uri_and_root_instance(
                    None, None, Box::new(std::io::Cursor::new(format!(
                        "<SolidColorBrush xmlns='https://github.com/ferroui' Color='{color}'/>"
                    ).into_bytes())),
                )
            }).collect();
            FerroXamlIlRuntimeCompiler::load_group(documents, &RuntimeXamlLoaderConfiguration::default())
        };
        let first = load("Green").expect("first transform");
        let brush = ferroui_base::metadata::from_markup_value::<Ref<SolidColorBrush>>(&first[0]).unwrap();
        let weak = brush.downgrade();
        let first_group = GROUPS.with(|cache| cache.borrow().entries.back().unwrap().2.clone());
        let second = load("Green").expect("cached transform");
        let second_brush = ferroui_base::metadata::from_markup_value::<Ref<SolidColorBrush>>(&second[0]).unwrap();
        assert!(!brush.ptr_eq(&second_brush));
        assert!(GROUPS.with(|cache| Rc::ptr_eq(&first_group, &cache.borrow().entries.back().unwrap().2)));
        drop(brush);
        drop(first);
        assert!(weak.upgrade().is_none(), "cached transforms must not retain built objects");
        let changed = load("Blue").expect("changed dependency text");
        let previous_color = ferroui_base::metadata::from_markup_value::<Ref<SolidColorBrush>>(&second[1]).unwrap().color();
        let next_color = ferroui_base::metadata::from_markup_value::<Ref<SolidColorBrush>>(&changed[1]).unwrap().color();
        assert_ne!(previous_color, next_color);
        assert!(GROUPS.with(|cache| !Rc::ptr_eq(&first_group, &cache.borrow().entries.back().unwrap().2)));
        let entries = GROUPS.with(|cache| cache.borrow().entries.len());
        assert!(load("not-a-color").is_err());
        assert_eq!(GROUPS.with(|cache| cache.borrow().entries.len()), entries);
        FerroXamlIlRuntimeCompiler::clear_cache();
    }
}

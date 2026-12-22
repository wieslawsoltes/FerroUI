//! The run-time back end over the types of another runtime.
//!
//! A language with reflection (.NET) has the types its markup names: their members, their attributes and
//! the objects made of them. The host gives them as a type system ([`ForeignTypes`]), under the names the
//! compiler knows the types of the framework by, and evaluates the nodes of the framework language with
//! calls of their members ([`ForeignBackEnd`]), as the IL of the managed original does. The parser, the
//! transformers and the interpreter are those of every other document.

use std::rc::Rc;

use ferroui_base::metadata::{IServiceProvider, MarkupValue};
use ferroui_base::BoxedValue;
use ferroui_markup_xaml::RuntimeXamlLoaderConfiguration;
use xamlx::exceptions::{XamlError, XamlResult};
use xamlx::transform::{TransformerConfiguration, XamlLanguageTypeMappings};
use xamlx::type_system::{IXamlType, IXamlTypeSystem};

use crate::compiler_extensions::group_transformers::XamlRuntimeIncludeFallback;
use crate::compiler_extensions::FerroXamlIlLanguageEmitMappings;
use crate::ferro_xaml_il_runtime_compiler::{DocumentSource, FerroXamlIlRuntimeCompiler, RuntimeBackEnd, TransformedGroup};
use crate::runtime::interpreter::Interpreter;
use crate::runtime::type_system::RuntimeTypeSystem;

/// The types of another runtime.
pub trait ForeignTypes {
    /// The type of a value of the interpreter.
    fn type_of(&self, value: &BoxedValue) -> Rc<dyn IXamlType>;
}

/// What a host does for the nodes of the framework language.
pub trait ForeignBackEnd {
    /// Adds the evaluators and the services of the host.
    fn configure(&self, interpreter: &mut Interpreter);
    /// Whether the document at `absolute_uri`, which is none of the group, can be loaded where another one includes it.
    fn can_load(&self, absolute_uri: &str) -> bool;
    /// The scheme of the URIs of its assets.
    fn scheme(&self) -> &'static str;
    /// The static method that gives the object of such a document, as the full name of its type and its own
    /// ([`XamlRuntimeIncludeFallback::set_loader`]).
    fn loader(&self) -> (&'static str, &'static str);
}

/// A document of a group.
pub struct ForeignDocument {
    pub xaml: String,
    /// The type of the object the document populates, if there is one.
    pub root_type: Option<Rc<dyn IXamlType>>,
    /// Its name in diagnostics.
    pub name: Option<String>,
    pub base_uri: Option<String>,
}

struct BackEnd(Rc<dyn ForeignBackEnd>);

impl RuntimeBackEnd for BackEnd {
    fn adapt_type_mappings(&self, mappings: &mut XamlLanguageTypeMappings) {
        // The services of the host have the inner ones.
        mappings.inner_service_provider_factory_method = None;
    }
    fn configure(&self, configuration: &TransformerConfiguration) {
        let host = self.0.clone();
        let fallback = configuration.get_or_create_extra::<XamlRuntimeIncludeFallback>();
        fallback.set_scheme(host.scheme());
        fallback.set_loader(host.loader());
        fallback.set(Some(Rc::new(move |uri: &str| host.can_load(uri))));
    }
    fn interpreter(
        &self,
        configuration: Rc<TransformerConfiguration>,
        types: Rc<RuntimeTypeSystem>,
        _emit_mappings: &FerroXamlIlLanguageEmitMappings,
    ) -> XamlResult<Rc<Interpreter>> {
        let mut interpreter = Interpreter::new(configuration, types);
        self.0.configure(&mut interpreter);
        Ok(Rc::new(interpreter))
    }
}

/// Documents that are parsed and transformed, to be built or populated any number of times.
pub struct ForeignGroup(TransformedGroup);

impl ForeignGroup {
    /// Parses and transforms the documents of a group, which may include each other.
    pub fn new(
        types: &Rc<dyn IXamlTypeSystem>,
        values: &Rc<RuntimeTypeSystem>,
        back_end: Rc<dyn ForeignBackEnd>,
        documents: Vec<ForeignDocument>,
        configuration: &RuntimeXamlLoaderConfiguration,
        local_assembly: Option<&str>,
    ) -> XamlResult<Self> {
        let sources: Vec<DocumentSource> = documents
            .into_iter()
            .enumerate()
            .map(|(index, document)| DocumentSource {
                xaml: document.xaml,
                override_type: document.root_type,
                name: document.name.unwrap_or_else(|| format!("runtimexaml{index}")),
                base_uri: document.base_uri,
                origin: None,
            })
            .collect();
        let back_end = BackEnd(back_end);
        FerroXamlIlRuntimeCompiler::transform_group(&back_end, values, types.clone(), &sources, configuration, local_assembly)
            .map(Self)
    }

    /// The type of the root object of a document.
    pub fn root_type(&self, index: usize) -> XamlResult<Rc<dyn IXamlType>> {
        self.0.root_types.get(index).cloned().ok_or_else(missing)
    }

    /// Builds the object of a document.
    pub fn build(&self, index: usize, services: Option<Rc<dyn IServiceProvider>>) -> XamlResult<MarkupValue> {
        self.0.providers.get(index).ok_or_else(missing)?.build(services)
    }

    /// Sets up an existing object from a document.
    pub fn populate(&self, index: usize, services: Option<Rc<dyn IServiceProvider>>, target: &MarkupValue) -> XamlResult<()> {
        self.0.providers.get(index).ok_or_else(missing)?.populate(services, target)
    }
}

fn missing() -> XamlError {
    XamlError::invalid_operation("The group has no such document")
}

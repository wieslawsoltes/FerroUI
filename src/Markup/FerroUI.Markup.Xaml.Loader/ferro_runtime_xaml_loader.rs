//! Port of `FerroRuntimeXamlLoader.cs`: the public API of the run-time XAML
//! loader.
//!
//! # Classes with markup (`x:Class`) without compiled markup
//!
//! In the managed original the constructor of a class with markup calls
//! `FerroXamlLoader.Load(this)`, which the XAML compiler rewrites to the
//! generated populate method of the class. Until markup is compiled here
//! (the Rust emitter), `FerroXamlLoader::load_object(instance)` delegates to
//! the registered run-time loader ([`FerroRuntimeXamlLoader::register`]),
//! which needs to know the document of the class:
//!
//! * a crate states it once, from its `register_types()`:
//!   `FerroRuntimeXamlLoader::register_class_document(MyControl::TYPE, "ferres://MyCrate/MyControl.xaml")`
//!   (the document is an asset of the crate, `ferroui_base::platform::register_assets`);
//! * `load_object` looks up the document of the class of the instance (or of the
//!   nearest base class that has one: the constructor of a base class with markup
//!   runs for instances of derived classes too), opens it through the asset loader
//!   and loads it with the instance as the root instance (`Populate`), the URI of
//!   the document as its base URI and the assembly of the asset as the local
//!   assembly. Includes of the document are linked at run time (the run-time
//!   include fallback of the include group transformer).
//!
//! A class without a registered document reports the error of the managed
//! original ("No precompiled XAML found for ..").

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::rc::Rc;
use std::sync::{OnceLock, RwLock};

use ferroui_base::data::core::{ValueType, ValueTypes};
use ferroui_base::metadata::{from_markup_value, IServiceProvider, MarkupAssembly};
use ferroui_base::platform::IAssetLoader;
use ferroui_base::utilities::UriRef;
use ferroui_base::{BoxedValue, FerroLocator, LocatorExtensions, TypeInfo};
use ferroui_markup_xaml::{
    IRuntimeXamlLoader, RuntimeXamlLoaderConfiguration, RuntimeXamlLoaderDocument, XamlLoadError,
};
use xamlx::ast::XamlLineInfo;
use xamlx::type_system::TypeSystemHelpers;

use crate::back_end::include_sources;
use crate::runtime::framework::load_exception;
use crate::runtime::interpreter::constant_value;

use crate::ferro_xaml_il_runtime_compiler::FerroXamlIlRuntimeCompiler;

/// Loads XAML at run time.
///
/// Every failure of a load (parsing, transforming, interpreting the
/// document, a member or markup extension that fails) is a
/// [`XamlLoadError`]: its message carries the line and position, its
/// inner error is the error of the compiler (`xamlx::exceptions::XamlError`).
pub struct FerroRuntimeXamlLoader;

impl FerroRuntimeXamlLoader {
    /// Loads XAML from a string.
    ///
    /// * `local_assembly`: the default assembly for `clr-namespace:`.
    /// * `root_instance`: the optional instance into which the XAML should
    ///   be loaded.
    /// * `uri`: the URL of the XAML being loaded, which relative references
    ///   in it are resolved against.
    /// * `design_mode`: whether the XAML is being loaded in design mode.
    pub fn load(
        xaml: &str,
        local_assembly: Option<&'static MarkupAssembly>,
        root_instance: Option<BoxedValue>,
        uri: Option<url::Url>,
        design_mode: bool,
    ) -> Result<BoxedValue, XamlLoadError> {
        let stream: Box<dyn Read> = Box::new(Cursor::new(xaml.as_bytes().to_vec()));
        Self::load_stream(stream, local_assembly, root_instance, uri, design_mode)
    }

    /// Loads XAML from a stream of UTF-8 text.
    pub fn load_stream(
        stream: Box<dyn Read>,
        local_assembly: Option<&'static MarkupAssembly>,
        root_instance: Option<BoxedValue>,
        uri: Option<url::Url>,
        design_mode: bool,
    ) -> Result<BoxedValue, XamlLoadError> {
        let document = RuntimeXamlLoaderDocument::from_stream_with_base_uri_and_root_instance(uri, root_instance, stream);
        let mut configuration = RuntimeXamlLoaderConfiguration::new();
        configuration.design_mode = design_mode;
        configuration.local_assembly = local_assembly;
        Self::load_document(document, Some(configuration))
    }

    /// Loads a document. Without a configuration the default one is used.
    ///
    /// The load runs in an error scope of the XAML runtime
    /// ([`with_xaml_errors`](ferroui_markup_xaml::xaml_error_scope::with_xaml_errors), #567): a
    /// deferred resource, include or template of the document that fails while it is loaded is
    /// the error of the load.
    pub fn load_document(
        document: RuntimeXamlLoaderDocument,
        configuration: Option<RuntimeXamlLoaderConfiguration>,
    ) -> Result<BoxedValue, XamlLoadError> {
        ferroui_markup_xaml::xaml_error_scope::with_xaml_errors(|| {
            Self::load_document_in_scope(document, configuration)
        })
    }

    fn load_document_in_scope(
        document: RuntimeXamlLoaderDocument,
        configuration: Option<RuntimeXamlLoaderConfiguration>,
    ) -> Result<BoxedValue, XamlLoadError> {
        let configuration = configuration.unwrap_or_default();
        // A document with a URL is loaded as a group with the documents it
        // includes (directly or not) that the asset loader has: the group transformers
        // then link them as the compiler links the documents of a project (a style or
        // resource include becomes the included object, merged resource includes are
        // merged into the including dictionary).
        let uri = document.base_uri.clone();
        let text = document
            .read_to_string()
            .map_err(|e| XamlLoadError::with_inner(format!("Unable to read the XAML document: {e}"), e))?;
        let mut included = Vec::new();
        let mut visited: Vec<String> = uri.iter().map(|uri| uri.as_str().to_string()).collect();
        collect_included_documents(&*asset_loader(), uri.as_ref(), &text, &mut visited, &|_| false, &mut included)?;

        // The text was read: the document is given again, with the same properties.
        let stream: Box<dyn Read> = Box::new(Cursor::new(text.into_bytes()));
        let mut root = RuntimeXamlLoaderDocument::from_stream_with_base_uri_and_root_instance(
            document.base_uri.clone(),
            document.root_instance.clone(),
            stream,
        );
        root.service_provider = document.service_provider.clone();
        root.document = document.document.clone();
        if included.is_empty() {
            return FerroXamlIlRuntimeCompiler::load(root, &configuration).map_err(load_exception);
        }
        let mut documents = vec![root];
        documents.extend(included.into_iter().map(|(uri, text)| included_document(uri, text)));
        let loaded = FerroXamlIlRuntimeCompiler::load_group(documents, &configuration).map_err(load_exception)?;
        match loaded.into_iter().next() {
            Some(Some(root)) => Ok(root),
            _ => Err(XamlLoadError::with_message("The document built a null root object".to_string())),
        }
    }

    /// Loads a group of documents that may refer to each other. Returns the
    /// loaded object of each input document, in order. As
    /// [`load_document`](Self::load_document), in an error scope of the XAML runtime.
    pub fn load_group(
        documents: Vec<RuntimeXamlLoaderDocument>,
        configuration: Option<RuntimeXamlLoaderConfiguration>,
    ) -> Result<Vec<Option<BoxedValue>>, XamlLoadError> {
        ferroui_markup_xaml::xaml_error_scope::with_xaml_errors(|| {
            FerroXamlIlRuntimeCompiler::load_group(documents, &configuration.unwrap_or_default())
                .map_err(load_exception)
        })
    }

    /// Parses XAML from a string.
    pub fn parse(xaml: &str, local_assembly: Option<&'static MarkupAssembly>) -> Result<BoxedValue, XamlLoadError> {
        Self::load(xaml, local_assembly, None, None, false)
    }

    /// Reads plain text with the compiler's primitive constant grammar. Returns
    /// `None` for types that the constant parser does not handle. A nullable
    /// value type uses the grammar and boxed value of its underlying type.
    pub fn parse_literal_constant(
        text: &str,
        target: ValueType,
    ) -> Result<Option<BoxedValue>, XamlLoadError> {
        let target = FerroXamlIlRuntimeCompiler::type_system().resolve(target);
        let type_ = if target.is_nullable() {
            target.generic_arguments().into_iter().next().unwrap_or(target)
        } else {
            target
        };
        let line = XamlLineInfo::default();
        let Some(node) = TypeSystemHelpers::parse_constant_if_type_allows(text, &type_, &line)
            .map_err(load_exception)?
        else {
            return Ok(None);
        };
        constant_value(&type_, &node.constant, &line).map_err(load_exception)
    }

    /// Parses XAML from a string to an object of type `T` (the handle type
    /// of the object: `Ref<Border>`, `Rc<Style>`, ...). The cast of the
    /// managed original: an object of another type is an invalid cast.
    pub fn parse_as<T: Clone + 'static>(xaml: &str, local_assembly: Option<&'static MarkupAssembly>) -> Result<T, XamlLoadError> {
        let loaded = Self::parse(xaml, local_assembly)?;
        let type_name = loaded.type_name();
        from_markup_value::<T>(&Some(loaded)).ok_or_else(|| {
            XamlLoadError::with_message(format!(
                "Unable to cast object of type '{type_name}' to type '{}'.",
                std::any::type_name::<T>()
            ))
        })
    }

    /// States that the markup of `class` (the class its root element names with
    /// `x:Class`) is the document with the absolute URI `uri`, an asset of the crate.
    /// Process-wide; a later registration for the same class replaces the earlier one.
    /// See the module documentation.
    pub fn register_class_document(class: &'static TypeInfo, uri: &str) {
        let mut documents = class_documents().write().unwrap_or_else(|e| e.into_inner());
        documents.insert(class as *const TypeInfo as usize, uri.to_string());
    }

    /// The URI of the document registered for `class` or, failing that, for the
    /// nearest of its base classes that has one.
    pub fn class_document(class: &'static TypeInfo) -> Option<String> {
        let documents = class_documents().read().unwrap_or_else(|e| e.into_inner());
        let mut current = Some(class);
        while let Some(class) = current {
            if let Some(uri) = documents.get(&(class as *const TypeInfo as usize)) {
                return Some(uri.clone());
            }
            current = class.base_type();
        }
        None
    }

    /// Whether a document is registered for exactly `class`.
    pub(crate) fn has_class_document(class: &'static TypeInfo) -> bool {
        let documents = class_documents().read().unwrap_or_else(|e| e.into_inner());
        documents.contains_key(&(class as *const TypeInfo as usize))
    }

    /// Runs `create` (the constructor of `class`) with `populate` in place of the
    /// document registered for the class: the counterpart of the populate override
    /// field the run-time compiler of the managed original sets while it creates an
    /// instance of a class with compiled markup, so that the constructor populates the
    /// instance from the document being loaded instead. Returns what `create` returns
    /// and the result of the populate, if the constructor asked for it.
    pub(crate) fn with_populate_override<T>(
        class: &'static TypeInfo,
        populate: Rc<dyn Fn(&BoxedValue) -> xamlx::exceptions::XamlResult<()>>,
        create: impl FnOnce() -> T,
    ) -> (T, Option<xamlx::exceptions::XamlResult<()>>) {
        let result = Rc::new(std::cell::RefCell::new(None));
        let captured = result.clone();
        let _guard = ferroui_markup_xaml::FerroXamlLoader::scoped_populate_override(class, Rc::new(move |_, target| {
            *captured.borrow_mut() = Some(populate(target));
            Ok(())
        }));
        let created = create();
        let populated = result.borrow_mut().take();
        (created, populated)
    }

    /// Populates `instance` from the document registered for its class
    /// ([`register_class_document`](Self::register_class_document)): what
    /// `FerroXamlLoader::load_object` does for a class without compiled markup.
    pub fn load_object(
        instance: &BoxedValue,
        service_provider: Option<&Rc<dyn IServiceProvider>>,
    ) -> Result<(), XamlLoadError> {
        let object = ValueTypes::as_object(&**instance);
        if let Some(object) = &object {
            if let Some(populate) = ferroui_markup_xaml::FerroXamlLoader::populate_override(object.get_type()) {
                return populate(service_provider, instance);
            }
        }
        let type_name = match &object {
            Some(object) => object.get_type().full_name(),
            None => (**instance).type_name().to_string(),
        };
        let Some(uri_text) = object.as_ref().and_then(|object| Self::class_document(object.get_type())) else {
            return Err(XamlLoadError::with_message(format!(
                "No precompiled XAML found for {type_name}, make sure to specify x:Class and include your XAML file as FerroResource"
            )));
        };
        let group = Self::document_group(&uri_text, &type_name)?;
        let (uri, text, included, assembly) = (group.uri, group.text, group.included, group.assembly);

        let stream: Box<dyn Read> = Box::new(Cursor::new(text.into_bytes()));
        let mut document =
            RuntimeXamlLoaderDocument::from_stream_with_base_uri_and_root_instance(Some(uri), Some(instance.clone()), stream);
        document.service_provider = service_provider.cloned();
        let mut documents = vec![document];
        documents.extend(included.into_iter().map(|(uri, text)| included_document(uri, text)));
        let mut configuration = RuntimeXamlLoaderConfiguration::new();
        configuration.local_assembly = assembly;
        Self::load_group(documents, Some(configuration)).map(|_| ())
    }

    /// The document at `uri_text` (of the class named `type_name`, for the
    /// errors) with every document it includes, directly or not, that the
    /// asset loader has, and the assembly of the document: the group the
    /// document of a class is loaded (and compiled) as.
    pub fn document_group(uri_text: &str, type_name: &str) -> Result<DocumentGroup, XamlLoadError> {
        Self::document_group_without(uri_text, type_name, &|_| false)
    }

    /// [`Self::document_group`] without the documents `skip` names, and without the
    /// documents only they include: the compiler of a crate leaves the documents of
    /// another crate with compiled markup to that crate (an include of one calls it
    /// there).
    #[cfg_attr(not(any(feature = "emitter", test)), allow(dead_code))]
    pub(crate) fn document_group_without(
        uri_text: &str,
        type_name: &str,
        skip: &dyn Fn(&url::Url) -> bool,
    ) -> Result<DocumentGroup, XamlLoadError> {
        let uri = UriRef::parse_absolute(uri_text).map_err(|e| {
            XamlLoadError::with_message(format!("The URI '{uri_text}' of the XAML document of {type_name} is invalid: {e}"))
        })?;
        // The document of a class is found wherever the class is created, as compiled
        // markup is: without an asset loader service the registered assets are read
        // directly.
        let assets = asset_loader();
        let (mut stream, assembly) = assets.open_and_get_assembly(&UriRef::from(uri.clone()), None).map_err(|e| {
            XamlLoadError::with_inner(format!("Could not open the XAML document {uri} of {type_name}: {e}"), e)
        })?;
        let mut text = String::new();
        stream.read_to_string(&mut text).map_err(|e| {
            XamlLoadError::with_inner(format!("Could not read the XAML document {uri} of {type_name}: {e}"), e)
        })?;

        // The document of a class is loaded as a group with every document it includes,
        // directly or not: the group transformers then link the documents to each other
        // as the compiler links the documents of a project (merged resource includes are
        // merged into the including dictionary, style and resource includes become the
        // included objects), so that the populated instance is the one compiled markup
        // builds.
        let mut included = Vec::new();
        collect_included_documents(&*assets, Some(&uri), &text, &mut vec![uri.as_str().to_string()], skip, &mut included)?;
        Ok(DocumentGroup { uri, text, included, assembly: MarkupAssembly::find(assembly.name()) })
    }

    /// Makes the run-time loader the loader `FerroXamlLoader` falls back to
    /// for documents without compiled markup (the `IRuntimeXamlLoader`
    /// service). An application or a test host calls this once per
    /// locator scope.
    pub fn register() {
        if FerroLocator::current().get_service::<dyn IRuntimeXamlLoader>().is_none() {
            let loader: Rc<dyn IRuntimeXamlLoader> = Rc::new(RuntimeXamlLoaderService);
            FerroLocator::current_mutable().bind::<dyn IRuntimeXamlLoader>().to_constant(loader);
        }
    }
}

/// The document of a class with the documents it includes
/// ([`FerroRuntimeXamlLoader::document_group`]).
pub struct DocumentGroup {
    /// The URL and the text of the document.
    pub uri: url::Url,
    pub text: String,
    /// The documents it includes, directly or not, in the order they are
    /// found, each with its URL and its text.
    pub included: Vec<(url::Url, String)>,
    /// The assembly of the document, if it is registered.
    pub assembly: Option<&'static MarkupAssembly>,
}

/// The run-time loader as the service of the XAML runtime library.
struct RuntimeXamlLoaderService;

impl IRuntimeXamlLoader for RuntimeXamlLoaderService {
    fn load(
        &self,
        document: RuntimeXamlLoaderDocument,
        configuration: RuntimeXamlLoaderConfiguration,
    ) -> Result<BoxedValue, XamlLoadError> {
        FerroRuntimeXamlLoader::load_document(document, Some(configuration))
    }

    fn load_object(
        &self,
        instance: &BoxedValue,
        service_provider: Option<&Rc<dyn IServiceProvider>>,
    ) -> Result<(), XamlLoadError> {
        FerroRuntimeXamlLoader::load_object(instance, service_provider)
    }
}

/// The documents of the classes with markup, by class.
fn class_documents() -> &'static RwLock<HashMap<usize, String>> {
    static DOCUMENTS: OnceLock<RwLock<HashMap<usize, String>>> = OnceLock::new();
    DOCUMENTS.get_or_init(Default::default)
}

/// The asset loader service, or the loader of the registered assets when there is none:
/// the documents of a group are found wherever they are loaded, as compiled markup is.
fn asset_loader() -> Rc<dyn IAssetLoader> {
    match FerroLocator::current().get_service::<dyn IAssetLoader>() {
        Some(assets) => assets,
        None => Rc::new(ferroui_base::platform::StandardAssetLoader::new(None)),
    }
}

/// An included document of a group, named by its path as the compiler names it.
fn included_document(uri: url::Url, text: String) -> RuntimeXamlLoaderDocument {
    let name = uri.path().trim_start_matches('/').to_string();
    let stream: Box<dyn Read> = Box::new(Cursor::new(text.into_bytes()));
    let mut document = RuntimeXamlLoaderDocument::from_stream_with_base_uri(Some(uri), stream);
    document.document = Some(name);
    document
}

/// Adds to `documents` the documents `xaml` (at `uri`, if it has one) includes, directly or not, that
/// the asset loader has and that are not in `visited` yet, each with its text.
///
/// `visited` holds the text of the URL of each document (the URL with its fragment, which
/// an include source does not write): one document reached by two spellings of its
/// reference (`Values.xaml`, `./Values.xaml`, `FERRES://App/Values.xaml`) is one entry.
fn collect_included_documents(
    assets: &dyn IAssetLoader,
    uri: Option<&url::Url>,
    xaml: &str,
    visited: &mut Vec<String>,
    skip: &dyn Fn(&url::Url) -> bool,
    documents: &mut Vec<(url::Url, String)>,
) -> Result<(), XamlLoadError> {
    for source in include_sources(xaml) {
        let Ok(reference) = UriRef::parse(&source) else { continue };
        // A relative source needs the URL of the including document.
        let included = match (reference.as_url(), uri) {
            (Some(included), _) => included.clone(),
            (None, Some(uri)) => match reference.resolve(uri) {
                Ok(included) => included,
                Err(_) => continue,
            },
            (None, None) => continue,
        };
        let key = included.as_str().to_string();
        if visited.contains(&key) || skip(&included) {
            continue;
        }
        visited.push(key);
        #[cfg(feature = "source-overlays")]
        let overlay = ferroui_markup_xaml::source_overlay::try_source(included.as_str())
            .map_err(XamlLoadError::with_message)?;
        #[cfg(not(feature = "source-overlays"))]
        let overlay: Option<String> = None;
        let text = match overlay {
            Some(text) => text,
            None => {
                let Ok(mut stream) = assets.open(&UriRef::from(included.clone()), None) else { continue };
                let mut text = String::new();
                if stream.read_to_string(&mut text).is_err() { continue; }
                text
            }
        };
        let at = documents.len();
        documents.push((included.clone(), String::new()));
        collect_included_documents(assets, Some(&included), &text, visited, skip, documents)?;
        documents[at].1 = text;
    }
    Ok(())
}

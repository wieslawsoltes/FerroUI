//! Development reload transactions. All targets and commits remain on the creating UI thread.
#![cfg(debug_assertions)]
mod component;
mod state_scope;
mod handlers;
#[cfg(test)]
mod handler_tests;
#[cfg(test)]
mod template_state_tests;
mod detached_context;
mod deferred_context;
mod editor;
mod frame_timing;
pub use frame_timing::record_frame_timing;
mod input_pause;
mod include_tracking;
pub use input_pause::InputPause;
mod restart_handoff;
pub use restart_handoff::{RestartHandoff, RestartParticipant, RestartResume};
mod panel;
mod resource_preparation;
mod resources;
pub use resource_preparation::ResourcePreparation;
mod root_properties;
mod root_resources;
mod root_styles;
mod root_preview;
#[cfg(test)]
mod root_binding_tests;
mod shaders;
mod styles;
mod source_info;
mod theme_patch;
mod xaml_patch;
pub use ferroui_rendering_contracts::media::effects::shader_hot_reload::{
    ShaderHotReloadRegistry, ShaderOverride, ShaderReloadReceipt, ShaderReloadSubscription,
    ShaderTargetId, ShaderValidationError,
};
pub use panel::PanelReloadTarget;
pub use resources::ResourceReloadTarget;
pub use shaders::ShaderReloadTarget;
pub use styles::StyleReloadTarget;
mod content;
mod control_state;
pub use control_state::{CapturedControlState, ControlStateAdapter, ControlStateRestoreContext};
pub use component::{ComponentRefresh, ComponentReloadTarget};
mod contract;
#[cfg(test)]
mod runtime_contract_tests;
mod identity;
mod manifest;
mod state;
pub use identity::KEY_NAMESPACE;
mod watcher;
mod x_bind;
pub use content::ContentReloadTarget;
pub use editor::notify_editor_on_open;
pub use contract::DocumentContract;
use ferroui_markup_xaml::source_overlay::{with_sources, Sources};
use ferroui_markup_xaml::xaml_error_scope;
pub use manifest::ReloadManifest;
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::{Rc, Weak},
    time::{Duration, Instant},
};
pub use watcher::{FileBatch, FileChange, FileWatcher, WatchDirectory, WatchRevision};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReloadError {
    Failed(String),
    RestartRequired(String),
}

impl std::fmt::Display for ReloadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Failed(message) => write!(f, "The reload failed: {message}"),
            Self::RestartRequired(message) => write!(f, "The reload requires a restart: {message}"),
        }
    }
}

impl std::error::Error for ReloadError {}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReloadStatus {
    Applied,
    Failed,
    RestartRequired,
    Superseded,
}
#[derive(Debug, Clone)]
pub struct ReloadOutcome {
    pub revision: u64,
    pub documents: Vec<String>,
    pub status: ReloadStatus,
    pub diagnostic: Option<String>,
    pub preparation: Duration,
    pub application: Duration,
    pub patched_in_place: bool,
}
/// An adapter must keep its prior state until `finish`. Rollback must also undo a partially
/// failed commit. Preparation must not change the live tree or run irreversible user effects.
pub trait PreparedReload {
    fn commit(&mut self) -> Result<(), ReloadError>;
    fn rollback(&mut self);
    fn finish(&mut self) {}
}
pub trait ReloadTarget {
    /// Complete state restoration from an earlier accepted revision at the UI
    /// boundary. Runs against accepted sources, before candidate resource previews
    /// or preparation. Custom adapters normally need only the default no-op.
    fn complete_pending_state(&self) {}
    /// Includes transitive document dependencies. A target may refresh this list after each revision.
    fn documents(&self) -> Vec<String>;
    fn prepare(&self, sources: Rc<Sources>) -> Result<Box<dyn PreparedReload>, ReloadError>;
    /// Resource owners provide a lazy preview before ordinary view preparation.
    fn resource_preparation(
        self: Rc<Self>,
        _sources: Rc<Sources>,
    ) -> Result<Option<ResourcePreparation>, ReloadError> {
        Ok(None)
    }
}
/// Sources become authoritative only after every affected live target commits successfully.
/// Session ownership is intentionally `!Send`: callers must pump it on the UI thread.
#[derive(Default)]
pub struct HotReloadSession {
    source_files: Rc<BTreeMap<String, std::path::PathBuf>>,
    watch_revision: Option<WatchRevision>,
    accepted: Rc<Sources>,
    published: Rc<std::cell::RefCell<Rc<Sources>>>,
    overrides: Vec<(
        &'static ferroui_base::TypeInfo,
        ferroui_markup_xaml::PopulateOverride,
    )>,
    source_registration: Option<ferroui_markup_xaml::source_overlay::SourceRegistration>,
    contracts: BTreeMap<String, DocumentContract>,
    runtime_contracts: bool,
    in_place_patching: bool,
    build_contracts: Option<Rc<contract::BuildContracts>>,
    pending: BTreeMap<String, String>,
    read_errors: BTreeMap<String, String>,
    watch_errors: Vec<String>,
    targets: Vec<Weak<dyn ReloadTarget>>,
    includes: include_tracking::IncludeTracking,
    revision: u64,
    applied_revision: u64,
    attempted_revision: u64,
}
impl HotReloadSession {
    pub fn new() -> Self {
        Self::default()
    }
    /// Creates a session for runtime-instantiated documents whose target adapters replace
    /// the entire affected object graph, including namescopes and event subscriptions.
    /// Structural contracts are accepted only after every target commits successfully.
    /// Compiled class population overrides are prohibited in this mode; application and
    /// manifest sessions retain the default restart protection for contract changes.
    pub fn for_runtime_documents() -> Self {
        let mut session = Self::new();
        session.runtime_contracts = true;
        session
    }
    /// Enables sub-millisecond stateful in-place patching across compatible targets
    /// and skips rebuilding views when a resource edit only touches keys that are
    /// not consumed via `StaticResource` in those views.
    pub fn with_in_place_patching(mut self, enabled: bool) -> Self {
        self.in_place_patching = enabled;
        self
    }
    /// Enables or disables sub-millisecond stateful in-place patching for subsequent reloads.
    pub fn set_in_place_patching(&mut self, enabled: bool) {
        self.in_place_patching = enabled;
    }
    pub fn register_document(&mut self, uri: String, source: String) -> Result<(), ReloadError> {
        let uri = document_key(&uri);
        if self.contracts.contains_key(&uri) || self.accepted.contains_key(&uri) {
            return Err(ReloadError::Failed(format!(
                "Document already registered: {uri}"
            )));
        }
        let contract = if is_wgsl_document(&uri) {
            None
        } else {
            Some(DocumentContract::parse_with_build(&source, self.build_contracts.as_deref())?)
        };
        if self.source_registration.is_none() {
            self.source_registration = Some(
                ferroui_markup_xaml::source_overlay::SourceRegistration::with_files(
                    &self.published, self.source_files.clone(),
                ).map_err(ReloadError::Failed)?,
            );
        }
        self.source_registration
            .as_ref()
            .unwrap()
            .check_document(&uri)
            .map_err(ReloadError::Failed)?;
        self.source_registration.as_ref().unwrap().register_compiled_source(&uri, &source);
        if let Some(contract) = contract {
            self.contracts.insert(uri.clone(), contract);
        }
        Rc::make_mut(&mut self.accepted).insert(uri, source);
        *self.published.borrow_mut() = self.accepted.clone();
        Ok(())
    }
    /// Registers a document alongside its filesystem path so editor protocol
    /// notifications (`FERROUI_RELOAD_V1`, including `Language::Wgsl` shaders)
    /// report the source file path when reloads apply or fail.
    pub fn register_document_file(
        &mut self,
        uri: String,
        path: std::path::PathBuf,
        source: String,
    ) -> Result<(), ReloadError> {
        let key = document_key(&uri);
        self.register_document(uri, source)?;
        Rc::make_mut(&mut self.source_files).insert(key, path);
        Ok(())
    }
    /// New instances populate from the last accepted snapshot. Existing instances need
    /// a ReloadTarget adapter; this hook never clears a live root.
    pub fn bind_class(
        &mut self,
        class: &'static ferroui_base::TypeInfo,
        uri: String,
        configuration: ferroui_markup_xaml::RuntimeXamlLoaderConfiguration,
    ) -> Result<(), ReloadError> {
        use ferroui_markup_xaml::{FerroXamlLoader, RuntimeXamlLoaderDocument};
        if self.runtime_contracts {
            return Err(ReloadError::Failed(
                "Runtime document sessions cannot bind compiled class population overrides".into(),
            ));
        }
        let uri = document_key(&uri);
        if !self.accepted.contains_key(&uri) {
            return Err(ReloadError::Failed(format!("Unregistered document: {uri}")));
        }
        if FerroXamlLoader::populate_override(class).is_some() {
            return Err(ReloadError::Failed(
                "Class already has a populate override".into(),
            ));
        }
        let base = document_url(&uri)
            .ok_or_else(|| ReloadError::Failed("Document URI must be absolute".into()))?;
        let sources = self.published.clone();
        let populate: ferroui_markup_xaml::PopulateOverride = Rc::new(move |sp, root| {
            let sources = sources.borrow().clone();
            let text = sources.get(&uri).ok_or_else(|| {
                ferroui_markup_xaml::XamlLoadError::with_message("Reload document was removed")
            })?;
            let prepared = crate::identity::runtime_source(text).map_err(|error| {
                ferroui_markup_xaml::XamlLoadError::with_message(format!("{error:?}"))
            })?;
            let mut document = RuntimeXamlLoaderDocument::with_base_uri_and_root_instance(
                Some(base.clone()),
                Some(root.clone()),
                &prepared,
            );
            document.service_provider = sp.cloned();
            with_sources(sources, || {
                ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::load_document(
                    document,
                    Some(configuration.clone()),
                )
                .map(|_| ())
            })
        });
        FerroXamlLoader::set_populate_override(class, Some(populate.clone()));
        self.overrides.push((class, populate));
        Ok(())
    }

    /// The application owns its adapters. Closed components disappear when their adapters are dropped.
    pub fn register_target(&mut self, target: &Rc<dyn ReloadTarget>) {
        self.targets.push(Rc::downgrade(target));
        if !self.pending.is_empty() {
            self.revision += 1;
        }
    }
    /// Track direct resource includes in this container, including later additions
    /// and removals. Only includes whose documents belong to this session are adopted.
    /// Owners are weakly held. Repeated registration keeps the first configuration.
    /// All registered targets conservatively depend on these includes, so static
    /// consumers prepare with the same resource revision. Do not also manually
    /// register adapters for the same contributions.
    pub fn track_resource_includes(
        &mut self,
        owner: &ferroui_base::Ref<ferroui_base::controls::ResourceDictionary>,
        configuration: ferroui_markup_xaml::RuntimeXamlLoaderConfiguration,
    ) {
        self.includes.resources(owner, configuration);
    }
    /// Track direct style includes with the same ownership and dependency rules as
    /// `track_resource_includes`. Arbitrary inline styles need explicit adapters.
    pub fn track_style_includes(
        &mut self,
        owner: &ferroui_base::Ref<ferroui_base::styling::Styles>,
        configuration: ferroui_markup_xaml::RuntimeXamlLoaderConfiguration,
    ) {
        self.includes.styles(owner, configuration);
    }
    pub fn submit(&mut self, uri: String, text: String) -> u64 {
        self.revision += 1;
        let uri = document_key(&uri);
        self.read_errors.remove(&uri);
        self.pending.insert(uri, text);
        self.revision
    }
    /// Reapply an explicitly registered view after its Rust builder changes.
    /// Keep a pending editor draft and any read errors: a builder request must
    /// not silently replace newer text with the accepted source or hide a failure.
    pub fn reapply_document(&mut self, uri: &str) -> Result<u64, ReloadError> {
        let uri = document_key(uri);
        let source = self
            .pending
            .get(&uri)
            .or_else(|| self.accepted.get(&uri))
            .cloned()
            .ok_or_else(|| {
                ReloadError::RestartRequired(format!("Unregistered builder document: {uri}"))
            })?;
        self.revision += 1;
        self.pending.insert(uri, source);
        Ok(self.revision)
    }
    /// Submit editor/supervisor text as one revision, without rebuilding targets
    /// for unchanged accepted documents. Returning to accepted text discards that
    /// document's failed draft; drafts and read errors for other documents remain.
    /// Resubmitting a pending draft explicitly retries its failed transaction.
    /// Use `submit` when a view must be reapplied even with identical markup.
    pub fn submit_texts(&mut self, documents: impl IntoIterator<Item = (String, String)>) -> u64 {
        let mut changed = false;
        for (uri, text) in documents {
            let uri = document_key(&uri);
            changed |= self.read_errors.remove(&uri).is_some();
            if self.accepted.get(&uri) == Some(&text) {
                changed |= self.pending.remove(&uri).is_some();
            } else {
                self.pending.insert(uri, text);
                changed = true;
            }
        }
        if changed {
            self.revision += 1;
        }
        self.revision
    }
    /// Submit a complete watcher snapshot as one revision. Read errors block the
    /// transaction, including older pending edits, until that document recovers.
    /// Editors can recover an unreadable file by submitting its unsaved text.
    pub fn submit_files(&mut self, batch: FileBatch) -> u64 {
        self.revision += 1;
        self.watch_revision = batch.revision;
        self.watch_errors = batch.diagnostics;
        for file in batch.files {
            let uri = document_key(&file.uri);
            match file.contents {
                Ok(text) => {
                    self.read_errors.remove(&uri);
                    if self.accepted.get(&uri) == Some(&text) {
                        self.pending.remove(&uri);
                    } else {
                        self.pending.insert(uri, text);
                    }
                }
                Err(error) => {
                    self.read_errors.insert(uri, error);
                }
            }
        }
        self.revision
    }
    pub fn sources(&self) -> Rc<Sources> {
        self.accepted.clone()
    }
    pub fn applied_revision(&self) -> u64 {
        self.applied_revision
    }
    pub fn has_pending_changes(&self) -> bool {
        !self.pending.is_empty()
            || !self.read_errors.is_empty()
            || !self.watch_errors.is_empty()
            || self
                .watch_revision
                .as_ref()
                .is_some_and(|revision| !revision.is_current())
    }
    pub fn apply_pending(&mut self) -> Option<ReloadOutcome> {
        let sources = ferroui_reload_protocol::enabled().then(|| self.pending.clone());
        let outcome = self.apply_pending_with(|| Ok(()))?;
        if let Some(sources) = sources {
            editor::report(&self.source_files, &sources, &outcome);
        }
        Some(outcome)
    }
    /// Coordinate an external update with the markup transaction. The callback
    /// runs once, after every target commits but before accepted sources publish
    /// and old graphs/subscriptions are released. A callback error rolls back all
    /// target commits. Preparation/commit failure never invokes the callback.
    ///
    /// The callback must leave its own state unchanged on error or panic. After
    /// success, adapter `finish` is infallible cleanup: it must not panic. This
    /// cannot roll back arbitrary external effects or an already installed patch.
    /// A supervisor can install a validated synchronous function patch here and
    /// publish both revisions only after installation succeeds. Observers invoked
    /// synchronously by adapter commit still see the provisional graph; adapters
    /// must honor their existing reversible-side-effect contract.
    pub fn apply_pending_with(
        &mut self,
        finalize: impl FnOnce() -> Result<(), ReloadError>,
    ) -> Option<ReloadOutcome> {
        if self.pending.is_empty() && self.read_errors.is_empty() && self.watch_errors.is_empty() {
            return None;
        }
        let start = Instant::now();
        let discovered = catch_reload(|| self.includes.refresh(&self.accepted));
        if self.attempted_revision == self.revision
            && discovered.as_ref().is_ok_and(|(_, changed)| *changed)
        {
            // A newly attached include can validate a previously rejected draft
            // without requiring another filesystem save.
            self.revision += 1;
        }
        if self.attempted_revision == self.revision {
            return None;
        }
        self.attempted_revision = self.revision;
        // Keep failed drafts: a later fix must retry the entire coherent batch, including
        // edits to other documents whose watcher has already observed their saved contents.
        let pending = self.pending.clone();
        let documents: Vec<_> = pending
            .keys()
            .chain(self.read_errors.keys())
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let mut outcome = ReloadOutcome {
            revision: self.revision,
            documents,
            status: ReloadStatus::Applied,
            diagnostic: None,
            preparation: Duration::ZERO,
            application: Duration::ZERO,
            patched_in_place: false,
        };
        if self
            .watch_revision
            .as_ref()
            .is_some_and(|revision| !revision.is_current())
        {
            outcome.status = ReloadStatus::Superseded;
            outcome.diagnostic =
                Some("A newer source read superseded this document revision".into());
            return Some(outcome);
        }
        if !self.read_errors.is_empty() || !self.watch_errors.is_empty() {
            outcome.fail(ReloadError::Failed(
                self.read_errors
                    .iter()
                    .map(|(uri, error)| format!("{uri}: {error}"))
                    .chain(self.watch_errors.iter().cloned())
                    .collect::<Vec<_>>()
                    .join("; "),
            ));
            return Some(outcome);
        }
        let completion = with_sources(self.accepted.clone(), || {
            for target in self.targets.iter().filter_map(Weak::upgrade) {
                catch_reload(|| {
                    target.complete_pending_state();
                    Ok(())
                })?;
            }
            Ok::<_, ReloadError>(())
        });
        if let Err(error) = completion {
            outcome.fail(error);
            outcome.preparation = start.elapsed();
            return Some(outcome);
        }
        let mut candidate = (*self.accepted).clone();
        let mut candidate_contracts = BTreeMap::new();
        for (uri, text) in &pending {
            if is_wgsl_document(uri) {
                if !self.accepted.contains_key(uri) {
                    outcome.fail(ReloadError::RestartRequired(format!(
                        "Unregistered document: {uri}"
                    )));
                    outcome.preparation = start.elapsed();
                    return Some(outcome);
                }
                candidate.insert(uri.clone(), text.clone());
                continue;
            }
            if let (Some(contracts), Some(before)) = (&self.build_contracts, self.accepted.get(uri)) {
                let check = contracts.fingerprint(before).and_then(|baseline| {
                    if baseline == contracts.fingerprint(text)? {
                        Ok(())
                    } else {
                        Err(ReloadError::RestartRequired(format!(
                            "Built handler or unresolved type contract changed: {uri}"
                        )))
                    }
                });
                if let Err(error) = check {
                    outcome.fail(error);
                    outcome.preparation = start.elapsed();
                    return Some(outcome);
                }
            }
            let check = DocumentContract::parse_with_build(text, self.build_contracts.as_deref())
                .and_then(|contract| match self.contracts.get(uri) {
                    Some(baseline)
                        if baseline == &contract
                            || (self.runtime_contracts
                                && self.build_contracts.is_none()
                                && self.overrides.is_empty()) =>
                    {
                        Ok(contract)
                    }
                    Some(_) => Err(ReloadError::RestartRequired(format!(
                        "XAML contract changed: {uri}"
                    ))),
                    None => Err(ReloadError::RestartRequired(format!(
                        "Unregistered document: {uri}"
                    ))),
                });
            let contract = match check {
                Ok(contract) => contract,
                Err(error) => {
                    outcome.fail(error);
                    outcome.preparation = start.elapsed();
                    return Some(outcome);
                }
            };
            candidate_contracts.insert(uri.clone(), contract);
            candidate.insert(uri.clone(), text.clone());
        }
        let candidate = Rc::new(candidate);
        self.targets.retain(|target| target.strong_count() != 0);
        let affected: BTreeSet<_> = pending.keys().cloned().collect();
        let changed_resource_keys = self
            .in_place_patching
            .then(|| {
                let mut all_keys = BTreeSet::new();
                for (uri, new_text) in &pending {
                    let old_text = self.accepted.get(uri)?;
                    let keys = theme_patch::diff_literal_resource_keys(old_text, new_text)?;
                    all_keys.extend(keys);
                }
                if !theme_patch::expand_transitive_resource_keys(&mut all_keys, &self.accepted)
                    || !theme_patch::expand_transitive_resource_keys(&mut all_keys, &candidate)
                {
                    return None;
                }
                Some(all_keys)
            })
            .flatten();
        let in_place_guard = InPlaceSessionScope::enter(
            self.in_place_patching,
            self.accepted.clone(),
            candidate.clone(),
            affected.clone(),
        );
        let prepared = with_sources(candidate.clone(), || {
            let (include_targets, _) = discovered?;
            let ambient_documents: Vec<_> = include_targets
                .iter()
                .flat_map(|target| target.documents())
                .collect();
            let validation = ferroui_markup_xaml::reload_validation::ValidationScope::new();
            let previews = ferroui_base::controls::resource_preview::ResourcePreviewScope::new();
            let mut prepared = Vec::new();
            let mut resources = Vec::new();
            let mut consumers = Vec::new();
            let mut covered = BTreeSet::new();
            for target in self.targets.iter().filter_map(Weak::upgrade).chain(include_targets) {
                let own_documents = target.documents();
                let mut documents = own_documents.clone();
                documents.extend(ambient_documents.iter().cloned());
                let dependencies = dependencies_of(documents, &candidate);
                if !dependencies.is_disjoint(&affected) {
                    if let Some(resource) =
                        catch_reload(|| target.clone().resource_preparation(candidate.clone()))?
                    {
                        note_resource_or_style_affected();
                        resource.register(&previews)?;
                        resources.push(resource);
                        covered.extend(dependencies);
                    } else {
                        // When in-place patching is active and only literal ResourceDictionary keys
                        // changed, skip rebuilding consumer views that do not reference any changed
                        // (or transitively affected) key through StaticResource (DynamicResource
                        // consumers update live).
                        let skip_consumer = changed_resource_keys.as_ref().is_some_and(|keys| {
                            let own_deps = dependencies_of(own_documents.clone(), &candidate);
                            let non_resource_docs: Vec<&String> = own_deps
                                .iter()
                                .filter(|doc_uri| !affected.contains(*doc_uri))
                                .collect();
                            if non_resource_docs.is_empty() {
                                return false;
                            }
                            !non_resource_docs.iter().any(|doc_uri| {
                                candidate.get(*doc_uri).is_none_or(|src| {
                                    theme_patch::document_references_any_static_resource(src, keys)
                                })
                            })
                        });
                        if !skip_consumer {
                            consumers.push(target);
                            covered.extend(dependencies);
                        }
                    }
                }
            }
            if !affected.is_subset(&covered) {
                return Err(ReloadError::RestartRequired(
                    "Changed document has no live validation adapter".into(),
                ));
            }
            // All factories are visible before any dictionary or view is built.
            for resource in resources {
                prepared.push(resource.take_change()?);
            }
            for target in consumers {
                prepared.push(catch_reload(|| target.prepare(candidate.clone()))?);
            }
            catch_reload(|| {
                validation
                    .validate()
                    .map_err(|error| ReloadError::Failed(error.to_string()))
            })?;
            Ok::<_, ReloadError>(prepared)
        });
        outcome.preparation = start.elapsed();
        let mut prepared = match prepared {
            Ok(prepared) => prepared,
            Err(error) => {
                outcome.fail(error);
                return Some(outcome);
            }
        };
        if self
            .watch_revision
            .as_ref()
            .is_some_and(|revision| !revision.is_current())
        {
            outcome.status = ReloadStatus::Superseded;
            outcome.diagnostic = Some("Sources changed while preparing the candidate view".into());
            return Some(outcome);
        }
        let start = Instant::now();
        let result = with_sources(candidate.clone(), || {
            for index in 0..prepared.len() {
                in_place_guard.begin_target_commit();
                if let Err(error) = catch_reload(|| prepared[index].commit()) {
                    for previous in prepared[..=index].iter_mut().rev() {
                        previous.rollback();
                    }
                    return Err(error);
                }
                in_place_guard.finish_target_commit();
            }
            if let Err(error) = catch_reload(finalize) {
                for change in prepared.iter_mut().rev() {
                    change.rollback();
                }
                return Err(error);
            }
            Ok(())
        });
        outcome.application = start.elapsed();
        match result {
            Err(error) => outcome.fail(error),
            Ok(()) => {
                outcome.patched_in_place = in_place_guard.all_committed_in_place(prepared.len());
                self.pending.clear();
                self.contracts.extend(candidate_contracts);
                self.accepted = candidate;
                *self.published.borrow_mut() = self.accepted.clone();
                self.applied_revision = self.revision;
                for change in &mut prepared {
                    change.finish();
                }
            }
        }
        drop(in_place_guard);
        Some(outcome)
    }
}
impl ReloadOutcome {
    fn fail(&mut self, error: ReloadError) {
        let (status, diagnostic) = match error {
            ReloadError::Failed(message) => (ReloadStatus::Failed, message),
            ReloadError::RestartRequired(message) => (ReloadStatus::RestartRequired, message),
        };
        self.status = status;
        self.diagnostic = Some(diagnostic);
    }
}
#[cfg(test)]
mod tests;
#[cfg(test)]
mod sub_ms_tests;

ferroui_base::ferro_thread_local! {
    /// The open scopes of [`catch_reload`] on the thread, innermost last: the depth of the
    /// error scope of the XAML runtime the step opened, and the first [`ReloadError`] raised in
    /// it ([`raise_reload_error`]).
    static RELOAD_SCOPES: std::cell::RefCell<Vec<(usize, Option<ReloadError>)>> =
        const { std::cell::RefCell::new(Vec::new()) };
    static IN_PLACE_SCOPES: std::cell::RefCell<Vec<InPlaceFrame>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

struct InPlaceFrame {
    enabled: bool,
    accepted: Rc<Sources>,
    candidate: Rc<Sources>,
    affected: BTreeSet<String>,
    resource_or_style_affected: bool,
    current_target_in_place: bool,
    in_place_commits: usize,
}

struct InPlaceSessionScope {
    depth: usize,
}

impl InPlaceSessionScope {
    fn enter(
        enabled: bool,
        accepted: Rc<Sources>,
        candidate: Rc<Sources>,
        affected: BTreeSet<String>,
    ) -> Self {
        let depth = IN_PLACE_SCOPES.with(|scopes| {
            let mut scopes = scopes.borrow_mut();
            scopes.push(InPlaceFrame {
                enabled,
                accepted,
                candidate,
                affected,
                resource_or_style_affected: false,
                current_target_in_place: false,
                in_place_commits: 0,
            });
            scopes.len()
        });
        Self { depth }
    }

    fn begin_target_commit(&self) {
        IN_PLACE_SCOPES.with(|scopes| {
            if let Some(frame) = scopes.borrow_mut().get_mut(self.depth - 1) {
                frame.current_target_in_place = false;
            }
        });
    }

    fn finish_target_commit(&self) {
        IN_PLACE_SCOPES.with(|scopes| {
            if let Some(frame) = scopes.borrow_mut().get_mut(self.depth - 1) {
                if frame.current_target_in_place {
                    frame.in_place_commits += 1;
                    frame.current_target_in_place = false;
                }
            }
        });
    }

    fn all_committed_in_place(&self, total_commits: usize) -> bool {
        total_commits > 0
            && IN_PLACE_SCOPES.with(|scopes| {
                scopes
                    .borrow()
                    .get(self.depth - 1)
                    .is_some_and(|frame| frame.in_place_commits == total_commits)
            })
    }
}

impl Drop for InPlaceSessionScope {
    fn drop(&mut self) {
        IN_PLACE_SCOPES.with(|scopes| {
            let mut scopes = scopes.borrow_mut();
            if scopes.len() == self.depth {
                scopes.pop();
            }
        });
    }
}

pub(crate) fn in_place_patching_enabled() -> bool {
    IN_PLACE_SCOPES.with(|scopes| {
        scopes
            .borrow()
            .last()
            .is_some_and(|frame| frame.enabled)
    })
}

fn note_resource_or_style_affected() {
    IN_PLACE_SCOPES.with(|scopes| {
        if let Some(frame) = scopes.borrow_mut().last_mut() {
            frame.resource_or_style_affected = true;
        }
    });
}

/// Returns `true` when in-place XML literal patching is enabled for `uri` and no
/// external resource/style or explicit/transitive dependency document was modified
/// in the same revision (which could require re-evaluating `StaticResource` lookups).
pub(crate) fn can_patch_document_in_place(
    uri: &str,
    dependencies: &[String],
    target_enabled: bool,
    before_source: &str,
    after_source: &str,
) -> bool {
    if before_source == after_source {
        return false;
    }
    IN_PLACE_SCOPES.with(|scopes| {
        let scopes = scopes.borrow();
        let Some(frame) = scopes.last() else {
            return target_enabled;
        };
        if !(target_enabled || frame.enabled) {
            return false;
        }
        if frame.resource_or_style_affected {
            return false;
        }
        if dependencies
            .iter()
            .any(|dep| dep != uri && frame.affected.contains(dep))
        {
            return false;
        }
        let mut roots = dependencies.to_vec();
        roots.push(uri.to_owned());
        let candidate_deps = dependencies_of(roots.clone(), &frame.candidate);
        if candidate_deps
            .iter()
            .any(|dep| dep != uri && frame.affected.contains(dep))
        {
            return false;
        }
        let accepted_deps = dependencies_of(roots, &frame.accepted);
        !accepted_deps
            .iter()
            .any(|dep| dep != uri && frame.affected.contains(dep))
    })
}

pub(crate) fn note_in_place_patch() {
    IN_PLACE_SCOPES.with(|scopes| {
        if let Some(frame) = scopes.borrow_mut().last_mut() {
            frame.current_target_in_place = true;
        }
    });
}

pub(crate) fn accepted_source(uri: &str) -> Option<String> {
    IN_PLACE_SCOPES.with(|scopes| {
        scopes
            .borrow()
            .last()
            .and_then(|frame| frame.accepted.get(uri).cloned())
    })
}

/// An open scope of [`catch_reload`]; closed when dropped, also when the action panics.
struct ReloadScope {
    depth: usize,
}

impl ReloadScope {
    /// Opens a scope whose step runs in the error scope of the XAML runtime that is opened
    /// next, at `xaml_depth` ([`xaml_error_scope::depth`]).
    fn open(xaml_depth: usize) -> Self {
        let depth = RELOAD_SCOPES.with(|scopes| {
            let mut scopes = scopes.borrow_mut();
            scopes.push((xaml_depth, None));
            scopes.len()
        });
        Self { depth }
    }

    /// The first error raised in the scope.
    fn close(self) -> Option<ReloadError> {
        let error = RELOAD_SCOPES.with(|scopes| {
            let mut scopes = scopes.borrow_mut();
            if scopes.len() == self.depth {
                scopes.pop().and_then(|(_, error)| error)
            } else {
                None
            }
        });
        std::mem::forget(self);
        error
    }
}

impl Drop for ReloadScope {
    fn drop(&mut self) {
        RELOAD_SCOPES.with(|scopes| {
            let mut scopes = scopes.borrow_mut();
            if scopes.len() == self.depth {
                scopes.pop();
            }
        });
    }
}

/// Raises `error` in the innermost scope of [`catch_reload`], which returns the first error
/// raised in it (#567): a resource lookup of a candidate that has no error channel (the
/// lookup returns a value) records why the reload cannot go on and returns its fallback, and
/// the reload fails with the error when the action ends. An error raised after the XAML
/// runtime reported one in the step is left out: that error ends the step, as its throw did
/// when it unwound. Outside a scope (nothing reaches that in correct operation) the error goes
/// to the dispatcher of the thread ([`Dispatcher::raise_unhandled_exception`]), without a panic.
///
/// [`Dispatcher::raise_unhandled_exception`]: ferroui_base::threading::Dispatcher::raise_unhandled_exception
pub(crate) fn raise_reload_error(error: ReloadError) {
    let unraised = RELOAD_SCOPES.with(|scopes| match scopes.borrow_mut().last_mut() {
        Some((xaml_depth, scope)) => {
            if scope.is_none() && !xaml_error_scope::has_error_at(*xaml_depth) {
                *scope = Some(error);
            }
            None
        }
        None => Some(error),
    });
    if let Some(error) = unraised {
        ferroui_base::threading::Dispatcher::current_dispatcher().raise_unhandled_exception(error);
    }
}

/// Runs a step of a reload: its error, else the first error raised in it
/// ([`raise_reload_error`]), else the first error the code of the application raised on the
/// dispatcher in it ([`Dispatcher::capture_unhandled_exceptions`]: a handler or callback that
/// returns its error, a markup delegate, an animation an animator rejects), else the first
/// error the XAML runtime reported in it, else the error of a panic of an adapter or of an
/// application callback (a bug, which only a build that unwinds survives).
///
/// [`Dispatcher::capture_unhandled_exceptions`]: ferroui_base::threading::Dispatcher::capture_unhandled_exceptions
///
/// The step runs in an error scope of the XAML runtime
/// ([`with_xaml_errors`](xaml_error_scope::with_xaml_errors), #567): a deferred resource,
/// include or template of the candidate that fails reports its error and the population stops at
/// the next node of the loader, without unwinding. The error is `ReloadError::Failed` with the
/// message the throw panicked with before.
fn catch_reload<T>(action: impl FnOnce() -> Result<T, ReloadError>) -> Result<T, ReloadError> {
    let scope = ReloadScope::open(xaml_error_scope::depth());
    let mut outcome = None;
    let dispatcher = ferroui_base::threading::Dispatcher::current_dispatcher();
    // Boundary (#567): adapters and application callbacks run here, and the contract of
    // `apply_pending_with` names their panics. Their errors reach the step as values (the
    // capture of the dispatcher); a panic is a bug, which ends the process with
    // `panic = "abort"`.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        dispatcher.capture_unhandled_exceptions(|| {
            xaml_error_scope::with_xaml_errors(|| {
                outcome = Some(action());
                Ok(())
            })
        })
    }));
    if let Some(error) = scope.close() {
        return Err(error);
    }
    match result {
        Ok(Err(message)) => Err(ReloadError::Failed(message)),
        Ok(Ok(Err(error))) => Err(ReloadError::Failed(error.to_string())),
        Ok(Ok(Ok(()))) => outcome.expect("the action of a step that returned ran"),
        Err(payload) => {
            if let Some(error) = payload.downcast_ref::<ReloadError>() {
                return Err(error.clone());
            }
            let message = payload
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| payload.downcast_ref::<&str>().map(|text| text.to_string()))
                .unwrap_or_else(|| "Reload callback panicked".into());
            Err(ReloadError::Failed(message))
        }
    }
}

impl Drop for HotReloadSession {
    fn drop(&mut self) {
        for (class, installed) in &self.overrides {
            ferroui_markup_xaml::FerroXamlLoader::remove_populate_override(class, installed);
        }
    }
}

/// The URL of the document `uri`, as the loaders read the URI of a document
/// (`UriRef::parse_absolute`, C5 of #423): the scheme and the authority in lower case.
pub(crate) fn document_url(uri: &str) -> Option<url::Url> {
    ferroui_base::utilities::UriRef::parse_absolute(uri).ok()
}

/// The key of a document in the maps of a session: the text of its URL, so that one
/// document reached by two spellings (`FERRES://App/Main.xaml`, `ferres://app/Main.xaml`)
/// is one entry and the key is the text the loaders resolve includes to. The fragment
/// stays part of the key: a document URI has none, and the maps never relied on the
/// fragment-insensitive equality of the port `Uri` (they are keyed by text). A text that
/// is not a URL is its own key.
fn document_key(uri: &str) -> String {
    document_url(uri).map(String::from).unwrap_or_else(|| uri.to_string())
}

/// The key of the document the include source `source` of the document at `base` names:
/// the text of the URL it resolves to (`UriRef::resolve`), as the loaders resolve it.
pub(crate) fn include_key(base: &url::Url, source: &str) -> Option<String> {
    let reference = ferroui_base::utilities::UriRef::parse(source).ok()?;
    reference.resolve(base).ok().map(String::from)
}

pub(crate) fn is_wgsl_document(uri: &str) -> bool {
    let path = document_url(uri)
        .map(|url| url.path().to_owned())
        .unwrap_or_else(|| uri.split(['?', '#']).next().unwrap_or(uri).to_owned());
    let file_name = path.rsplit('/').next().unwrap_or(&path);
    file_name
        .rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("wgsl"))
}

fn dependencies_of(roots: Vec<String>, sources: &Sources) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut pending = roots;
    while let Some(uri) = pending.pop() {
        let key = document_key(&uri);
        if !seen.insert(key.clone()) {
            continue;
        }
        if is_wgsl_document(&key) {
            continue;
        }
        let Some(source) = sources.get(&key) else {
            continue;
        };
        let (Ok(document), Some(base)) = (
            roxmltree::Document::parse(source),
            document_url(&key),
        ) else {
            continue;
        };
        for node in document.descendants().filter(|node| node.is_element()) {
            if !matches!(
                node.tag_name().name(),
                "StyleInclude" | "ResourceInclude" | "MergeResourceInclude"
            ) {
                continue;
            }
            if let Some(included) = node.attribute("Source").and_then(|source| include_key(&base, source)) {
                pending.push(included);
            }
        }
    }
    seen
}

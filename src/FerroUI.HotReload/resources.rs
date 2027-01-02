//! Ownership-aware replacement of a merged resource-dictionary contribution.
use crate::{PreparedReload, ReloadError, ReloadTarget};
use ferroui_base::{
    controls::{
        resource_provider_ptr_eq, IResourceProvider, ResourceDictionary,
        ResourceDictionaryChange, ResourceDictionaryOwnership,
    },
    Ref, WeakRef,
};
use ferroui_markup_xaml::{
    source_overlay::Sources, FromXamlObject, RuntimeXamlLoaderConfiguration,
    RuntimeXamlLoaderDocument,
};
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

type PreparedResourceEntry = (
    Rc<dyn ferroui_base::controls::IResourceNode>,
    Box<dyn PreparedReload>,
);

enum ResourceTargetKind {
    Merged {
        container: WeakRef<ResourceDictionary>,
        current: Rc<RefCell<Weak<dyn IResourceProvider>>>,
    },
    InPlace {
        dictionary: WeakRef<ResourceDictionary>,
        ownership: ResourceDictionaryOwnership,
    },
}

/// Replaces one explicitly owned merged dictionary (or patches a live dictionary
/// in place via [`Self::in_place`]), preserving its container, direct application
/// resources, and all other merged dictionaries. Register static-resource consumers
/// with this document as a dependency so the session prepares their replacements in
/// the same revision. Dynamic-resource and implicit `ControlTheme` consumers update
/// live through resource owner notifications.
pub struct ResourceReloadTarget {
    kind: ResourceTargetKind,
    uri: String,
    dependencies: Vec<String>,
    configuration: RuntimeXamlLoaderConfiguration,
}
impl ResourceReloadTarget {
    /// Declares resources/styles outside the document's inline includes, such as
    /// application resources consumed through StaticResource. Their revisions are
    /// prepared and committed in the same transaction as this target.
    pub fn with_dependencies(mut self, dependencies: impl IntoIterator<Item = String>) -> Self {
        self.dependencies = dependencies
            .into_iter()
            .map(|uri| crate::document_key(&uri))
            .collect();
        self
    }

    pub fn merged(
        container: &Ref<ResourceDictionary>,
        index: usize,
        uri: String,
        configuration: RuntimeXamlLoaderConfiguration,
    ) -> Result<Self, ReloadError> {
        let provider = container
            .merged_dictionaries()
            .to_vec()
            .get(index)
            .cloned()
            .ok_or_else(|| ReloadError::Failed("Invalid merged-resource index".into()))?;
        Ok(Self {
            kind: ResourceTargetKind::Merged {
                container: container.downgrade(),
                current: Rc::new(RefCell::new(Rc::downgrade(&provider))),
            },
            uri: crate::document_key(&uri),
            dependencies: Vec::new(),
            configuration,
        })
    }

    /// Patches an owned live `ResourceDictionary` in place (diffing keys, merged
    /// dictionaries, and `ThemeDictionaries` transactionally while preserving the
    /// live dictionary identity and untouched application keys).
    pub fn in_place(
        dictionary: &Ref<ResourceDictionary>,
        uri: String,
        configuration: RuntimeXamlLoaderConfiguration,
    ) -> Self {
        Self {
            kind: ResourceTargetKind::InPlace {
                dictionary: dictionary.downgrade(),
                ownership: ResourceDictionaryOwnership::capture(dictionary),
            },
            uri: crate::document_key(&uri),
            dependencies: Vec::new(),
            configuration,
        }
    }

    /// Discovers direct merged include contributions without loading their source.
    /// Keep the returned adapters alive and register their documents as dependencies
    /// of static consumers. Nested includes are covered by source dependency traversal.
    pub fn discover_merged(
        container: &Ref<ResourceDictionary>,
        configuration: RuntimeXamlLoaderConfiguration,
    ) -> Result<Vec<Self>, ReloadError> {
        container
            .merged_dictionaries()
            .to_vec()
            .iter()
            .enumerate()
            .filter_map(|(index, provider)| provider.development_source().map(|uri| (index, uri)))
            .map(|(index, uri)| Self::merged(container, index, uri, configuration.clone()))
            .collect()
    }

    pub fn is_alive(&self) -> bool {
        match &self.kind {
            ResourceTargetKind::Merged { container, .. } => container.upgrade().is_some(),
            ResourceTargetKind::InPlace { dictionary, .. } => dictionary.upgrade().is_some(),
        }
    }
    pub(crate) fn tracks(&self, provider: &Rc<dyn IResourceProvider>) -> bool {
        match &self.kind {
            ResourceTargetKind::Merged { current, .. } => current
                .borrow()
                .upgrade()
                .is_some_and(|current| resource_provider_ptr_eq(&current, provider)),
            ResourceTargetKind::InPlace { dictionary, .. } => dictionary.upgrade().is_some_and(|d| {
                provider
                    .as_object()
                    .and_then(|o| o.downcast_ref::<ResourceDictionary>())
                    .is_some_and(|other| std::ptr::eq(&*d, other))
            }),
        }
    }
    pub(crate) fn is_attached(&self) -> bool {
        match &self.kind {
            ResourceTargetKind::Merged { container, .. } => {
                container.upgrade().is_some_and(|container| {
                    container
                        .merged_dictionaries()
                        .to_vec()
                        .iter()
                        .any(|provider| self.tracks(provider))
                })
            }
            ResourceTargetKind::InPlace { dictionary, .. } => dictionary.upgrade().is_some(),
        }
    }
}

fn provider_has_implicit_theme(provider: &Rc<dyn IResourceProvider>) -> bool {
    if let Some(dict) = provider
        .as_object()
        .and_then(|obj| obj.downcast_ref::<ResourceDictionary>())
    {
        return dict.contains_implicit_theme();
    }
    if let Some(dict) = provider.resource_dictionary() {
        if let Some(rd) = dict
            .as_object()
            .and_then(|obj| obj.downcast_ref::<ResourceDictionary>())
        {
            return rd.contains_implicit_theme();
        }
    }
    false
}

/// Composed preview node for `ResourceTargetKind::InPlace` so StaticResource
/// consumers observe candidate entries + preserved application keys/themes/merged
/// dictionaries with exact post-commit precedence.
struct ComposedPreviewNode {
    candidate: Ref<ResourceDictionary>,
    ownership: ResourceDictionaryOwnership,
}

impl ferroui_base::controls::IResourceNode for ComposedPreviewNode {
    fn has_resources(&self) -> bool {
        true
    }

    fn try_get_resource(
        &self,
        key: &ferroui_base::controls::ResourceKey,
        theme: Option<&ferroui_base::styling::ThemeVariant>,
    ) -> Option<ferroui_base::controls::ResourceValue> {
        self.ownership
            .preview_resource(&self.candidate, key, theme)
            .unwrap_or_else(|error| {
                crate::raise_reload_error(ReloadError::RestartRequired(error));
                None
            })
    }
}

struct MergedChange {
    container: Ref<ResourceDictionary>,
    index: usize,
    old: Rc<dyn IResourceProvider>,
    new: Rc<dyn IResourceProvider>,
    current: Rc<RefCell<Weak<dyn IResourceProvider>>>,
    fast_built: bool,
    started: bool,
}
impl PreparedReload for MergedChange {
    fn commit(&mut self) -> Result<(), ReloadError> {
        let entries = self.container.merged_dictionaries().to_vec();
        if entries
            .get(self.index)
            .is_none_or(|entry| !resource_provider_ptr_eq(entry, &self.old))
        {
            return Err(ReloadError::RestartRequired(
                "Owned resource contribution changed after preparation".into(),
            ));
        }
        self.started = true;
        let implicit_theme =
            provider_has_implicit_theme(&self.old) || provider_has_implicit_theme(&self.new);
        // The collection transfers ownership through RemoveOwner/AddOwner and
        // the dictionaries raise hosted-resource notifications, including themes.
        self.container
            .merged_dictionaries()
            .set(self.index, self.new.clone());
        if implicit_theme {
            self.container.raise_implicit_theme_resources_changed();
        }
        if self.fast_built {
            crate::note_in_place_patch();
        }
        Ok(())
    }
    fn rollback(&mut self) {
        if self.started {
            let implicit_theme =
                provider_has_implicit_theme(&self.old) || provider_has_implicit_theme(&self.new);
            self.container
                .merged_dictionaries()
                .set(self.index, self.old.clone());
            if implicit_theme {
                self.container.raise_implicit_theme_resources_changed();
            }
        }
    }
    fn finish(&mut self) {
        *self.current.borrow_mut() = Rc::downgrade(&self.new);
    }
}

struct InPlaceResourceChange {
    change: ResourceDictionaryChange,
}
impl PreparedReload for InPlaceResourceChange {
    fn commit(&mut self) -> Result<(), ReloadError> {
        self.change.commit().map_err(ReloadError::RestartRequired)?;
        crate::note_in_place_patch();
        Ok(())
    }
    fn rollback(&mut self) {
        self.change.rollback();
    }
    fn finish(&mut self) {
        self.change.finish();
    }
}

impl ReloadTarget for ResourceReloadTarget {
    fn documents(&self) -> Vec<String> {
        let mut documents = self.dependencies.clone();
        documents.push(self.uri.clone());
        documents
    }
    fn prepare(&self, sources: Rc<Sources>) -> Result<Box<dyn PreparedReload>, ReloadError> {
        self.prepare_any(sources).map(|(_, change)| change)
    }
    fn resource_preparation(
        self: Rc<Self>,
        sources: Rc<Sources>,
    ) -> Result<Option<crate::ResourcePreparation>, ReloadError> {
        let original: Rc<dyn ferroui_base::controls::IResourceNode> = match &self.kind {
            ResourceTargetKind::Merged { current, .. } => {
                let old = current.borrow().upgrade().ok_or_else(|| {
                    ReloadError::RestartRequired(
                        "Owned resource/style contribution was removed".into(),
                    )
                })?;
                old
            }
            ResourceTargetKind::InPlace { dictionary, .. } => {
                let live = dictionary.upgrade().ok_or_else(|| {
                    ReloadError::RestartRequired("Owned resource dictionary was dropped".into())
                })?;
                let provider: Rc<dyn IResourceProvider> = live.into();
                provider
            }
        };
        Ok(Some(crate::ResourcePreparation::new(original, move || {
            self.prepare_any(sources.clone())
        })))
    }
}

impl ResourceReloadTarget {
    fn build_candidate(
        &self,
        sources: &Sources,
    ) -> Result<(Ref<ResourceDictionary>, bool), ReloadError> {
        let source = sources
            .get(&self.uri)
            .ok_or_else(|| ReloadError::Failed("Missing resource source".into()))?;
        let xml = roxmltree::Document::parse(source)
            .map_err(|error| ReloadError::Failed(error.to_string()))?;
        let root = xml.root_element();
        if root.tag_name().name() != "ResourceDictionary"
            || root.tag_name().namespace() != Some("https://github.com/ferroui")
            || crate::DocumentContract::parse(source)?.class.is_some()
        {
            return Err(ReloadError::RestartRequired(
                "Custom resource roots require an explicit adapter".into(),
            ));
        }
        if !self.configuration.create_source_info()
            && self.configuration.diagnostic_handler.is_none()
        {
            if let Some(fast) = crate::theme_patch::try_build_fast_resource_dictionary(source) {
                return Ok((fast, true));
            }
        }
        let uri = crate::document_url(&self.uri)
            .ok_or_else(|| ReloadError::Failed("Invalid resource URI".into()))?;
        let candidate = ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::load_document(
            RuntimeXamlLoaderDocument::with_base_uri(Some(uri), source),
            Some(self.configuration.clone()),
        )
        .map_err(|error| ReloadError::Failed(error.to_string()))?;
        let dict = Ref::<ResourceDictionary>::from_xaml_object(&candidate)
            .ok_or_else(|| ReloadError::Failed("Expected resource dictionary".into()))?;
        Ok((dict, false))
    }

    fn prepare_any(
        &self,
        sources: Rc<Sources>,
    ) -> Result<PreparedResourceEntry, ReloadError> {
        match &self.kind {
            ResourceTargetKind::Merged { container, current } => {
                let container = container
                    .upgrade()
                    .ok_or_else(|| ReloadError::Failed("Resource container closed".into()))?;
                let old = current.borrow().upgrade().ok_or_else(|| {
                    ReloadError::RestartRequired("Owned resource contribution was removed".into())
                })?;
                let entries = container.merged_dictionaries().to_vec();
                let mut matches = entries
                    .iter()
                    .enumerate()
                    .filter(|(_, entry)| resource_provider_ptr_eq(entry, &old));
                let index = matches.next().map(|(index, _)| index).ok_or_else(|| {
                    ReloadError::RestartRequired("Owned resource contribution was replaced".into())
                })?;
                if matches.next().is_some() {
                    return Err(ReloadError::RestartRequired(
                        "Ambiguous resource contribution ownership".into(),
                    ));
                }
                let (dictionary, fast_built) = self.build_candidate(&sources)?;
                let new: Rc<dyn IResourceProvider> = dictionary.into();
                let preview: Rc<dyn ferroui_base::controls::IResourceNode> = new.clone();
                Ok((
                    preview,
                    Box::new(MergedChange {
                        container,
                        index,
                        old,
                        new,
                        current: current.clone(),
                        fast_built,
                        started: false,
                    }),
                ))
            }
            ResourceTargetKind::InPlace {
                dictionary,
                ownership,
            } => {
                let live = dictionary
                    .upgrade()
                    .ok_or_else(|| ReloadError::Failed("Resource dictionary closed".into()))?;
                if !ownership.owns_container(&live) {
                    return Err(ReloadError::RestartRequired(
                        "Owned resource dictionary identity changed".into(),
                    ));
                }
                let (candidate, _fast_built) = self.build_candidate(&sources)?;
                let change = ownership
                    .prepare_with_preview(&candidate)
                    .map_err(ReloadError::RestartRequired)?;
                let preview_node: Rc<dyn ferroui_base::controls::IResourceNode> =
                    Rc::new(ComposedPreviewNode {
                        candidate,
                        ownership: ownership.clone(),
                    });
                Ok((preview_node, Box::new(InPlaceResourceChange { change })))
            }
        }
    }
}

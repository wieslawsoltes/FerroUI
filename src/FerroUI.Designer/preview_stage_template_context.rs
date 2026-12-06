//! Resolve the current files and fixture for one persisted template stage context.

use super::{
    IncludeCatalog, PreviewStageBoard, PreviewStageSource, PreviewStageSpec, PreviewStageTarget,
    PreviewStageTemplateConsumer, SourceStamp,
    template_consumer::{authored_slot, verify_local_slot},
};
use crate::definition_projection::{DefinitionScope, scope_for};
use crate::item_template_samples::{ItemTemplatePreview, assigned_fixture};
use crate::runtime_include_sources::IncludeLookup;
use ferroui_designer_core::{Document, design_fixtures::DesignFixtures};
use ferroui_designer_tools::{ItemTemplateValue, component_resource_location};
use std::{collections::BTreeMap, rc::Rc};

#[derive(Clone)]
pub(super) struct ConsumerStamp {
    source: Rc<SourceStamp>,
    uri: String,
    inputs: Rc<IncludeCatalog>,
}

impl ConsumerStamp {
    fn matches(&self, source: &PreviewStageSource, inputs: &IncludeCatalog) -> bool {
        self.uri == source.uri
            && self.source.matches_buffer(source)
            && self
                .inputs
                .preview_includes
                .authored_sources()
                .map(include_identity)
                .eq(inputs
                    .preview_includes
                    .authored_sources()
                    .map(include_identity))
    }

    pub(super) fn matches_buffers(
        &self,
        sources: &[PreviewStageSource],
        native: &BTreeMap<String, &PreviewStageSource>,
    ) -> bool {
        sources
            .iter()
            .find(|source| source.uri == self.uri)
            .is_some_and(|source| self.source.matches_buffer(source))
            && self
                .inputs
                .preview_includes
                .authored_sources()
                .all(|(address, include)| {
                    // Compiled URI aliases may point at an open physical buffer under another address.
                    let current = native
                        .get(address)
                        .copied()
                        .or_else(|| sources.iter().find(|source| source.uri == include.uri));
                    current.is_none_or(|source| {
                        !source.pending
                            && source.document.is_valid()
                            && source.document.source() == include.document.source()
                    })
                })
    }
}

fn include_identity<'a>(
    (address, source): (&'a str, &'a ferroui_designer_project::PreviewInclude),
) -> (&'a str, &'a str, &'a str) {
    (address, &source.uri, source.document.source())
}

impl PreviewStageBoard {
    pub(super) fn consumer_stamp(&self, spec: &PreviewStageSpec) -> Option<ConsumerStamp> {
        let uri = spec.configuration.target.external_template_consumer_uri()?;
        let source = self.sources.get(uri)?;
        Some(ConsumerStamp {
            source: Rc::new(SourceStamp::new(source, self.options_epoch)),
            uri: uri.to_owned(),
            inputs: self.includes.for_document(uri).clone(),
        })
    }

    pub(super) fn consumer_is_current(
        &self,
        spec: &PreviewStageSpec,
        stamp: Option<&ConsumerStamp>,
    ) -> bool {
        let current = spec
            .configuration
            .target
            .external_template_consumer_uri()
            .and_then(|uri| self.sources.get(uri));
        match (current, stamp) {
            (Some(source), Some(stamp)) => {
                stamp.matches(source, self.includes.for_document(&source.uri))
            }
            (None, None) => true,
            _ => false,
        }
    }

    pub(crate) fn stage_definition_scope(
        &self,
        spec: &PreviewStageSpec,
        document: &Document,
    ) -> Result<Option<DefinitionScope>, String> {
        let config = &spec.configuration;
        let PreviewStageTarget::Definition {
            anchor,
            options,
            consumer,
        } = &config.target
        else {
            return Ok(None);
        };
        let mut scope = scope_for(
            document,
            anchor.resolve(document)?,
            options.clone(),
            Vec::new(),
        )?;
        match consumer {
            Some(PreviewStageTemplateConsumer::Assigned { owner, property }) => {
                let owner = owner.resolve(document)?;
                verify_local_slot(document, owner, scope.node, *property)?;
                ensure_fixture(document, spec)?;
                scope.item_template = Some(ItemTemplatePreview::Assigned {
                    owner,
                    property: *property,
                });
            }
            Some(PreviewStageTemplateConsumer::Included {
                source_uri,
                owner,
                property,
                key,
            }) => {
                let source = self.template_consumer_source(source_uri)?;
                let target = owner.resolve(&source.document)?;
                let key = key
                    .as_deref()
                    .ok_or("This stage has no authored template resource key")?;
                let graph = &self.includes.for_document(source_uri).preview_includes;
                let slot = authored_slot(&source.document, target, *property)?;
                let includes = IncludeLookup(graph);
                let location = component_resource_location(
                    &source.document,
                    source_uri,
                    target,
                    key,
                    None,
                    &includes,
                )
                .map_err(|error| error.to_string())?;
                let assigned = matches!(slot.value, ItemTemplateValue::Resource { key: actual, .. } if actual == key);
                let matching_definition = location.is_some_and(|location| {
                    graph
                        .authored_source(location.address)
                        .is_some_and(|found| {
                            found.uri == config.source_uri
                                && found.document.source() == document.source()
                                && anchor.resolve(&found.document).ok() == Some(location.node)
                        })
                });
                if !assigned || !matching_definition {
                    return Err("The consumer no longer resolves this template resource. Reopen its assignment.".into());
                }
                ensure_fixture(&source.document, spec)?;
                let sample = if config.design_time_data && !options.sample_content_override {
                    assigned_fixture(
                        &source.document,
                        target,
                        *property,
                        spec.design_fixture.as_deref(),
                    )?
                } else {
                    None
                };
                scope.item_template = Some(ItemTemplatePreview::Included {
                    key: Some(key.to_owned()),
                    property: *property,
                    sample,
                    consumer: source_uri.clone(),
                    consumer_owner: Some(owner.clone()),
                    consumer_fixture: spec.design_fixture.clone(),
                });
            }
            None => {}
        }
        Ok(Some(scope))
    }

    pub(super) fn template_consumer_source(
        &self,
        uri: &str,
    ) -> Result<&PreviewStageSource, String> {
        let source = self
            .sources
            .get(uri)
            .ok_or("Open the template consumer document to render this stage")?;
        if source.pending || !source.document.is_valid() {
            return Err(
                "Apply or repair the template consumer draft before refreshing the stage".into(),
            );
        }
        Ok(source)
    }
}

fn ensure_fixture(document: &Document, spec: &PreviewStageSpec) -> Result<(), String> {
    if let Some(name) = spec
        .design_fixture
        .as_deref()
        .filter(|_| spec.configuration.design_time_data)
    {
        if !DesignFixtures::from_document(document)?
            .is_some_and(|fixtures| fixtures.get(name).is_some())
        {
            return Err(format!(
                "The template consumer's design fixture '{name}' is unavailable"
            ));
        }
    }
    Ok(())
}

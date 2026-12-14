//! Durable source identities and contextual stage capture.

use super::{
    MAX_STAGE_NAME_BYTES, PreviewEnvironment, PreviewSourceAnchor, PreviewStageConfiguration,
    PreviewStageMode, PreviewStageSpec, PreviewStageState, PreviewStageTarget, bounded,
    native_source_uri, validate_uri,
};
use crate::component_session::property_schema;
use crate::item_template_authoring::authored_member;
use crate::item_template_samples::ItemTemplatePreview;
use crate::{DesignerSession, PreviewStatus};
use ferroui_designer_core::{Document, NodeId};
use ferroui_designer_tools::{ItemTemplateMember, ItemTemplateSlot};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The authored template property whose current application data supplies a stage.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PreviewStageTemplateConsumer {
    Assigned {
        owner: PreviewSourceAnchor,
        property: ItemTemplateMember,
    },
    Included {
        source_uri: String,
        owner: PreviewSourceAnchor,
        property: ItemTemplateMember,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        key: Option<String>,
    },
}

impl PreviewStageTemplateConsumer {
    pub(super) fn validate(&self, definition_uri: &str) -> Result<(), String> {
        match self {
            Self::Assigned { owner, .. } => owner.validate(),
            Self::Included {
                source_uri,
                owner,
                key,
                ..
            } => {
                validate_uri(source_uri)?;
                if native_source_uri(source_uri)? == native_source_uri(definition_uri)? {
                    return Err(
                        "Use an assigned consumer for a template in the same document".into(),
                    );
                }
                owner.validate()?;
                let key = key
                    .as_deref()
                    .ok_or("An included stage requires an authored template resource key")?;
                bounded(key, 512, "Included template key", false)
            }
        }
    }

    pub(super) fn text_size(&self) -> usize {
        match self {
            Self::Assigned { owner, .. } => owner.text_size() + 64,
            Self::Included {
                source_uri,
                owner,
                key,
                ..
            } => source_uri.len() + owner.text_size() + key.as_ref().map_or(0, String::len) + 64,
        }
    }
}

impl PreviewStageTarget {
    pub fn external_template_consumer_uri(&self) -> Option<&str> {
        match self {
            Self::Definition {
                consumer: Some(PreviewStageTemplateConsumer::Included { source_uri, .. }),
                ..
            } => Some(source_uri),
            _ => None,
        }
    }

    pub(super) fn retarget_template_consumer(&mut self, moves: &BTreeMap<String, String>) -> bool {
        let Self::Definition {
            consumer: Some(PreviewStageTemplateConsumer::Included { source_uri, .. }),
            ..
        } = self
        else {
            return false;
        };
        let Some(next) = moves.get(source_uri) else {
            return false;
        };
        source_uri.clone_from(next);
        true
    }
}

impl DesignerSession {
    /// Capture the current, accepted definition and the source of its template sample.
    pub fn capture_preview_definition_stage(
        &self,
        environment: PreviewEnvironment,
        mode: PreviewStageMode,
    ) -> Result<PreviewStageSpec, String> {
        let scope = self
            .definition_scope()
            .ok_or("Open an authored definition first")?;
        let document = self.document();
        if !self.authored_is_valid()
            || !matches!(self.preview_status(), PreviewStatus::Ready { revision } if *revision == document.revision())
        {
            return Err("Refresh the definition preview before creating a stage".into());
        }
        let anchor = PreviewSourceAnchor::capture(document, scope.node)?;
        let mut fixture = self.design_fixture().map(str::to_owned);
        let consumer = match &scope.item_template {
            Some(ItemTemplatePreview::Assigned { owner, property }) => {
                verify_local_slot(document, *owner, scope.node, *property)?;
                Some(PreviewStageTemplateConsumer::Assigned {
                    owner: PreviewSourceAnchor::capture(document, *owner)?,
                    property: *property,
                })
            }
            Some(ItemTemplatePreview::Included {
                key,
                property,
                consumer,
                consumer_owner,
                consumer_fixture,
                ..
            }) => {
                fixture = consumer_fixture.clone();
                Some(PreviewStageTemplateConsumer::Included {
                    source_uri: consumer.clone(),
                    owner: consumer_owner.clone().ok_or(
                        "The template consumer has no durable source identity. Reopen its authored template assignment.",
                    )?,
                    property: *property,
                    key: key.clone(),
                })
            }
            None => None,
        };
        let mut end = scope.title.len().min(MAX_STAGE_NAME_BYTES);
        while !scope.title.is_char_boundary(end) {
            end -= 1;
        }
        let mut configuration = PreviewStageConfiguration::new(
            scope.title[..end].trim(),
            self.document_uri(),
            environment,
        );
        configuration.mode = mode;
        configuration.design_time_data = self.design_time_enabled();
        configuration.target = PreviewStageTarget::Definition {
            anchor,
            options: scope.options.clone(),
            consumer,
        };
        configuration.states = self
            .active_preview_states()
            .into_iter()
            .filter(|(owner, _, _)| {
                document
                    .ast()
                    .subtree(scope.node)
                    .any(|node| node.id == *owner)
            })
            .map(|(owner, group, state)| {
                Ok(PreviewStageState {
                    owner: PreviewSourceAnchor::capture(document, owner)?,
                    group,
                    state,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let spec = PreviewStageSpec {
            configuration,
            design_fixture: fixture,
        };
        spec.validate()?;
        Ok(spec)
    }
}

pub(super) fn authored_slot(
    document: &Document,
    owner: NodeId,
    property: ItemTemplateMember,
) -> Result<ItemTemplateSlot, String> {
    let node = document
        .ast()
        .node(owner)
        .ok_or("The template consumer was removed")?;
    let declaration = authored_member(property_schema(), document, node, property)?;
    ItemTemplateSlot::read(document, owner, property, declaration, None)
        .map_err(|error| error.to_string())
}

pub(super) fn verify_local_slot(
    document: &Document,
    owner: NodeId,
    definition: NodeId,
    property: ItemTemplateMember,
) -> Result<(), String> {
    if authored_slot(document, owner, property)?.value.definition() == Some(definition) {
        Ok(())
    } else {
        Err("The consumer's authored template assignment changed or is inherited. Reopen the assignment.".into())
    }
}

#[cfg(test)]
#[path = "preview_stage_template_consumer_tests.rs"]
mod tests;

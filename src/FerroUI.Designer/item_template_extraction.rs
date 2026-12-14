//! Plan and apply shared XAML template extraction against an accepted preview.
use crate::{component_session::property_schema, DesignerSession};
use ferroui_designer_core::{Document, NodeId, NodeKind, TextPatch};
use ferroui_designer_language::LineIndex;
use ferroui_designer_tools::{
    IncludedResourceDocument, ItemTemplateMember, ItemTemplateSlot, ItemTemplateValue,
    ResourceCopySources,
};
use serde::Serialize;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

const LABEL: &str = "Extract template to resources";

#[derive(Clone, Serialize)]
pub(crate) struct TemplateResourceOwner {
    pub(crate) node: NodeId,
    pub(crate) label: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TemplateExtractionPlan {
    pub(crate) before: String,
    pub(crate) after: String,
    pub(crate) model: String,
    pub(crate) key: String,
    pub(crate) resource_owner: NodeId,
    pub(crate) owner_label: String,
    #[serde(skip)]
    pub(crate) basis: Document,
    #[serde(skip)]
    pub(crate) patches: Vec<TextPatch>,
}

impl DesignerSession {
    pub(crate) fn inline_template_extraction_owners(
        &self,
        slot: &ItemTemplateSlot,
    ) -> Vec<TemplateResourceOwner> {
        if self.uses_rust_source()
            || self.ensure_writable().is_err()
            || slot.reason.is_some()
            || !matches!(slot.value, ItemTemplateValue::Inline { .. })
            || self.accepted_preview_includes().is_none()
        {
            return Vec::new();
        }
        let document = self.document();
        let ast = document.ast();
        let root = self
            .definition_scope()
            .map_or_else(|| ast.root(), |scope| scope.node);
        let outside_scope = ast.node(root).and_then(|node| node.parent);
        let schema = property_schema();
        let ancestors =
            || std::iter::successors(ast.node(slot.owner), |node| ast.node(node.parent?));
        if !ancestors().any(|node| node.id == root) {
            return Vec::new();
        }
        let index = LineIndex::new(document.source());
        ancestors()
            .take_while(|node| Some(node.id) != outside_scope)
            .filter(|node| {
                node.kind == NodeKind::Element
                    && schema
                        .property(&node.name, node.namespace_uri.as_deref(), "Resources")
                        .is_some_and(|property| {
                            property.type_name == "Rc<dyn IResourceDictionary>"
                                && !property.event
                                && !property.attached
                        })
                    && self.ensure_layer_manipulable(node.id).is_ok()
            })
            .map(|node| TemplateResourceOwner {
                node: node.id,
                label: match (node.xaml_name(), index.position(node.name_span.start)) {
                    (Some(name), _) => name.into(),
                    (None, Ok(position)) => {
                        format!("{} · line {}", node.local_name(), position.line + 1)
                    }
                    (None, Err(_)) => node.local_name().into(),
                },
            })
            .collect()
    }

    pub(crate) fn plan_inline_template_extraction(
        &self,
        slot: &ItemTemplateSlot,
        resource_owner: NodeId,
        key: &str,
    ) -> Result<TemplateExtractionPlan, String> {
        let owner = self
            .inline_template_extraction_owners(slot)
            .into_iter()
            .find(|owner| owner.node == resource_owner)
            .ok_or("Choose a resource scope on the template owner or an editable ancestor")?;
        let includes = self
            .accepted_preview_includes()
            .ok_or("Refresh Design before extracting a template")?;
        let document = self.document();
        if slot.property == ItemTemplateMember::Template {
            let definition = slot
                .value
                .definition()
                .and_then(|node| document.ast().node(node));
            if !definition
                .is_some_and(|node| self.control_template_matches(slot.owner, document, node))
            {
                return Err(
                    "The inline control template TargetType needs to match its owner".into(),
                );
            }
        }
        let documents = includes
            .authored_sources()
            .map(|(address, include)| IncludedResourceDocument {
                address,
                uri: &include.uri,
                document: &include.document,
            })
            .collect::<Vec<_>>();
        let sources = ResourceCopySources {
            address: self.document_uri(),
            graph: &self.preview.resource_sources,
            includes: &documents,
        };
        let patches = slot
            .plan_resource_extraction(document, &sources, resource_owner, key)
            .map_err(|error| error.to_string())?;
        let mut candidate = document.snapshot_without_history();
        candidate
            .apply_text_patches(document.revision(), LABEL, patches.clone())
            .map_err(|error| error.to_string())?;
        let before = document.source();
        let after = candidate.source();
        let mut hash = DefaultHasher::new();
        self.instance_id.hash(&mut hash);
        self.document_uri().hash(&mut hash);
        document.revision().hash(&mut hash);
        Arc::as_ptr(&document.ast_snapshot()).hash(&mut hash);
        self.definition_scope_epoch().hash(&mut hash);
        self.layer_view_epoch().hash(&mut hash);
        self.preview_host_options_epoch().hash(&mut hash);
        slot.owner.hash(&mut hash);
        slot.property.name().hash(&mut hash);
        resource_owner.hash(&mut hash);
        key.hash(&mut hash);
        after.hash(&mut hash);
        for include in &documents {
            include.address.hash(&mut hash);
            include.document.source().hash(&mut hash);
        }
        Ok(TemplateExtractionPlan {
            before: before.into(),
            after: after.into(),
            model: format!("{:016x}", hash.finish()),
            key: key.into(),
            resource_owner,
            owner_label: owner.label,
            basis: candidate,
            patches,
        })
    }

    pub(crate) fn reviewed_inline_template_extraction(
        &self,
        slot: &ItemTemplateSlot,
        resource_owner: NodeId,
        key: &str,
        expected_model: &str,
    ) -> Result<TemplateExtractionPlan, String> {
        self.ensure_writable().map_err(|error| error.to_string())?;
        let current = self.item_template_slot(slot.owner, slot.property)?;
        let plan = self.plan_inline_template_extraction(&current, resource_owner, key)?;
        if plan.model != expected_model {
            return Err(
                "The template or its resources changed. Review the current extraction.".into(),
            );
        }
        Ok(plan)
    }

    pub(crate) fn apply_reviewed_inline_template_extraction(
        &mut self,
        slot: &ItemTemplateSlot,
        resource_owner: NodeId,
        key: &str,
        expected_model: &str,
    ) -> Result<(), String> {
        let plan =
            self.reviewed_inline_template_extraction(slot, resource_owner, key, expected_model)?;
        self.commit_xaml_patches(LABEL.into(), plan.patches)
            .map_err(|error| error.to_string())?;
        self.changed(true);
        Ok(())
    }
}

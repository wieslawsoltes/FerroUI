//! Move an inline template to a reusable resource without changing its consumer.
use super::super::{resource_copy::match_insertion_line_endings, resource_move};
use super::*;
use ferroui_designer_core::TextPatch;

#[path = "item_template_extract/checks.rs"]
mod checks;
#[cfg(test)]
#[path = "item_template_extract/tests.rs"]
mod tests;

impl ItemTemplateSlot {
    /// Extract this exact inline template to an ancestor's authored Resources.
    /// The caller checks that the destination exposes a writable Resources member
    /// and authorizes edits to both the consumer and the destination.
    pub fn plan_resource_extraction(
        &self,
        document: &Document,
        sources: &ResourceCopySources<'_>,
        resource_owner: NodeId,
        key: &str,
    ) -> Result<Vec<Edit>> {
        self.ensure_editable()?;
        let current = Self::read(
            document,
            self.owner,
            self.property,
            self.declaration.clone(),
            None,
        )?;
        require(current == *self, "The template declaration changed")?;
        let (ItemTemplateDeclaration::Element(wrapper), ItemTemplateValue::Inline { definition }) =
            (&self.declaration, &self.value)
        else {
            return Err(ToolError("Select an authored inline template".into()));
        };
        let template = element(document, *definition)?;
        let wrapper = element(document, *wrapper)?;
        checks::template(document, template, self.property)?;
        let scope = checks::destination(document, template, resource_owner)?;
        checks::fresh_key(document, sources, self.owner, key)?;
        let fragment =
            resource_move::resource_move_fragment(document, template.id, document, scope)?;

        let mut insertion = plan_component_action(
            document,
            &ComponentAction::CreateResource {
                owner: resource_owner,
                key: key.into(),
                source: fragment.source().into(),
            },
        )?;
        match_insertion_line_endings(document, &mut insertion);
        let mut installed = document.snapshot_without_history();
        let mut patches = installed
            .apply("Insert template resource", insertion)
            .map_err(error)?
            .patches;
        patches.push(TextPatch {
            span: template.span,
            replacement: resource_reference(document, wrapper.id, key),
        });
        let mut candidate = document.snapshot_without_history();
        candidate
            .apply_text_patches(
                document.revision(),
                "Extract template resource",
                patches.clone(),
            )
            .map_err(error)?;
        self.verify_extraction(&candidate, sources, wrapper.id, resource_owner, key)
            .and_then(|copied| {
                checks::dependencies(document, template.id, &candidate, copied, sources)
            })?;
        // Document transactions apply Edit::Text sequentially. Keep each span
        // valid by applying the later authored range first.
        patches.sort_by_key(|patch| std::cmp::Reverse(patch.span.start));
        Ok(patches
            .into_iter()
            .map(|patch| Edit::Text {
                span: patch.span,
                replacement: patch.replacement,
            })
            .collect())
    }

    fn verify_extraction(
        &self,
        candidate: &Document,
        sources: &ResourceCopySources<'_>,
        wrapper: NodeId,
        resource_owner: NodeId,
        key: &str,
    ) -> Result<NodeId> {
        let destination =
            authoring::resource_container(candidate, resource_owner)?.ok_or_else(|| {
                ToolError("The template destination dictionary was not created".into())
            })?;
        let copied = candidate
            .ast()
            .element_children(destination)
            .into_iter()
            .find(|&node| {
                candidate
                    .ast()
                    .node(node)
                    .is_some_and(|node| keyed_template(node, self.property).as_deref() == Some(key))
            })
            .ok_or_else(|| ToolError("The extracted template could not be found".into()))?;
        let slot = Self::read(
            candidate,
            self.owner,
            self.property,
            ItemTemplateDeclaration::Element(wrapper),
            None,
        )?;
        let children = candidate.ast().element_children(wrapper);
        let [reference] = children.as_slice() else {
            return Err(ToolError(
                "The extracted template assignment changed".into(),
            ));
        };
        require(
            matches!(slot.value, ItemTemplateValue::Resource { key: actual, dynamic: false, .. } if actual == key)
                && references::resolve(sources.scope(candidate), *reference, key, None)?
                    .unique()
                    .is_some_and(|location| location.uri.is_none() && location.node == copied),
            "The template reference would not resolve to the extracted definition",
        )?;
        Ok(copied)
    }
}

fn resource_reference(document: &Document, wrapper: NodeId, key: &str) -> String {
    let namespaces = document.ast().namespaces(wrapper);
    let key = escape(&references::escaped_literal(key))
        .replace('\t', "&#9;")
        .replace('\n', "&#10;")
        .replace('\r', "&#13;");
    if let Some((prefix, _)) = namespaces
        .iter()
        .find(|(_, uri)| framework_type_namespace("StaticResource", uri))
    {
        let prefix = if prefix.is_empty() {
            String::new()
        } else {
            format!("{prefix}:")
        };
        format!("<{prefix}StaticResource ResourceKey=\"{key}\" />")
    } else {
        format!("<StaticResource xmlns=\"{FRAMEWORK}\" ResourceKey=\"{key}\" />")
    }
}

//! Native property identity and source guards shared by the layout authoring tools.
use crate::{DesignerSession, PreviewStatus};
use ferroui_base::data::{BindingOperations, BindingPriority};
use ferroui_base::diagnostics::FerroObjectDiagnosticExtensions;
use ferroui_base::layout::Layoutable;
use ferroui_base::{FerroProperty, Ref};
use ferroui_designer_core::{Attribute, NodeId, NodeKind};
use ferroui_designer_rsx::{RsxNode, RsxProjection};

pub(crate) type RustSource<'a> = (&'a str, &'a RsxProjection<'a>);

pub(crate) struct RustLayoutMap<'a> {
    source: &'a str,
    nodes: &'a [RsxNode],
    offsets: Vec<usize>,
}

impl<'a> RustLayoutMap<'a> {
    pub(crate) fn new((source, projection): RustSource<'a>) -> Self {
        Self {
            source,
            nodes: &projection.nodes,
            offsets: projection.preview_markup().controls,
        }
    }

    fn at(&self, offset: usize) -> Option<(&'a str, &'a RsxNode)> {
        let index = self.offsets.binary_search(&offset).ok()?;
        Some((self.source, self.nodes.get(index)?))
    }
}

pub(crate) struct LayoutTarget<'a> {
    pub(crate) session: &'a DesignerSession,
    pub(crate) node: NodeId,
    pub(crate) layout: Ref<Layoutable>,
    pub(crate) rust: Option<(&'a str, &'a RsxNode)>,
}

impl<'a> LayoutTarget<'a> {
    pub(crate) fn find(
        session: &'a DesignerSession,
        node: NodeId,
        rust: Option<&RustLayoutMap<'a>>,
    ) -> Result<Option<Self>, String> {
        if !session.authored_is_valid()
            || !matches!(session.preview_status(), PreviewStatus::Ready { revision } if *revision == session.document().revision())
        {
            return Err("Wait for the current design preview before inspecting layout".into());
        }
        let Some(source) = session
            .document()
            .ast()
            .node(node)
            .filter(|node| node.kind == NodeKind::Element)
        else {
            return Ok(None);
        };
        let Some(layout) = session
            .preview
            .visual(node)
            .and_then(|visual| visual.cast::<Layoutable>())
        else {
            return Ok(None);
        };
        let rust = match rust {
            Some(rust) => {
                let Some(mapped) = rust.at(source.span.start) else {
                    return Ok(None);
                };
                Some(mapped)
            }
            None => None,
        };
        Ok(Some(Self {
            session,
            node,
            layout,
            rust,
        }))
    }

    pub(crate) fn guard(&self) -> Result<(), String> {
        self.session
            .ensure_writable()
            .map_err(|error| error.to_string())?;
        self.session.ensure_layer_manipulable(self.node)?;
        if self.session.can_manipulate() {
            Ok(())
        } else {
            Err("The current design is read-only".into())
        }
    }

    pub(crate) fn authored(&self, property: &FerroProperty, name: &str) -> Option<String> {
        if let Some((source, mapped)) = self.rust {
            let span = mapped
                .properties
                .get(name)
                .or_else(|| mapped.expressions.get(name))?;
            return source.get(span.range()).map(str::to_owned);
        }
        let document = self.session.document();
        let node = document.ast().node(self.node)?;
        let resolves = |id, name: &str| {
            crate::selection_layout::matches_property(
                document,
                id,
                self.layout.get_type(),
                name,
                property,
            )
        };
        if let Some(attribute) = node
            .attributes
            .iter()
            .find(|attribute| !attribute.is_namespace() && resolves(node.id, &attribute.name))
        {
            return Some(attribute.value.clone());
        }
        let slot = node
            .children
            .iter()
            .filter_map(|id| document.ast().node(*id))
            .find(|child| {
                child.kind == NodeKind::PropertyElement && resolves(child.id, &child.name)
            })?;
        document
            .source()
            .get(slot.span.range())
            .map(|value| value.chars().take(256).collect())
    }

    pub(crate) fn check_property(
        &self,
        property: &'static FerroProperty,
        name: &str,
    ) -> Result<(), String> {
        if !ferroui_inspect::Inspector::property(&self.layout, name)
            .is_ok_and(|actual| actual.id() == property.id())
        {
            return Err(format!(
                "{name} does not resolve to a native layout property"
            ));
        }
        self.check_runtime_property(property, name)?;
        self.writable_attribute(property)?;
        if let Some((_, mapped)) = self.rust {
            if mapped.expressions.contains_key(name) || !mapped.supports_literal(name) {
                return Err(format!("{name} has no editable RSX literal"));
            }
        }
        Ok(())
    }

    /// Verify that a measured property can remain stable during a layout draft.
    pub(crate) fn check_runtime_property(
        &self,
        property: &'static FerroProperty,
        name: &str,
    ) -> Result<(), String> {
        if self.layout.has_local_value_binding(property)
            || BindingOperations::get_binding_expression_base(&self.layout, property).is_some()
        {
            return Err(format!("{name} is bound; change it in source"));
        }
        let diagnostic = self.layout.get_diagnostic(property);
        if diagnostic.priority() == BindingPriority::Animation
            || diagnostic.is_overridden_current_value()
        {
            return Err(format!(
                "{name} is currently controlled by an animation or runtime override"
            ));
        }
        Ok(())
    }

    pub(crate) fn writable_attribute(
        &self,
        property: &FerroProperty,
    ) -> Result<Option<&Attribute>, String> {
        let document = self.session.document();
        let node = document
            .ast()
            .node(self.node)
            .ok_or("The selected layout control changed")?;
        crate::selection_layout::authored_attribute(
            document,
            node,
            self.layout.get_type(),
            property,
        )
    }
}

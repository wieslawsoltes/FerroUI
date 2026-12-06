//! A checked panel type replacement with the same authored children and native artboard.
use crate::flow_layout_review::geometry::{label, native_layout, NativeLayout};
use crate::layout_review_origin::AcceptedLayout;
use crate::panel_conversion_recipe::{Recipe, PANEL_TYPES};
use crate::{
    layout_candidate, DesignerSession, FlowLayoutReviewItem, PreviewStageImage, WrapSourceChange,
};
#[cfg(feature = "mcp")]
use ferroui_base::Size;
use ferroui_designer_core::{Document, NodeId, SourceSpan};
use ferroui_designer_rsx::RsxProjection;
use ferroui_designer_tools::{plan_panel_conversion, supports_panel_conversion};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

const LABEL: &str = "Convert panel type";

pub struct PreparedPanelConversion {
    pub(crate) panel: NodeId,
    pub(crate) replacement: NodeId,
    pub(crate) panel_label: String,
    pub(crate) source_type: String,
    pub(crate) target: String,
    pub(crate) changes: Vec<PanelConversionField>,
    pub(crate) items: Vec<FlowLayoutReviewItem>,
    pub(crate) images: Option<(PreviewStageImage, PreviewStageImage)>,
    pub basis: Document,
    pub change: WrapSourceChange,
    pub selection: SourceSpan,
    accepted: AcceptedLayout,
}

#[derive(PartialEq, Serialize)]
pub(crate) struct PanelConversionField {
    pub(crate) property: &'static str,
    pub(crate) before: Option<String>,
    pub(crate) after: Option<String>,
}

#[derive(Serialize)]
#[cfg(feature = "mcp")]
pub(crate) struct PanelConversionChoice {
    target: &'static str,
    label: &'static str,
    reason: Option<String>,
}

impl PreparedPanelConversion {
    pub(crate) fn matches_review(&self, current: &Self) -> bool {
        self.accepted == current.accepted
            && self.panel == current.panel
            && self.replacement == current.replacement
            && self.target == current.target
            && self.items == current.items
            && self.changes == current.changes
            && self.change.patches() == current.change.patches()
    }

    #[cfg(feature = "mcp")]
    pub(crate) fn viewport(&self) -> Size {
        self.accepted.viewport
    }
    #[cfg(feature = "mcp")]
    pub(crate) fn layout_scale(&self) -> f64 {
        self.accepted.scale
    }
}

struct Conversion<'a, 'source> {
    session: &'a DesignerSession,
    projection: Option<&'a RsxProjection<'source>>,
    panel: NodeId,
    source_type: &'a str,
    native: NativeLayout,
    recipe: Recipe,
    accepted: AcceptedLayout,
}

impl<'a, 'source> Conversion<'a, 'source> {
    fn new(
        session: &'a DesignerSession,
        panel: NodeId,
        projection: Option<&'a RsxProjection<'source>>,
    ) -> Result<Self, String> {
        let accepted = AcceptedLayout::capture(session)?;
        session.ensure_layer_manipulable(panel)?;
        let document = session.document();
        let source_type = document
            .ast()
            .node(panel)
            .map(|node| node.local_name())
            .filter(|kind| supports_panel_conversion(kind))
            .ok_or("Select a native StackPanel, ReversibleStackPanel, WrapPanel, or FlexPanel")?;
        let native = native_layout(&session.preview, document, panel)?;
        for &child in &native.members {
            session.ensure_layer_manipulable(child)?;
        }
        let visual = session
            .preview
            .visual(panel)
            .ok_or("The accepted native panel changed")?;
        let recipe = Recipe::read(&visual, source_type)?;
        Ok(Self {
            session,
            projection,
            panel,
            source_type,
            native,
            recipe,
            accepted,
        })
    }

    fn source(&self, target: &str, values: &[(&str, String)]) -> Result<ConversionSource, String> {
        if target == self.source_type || !PANEL_TYPES.contains(&target) {
            return Err("Choose a different supported panel type".into());
        }
        if self.source_type == "FlexPanel" {
            reject_flex_items(&self.session.preview, &self.native)?;
        }
        let document = self.session.document();
        let plan = plan_panel_conversion(document, self.panel, target, values)
            .map_err(|error| error.to_string())?;
        if plan.children != self.native.members {
            return Err("The conversion draft changed the authored children".into());
        }
        let (change, selection) = if let Some(projection) = self.projection {
            let edit =
                projection.convert_panel(document, &plan.draft, self.panel, plan.panel, values)?;
            let selection = *edit
                .controls
                .get(&plan.panel)
                .ok_or("The replacement panel has no authored Rust range")?;
            (WrapSourceChange::Rust(edit), selection)
        } else {
            let selection = plan
                .draft
                .ast()
                .node(plan.panel)
                .ok_or("The replacement panel has no authored XAML range")?
                .name_span;
            (WrapSourceChange::Xaml(plan.patches), selection)
        };
        Ok(ConversionSource {
            basis: plan.draft,
            change,
            replacement: plan.panel,
            selection,
        })
    }

    fn review(self, target: &str, images: bool) -> Result<PreparedPanelConversion, String> {
        let values = self.recipe.values_for(target)?;
        let source = self.source(target, &values)?;
        let nodes: Vec<_> = std::iter::once(self.panel)
            .chain(self.native.visible.iter().copied())
            .collect();
        let before = crate::workspace_tools::measured_artboard_bounds(self.session, &nodes)?;
        let candidate_nodes: Vec<_> = std::iter::once(source.replacement)
            .chain(self.native.visible.iter().copied())
            .collect();
        let mut after_recipe = None;
        let candidate = layout_candidate::compare_checked(
            self.session,
            &source.basis,
            &candidate_nodes,
            images,
            |preview| {
                let native = native_layout(preview, &source.basis, source.replacement)?;
                if native.members != self.native.members || native.visible != self.native.visible {
                    return Err(
                        "The destination type changed the set of visible authored children".into(),
                    );
                }
                if target == "FlexPanel" {
                    reject_flex_items(preview, &native)?;
                }
                let visual = preview
                    .visual(source.replacement)
                    .ok_or("The replacement panel did not render")?;
                let recipe = Recipe::read(&visual, target)?;
                if values
                    .iter()
                    .any(|(key, value)| recipe.fields.get(key) != Some(value))
                {
                    return Err(
                        "The proposed panel did not accept the translated layout values".into(),
                    );
                }
                after_recipe = Some(recipe);
                Ok(())
            },
        )?;
        let after_recipe = after_recipe.ok_or("The native conversion result was not verified")?;
        let document = self.session.document();
        let items = before
            .into_iter()
            .zip(candidate.bounds)
            .map(|((node, before), (_, after))| {
                before.validate().map_err(|error| error.to_string())?;
                Ok(FlowLayoutReviewItem {
                    node,
                    label: label(document, node),
                    before,
                    after,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(PreparedPanelConversion {
            panel: self.panel,
            replacement: source.replacement,
            panel_label: label(document, self.panel),
            source_type: self.source_type.into(),
            target: target.into(),
            changes: field_changes(self.recipe.fields, after_recipe.fields),
            items,
            images: candidate.images,
            basis: source.basis,
            change: source.change,
            selection: source.selection,
            accepted: self.accepted,
        })
    }
}

struct ConversionSource {
    basis: Document,
    change: WrapSourceChange,
    replacement: NodeId,
    selection: SourceSpan,
}

fn reject_flex_items(
    preview: &crate::runtime::RuntimePreview,
    native: &NativeLayout,
) -> Result<(), String> {
    use ferroui_controls::Flex;
    let properties = [
        Flex::align_self_property().as_property(),
        Flex::order_property().as_property(),
        Flex::basis_property().as_property(),
        Flex::shrink_property().as_property(),
        Flex::grow_property().as_property(),
    ];
    for &node in &native.members {
        let visual = preview
            .visual(node)
            .ok_or("An authored Flex child changed")?;
        if let Some(property) = properties.iter().find(|property| visual.is_set(property)) {
            return Err(format!(
                "Review Flex.{} on the direct children before changing the panel type",
                property.name()
            ));
        }
    }
    Ok(())
}

fn field_changes(
    before: BTreeMap<&'static str, String>,
    after: BTreeMap<&'static str, String>,
) -> Vec<PanelConversionField> {
    before
        .keys()
        .chain(after.keys())
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter_map(|property| {
            let old = before.get(property);
            let new = after.get(property);
            (old != new).then(|| PanelConversionField {
                property,
                before: old.cloned(),
                after: new.cloned(),
            })
        })
        .collect()
}

impl DesignerSession {
    #[cfg(feature = "mcp")]
    pub(crate) fn panel_conversion_choices(
        &self,
        panel: NodeId,
        projection: Option<&RsxProjection<'_>>,
    ) -> Result<Vec<PanelConversionChoice>, String> {
        self.with_panel_conversion(panel, projection, |conversion| {
            Ok(PANEL_TYPES
                .into_iter()
                .filter(|target| *target != conversion.source_type)
                .map(|target| {
                    let reason = conversion
                        .recipe
                        .values_for(target)
                        .and_then(|values| conversion.source(target, &values))
                        .err();
                    PanelConversionChoice {
                        target,
                        label: target,
                        reason,
                    }
                })
                .collect())
        })
    }

    pub(crate) fn review_panel_conversion(
        &self,
        panel: NodeId,
        target: &str,
        projection: Option<&RsxProjection<'_>>,
        images: bool,
    ) -> Result<PreparedPanelConversion, String> {
        self.with_panel_conversion(panel, projection, |conversion| {
            conversion.review(target, images)
        })
    }

    fn with_panel_conversion<T>(
        &self,
        panel: NodeId,
        projection: Option<&RsxProjection<'_>>,
        prepare: impl FnOnce(Conversion<'_, '_>) -> Result<T, String>,
    ) -> Result<T, String> {
        if let Some(projection) = projection {
            return prepare(Conversion::new(self, panel, Some(projection))?);
        }
        let projection = self
            .rust
            .as_ref()
            .map(|rust| rust.projection())
            .transpose()?;
        prepare(Conversion::new(self, panel, projection.as_ref())?)
    }

    pub(crate) fn commit_panel_conversion(
        &mut self,
        plan: PreparedPanelConversion,
    ) -> Result<(), String> {
        self.ensure_writable().map_err(|error| error.to_string())?;
        if AcceptedLayout::capture(self)? != plan.accepted {
            return Err(
                "The accepted layout changed. Review the current conversion before applying."
                    .into(),
            );
        }
        match plan.change {
            WrapSourceChange::Xaml(patches) => self.commit_xaml_patches(LABEL.into(), patches),
            WrapSourceChange::Rust(edit) => self.commit_rust_child_edit(LABEL, edit, &plan.basis),
        }
        .map_err(|error| error.to_string())?;
        self.changed(true);
        self.select([plan.replacement]);
        Ok(())
    }
}

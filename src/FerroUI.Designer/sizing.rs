//! Measured responsive sizing for one authored layout axis.
use crate::sizing_context::{AxisBehavior, SizeAxis, axis_behavior};
use crate::{DesignerSession, PreviewStatus};
use ferroui_base::data::{BindingOperations, BindingPriority};
use ferroui_base::diagnostics::FerroObjectDiagnosticExtensions;
use ferroui_base::layout::Layoutable;
use ferroui_base::{FerroProperty, Ref};
use ferroui_designer_core::{Attribute, Edit, NodeId, NodeKind};
use ferroui_designer_rsx::{RsxNode, RsxProjection};

pub(crate) const SIZING_LABEL: &str = "Edit responsive sizing";

#[path = "sizing_model.rs"]
mod model;
#[path = "sizing_plan.rs"]
mod plan;
pub(crate) use model::{
    AuthoredSize, EffectiveSize, SizingAxisModel, SizingEdit, SizingLimit, SizingMode, SizingModel,
    SizingOwner, SizingSupport, Support,
};

type RustSource<'a> = (&'a str, &'a RsxProjection<'a>);

struct Target<'a> {
    session: &'a DesignerSession,
    node: NodeId,
    layout: Ref<Layoutable>,
    rust: Option<(&'a str, &'a RsxNode)>,
}

struct AxisProperties {
    size: &'static FerroProperty,
    alignment: &'static FerroProperty,
    min: &'static FerroProperty,
    max: &'static FerroProperty,
    leading: &'static str,
}

impl SizeAxis {
    fn properties(self) -> AxisProperties {
        match self {
            Self::Width => AxisProperties {
                size: Layoutable::width_property().as_property(),
                alignment: Layoutable::horizontal_alignment_property().as_property(),
                min: Layoutable::min_width_property().as_property(),
                max: Layoutable::max_width_property().as_property(),
                leading: "Left",
            },
            Self::Height => AxisProperties {
                size: Layoutable::height_property().as_property(),
                alignment: Layoutable::vertical_alignment_property().as_property(),
                min: Layoutable::min_height_property().as_property(),
                max: Layoutable::max_height_property().as_property(),
                leading: "Top",
            },
        }
    }

    fn effective(self, layout: &Layoutable) -> EffectiveSize {
        let (size, alignment, min, max) = match self {
            Self::Width => (
                layout.width(),
                format!("{:?}", layout.horizontal_alignment()),
                layout.min_width(),
                layout.max_width(),
            ),
            Self::Height => (
                layout.height(),
                format!("{:?}", layout.vertical_alignment()),
                layout.min_height(),
                layout.max_height(),
            ),
        };
        EffectiveSize {
            size: finite(size),
            alignment,
            min,
            max: finite(max),
        }
    }
}

impl DesignerSession {
    pub(crate) fn sizing_model(&self, node: NodeId) -> Result<Option<SizingModel>, String> {
        let projection = self
            .rust
            .as_ref()
            .map(|rust| rust.projection())
            .transpose()?;
        self.sizing_model_with_source(
            node,
            projection
                .as_ref()
                .map(|projection| (self.authored_source(), projection)),
        )
    }

    pub(crate) fn sizing_model_with_source(
        &self,
        node: NodeId,
        rust: Option<RustSource<'_>>,
    ) -> Result<Option<SizingModel>, String> {
        let Some(target) = Target::find(self, node, rust)? else {
            return Ok(None);
        };
        let owner = crate::workspace_tools::parent(self, node)
            .ok()
            .and_then(|owner| {
                let source = self.document().ast().node(owner)?;
                Some(SizingOwner {
                    node: owner,
                    control_type: source.local_name().into(),
                    name: source.xaml_name().map(str::to_owned),
                })
            });
        Ok(Some(SizingModel {
            node,
            owner,
            axes: [
                target.model(SizeAxis::Width),
                target.model(SizeAxis::Height),
            ],
        }))
    }

    pub(crate) fn apply_sizing(
        &mut self,
        node: NodeId,
        axis: SizeAxis,
        edit: SizingEdit,
    ) -> Result<(), String> {
        let projection = self
            .rust
            .as_ref()
            .map(|rust| rust.projection())
            .transpose()?;
        let edits = self.plan_sizing(
            node,
            axis,
            edit,
            projection
                .as_ref()
                .map(|projection| (self.authored_source(), projection)),
        )?;
        self.apply_layout_source(SIZING_LABEL, edits)
    }

    pub(crate) fn plan_sizing(
        &self,
        node: NodeId,
        axis: SizeAxis,
        edit: SizingEdit,
        rust: Option<RustSource<'_>>,
    ) -> Result<Vec<Edit>, String> {
        Target::find(self, node, rust)?
            .ok_or("Select an authored, measured control")?
            .plan(axis, edit)
    }
}

impl<'a> Target<'a> {
    fn find(
        session: &'a DesignerSession,
        node: NodeId,
        rust: Option<RustSource<'a>>,
    ) -> Result<Option<Self>, String> {
        if !session.authored_is_valid()
            || !matches!(session.preview_status(), PreviewStatus::Ready { revision } if *revision == session.document().revision())
        {
            return Err("Wait for the current design preview before inspecting sizing".into());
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
            Some((source_text, projection)) => {
                let Some(mapped) = projection
                    .preview_markup()
                    .controls
                    .binary_search(&source.span.start)
                    .ok()
                    .and_then(|index| projection.nodes.get(index))
                else {
                    return Ok(None);
                };
                Some((source_text, mapped))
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

    fn model(&self, axis: SizeAxis) -> SizingAxisModel {
        let properties = axis.properties();
        let effective = axis.effective(&self.layout);
        let parent = self.layout.visual_parent();
        let behavior = axis_behavior(&self.layout, parent.as_deref(), axis);
        let slot = self
            .layout
            .previous_arrange()
            .and_then(|slot| finite(axis.extent(slot.size())));
        let finite_measure = self
            .layout
            .previous_measure()
            .is_some_and(|size| axis.extent(size).is_finite());
        let fill = fill_slot(behavior, slot, finite_measure);
        let mode = if effective.size.is_some() {
            SizingMode::Fixed
        } else if effective.alignment != "Stretch" || behavior.content_sized() {
            SizingMode::FitContent
        } else if fill.is_ok() {
            SizingMode::Fill
        } else {
            SizingMode::Automatic
        };
        let guard = self
            .session
            .ensure_writable()
            .map_err(|error| error.to_string())
            .and_then(|()| self.session.ensure_layer_manipulable(self.node))
            .and_then(|()| {
                if self.session.can_manipulate() {
                    Ok(())
                } else {
                    Err("The current design is read-only".into())
                }
            });
        let check = |property, auto| {
            guard
                .clone()
                .and_then(|()| self.check_property(property, auto))
        };
        let automatic = check(properties.size, true);
        let aligned = automatic
            .clone()
            .and_then(|()| check(properties.alignment, false));
        SizingAxisModel {
            axis,
            mode,
            behavior,
            behavior_description: behavior.description(),
            effective,
            slot,
            authored: AuthoredSize {
                size: self.authored(properties.size),
                alignment: self.authored(properties.alignment),
                min: self.authored(properties.min),
                max: self.authored(properties.max),
            },
            actual: finite(axis.extent(self.layout.bounds().size())),
            desired: finite(axis.extent(self.layout.desired_size())),
            supports: SizingSupport {
                fixed: Support::new(check(properties.size, false)),
                fit_content: Support::new(if behavior.content_sized() {
                    automatic
                } else {
                    aligned.clone()
                }),
                fill: Support::new(fill.and(aligned)),
                min: Support::new(check(properties.min, false)),
                max: Support::new(check(properties.max, false)),
            },
        }
    }

    fn authored(&self, property: &FerroProperty) -> Option<String> {
        let name = property.name();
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

    fn check_property(
        &self,
        property: &'static FerroProperty,
        automatic: bool,
    ) -> Result<(), String> {
        let name = property.name();
        if !ferroui_inspect::Inspector::property(&self.layout, name)
            .is_ok_and(|actual| actual.id() == property.id())
        {
            return Err(format!(
                "{name} does not resolve to a native layout property"
            ));
        }
        if self.layout.has_local_value_binding(property)
            || BindingOperations::get_binding_expression_base(&self.layout, property).is_some()
        {
            return Err(format!("{name} is bound; edit its source to change sizing"));
        }
        let diagnostic = self.layout.get_diagnostic(property);
        if diagnostic.priority() == BindingPriority::Animation
            || diagnostic.is_overridden_current_value()
        {
            return Err(format!(
                "{name} is currently controlled by an animation or runtime override"
            ));
        }
        self.writable_attribute(property)?;
        if let Some((_, mapped)) = self.rust {
            if mapped.expressions.contains_key(name)
                || !mapped.supports_literal(name)
                || (automatic && !mapped.supports_automatic_dimension(name))
            {
                return Err(format!("{name} has no editable RSX sizing literal"));
            }
        }
        Ok(())
    }

    fn writable_attribute(&self, property: &FerroProperty) -> Result<Option<&Attribute>, String> {
        let document = self.session.document();
        let node = document
            .ast()
            .node(self.node)
            .ok_or("The selected sizing control changed")?;
        crate::selection_layout::authored_attribute(
            document,
            node,
            self.layout.get_type(),
            property,
        )
    }
}

fn finite(value: f64) -> Option<f64> {
    value.is_finite().then_some(value)
}

fn fill_slot(
    behavior: AxisBehavior,
    slot: Option<f64>,
    finite_measure: bool,
) -> Result<(), String> {
    if let Some(reason) = behavior.fill_limitation() {
        return Err(reason.into());
    }
    if !finite_measure {
        return Err("The parent measures this axis without a finite constraint".into());
    }
    if !slot.is_some_and(|slot| slot > 0.0) {
        return Err("Fill needs a measured finite layout slot".into());
    }
    Ok(())
}

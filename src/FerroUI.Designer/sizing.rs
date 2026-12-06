//! Measured responsive sizing for one authored layout axis.
use crate::DesignerSession;
use crate::layout_property::{LayoutTarget as Target, RustLayoutMap, RustSource};
use crate::sizing_context::{AxisBehavior, SizeAxis, axis_behavior};
use ferroui_base::FerroProperty;
use ferroui_base::layout::Layoutable;
use ferroui_designer_core::{Edit, NodeId};

pub(crate) const SIZING_LABEL: &str = "Edit responsive sizing";

#[path = "sizing_model.rs"]
mod model;
#[path = "sizing_plan.rs"]
mod plan;
pub(crate) use model::{
    AuthoredSize, EffectiveSize, SizingAxisModel, SizingEdit, SizingLimit, SizingMode, SizingModel,
    SizingOwner, SizingSupport, Support,
};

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
        let rust = rust.map(RustLayoutMap::new);
        let Some(target) = Target::find(self, node, rust.as_ref())? else {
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
        let rust = rust.map(RustLayoutMap::new);
        Target::find(self, node, rust.as_ref())?
            .ok_or("Select an authored, measured control")?
            .plan(axis, edit)
    }
}

impl Target<'_> {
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
        let guard = self.guard();
        let check = |property, auto| {
            guard
                .clone()
                .and_then(|()| self.check_sizing_property(property, auto))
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
                size: self.authored(properties.size, properties.size.name()),
                alignment: self.authored(properties.alignment, properties.alignment.name()),
                min: self.authored(properties.min, properties.min.name()),
                max: self.authored(properties.max, properties.max.name()),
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

    fn check_sizing_property(
        &self,
        property: &'static FerroProperty,
        automatic: bool,
    ) -> Result<(), String> {
        let name = property.name();
        self.check_property(property, name)?;
        if automatic
            && self
                .rust
                .is_some_and(|(_, mapped)| !mapped.supports_automatic_dimension(name))
        {
            return Err(format!("{name} has no editable RSX automatic dimension"));
        }
        Ok(())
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

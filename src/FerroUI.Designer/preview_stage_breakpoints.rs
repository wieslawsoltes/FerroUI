//! Native responsive outcomes of one accepted, mounted stage.

use super::{
    PreviewStageBoard, PreviewStageId, PreviewStageSize, RenderedStage, with_runtime_errors,
};
use ferroui_base::diagnostics::DesignTextEnvironment;
use ferroui_base::{FerroObject, Ref, Visual};
use ferroui_controls::Control;
use ferroui_controls::visual_state::{AdaptiveTrigger, VisualStateGroup, VisualStateManager};
use ferroui_designer_core::NodeId;
use ferroui_xaml_interactions_responsive::{
    AdaptiveBehavior, AspectRatioBehavior, ResponsiveClassEvaluation,
};
use ferroui_xaml_interactivity::Interaction;
use serde::Serialize;
use std::collections::BTreeMap;

#[path = "preview_stage_setter_values.rs"]
mod setter_values;
pub(crate) use setter_values::validate_state_setter_literal;
pub use setter_values::{
    PreviewStageSetterKind, PreviewStageSetterValue, PreviewStageStateSetter,
    PreviewStageStateSetters,
};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewStageBreakpoints {
    pub stage: PreviewStageId,
    pub epoch: u64,
    pub revision: u64,
    pub source_uri: String,
    /// The virtual window used by native adaptive triggers.
    pub viewport: PreviewStageSize,
    /// The laid-out stage, independent of the card's display scale.
    pub measured: PreviewStageSize,
    pub fixture: Option<String>,
    pub groups: Vec<PreviewStageBreakpointGroup>,
    pub classes: Vec<PreviewStageBreakpointClass>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewStageBreakpointGroup {
    pub owner: NodeId,
    pub node: Option<NodeId>,
    pub group: String,
    pub current: Option<String>,
    pub native: Option<String>,
    pub manual: Option<String>,
    pub triggers: Vec<PreviewStageBreakpointTrigger>,
    pub setters: Vec<PreviewStageBreakpointSetter>,
    pub state_setters: Vec<PreviewStageStateSetters>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewStageBreakpointTrigger {
    pub node: Option<NodeId>,
    pub state_node: Option<NodeId>,
    pub state: String,
    pub min_width: Option<f64>,
    pub min_height: Option<f64>,
    pub qualified: Option<bool>,
    pub winning: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewStageBreakpointSetter {
    pub target: Option<NodeId>,
    pub property: String,
    pub value: String,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PreviewStageBreakpointClassKind {
    AdaptiveClass,
    AspectRatioClass,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewStageBreakpointClass {
    pub owner: NodeId,
    pub node: Option<NodeId>,
    pub kind: PreviewStageBreakpointClassKind,
    pub class_name: String,
    pub source: Option<NodeId>,
    pub target: Option<NodeId>,
    pub bounds: PreviewStageSize,
    pub qualified: bool,
    pub active: bool,
}

impl PreviewStageBoard {
    pub(crate) fn breakpoint_source_is_current(
        &self,
        id: PreviewStageId,
        document: &ferroui_designer_core::Document,
    ) -> bool {
        let Ok(index) = self.index(id) else {
            return false;
        };
        let stage = &self.stages[index];
        stage.rendered.as_ref().is_some_and(|rendered| {
            self.source_is_current(
                id,
                &stage.spec.configuration.source_uri,
                document,
                false,
                rendered.options_epoch,
            )
        })
    }

    /// Read native breakpoints from an accepted stage at its current source revision.
    pub fn preview_breakpoints(
        &self,
        id: PreviewStageId,
    ) -> Result<PreviewStageBreakpoints, String> {
        let stage = &self.stages[self.index(id)?];
        let rendered = self.current(stage)?;
        if !rendered.scope.is_attached_to_visual_tree() || !rendered.scope.is_arrange_valid() {
            return Err("Responsive breakpoints require a mounted, laid-out stage".into());
        }
        let environment = stage.spec.configuration.environment;
        let mut report = PreviewStageBreakpoints {
            stage: id,
            epoch: stage.epoch,
            revision: rendered.document.revision(),
            source_uri: stage.spec.configuration.source_uri.clone(),
            viewport: PreviewStageSize {
                width: environment.width,
                height: environment.height,
            },
            measured: stage.control.layout_size(),
            fixture: rendered.preview.design_fixture().map(str::to_owned),
            groups: Vec::new(),
            classes: Vec::new(),
        };
        let text = DesignTextEnvironment::get(&rendered.scope);
        DesignTextEnvironment::run(text.as_ref(), || {
            rendered.source_snapshot.run(|| {
                with_runtime_errors("responsive breakpoint inspection", || {
                    for (owner, control) in unique_controls(rendered) {
                        report.read_owner(rendered, owner, &control);
                    }
                    Ok(report)
                })
            })
        })
    }
}

/// Repeated native instances cannot claim a single authored owner. A definition
/// stage can isolate the instance whose responsive behavior should be inspected.
fn unique_controls(rendered: &RenderedStage) -> BTreeMap<NodeId, Ref<Control>> {
    let mut owners = BTreeMap::new();
    let mut pending = rendered
        .preview
        .root()
        .map(|root| root.upcast::<Visual>())
        .into_iter()
        .collect::<Vec<_>>();
    while let Some(visual) = pending.pop() {
        if let (Some(owner), Some(control)) = (
            rendered.preview.source_id(&visual),
            visual.cast::<Control>(),
        ) {
            owners
                .entry(owner)
                .and_modify(|entry| *entry = None)
                .or_insert(Some(control));
        }
        if let Some(children) = visual.visual_children_snapshot() {
            pending.extend(children.iter().rev().cloned());
        }
    }
    owners
        .into_iter()
        .filter_map(|(id, control)| Some((id, control?)))
        .collect()
}

impl PreviewStageBreakpoints {
    fn read_owner(&mut self, rendered: &RenderedStage, owner: NodeId, control: &Control) {
        if let Some(groups) = control.get_value(VisualStateManager::visual_state_groups_property())
        {
            for group in groups.snapshot().iter() {
                if let Some(group) = read_group(rendered, owner, group) {
                    self.groups.push(group);
                }
            }
        }
        let Some(behaviors) = control.get_value(Interaction::behaviors_property()) else {
            return;
        };
        for behavior in behaviors.list().snapshot().iter() {
            if let Some(adaptive) = behavior.cast::<AdaptiveBehavior>() {
                for setter in adaptive.setters().snapshot().iter() {
                    self.classes.extend(class_row(
                        rendered,
                        owner,
                        rendered.preview.authored_object(&rendered.document, setter),
                        PreviewStageBreakpointClassKind::AdaptiveClass,
                        setter.class_name(),
                        adaptive.inspect_setter(setter),
                    ));
                }
            }
            if let Some(aspect) = behavior.cast::<AspectRatioBehavior>() {
                for setter in aspect.setters().snapshot().iter() {
                    self.classes.extend(class_row(
                        rendered,
                        owner,
                        rendered.preview.authored_object(&rendered.document, setter),
                        PreviewStageBreakpointClassKind::AspectRatioClass,
                        setter.class_name(),
                        aspect.inspect_setter(setter),
                    ));
                }
            }
        }
    }
}

fn read_group(
    rendered: &RenderedStage,
    owner: NodeId,
    group: &VisualStateGroup,
) -> Option<PreviewStageBreakpointGroup> {
    let authored =
        |object: &FerroObject| rendered.preview.authored_object(&rendered.document, object);
    let viewport = group.trigger_viewport();
    let winning_trigger = group.winning_trigger();
    let mut triggers = Vec::new();
    for state in group.states().snapshot().iter() {
        for trigger in state.state_triggers().snapshot().iter() {
            let winning = winning_trigger.as_ref() == Some(trigger);
            let Some(trigger) = trigger.cast::<AdaptiveTrigger>() else {
                continue;
            };
            triggers.push(PreviewStageBreakpointTrigger {
                node: authored(&trigger),
                state_node: authored(state),
                state: state.name(),
                min_width: finite_threshold(trigger.min_window_width()),
                min_height: finite_threshold(trigger.min_window_height()),
                qualified: viewport.map(|size| trigger.qualifies_at(size)),
                winning,
            });
        }
    }
    if triggers.is_empty() {
        return None;
    }
    let name = group.name();
    let manual = rendered
        .spec
        .configuration
        .states
        .iter()
        .find(|state| {
            state.group == name && state.owner.resolve(&rendered.document).ok() == Some(owner)
        })
        .map(|state| state.state.clone());
    let state_setters = setter_values::read(rendered, group);
    let setters = state_setters
        .iter()
        .filter(|state| state.current)
        .flat_map(|state| &state.setters)
        .filter_map(|setter| {
            Some(PreviewStageBreakpointSetter {
                target: setter.target,
                property: setter.property.clone()?,
                value: setter.effective.as_ref()?.value.clone(),
            })
        })
        .collect();
    Some(PreviewStageBreakpointGroup {
        owner,
        node: authored(group),
        group: name,
        current: group.current_state().map(|state| state.name()),
        native: group.trigger_state().map(|state| state.name()),
        manual,
        triggers,
        setters,
        state_setters,
    })
}

fn finite_threshold(value: f64) -> Option<f64> {
    (value.is_finite() && value >= 0.0).then_some(value)
}

fn class_row(
    rendered: &RenderedStage,
    owner: NodeId,
    node: Option<NodeId>,
    kind: PreviewStageBreakpointClassKind,
    class_name: Option<String>,
    evaluation: Option<ResponsiveClassEvaluation>,
) -> Option<PreviewStageBreakpointClass> {
    let class_name = class_name.filter(|class_name| !class_name.is_empty())?;
    let ResponsiveClassEvaluation {
        source,
        target,
        bounds,
        qualified,
    } = evaluation?;
    let active = target.classes().contains(&class_name);
    Some(PreviewStageBreakpointClass {
        owner,
        node,
        kind,
        class_name,
        source: rendered.preview.source_id(&source),
        target: rendered.preview.source_id(&target),
        bounds: PreviewStageSize {
            width: bounds.width,
            height: bounds.height,
        },
        qualified,
        active,
    })
}

#[cfg(test)]
#[path = "preview_stage_breakpoints_tests.rs"]
mod tests;

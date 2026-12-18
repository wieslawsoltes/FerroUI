//! Read and validate responsive state setter values by their native identities.

use super::super::RenderedStage;
use ferroui_base::data::BindingPriority;
use ferroui_base::data::core::{ValueType, ValueTypes};
use ferroui_base::diagnostics::{
    PropertyValueTrace, ValueContributor, ValueContributorKind, ValueContributorState,
};
use ferroui_base::styling::SetterValue;
use ferroui_base::{BoxedValue, FerroObject, FerroProperty, FerroPropertyRegistry, Ref, Visual};
use ferroui_controls::visual_state::{VisualStateGroup, VisualStateSetterInspection};
use ferroui_designer_core::NodeId;
use ferroui_inspect::{display_property_value, property_name};
use ferroui_markup_xaml_loader::FerroRuntimeXamlLoader;
use serde::Serialize;
use std::rc::Rc;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewStageStateSetters {
    pub state_node: Option<NodeId>,
    pub state: String,
    pub state_index: usize,
    pub current: bool,
    pub pending: bool,
    pub setters: Vec<PreviewStageStateSetter>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PreviewStageSetterKind {
    Literal,
    Binding,
    Template,
    Unset,
    Unsupported,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewStageStateSetter {
    pub ordinal: usize,
    pub target: Option<NodeId>,
    pub target_name: String,
    pub path: String,
    pub property: Option<String>,
    pub property_id: Option<u32>,
    pub value_type: Option<&'static str>,
    pub kind: PreviewStageSetterKind,
    pub active: bool,
    pub effective: Option<PreviewStageSetterValue>,
    pub base: Option<PreviewStageSetterValue>,
    pub reason: Option<&'static str>,
    #[serde(skip)]
    pub(crate) validation_property: Option<&'static FerroProperty>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewStageSetterValue {
    pub value: String,
    pub source: Option<NodeId>,
    pub kind: &'static str,
    pub priority: String,
    pub binding: bool,
}

pub(super) fn read(
    rendered: &RenderedStage,
    group: &VisualStateGroup,
) -> Vec<PreviewStageStateSetters> {
    let current = group.current_state();
    let pending = group.pending_state();
    group
        .states()
        .snapshot()
        .iter()
        .enumerate()
        .map(|(state_index, state)| {
            let state_node = authored(rendered, state);
            let is_current = current.as_ref() == Some(state);
            let state_reason = if state_node.is_none() {
                Some("This state has no exact authored source")
            } else if pending.is_some() {
                Some("Wait for the native state transition to finish")
            } else {
                None
            };
            let rows = group.inspect_state_setters(state);
            let setters = rows
                .iter()
                .map(|row| {
                    let reason = state_reason.or_else(|| {
                        has_conflicting_setter(row, &rows)
                            .then_some("Several setters in this state address the same property")
                    });
                    read_setter(rendered, row, is_current, reason)
                })
                .collect();
            PreviewStageStateSetters {
                state_node,
                state: state.name(),
                state_index,
                current: is_current,
                pending: pending.as_ref() == Some(state),
                setters,
            }
        })
        .collect()
}

fn has_conflicting_setter(
    row: &VisualStateSetterInspection,
    rows: &[VisualStateSetterInspection],
) -> bool {
    let Some((target, property)) = row.target.as_ref().zip(row.property) else {
        return false;
    };
    rows.iter().any(|other| {
        other.ordinal != row.ordinal
            && other.target.as_ref() == Some(target)
            && other.property.map(FerroProperty::id) == Some(property.id())
    })
}

fn read_setter(
    rendered: &RenderedStage,
    row: &VisualStateSetterInspection,
    current: bool,
    state_reason: Option<&'static str>,
) -> PreviewStageStateSetter {
    let kind = setter_kind(row);
    let target = row
        .target
        .as_ref()
        .and_then(|target| authored(rendered, target));
    let resolved = row
        .target
        .as_ref()
        .zip(row.property)
        .filter(|(target, property)| {
            FerroPropertyRegistry::instance().is_registered_for(target, property)
        });
    let trace = resolved.map(|(target, property)| PropertyValueTrace::read(target, property));
    let reason = state_reason
        .or_else(|| validate_identity(rendered, row, kind, target, resolved, trace.as_ref()));
    let (effective, base) = trace
        .as_ref()
        .map_or((None, None), |trace| values(rendered, trace));
    PreviewStageStateSetter {
        ordinal: row.ordinal,
        target,
        target_name: row.target_name.clone(),
        path: row.path.clone(),
        property: row.property.map(property_name),
        property_id: row.property.map(FerroProperty::id),
        value_type: row.property.map(FerroProperty::property_type_name),
        kind,
        active: current && row.applied_in_group,
        effective,
        base,
        reason,
        validation_property: reason.is_none().then_some(row.property).flatten(),
    }
}

fn setter_kind(row: &VisualStateSetterInspection) -> PreviewStageSetterKind {
    match &row.value {
        Some(SetterValue::Value(_)) => PreviewStageSetterKind::Literal,
        Some(SetterValue::Binding(_) | SetterValue::BindingBase(_)) => {
            PreviewStageSetterKind::Binding
        }
        Some(SetterValue::Template(_)) => PreviewStageSetterKind::Template,
        None if row.supported => PreviewStageSetterKind::Unset,
        None => PreviewStageSetterKind::Unsupported,
    }
}

fn validate_identity(
    rendered: &RenderedStage,
    row: &VisualStateSetterInspection,
    kind: PreviewStageSetterKind,
    authored_target: Option<NodeId>,
    resolved: Option<(&Ref<FerroObject>, &'static FerroProperty)>,
    trace: Option<&PropertyValueTrace>,
) -> Option<&'static str> {
    if kind != PreviewStageSetterKind::Literal {
        return Some("Edit this nonliteral setter in source");
    }
    let Some((target, property)) = resolved else {
        return Some("The native setter target or property could not be resolved");
    };
    if property.is_direct() || property.is_read_only() {
        return Some("This is not a writable styled property");
    }
    if row.target_name.is_empty()
        || row.path.is_empty()
        || row
            .path_property
            .is_some_and(|path| path.id() != property.id())
    {
        return Some("The setter has no exact named native property path");
    }
    let mapped =
        authored_target.and_then(|id| rendered.preview.unique_scenario_visual(id).ok().flatten());
    if mapped.is_none() || mapped != target.cast::<Visual>() {
        return Some("Open a definition stage to resolve a unique authored target");
    }
    if trace.is_some_and(|trace| competing_value(trace, row.applied_in_group)) {
        return Some("Another animation or override controls this property");
    }
    None
}

fn competing_value(trace: &PropertyValueTrace, applied_in_group: bool) -> bool {
    if trace.effective.is_overridden_current_value() {
        return true;
    }
    trace.effective.priority() == BindingPriority::Animation
        && (!applied_in_group
            || trace
                .contributors
                .iter()
                .filter(|entry| {
                    entry.kind == ValueContributorKind::Animation
                        && matches!(
                            entry.state,
                            ValueContributorState::Effective | ValueContributorState::Overridden
                        )
                })
                .count()
                > 1)
}

fn values(
    rendered: &RenderedStage,
    trace: &PropertyValueTrace,
) -> (
    Option<PreviewStageSetterValue>,
    Option<PreviewStageSetterValue>,
) {
    let effective = trace
        .contributors
        .iter()
        .find(|entry| entry.state == ValueContributorState::Effective)
        .map(|entry| value(rendered, entry, trace.effective.value()));
    let base = trace
        .contributors
        .iter()
        .find(|entry| entry.state == ValueContributorState::Base)
        .and_then(|entry| Some(value(rendered, entry, entry.value.as_ref()?)))
        .or_else(|| {
            (trace.effective.priority() != BindingPriority::Animation
                && !trace.effective.is_overridden_current_value()
                && !trace.effective.property().is_direct())
            .then(|| effective.clone())
            .flatten()
        });
    (effective, base)
}

fn value(
    rendered: &RenderedStage,
    entry: &ValueContributor,
    value: &BoxedValue,
) -> PreviewStageSetterValue {
    let kind = match entry.kind {
        ValueContributorKind::Direct => "direct",
        ValueContributorKind::CurrentValue => "currentValue",
        ValueContributorKind::Animation => "animation",
        ValueContributorKind::Local => "local",
        ValueContributorKind::Style => "style",
        ValueContributorKind::Theme => "theme",
        ValueContributorKind::Template => "template",
        ValueContributorKind::Inherited => "inherited",
        ValueContributorKind::Default => "default",
    };
    PreviewStageSetterValue {
        value: display_property_value(value).unwrap_or_else(|| "Null".into()),
        source: entry
            .source
            .as_ref()
            .and_then(|source| authored(rendered, source)),
        kind,
        priority: format!("{:?}", entry.priority),
        binding: entry.binding,
    }
}

fn authored(rendered: &RenderedStage, object: &FerroObject) -> Option<NodeId> {
    rendered.preview.authored_object(&rendered.document, object)
}

/// Validate a source literal using XAML's constant grammar or the registered
/// conversion, and the reviewed property's native validator.
pub(crate) fn validate_state_setter_literal(
    property: &'static FerroProperty,
    value: &str,
) -> Result<(), String> {
    if property.is_direct() || property.is_read_only() {
        return Err("The native property is not a writable styled property".into());
    }
    let target = ValueType::new(property.property_type(), property.property_type_name());
    let invalid = || format!("Invalid value for {}", property_name(property));
    let source: BoxedValue = FerroRuntimeXamlLoader::parse_literal_constant(value, target)
        .map_err(|_| invalid())?
        .unwrap_or_else(|| Rc::new(value.to_owned()));
    ValueTypes::try_convert(Some(&source), target)
        .flatten()
        .filter(|value| property.is_valid_value(value.as_any()))
        .map(|_| ())
        .ok_or_else(invalid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_base::layout::Layoutable;

    #[test]
    fn setter_literal_uses_the_native_converter_and_dimension_validator() {
        let width = Layoutable::width_property().as_property();
        assert!(validate_state_setter_literal(width, "235.5").is_ok());
        assert!(validate_state_setter_literal(width, "1,235.5").is_ok());
        assert!(validate_state_setter_literal(width, "NaN").is_ok());
        assert!(validate_state_setter_literal(width, "+NaN").is_err());
        assert!(validate_state_setter_literal(width, "-NaN").is_err());
        assert!(validate_state_setter_literal(width, "-235.5").is_err());
        assert!(validate_state_setter_literal(width, "not a dimension").is_err());
        let max_width = Layoutable::max_width_property().as_property();
        assert!(validate_state_setter_literal(max_width, "Infinity").is_ok());
        assert!(validate_state_setter_literal(max_width, "∞").is_ok());
        assert!(validate_state_setter_literal(max_width, "inf").is_err());
        assert!(validate_state_setter_literal(width, "Infinity").is_err());
        assert!(
            validate_state_setter_literal(
                Layoutable::desired_size_property().as_property(),
                "235, 60"
            )
            .is_err()
        );
    }

    #[test]
    fn setter_literal_unwraps_the_xaml_nullable_constant_type() {
        let target = ValueType::of::<Option<f64>>();
        let value = FerroRuntimeXamlLoader::parse_literal_constant("1,235.5", target)
            .unwrap()
            .unwrap();
        let converted = ValueTypes::try_convert(Some(&value), target)
            .flatten()
            .unwrap();
        assert_eq!(converted.downcast_ref::<Option<f64>>(), Some(&Some(1235.5)));
        assert!(FerroRuntimeXamlLoader::parse_literal_constant("inf", target).is_err());
    }
}

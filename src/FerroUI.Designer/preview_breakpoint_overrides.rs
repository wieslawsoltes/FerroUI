//! Join typed stage observations to the exact authored setter collection.
use super::BreakpointLink;
use crate::preview_stages::{
    validate_state_setter_literal, PreviewStageBreakpointGroup, PreviewStageSetterValue,
    PreviewStageStateSetters,
};
use ferroui_base::FerroProperty;
use ferroui_designer_core::{Document, NodeId, SourceSpan, TextPatch};
use ferroui_designer_tools::breakpoints::{
    plan_visual_state_setter_edit, visual_state_setters, VisualStateSetter,
};
use serde::Serialize;
use std::any::TypeId;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BreakpointReviewOverride {
    pub id: String,
    pub label: String,
    pub authored: Option<String>,
    pub value: Option<String>,
    pub kind: &'static str,
    pub choices: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<bool>,
    pub effective: Option<String>,
    pub effective_origin: Option<String>,
    pub base: Option<String>,
    pub base_origin: Option<String>,
    pub source: Option<BreakpointLink>,
    pub reason: Option<String>,
    #[serde(skip)]
    pub(crate) source_span: SourceSpan,
    #[serde(skip)]
    edit: Option<SetterEdit>,
}

struct SetterEdit {
    state: NodeId,
    node: NodeId,
    property: &'static FerroProperty,
}

impl BreakpointReviewOverride {
    pub(super) fn patches(
        &self,
        document: &Document,
        value: &str,
    ) -> Result<Vec<TextPatch>, String> {
        let edit = self.edit.as_ref().ok_or_else(|| {
            self.reason
                .clone()
                .unwrap_or_else(|| "Choose a source-backed state setter".into())
        })?;
        if self.value.as_deref() == Some(value) {
            return Ok(Vec::new());
        }
        validate_state_setter_literal(edit.property, value)?;
        plan_visual_state_setter_edit(document, edit.state, edit.node, value)
            .map_err(|error| error.to_string())
    }
}

pub(super) fn read(
    document: &Document,
    state: Option<NodeId>,
    group: Option<&PreviewStageBreakpointGroup>,
) -> Vec<BreakpointReviewOverride> {
    let Some(state) = state else {
        return Vec::new();
    };
    let Ok(source) = visual_state_setters(document, state) else {
        return Vec::new();
    };
    let mut matching = group
        .into_iter()
        .flat_map(|group| &group.state_setters)
        .filter(|snapshot| snapshot.state_node == Some(state));
    let native = matching
        .next()
        .filter(|_| matching.next().is_none())
        .filter(|snapshot| inventory_matches(snapshot, &source));
    source
        .into_iter()
        .enumerate()
        .map(|(index, source)| read_setter(document, source, native, index))
        .collect()
}

fn inventory_matches(state: &PreviewStageStateSetters, source: &[VisualStateSetter]) -> bool {
    state.setters.len() == source.len()
        && state.setters.iter().zip(source).all(|(native, source)| {
            native.ordinal == source.ordinal
                && source.target.as_ref().is_none_or(|target| {
                    native.target_name == target.name && native.path == target.path
                })
        })
}

fn read_setter(
    document: &Document,
    source: VisualStateSetter,
    state: Option<&PreviewStageStateSetters>,
    index: usize,
) -> BreakpointReviewOverride {
    let native = state.and_then(|state| state.setters.get(index));
    let property = native.and_then(|row| row.validation_property);
    let reason = source.reason.or_else(|| match native {
        Some(row) => row.reason.or_else(|| {
            property
                .is_none()
                .then_some("The native setter has no editable property")
        }),
        None => Some("The accepted stage cannot match this setter to one native target"),
    });
    let edit = property
        .filter(|_| reason.is_none())
        .map(|property| SetterEdit {
            state: source.state,
            node: source.node,
            property,
        });
    let kind = property.map_or("text", editor_kind);
    let effective = native.and_then(|row| row.effective.as_ref());
    let base = native.and_then(|row| row.base.as_ref());
    BreakpointReviewOverride {
        id: format!("setter:{}", source.node),
        label: source.target.as_ref().map_or_else(
            || "State setter".into(),
            |target| format!("{}.{}", target.name, target.path),
        ),
        authored: source.authored,
        value: source.value,
        kind,
        choices: if kind == "boolean" {
            vec!["True", "False"]
        } else {
            Vec::new()
        },
        active: state.map(|state| state.current),
        effective: effective.map(|row| row.value.clone()),
        effective_origin: effective.map(|row| {
            state
                .filter(|_| {
                    row.kind == "animation"
                        && reason.is_none()
                        && native.is_some_and(|setter| setter.active)
                })
                .map_or_else(
                    || origin(document, row),
                    |state| format!("State {}", state.state),
                )
        }),
        base: base.map(|row| row.value.clone()),
        base_origin: base.map(|row| origin(document, row)),
        source: None,
        reason: reason.map(str::to_owned),
        source_span: source.value_span.unwrap_or(source.span),
        edit,
    }
}

fn origin(document: &Document, row: &PreviewStageSetterValue) -> String {
    let kind = match row.kind {
        "currentValue" => "Current value",
        "direct" => "Direct",
        "animation" => "Animation",
        "local" => "Local",
        "style" => "Style",
        "theme" => "Theme",
        "template" => "Template",
        "inherited" => "Inherited",
        "default" => "Default",
        _ => row.kind,
    };
    if let Some(source) = row.source {
        let label = crate::flow_layout_review::geometry::label(document, source);
        format!("{kind} · {label}")
    } else {
        kind.to_owned()
    }
}

fn editor_kind(property: &FerroProperty) -> &'static str {
    let ty = property.property_type();
    if ty == TypeId::of::<bool>() {
        "boolean"
    } else if [
        TypeId::of::<f64>(),
        TypeId::of::<f32>(),
        TypeId::of::<i32>(),
        TypeId::of::<i64>(),
        TypeId::of::<u32>(),
        TypeId::of::<u64>(),
    ]
    .contains(&ty)
    {
        "number"
    } else {
        "text"
    }
}

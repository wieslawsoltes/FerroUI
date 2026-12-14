//! Render one observed XAML state override with the shared field editor.
use super::{field_row, text, Submit};
use crate::{BreakpointReviewField, BreakpointReviewOverride};
use ferroui_controls::{Control, StackPanel};

pub(super) fn add_row(
    rows: &StackPanel,
    rule: &str,
    value: &BreakpointReviewOverride,
    submit: &Submit,
) {
    let field = BreakpointReviewField {
        id: value.id.clone(),
        label: value.label.clone(),
        kind: value.kind,
        value: value
            .value
            .clone()
            .or_else(|| value.authored.clone())
            .unwrap_or_default(),
        authored: value.authored.clone(),
        minimum: None,
        allow_infinity: false,
        choices: value
            .choices
            .iter()
            .map(|value| (*value).to_owned())
            .collect(),
        reason: value.reason.clone(),
        source: value.source.clone(),
        probes: Vec::new(),
        probe_reason: None,
    };
    rows.children().add(field_row(rule, &field, submit));
    let trace = |label, value: Option<&str>, origin: Option<&str>| {
        value.map(|value| match origin {
            Some(origin) => format!("{label} {value} · {origin}"),
            None => format!("{label} {value}"),
        })
    };
    let detail = [
        value.active.map(|active| {
            if active {
                "Active in this stage"
            } else {
                "Inactive in this stage"
            }
            .to_owned()
        }),
        trace(
            "Effective",
            value.effective.as_deref(),
            value.effective_origin.as_deref(),
        ),
        trace("Base", value.base.as_deref(), value.base_origin.as_deref()),
        value.reason.clone(),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    if !detail.is_empty() {
        rows.children().add(text(&detail).upcast::<Control>());
    }
}

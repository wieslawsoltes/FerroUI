//! Link source declarations to native measurements without inventing matches for ambiguous instances.
use super::{BreakpointOutcome, BreakpointStatus};
use crate::preview_stages::{PreviewStageBreakpointClassKind, PreviewStageBreakpoints};
use ferroui_designer_core::Document;
use ferroui_designer_tools::breakpoints::{BreakpointKind, BreakpointRule};

pub(super) fn read(
    native: &PreviewStageBreakpoints,
    document: &Document,
    rule: &BreakpointRule,
) -> BreakpointOutcome {
    if rule.kind == BreakpointKind::AdaptiveTrigger {
        return state_outcome(native, document, rule);
    }
    let class = rule
        .fields
        .iter()
        .find(|field| field.key == "ClassName")
        .and_then(|field| field.value.as_deref());
    let kind = match rule.kind {
        BreakpointKind::AdaptiveClass => PreviewStageBreakpointClassKind::AdaptiveClass,
        BreakpointKind::AspectRatioClass => PreviewStageBreakpointClassKind::AspectRatioClass,
        BreakpointKind::AdaptiveTrigger => unreachable!("Window triggers are reported separately"),
    };
    let mut matched = native.classes.iter().filter(|row| {
        row.node == Some(rule.node)
            || (row.node.is_none()
                && row.owner == rule.owner
                && std::mem::discriminant(&row.kind) == std::mem::discriminant(&kind)
                && class == Some(row.class_name.as_str()))
    });
    let Some(row) = matched.next().filter(|_| matched.next().is_none()) else {
        return BreakpointOutcome::default();
    };
    let status = match (row.qualified, row.active) {
        (true, true) => BreakpointStatus::Winning,
        (true, false) => BreakpointStatus::Matching,
        (false, _) => BreakpointStatus::Inactive,
    };
    let target = row
        .target
        .map(|id| crate::flow_layout_review::geometry::label(document, id));
    let settings = target
        .into_iter()
        .map(|target| format!("Target {target}"))
        .collect();
    BreakpointOutcome {
        status,
        measured: Some(row.bounds),
        classes: row
            .active
            .then(|| row.class_name.clone())
            .into_iter()
            .collect(),
        settings,
        ..BreakpointOutcome::default()
    }
}

fn state_outcome(
    native: &PreviewStageBreakpoints,
    document: &Document,
    rule: &BreakpointRule,
) -> BreakpointOutcome {
    let threshold = |name| {
        rule.fields
            .iter()
            .find(|field| field.key == name)
            .and_then(|field| field.value.as_ref()?.parse::<f64>().ok())
            .filter(|limit| limit.is_finite() && *limit >= 0.0)
    };
    let mut matched = native
        .groups
        .iter()
        .flat_map(|group| group.triggers.iter().map(move |trigger| (group, trigger)))
        .filter(|(group, trigger)| {
            if let Some(node) = trigger.node {
                return node == rule.node;
            }
            (group.owner == rule.owner || group.node.is_some() && group.node == rule.group)
                && rule.group_name.as_deref() == Some(group.group.as_str())
                && rule.state_name.as_deref() == Some(trigger.state.as_str())
                && trigger.min_width == threshold("MinWindowWidth")
                && trigger.min_height == threshold("MinWindowHeight")
        });
    let Some((group, trigger)) = matched.next().filter(|_| matched.next().is_none()) else {
        return BreakpointOutcome {
            overrides: super::overrides::read(document, rule.state, None),
            ..BreakpointOutcome::default()
        };
    };
    let resolved = group.current.as_deref() == Some(trigger.state.as_str());
    let status = match trigger.qualified {
        Some(true) if resolved && trigger.winning && group.manual.is_none() => {
            BreakpointStatus::Winning
        }
        Some(true) => BreakpointStatus::Matching,
        Some(false) => BreakpointStatus::Inactive,
        None => BreakpointStatus::Unknown,
    };
    let mut settings = Vec::new();
    if let Some(state) = &group.manual {
        settings.push(format!("Stage state override {state}"));
    }
    if let Some(state) = &group.native {
        settings.push(format!("Native precedence selects {state}"));
    }
    if let Some(state) = &group.current {
        settings.push(format!("Effective state {state}"));
    }
    let overrides = super::overrides::read(document, rule.state, Some(group));
    if resolved && overrides.is_empty() {
        settings.extend(group.setters.iter().map(|setter| {
            let target = setter
                .target
                .map(|id| crate::flow_layout_review::geometry::label(document, id));
            match target {
                Some(target) => format!("{target} · {} = {}", setter.property, setter.value),
                None => format!("{} = {}", setter.property, setter.value),
            }
        }));
    }
    BreakpointOutcome {
        status,
        measured: Some(native.viewport),
        classes: Vec::new(),
        settings,
        overrides,
    }
}

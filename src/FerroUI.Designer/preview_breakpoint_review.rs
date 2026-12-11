//! Combine accepted native outcomes with the exact source fields that can be changed.
use crate::{
    PreviewStageBoard, PreviewStageId, PreviewStageInfo, PreviewStageMatrixSize, PreviewStageSize,
    PreviewStageTarget,
};
use ferroui_base::Size;
use ferroui_designer_core::{Ast, Document, NodeId, SourceSpan, TextPatch};
use ferroui_designer_language::{LineIndex, Range};
use ferroui_designer_rsx::RsxProjection;
use ferroui_designer_tools::breakpoints::{
    breakpoints, BreakpointFieldKind, BreakpointKind, BreakpointRule,
};
use serde::{Deserialize, Serialize};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

#[path = "preview_breakpoint_outcome.rs"]
mod native_outcome;
#[path = "preview_breakpoint_overrides.rs"]
mod overrides;
pub use overrides::BreakpointReviewOverride;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BreakpointChange {
    pub rule: String,
    pub field: String,
    pub value: String,
    pub expected_model: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BreakpointReview {
    pub model: String,
    pub uri: String,
    pub rules: Vec<BreakpointReviewRule>,
    pub viewport: PreviewStageSize,
    pub measured: PreviewStageSize,
    pub fixture: Option<String>,
    #[serde(skip)]
    snapshot: Arc<Ast>,
    #[serde(skip)]
    revision: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BreakpointReviewRule {
    pub id: String,
    pub label: String,
    pub owner: String,
    pub kind: BreakpointKind,
    pub scope: &'static str,
    pub status: BreakpointStatus,
    pub condition: String,
    pub group: Option<String>,
    pub measured: Option<PreviewStageSize>,
    pub classes: Vec<String>,
    pub settings: Vec<String>,
    pub source: Option<BreakpointLink>,
    pub fields: Vec<BreakpointReviewField>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub overrides: Vec<BreakpointReviewOverride>,
    #[serde(skip)]
    pub(crate) node: NodeId,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BreakpointStatus {
    Winning,
    Matching,
    Inactive,
    #[default]
    Unknown,
}

impl BreakpointStatus {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Winning => "Active",
            Self::Matching => "Matches",
            Self::Inactive => "Inactive",
            Self::Unknown => "Not realized",
        }
    }
}

#[derive(Clone, Serialize)]
pub struct BreakpointLink {
    pub uri: String,
    pub range: Range,
    #[serde(skip)]
    pub(crate) span: SourceSpan,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BreakpointReviewField {
    pub id: String,
    pub label: String,
    pub kind: &'static str,
    pub value: String,
    pub authored: Option<String>,
    pub minimum: Option<f64>,
    pub allow_infinity: bool,
    pub choices: Vec<String>,
    pub reason: Option<String>,
    pub source: Option<BreakpointLink>,
    pub probes: Vec<PreviewStageMatrixSize>,
    pub probe_reason: Option<String>,
}

#[derive(Default)]
pub(crate) struct BreakpointOutcome {
    pub(crate) status: BreakpointStatus,
    pub(crate) measured: Option<PreviewStageSize>,
    pub(crate) classes: Vec<String>,
    pub(crate) settings: Vec<String>,
    pub(crate) overrides: Vec<BreakpointReviewOverride>,
}

impl PreviewStageBoard {
    /// Review the accepted stage against its source owner's current snapshot.
    pub fn review_breakpoints(
        &self,
        id: PreviewStageId,
        document: &Document,
        source: &str,
        rsx: Option<&RsxProjection<'_>>,
    ) -> Result<BreakpointReview, String> {
        let stage = self.stage(id).ok_or("The preview stage was removed")?;
        if !self.breakpoint_source_is_current(id, document)
            || rsx.map_or(document.source(), RsxProjection::source) != source
        {
            return Err("The breakpoint source changed. Refresh the stage.".into());
        }
        let native = self.preview_breakpoints(id)?;
        if native.revision != document.revision() || !document.is_valid() {
            return Err("The breakpoint source changed. Refresh the stage.".into());
        }
        let mut report = review(&stage, document, source, rsx, |rule| {
            native_outcome::read(&native, document, rule)
        })?;
        report.fixture = native.fixture;
        Ok(report)
    }
}

pub(crate) fn review(
    stage: &PreviewStageInfo,
    document: &Document,
    source: &str,
    rsx: Option<&RsxProjection<'_>>,
    outcome: impl Fn(&BreakpointRule) -> BreakpointOutcome,
) -> Result<BreakpointReview, String> {
    let uri = &stage.configuration.source_uri;
    let index = LineIndex::new(source);
    let link = |source_span: SourceSpan| {
        index.range(source_span).ok().map(|range| BreakpointLink {
            uri: uri.clone(),
            range,
            span: source_span,
        })
    };
    let scope = match &stage.configuration.target {
        PreviewStageTarget::Document => None,
        PreviewStageTarget::Definition { anchor, .. } => Some(anchor.resolve(document)?),
    };
    let rules = breakpoints(document)
        .into_iter()
        .filter(|rule| scope.is_none_or(|scope| inside(document, rule.node, scope)))
        .map(|rule| {
            let mut native = outcome(&rule);
            if rsx.is_some() {
                native.overrides.clear();
            } else {
                for row in &mut native.overrides {
                    row.source = link(row.source_span);
                }
            }
            let is_window = rule.kind == BreakpointKind::AdaptiveTrigger;
            let condition = condition(&rule);
            let rust_span = rsx
                .and_then(|rsx| rsx.breakpoint_source(document.ast().node(rule.node)?.span.start));
            let mapped = rsx.is_none() || rust_span.is_some();
            let rule_source = if rsx.is_some() {
                rust_span
            } else {
                Some(rule.span)
            };
            let fields = rule
                .fields
                .into_iter()
                .map(|field| {
                    let mut probes = Vec::new();
                    let mut probe_reason = None;
                    let value = field.value.unwrap_or_default();
                    if matches!(field.kind, BreakpointFieldKind::Number)
                        && field.authored.is_some()
                        && field.reason.is_none()
                    {
                        if let Ok(limit) = value.parse::<f64>() {
                            let measured = native
                                .measured
                                .map(|size| Size::new(size.width, size.height));
                            match crate::preview_breakpoint_probes::sizes(
                                stage, field.key, limit, measured,
                            ) {
                                Ok(sizes) => probes = sizes,
                                Err(reason) => probe_reason = Some(reason),
                            }
                        }
                    }
                    BreakpointReviewField {
                        id: field.key.to_owned(),
                        label: field.label.to_owned(),
                        kind: match field.kind {
                            BreakpointFieldKind::Number => "number",
                            BreakpointFieldKind::Operator => "choice",
                            BreakpointFieldKind::Class => "text",
                            BreakpointFieldKind::Toggle => "boolean",
                        },
                        value,
                        authored: field.authored,
                        minimum: matches!(field.kind, BreakpointFieldKind::Number)
                            .then_some(if is_window { -1.0 } else { 0.0 }),
                        allow_infinity: field.allow_infinity,
                        choices: field
                            .choices
                            .iter()
                            .map(|choice| (*choice).to_owned())
                            .collect(),
                        reason: field.reason.map(str::to_owned).or_else(|| {
                            (!mapped).then(|| {
                                "Open the authored Rust expression to edit this value".to_owned()
                            })
                        }),
                        source: (if rsx.is_some() { None } else { field.source }).and_then(link),
                        probes,
                        probe_reason,
                    }
                })
                .collect();
            BreakpointReviewRule {
                id: rule.node.to_string(),
                label: rule.label,
                owner: crate::flow_layout_review::geometry::label(document, rule.owner),
                kind: rule.kind,
                scope: if is_window { "viewport" } else { "control" },
                status: native.status,
                condition,
                group: rule.group_name,
                measured: native.measured,
                classes: native.classes,
                settings: native.settings,
                source: rule_source.and_then(link),
                fields,
                overrides: native.overrides,
                node: rule.node,
            }
        })
        .collect::<Vec<_>>();
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    stage.id.hash(&mut hash);
    stage.epoch.hash(&mut hash);
    stage.rendered_revision.hash(&mut hash);
    uri.hash(&mut hash);
    source.hash(&mut hash);
    serde_json::to_string(&rules)
        .map_err(|error| error.to_string())?
        .hash(&mut hash);
    Ok(BreakpointReview {
        model: format!("{:016x}", hash.finish()),
        uri: uri.clone(),
        rules,
        viewport: PreviewStageSize {
            width: stage.configuration.environment.width,
            height: stage.configuration.environment.height,
        },
        measured: stage.layout_size,
        fixture: None,
        snapshot: document.ast_snapshot(),
        revision: document.revision(),
    })
}

fn inside(document: &Document, mut node: NodeId, scope: NodeId) -> bool {
    loop {
        if node == scope {
            return true;
        }
        let Some(parent) = document.ast().node(node).and_then(|node| node.parent) else {
            return false;
        };
        node = parent;
    }
}

fn condition(rule: &BreakpointRule) -> String {
    let fields = &rule.fields;
    let parts = fields
        .iter()
        .filter(|field| field.kind == BreakpointFieldKind::Number && field.authored.is_some())
        .map(|field| {
            let value = field.value.as_deref().unwrap_or("Unavailable");
            if rule.kind == BreakpointKind::AdaptiveTrigger {
                return format!("{} {value}", field.label);
            }
            let operator = fields
                .iter()
                .find(|candidate| candidate.key == format!("{}Operator", field.key))
                .and_then(|candidate| candidate.value.as_deref());
            let symbol = match operator {
                Some("LessThan") => "<",
                Some("LessThanOrEqual") => "≤",
                Some("GreaterThan") => ">",
                Some("GreaterThanOrEqual") => "≥",
                Some("Equal") => "=",
                Some("NotEqual") => "≠",
                _ => "",
            };
            format!("{} {symbol} {value}", field.label)
        })
        .collect::<Vec<_>>();
    if parts.is_empty() {
        "No authored threshold".into()
    } else {
        parts.join(" · ")
    }
}

impl BreakpointReview {
    fn rule_for_change(&self, change: &BreakpointChange) -> Result<&BreakpointReviewRule, String> {
        if change.expected_model != self.model {
            return Err("The breakpoint review changed. Read the current stage again.".into());
        }
        self.rules
            .iter()
            .find(|rule| rule.id == change.rule)
            .ok_or_else(|| "The breakpoint was removed".into())
    }

    fn require_rule_field(rule: &BreakpointReviewRule, field: &str) -> Result<(), String> {
        let field = rule
            .fields
            .iter()
            .find(|row| row.id == field)
            .ok_or("Choose an authored breakpoint field")?;
        if let Some(reason) = &field.reason {
            return Err(reason.clone());
        }
        Ok(())
    }

    /// Validate the accepted field and produce source-preserving XAML replacements.
    pub fn xaml_patches(
        &self,
        document: &Document,
        change: &BreakpointChange,
    ) -> Result<Vec<TextPatch>, String> {
        self.require_snapshot(document)?;
        let rule = self.rule_for_change(change)?;
        if let Some(setter) = rule.overrides.iter().find(|row| row.id == change.field) {
            return setter.patches(document, &change.value);
        }
        Self::require_rule_field(rule, &change.field)?;
        let edits = ferroui_designer_tools::breakpoints::plan_breakpoint_edit(
            document,
            rule.node,
            &change.field,
            Some(&change.value),
        )
        .map_err(|error| error.to_string())?;
        let mut candidate = document.snapshot_without_history();
        candidate
            .apply("Edit breakpoint", edits)
            .map(|change| change.patches)
            .map_err(|error| error.to_string())
    }

    /// Validate the accepted field and preserve all text outside its Rust literal.
    pub fn rust_patches(
        &self,
        document: &Document,
        projection: &RsxProjection<'_>,
        change: &BreakpointChange,
    ) -> Result<Vec<TextPatch>, String> {
        self.require_snapshot(document)?;
        let rule = self.rule_for_change(change)?;
        Self::require_rule_field(rule, &change.field)?;
        let offset = document
            .ast()
            .node(rule.node)
            .ok_or("The breakpoint was removed")?
            .span
            .start;
        if rule.source.as_ref().map(|link| link.span) != projection.breakpoint_source(offset) {
            return Err("The Rust breakpoint moved to another source scope".into());
        }
        projection.plan_breakpoint_edit(document, rule.node, &change.field, Some(&change.value))
    }

    fn require_snapshot(&self, document: &Document) -> Result<(), String> {
        if document.revision() != self.revision
            || !Arc::ptr_eq(&self.snapshot, &document.ast_snapshot())
        {
            Err("The breakpoint source changed. Refresh the stage.".into())
        } else {
            Ok(())
        }
    }
}

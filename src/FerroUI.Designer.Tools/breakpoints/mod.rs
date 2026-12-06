//! Discover and edit the concrete responsive declarations owned by a XAML document.
mod field_definition;
mod fields;
mod names;
mod source;
mod visual_state_setters;

use crate::{error, require, Result, ToolError};
use ferroui_designer_core::{Document, Edit, NodeId, SourceSpan};
use serde::Serialize;

pub use fields::{BreakpointField, BreakpointFieldKind};
pub use visual_state_setters::{
    plan_visual_state_setter_edit, visual_state_setters, VisualStateSetter, VisualStateSetterTarget,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BreakpointKind {
    AdaptiveTrigger,
    AdaptiveClass,
    AspectRatioClass,
}

/// A native breakpoint declaration and the authored owner or definition that contains it.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BreakpointRule {
    pub node: NodeId,
    pub owner: NodeId,
    pub kind: BreakpointKind,
    pub label: String,
    pub span: SourceSpan,
    /// Index among the source elements in the native collection.
    pub ordinal: usize,
    pub group: Option<NodeId>,
    pub state: Option<NodeId>,
    pub behavior: Option<NodeId>,
    pub group_name: Option<String>,
    pub state_name: Option<String>,
    pub source_control: Option<String>,
    pub target_control: Option<String>,
    pub fields: Vec<BreakpointField>,
}

/// Discover responsive declarations in source order without evaluating the app.
pub fn breakpoints(document: &Document) -> Vec<BreakpointRule> {
    if !document.is_valid() {
        return Vec::new();
    }
    document
        .ast()
        .elements()
        .filter_map(|node| source::Declaration::find(document, node.id))
        .map(|declaration| declaration.report(document))
        .collect()
}

/// Resolve one breakpoint from the current source snapshot.
pub fn breakpoint(document: &Document, node: NodeId) -> Option<BreakpointRule> {
    if !document.is_valid() {
        return None;
    }
    source::Declaration::find(document, node).map(|declaration| declaration.report(document))
}

/// Check the declared native type of a responsive behavior container.
pub fn is_responsive_behavior_definition(document: &Document, node: NodeId) -> bool {
    document.is_valid() && source::is_responsive_behavior(document, node)
}

/// Plan one exact literal or reset. The caller owns the source revision and undo transaction.
pub fn plan_breakpoint_edit(
    document: &Document,
    node: NodeId,
    field: &str,
    value: Option<&str>,
) -> Result<Vec<Edit>> {
    require(
        document.is_valid(),
        "Repair the source before editing breakpoints",
    )?;
    let declaration = source::Declaration::find(document, node)
        .ok_or_else(|| ToolError("Select an authored breakpoint declaration".into()))?;
    let edits = fields::plan(document, &declaration, field, value)?;
    if edits.is_empty() {
        return Ok(edits);
    }
    let mut candidate = document.snapshot_without_history();
    candidate
        .apply("Edit breakpoint", edits.clone())
        .map_err(error)?;
    let updated = source::Declaration::find(&candidate, node)
        .ok_or_else(|| ToolError("The edit changed the breakpoint's source identity".into()))?;
    require(
        declaration.identity() == updated.identity(),
        "The edit changed the breakpoint's authored owner",
    )?;
    Ok(edits)
}

#[cfg(test)]
mod tests;

//! Checked source ownership of existing native VisualState setter literals.
mod source;
#[cfg(test)]
mod tests;

use crate::{error, require, Result, ToolError};
use ferroui_designer_core::{Document, Edit, NodeId, SourceSpan, TextPatch};
use serde::Serialize;
use std::collections::BTreeMap;

/// One direct item in the authored state setter collection, in source order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VisualStateSetter {
    pub state: NodeId,
    pub node: NodeId,
    pub ordinal: usize,
    pub span: SourceSpan,
    pub target: Option<VisualStateSetterTarget>,
    /// XML-decoded attribute spelling, which may be an unavailable markup expression.
    pub authored: Option<String>,
    /// Plaintext XAML literal with the escape removed, when the value is expressible as a literal.
    pub value: Option<String>,
    pub value_span: Option<SourceSpan>,
    pub reason: Option<&'static str>,
}

/// The literal target name and native property path, preserving attachment parentheses.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VisualStateSetterTarget {
    pub name: String,
    pub path: String,
}

/// Inspect only the direct setter list in this exact native state.
pub fn visual_state_setters(document: &Document, state: NodeId) -> Result<Vec<VisualStateSetter>> {
    require(
        document.is_valid(),
        "Repair the source before inspecting state setters",
    )?;
    let entries = source::entries(document, state)?;
    let mut counts = BTreeMap::new();
    for entry in &entries {
        if let Some(key) = source::target_key(document, entry) {
            *counts.entry(key).or_insert(0_usize) += 1;
        }
    }
    Ok(entries
        .into_iter()
        .map(|mut entry| {
            if source::target_key(document, &entry).is_some_and(|key| counts[&key] > 1) {
                entry.reason =
                    Some("More than one setter writes this target property in the same state.");
            }
            entry
        })
        .collect())
}

/// Return an exact attribute-value patch after rechecking source ownership and syntax.
/// The native caller must separately prove the mapped property identity and validate its type.
pub fn plan_visual_state_setter_edit(
    document: &Document,
    state: NodeId,
    setter: NodeId,
    value: &str,
) -> Result<Vec<TextPatch>> {
    let before = visual_state_setters(document, state)?
        .into_iter()
        .find(|row| row.node == setter)
        .ok_or_else(|| ToolError("Select an authored setter from this state".into()))?;
    if let Some(reason) = before.reason {
        return Err(ToolError(reason.into()));
    }
    let old = before
        .value
        .as_deref()
        .ok_or_else(|| ToolError("Select an existing literal setter value".into()))?;
    if old == value {
        return Ok(Vec::new());
    }
    require(
        value.chars().all(xml_character),
        "The setter value contains a character that XAML cannot store",
    )?;
    let attribute = source::literal_value_attribute(document, setter)
        .ok_or_else(|| ToolError("The authored setter value changed".into()))?;
    let escaped = if value.starts_with('{') || value.starts_with("\\{") {
        format!("{{}}{value}")
    } else {
        value.to_owned()
    };
    let patches = document
        .plan_attribute_patches(vec![Edit::SetAttribute {
            node: setter,
            name: attribute.name.clone(),
            value: escaped,
        }])
        .map_err(error)?;
    require(
        matches!(patches.as_slice(), [patch] if Some(patch.span) == before.value_span),
        "The candidate would change source outside this setter value",
    )?;
    let mut candidate = document.snapshot_without_history();
    candidate
        .apply_text_patches(
            document.revision(),
            "Edit visual state setter",
            patches.clone(),
        )
        .map_err(error)?;
    let next = visual_state_setters(&candidate, state)?
        .into_iter()
        .find(|row| row.node == setter)
        .ok_or_else(|| ToolError("The candidate changed the setter's source identity".into()))?;
    require(
        next.target == before.target
            && next.ordinal == before.ordinal
            && next.reason.is_none()
            && next.value.as_deref() == Some(value),
        "The candidate did not preserve the setter's target, position, and literal value",
    )?;
    Ok(patches)
}

fn xml_character(value: char) -> bool {
    matches!(value, '\t' | '\r' | '\n' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..='\u{10FFFF}')
}

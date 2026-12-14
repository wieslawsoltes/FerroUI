//! Validate the native threshold, comparison and class literals without evaluating source.
use super::{
    field_definition::{definitions, Definition, CLASS, PSEUDO},
    names::attributes,
    source::Declaration,
};
use crate::{require, Result, ToolError};
use ferroui_designer_core::{Attribute, Document, Edit, MarkupValue, SourceSpan};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BreakpointFieldKind {
    Number,
    Operator,
    Class,
    Toggle,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BreakpointField {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: BreakpointFieldKind,
    /// Canonical authored value or native default. Dynamic values are unknown.
    pub value: Option<String>,
    /// Decoded source spelling, including protected source expressions.
    pub authored: Option<String>,
    pub source: Option<SourceSpan>,
    pub choices: &'static [&'static str],
    pub allow_infinity: bool,
    pub reason: Option<&'static str>,
}

pub(super) fn describe(document: &Document, declaration: &Declaration<'_>) -> Vec<BreakpointField> {
    definitions(declaration.kind)
        .iter()
        .map(|&field| read(document, declaration, field).1)
        .collect()
}

pub(super) fn plan(
    document: &Document,
    declaration: &Declaration<'_>,
    key: &str,
    value: Option<&str>,
) -> Result<Vec<Edit>> {
    let field = definitions(declaration.kind)
        .iter()
        .find(|field| field.key == key)
        .copied()
        .ok_or_else(|| ToolError("This field does not belong to the breakpoint".into()))?;
    let value = value.map(|value| field.normalize(value)).transpose()?;
    let mut edits = Vec::new();
    if let Some(edit) = edit(document, declaration, field, value.as_deref())? {
        edits.push(edit);
    } else {
        return Ok(edits);
    }
    if field.kind == BreakpointFieldKind::Class {
        if let Some(value) = value.as_deref() {
            let (_, toggle) = read(document, declaration, PSEUDO);
            require(
                toggle.reason.is_none(),
                "Resolve the pseudo-class expression in source first",
            )?;
            require(
                value.starts_with(':') == (toggle.value.as_deref() == Some("True")),
                "Pseudo-class tokens must begin with a colon, and ordinary classes must omit it",
            )?;
        }
    } else if field.kind == BreakpointFieldKind::Toggle {
        let (_, class) = read(document, declaration, CLASS);
        require(
            class.reason.is_none(),
            "Resolve the class expression in source first",
        )?;
        if let Some(class) = class.value {
            let token = class.trim_start_matches(':');
            let updated = if value.as_deref() == Some("True") {
                format!(":{token}")
            } else {
                token.to_owned()
            };
            edits.extend(edit(document, declaration, CLASS, Some(&updated))?);
        }
    }
    Ok(edits)
}

fn edit(
    document: &Document,
    declaration: &Declaration<'_>,
    definition: Definition,
    value: Option<&str>,
) -> Result<Option<Edit>> {
    let (attribute, field) = read(document, declaration, definition);
    if let Some(reason) = field.reason {
        return Err(ToolError(reason.into()));
    }
    let node = declaration.node.id;
    Ok(match (attribute, value) {
        (Some(attribute), Some(value)) if field.value.as_deref() != Some(value) => {
            Some(Edit::SetAttribute {
                node,
                name: attribute.name.clone(),
                value: value.into(),
            })
        }
        (None, Some(value)) => Some(Edit::SetAttribute {
            node,
            name: definition.key.into(),
            value: value.into(),
        }),
        (Some(attribute), None) => Some(Edit::RemoveAttribute {
            node,
            name: attribute.name.clone(),
        }),
        _ => None,
    })
}

fn read<'a>(
    document: &Document,
    declaration: &Declaration<'a>,
    definition: Definition,
) -> (Option<&'a Attribute>, BreakpointField) {
    let node = declaration.node;
    let mut result = BreakpointField {
        key: definition.key,
        label: definition.label,
        kind: definition.kind,
        value: None,
        authored: None,
        source: None,
        choices: definition.choices(),
        allow_infinity: definition.default == Some("Infinity"),
        reason: None,
    };
    let family = declaration.family();
    let attributes = attributes(document, node, family, definition.key);
    let name = format!("{}.{}", node.local_name(), definition.key);
    if let Some(slot) = node
        .children
        .iter()
        .filter_map(|&id| document.ast().node(id))
        .find(|child| family.slot(child, &name))
    {
        result.authored = document.source().get(slot.span.range()).map(str::to_owned);
        result.source = Some(slot.span);
        result.reason = Some("This value is authored as a property element. Edit it in source.");
        return (None, result);
    }
    let attribute = match attributes.as_slice() {
        [] => {
            result.value = definition.default.map(str::to_owned);
            return (None, result);
        }
        [attribute] => *attribute,
        _ => {
            result.reason =
                Some("This value has duplicate namespace aliases. Resolve them in source.");
            return (None, result);
        }
    };
    result.authored = Some(attribute.value.clone());
    result.source = Some(attribute.value_span);
    result.value = match MarkupValue::parse(attribute.value.trim_start()) {
        Ok(MarkupValue::Literal(value)) => definition.normalize(&value).ok(),
        _ => None,
    };
    if result.value.is_none() {
        result.reason =
            Some("This value is dynamic or has no supported literal form. Edit it in source.");
    }
    (Some(attribute), result)
}

//! Translate a checked responsive XAML field back to the exact Rust operand.
use crate::animation::syntax::span as source_span;
use crate::blocks::keep_comments;
use crate::literal::Literal;
use crate::RsxBehavior;
use crate::RsxProjection;
use ferroui_designer_animation::{BehaviorAction, BehaviorModel, BehaviorTrigger};
use ferroui_designer_core::{Document, Edit, NodeId, SourceSpan, TextPatch};
use ferroui_designer_tools::breakpoints::{breakpoint, plan_breakpoint_edit, BreakpointFieldKind};
use std::collections::{BTreeMap, BTreeSet};
use syn::{Expr, ExprLit, Lit};

pub(in super::super) fn patch_model(
    behavior: &RsxBehavior,
    source: &str,
    model: &BehaviorModel,
) -> Result<Vec<TextPatch>, String> {
    let (
        BehaviorTrigger::Custom {
            type_name: before,
            properties: previous,
        },
        BehaviorTrigger::Custom {
            type_name: after,
            properties: next,
        },
    ) = (&behavior.model().trigger, &model.trigger)
    else {
        return Err("Change responsive behavior types in Rust source".into());
    };
    if before != after || behavior.actions.len() != model.actions.len() {
        return Err("Change responsive rule collections in Rust source".into());
    }
    let mut patches = Vec::new();
    for (index, key) in ["SourceControl", "TargetControl"].into_iter().enumerate() {
        if previous.get(key) != next.get(key) {
            let span = behavior.trigger.operands[index];
            patches.push(with_comments(
                source,
                span,
                super::render::target(next, key)?,
            )?);
        }
    }
    for index in 0..behavior.actions.len() {
        let (
            BehaviorAction::Custom {
                type_name: before,
                properties: previous,
                ..
            },
            BehaviorAction::Custom {
                type_name: after,
                properties: next,
                ..
            },
        ) = (&behavior.model().actions[index], &model.actions[index])
        else {
            return Err("Change responsive rule types in Rust source".into());
        };
        if before != after {
            return Err("Change responsive rule types in Rust source".into());
        }
        let slots = behavior.actions[index]
            .responsive_operands
            .as_ref()
            .ok_or("Select a breakpoint with mapped Rust literals")?;
        for key in previous.keys().chain(next.keys()).collect::<BTreeSet<_>>() {
            if previous.get(key) == next.get(key) {
                continue;
            }
            let span = *slots
                .get(key.as_str())
                .ok_or("This breakpoint value is not a Rust literal operand")?;
            let patch = if key == "TargetControl" {
                with_comments(source, span, super::render::target(next, key)?)?
            } else {
                let kind = match key.as_str() {
                    "ClassName" => BreakpointFieldKind::Class,
                    "IsPseudoClass" => BreakpointFieldKind::Toggle,
                    key if key.ends_with("Operator") => BreakpointFieldKind::Operator,
                    _ => BreakpointFieldKind::Number,
                };
                patch_operand(source, span, kind, next.get(key).map(String::as_str))?
            };
            patches.push(patch);
        }
    }
    Ok(patches)
}

impl RsxProjection<'_> {
    /// Return the original adaptive or aspect ratio rule at the projected XML element start.
    pub fn breakpoint_source(&self, projected_offset: usize) -> Option<SourceSpan> {
        let markup = self.preview_markup();
        let span = behavior_span(&markup.behavior_sources, projected_offset)?;
        self.traced_breakpoint(span)?;
        Some(span)
    }

    /// Plan exact checked edits to the typed Rust declaration of an accepted projected breakpoint.
    pub fn plan_breakpoint_edit(
        &self,
        current: &Document,
        node: NodeId,
        key: &str,
        value: Option<&str>,
    ) -> Result<Vec<TextPatch>, String> {
        let markup = self.preview_markup();
        if current.source() != markup.source {
            return Err("Use the accepted Rust projection before editing its breakpoint".into());
        }
        let offset = current
            .ast()
            .node(node)
            .ok_or("The breakpoint changed")?
            .span
            .start;
        let authored = behavior_span(&markup.behavior_sources, offset)
            .and_then(|span| self.traced_breakpoint(span))
            .ok_or("Select a breakpoint with mapped Rust literals")?;
        let (owner, behavior, index, slots) = authored;
        let edits =
            plan_breakpoint_edit(current, node, key, value).map_err(|error| error.to_string())?;
        if edits.is_empty() {
            return Ok(Vec::new());
        }
        let mut candidate = current.snapshot_without_history();
        candidate
            .apply("Edit breakpoint", edits.clone())
            .map_err(|error| error.to_string())?;
        let revised = breakpoint(&candidate, node).ok_or("The breakpoint changed")?;
        let mut expected = self
            .nodes
            .iter()
            .enumerate()
            .map(|(owner, _)| {
                self.behaviors(owner)
                    .iter()
                    .map(|item| item.model().clone())
                    .collect::<Vec<BehaviorModel>>()
            })
            .collect::<Vec<_>>();
        let BehaviorAction::Custom { properties, .. } =
            &mut expected[owner][behavior].actions[index]
        else {
            return Err("Choose an authored responsive class".into());
        };
        let mut patches = Vec::new();
        for edit in edits {
            let (field, reset) = match edit {
                Edit::SetAttribute { name, .. } => (name, false),
                Edit::RemoveAttribute { name, .. } => (name, true),
                _ => return Err("This breakpoint change has no mapped Rust literal".into()),
            };
            let value = revised
                .fields
                .iter()
                .find(|item| item.key == field)
                .ok_or("The breakpoint property changed")?;
            let span = *slots
                .get(field.as_str())
                .ok_or("This breakpoint value is not a Rust literal operand")?;
            let canonical = if reset && value.kind == BreakpointFieldKind::Number {
                None
            } else {
                value.value.as_deref()
            };
            patches.push(patch_operand(self.source, span, value.kind, canonical)?);
            if let Some(value) = canonical {
                properties.insert(field, value.into());
            } else {
                properties.remove(&field);
            }
        }
        patches.sort_by_key(|patch| patch.span.start);
        let draft = TextPatch::apply_all(self.source, patches.clone())
            .map_err(|error| error.to_string())?;
        let modules = self.draft_module_sources(&draft)?;
        let projected =
            self.catalog
                .project_with_modules(&draft, self.invocation.start, modules.as_ref())?;
        if self.tree != projected.tree
            || self.omitted_count != projected.omitted_count
            || !projected.matches_behavior_models(&expected)
        {
            return Err(
                "The breakpoint edit changes an unmapped Rust control or declaration".into(),
            );
        }
        Ok(patches)
    }

    fn traced_breakpoint(
        &self,
        span: SourceSpan,
    ) -> Option<(usize, usize, usize, &BTreeMap<&'static str, SourceSpan>)> {
        self.nodes.iter().enumerate().find_map(|(owner, _)| {
            self.behaviors(owner)
                .iter()
                .enumerate()
                .find_map(|(behavior, item)| {
                    item.actions.iter().enumerate().find_map(|(index, action)| {
                        if action.call.span != span {
                            return None;
                        }
                        Some((owner, behavior, index, action.responsive_operands.as_ref()?))
                    })
                })
        })
    }
}

fn patch_operand(
    source: &str,
    span: SourceSpan,
    kind: BreakpointFieldKind,
    value: Option<&str>,
) -> Result<TextPatch, String> {
    if let Some(value) = value.filter(|_| kind == BreakpointFieldKind::Number) {
        let original = source.get(span.range()).ok_or("The Rust operand changed")?;
        let expression = syn::parse_str::<Expr>(original)
            .map_err(|error| format!("The Rust breakpoint operand changed: {error}"))?;
        if let Some(argument) = super::present_threshold(&expression) {
            let (literal, suffix) = match argument {
                Expr::Lit(ExprLit {
                    lit: Lit::Float(number),
                    ..
                }) => (source_span(number), number.suffix()),
                Expr::Path(path) => (source_span(&path.path), ""),
                _ => return Err("The Rust breakpoint has no mapped numeric value".into()),
            };
            let range = SourceSpan::new(span.start + literal.start, span.start + literal.end);
            let mut replacement = number_operand(value)?;
            if value != "Infinity" {
                let token = original
                    .get(literal.range())
                    .ok_or("The Rust breakpoint value changed")?;
                let magnitude = token
                    .strip_suffix(suffix)
                    .ok_or("The Rust breakpoint suffix changed")?;
                replacement.push_str(&token[magnitude.trim_end_matches('_').len()..]);
            }
            return with_comments(source, range, replacement);
        }
    }
    with_comments(source, span, operand(kind, value)?)
}

fn with_comments(source: &str, span: SourceSpan, replacement: String) -> Result<TextPatch, String> {
    let original = source.get(span.range()).ok_or("The Rust operand changed")?;
    Ok(TextPatch {
        span,
        replacement: format!("{}{replacement}", keep_comments(original)?),
    })
}

fn behavior_span(sources: &[(usize, SourceSpan)], offset: usize) -> Option<SourceSpan> {
    let position = sources
        .binary_search_by_key(&offset, |(position, _)| *position)
        .ok()?;
    Some(sources[position].1)
}

pub(super) fn operand(kind: BreakpointFieldKind, value: Option<&str>) -> Result<String, String> {
    match (kind, value) {
        (BreakpointFieldKind::Number, None) => Ok("::core::option::Option::None".into()),
        (BreakpointFieldKind::Number, Some(value)) => Ok(format!(
            "::core::option::Option::Some({})",
            number_operand(value)?,
        )),
        (BreakpointFieldKind::Toggle, Some(value)) => Literal::Bool
            .rust(value)
            .ok_or_else(|| "Choose True or False".into()),
        (BreakpointFieldKind::Operator, Some(value)) => {
            Ok(format!("::ferroui_view::behavior::Comparison::{value}"))
        }
        (BreakpointFieldKind::Class, Some(value)) => Ok(format!("{value:?}")),
        (BreakpointFieldKind::Class, None) => {
            Err("The Rust responsive class builder requires a class token".into())
        }
        _ => Err("This breakpoint has no editable Rust literal".into()),
    }
}

fn number_operand(value: &str) -> Result<String, String> {
    if value == "Infinity" {
        Ok("::core::primitive::f64::INFINITY".into())
    } else {
        Literal::Number
            .rust(value)
            .ok_or_else(|| "Enter a finite breakpoint value".into())
    }
}

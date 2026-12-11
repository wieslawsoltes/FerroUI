//! Classify the original builder fields before changing a native panel's Rust type.
use crate::catalog;
use crate::registered::Class;
use crate::source_edits::{insert_field, merge_insertions};
use crate::{event_setter, RsxProjection};
use ferroui_designer_core::{SourceSpan, TextPatch};
use ferroui_designer_language::PropertyInfo;
use ferroui_designer_tools::panel_conversion_property;
use ferroui_view_syntax::{snake_case, Attribute, Node};
use std::collections::{BTreeMap, BTreeSet};
use syn::ext::IdentExt;

pub(super) fn plan(
    projection: &RsxProjection<'_>,
    index: usize,
    target: &Class,
    values: &[(&str, String)],
) -> Result<Vec<TextPatch>, String> {
    let panel = &projection.nodes[index];
    let from = panel.class.name();
    let to = target.name();
    let source = projection.source;
    let original = source[panel.span.range()]
        .parse()
        .map_err(|_| "Read the current Rust panel tokens first")?;
    let nodes = ferroui_view_syntax::parse(original)
        .map_err(|_| "The Rust panel constructor is ambiguous")?;
    let [Node::Element(element)] = nodes.as_slice() else {
        return Err("Choose one mapped Rust panel constructor".into());
    };
    let leaf = element
        .path
        .segments
        .last()
        .ok_or("The Rust panel type changed")?
        .ident
        .span()
        .byte_range();
    let rename = if element.path.segments.len() == 1 {
        TextPatch {
            span: panel.name,
            replacement: format!("::ferroui_view::prelude::{to}"),
        }
    } else {
        TextPatch {
            span: SourceSpan::new(panel.span.start + leaf.start, panel.span.start + leaf.end),
            replacement: to.into(),
        }
    };
    let mut patches = vec![rename];
    let mut requested = BTreeMap::new();
    for (key, value) in values {
        if !panel_conversion_property(to, key) || requested.insert(*key, value).is_some() {
            return Err(format!(
                "{key} is not a unique layout field for the replacement panel"
            ));
        }
    }
    let from_members = catalog::schema().properties(from, None);
    let to_members = catalog::schema().properties(to, None);
    let mut changed = BTreeSet::new();
    for attribute in &element.attributes {
        let (owner, name) = match attribute {
            Attribute::Value { owner, name, .. } => {
                (owner.as_ref().map(|name| name.unraw().to_string()), name)
            }
            Attribute::Call { name, .. } => (None, name),
        };
        let setter = name.unraw().to_string();
        if owner.is_none() && setter == "children" && panel.child_collection.is_some() {
            continue;
        }
        let key = panel.class.xaml_property(owner.as_deref(), &setter);
        if let Some(key) = key
            .as_ref()
            .filter(|key| panel_conversion_property(from, key))
        {
            let value = requested.get(key.as_str());
            let retained = panel_conversion_property(to, key);
            if (value.is_some() || !retained) && !changed.insert(key.clone()) {
                return Err(format!(
                    "Edit the repeated Rust {key} value before converting the panel"
                ));
            }
            match (retained, value) {
                (true, Some(value)) => {
                    let codec = target
                        .literal(key)
                        .filter(|codec| Some(codec.clone()) == panel.class.literal(key))
                        .ok_or_else(|| {
                            format!("The replacement has no matching Rust literal for {key}")
                        })?;
                    let desired = codec.normalize(value).ok_or_else(|| {
                        format!("Choose a literal {key} value for the replacement panel")
                    })?;
                    let authored = panel
                        .properties
                        .get(key)
                        .and_then(|span| syn::parse_str(&source[span.range()]).ok())
                        .and_then(|expr| codec.read_rust(&expr));
                    if authored.as_ref() != Some(&desired) {
                        patches.push(projection.edit_property(index, key, Some(value))?);
                    }
                }
                (false, _) => patches.push(projection.edit_property(index, key, None)?),
                (true, None) => {}
            }
            continue;
        }
        let same_mapping = key.as_ref().is_some_and(|key| {
            target.xaml_property(owner.as_deref(), &setter).as_ref() == Some(key)
                && target.literal(key) == panel.class.literal(key)
        });
        let common = owner.is_none()
            && (matches!(
                setter.as_str(),
                "styles" | "visual_states" | "state_trigger" | "behaviors" | "transitions" | "key"
            ) || shared_member(&from_members, &to_members, &setter));
        if !same_mapping && !common {
            return Err(format!(
                "The replacement cannot preserve the Rust `{name}` declaration"
            ));
        }
    }
    for (key, value) in requested {
        if changed.contains(key) {
            continue;
        }
        let literal = target
            .literal(key)
            .and_then(|codec| codec.rust(value))
            .ok_or_else(|| format!("Choose a literal {key} value for the replacement panel"))?;
        patches.push(insert_field(
            source,
            panel.open,
            &format!("{}: {literal}", target.setter(key)),
        ));
    }
    merge_insertions(&mut patches);
    Ok(patches)
}

fn shared_member(
    from: &BTreeMap<String, PropertyInfo>,
    to: &BTreeMap<String, PropertyInfo>,
    setter: &str,
) -> bool {
    from.values().any(|member| {
        let name = if member.event {
            event_setter(&member.name)
        } else {
            snake_case(&member.name)
        };
        !member.attached
            && (member.event || !member.read_only)
            && name == setter
            && to.get(&member.name).is_some_and(|replacement| {
                replacement.documentation == member.documentation
                    && replacement.type_name == member.type_name
                    && replacement.event == member.event
            })
    })
}

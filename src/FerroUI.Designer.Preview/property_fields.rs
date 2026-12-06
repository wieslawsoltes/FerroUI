use crate::document::DesignDocument;
use crate::edits::editable_attribute;
use ferroui_base::data::core::ValueTypes;
use ferroui_designer_core::{Attribute, MarkupValue, Node, NodeKind, SourceSpan};
use ferroui_designer_language::{PropertyInfo, Range};
use ferroui_designer_rsx::RsxNode;
use ferroui_designer_tools::{PropertyComponentType, PropertyComponents, PropertyDescriptor, PropertyKind, PropertyRegistry};
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PropertyField {
    name: String,
    group: String,
    kind: &'static str,
    options: Vec<String>,
    authored: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    canvas_text: Option<String>,
    effective: Option<String>,
    origin: Option<String>,
    range: Option<Range>,
    editable: bool,
    can_reset: bool,
    can_bind: bool,
    can_promote: bool,
    can_edit_brush: bool,
    can_record: bool,
    can_trace: bool,
    mixed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    components: Option<PropertyComponents>,
}

impl PropertyField {
    pub(crate) fn runtime(name: &str, origin: &str, effective: String) -> Self {
        Self {
            name: name.into(),
            group: "Runtime".into(),
            kind: "text",
            options: Vec::new(),
            authored: None,
            canvas_text: None,
            effective: Some(effective),
            origin: Some(origin.into()),
            range: None,
            editable: false,
            can_reset: false,
            can_bind: false,
            can_promote: false,
            can_edit_brush: false,
            can_record: false,
            can_trace: true,
            mixed: false,
            components: None,
        }
    }
}

pub(crate) fn intersect(properties: &mut Vec<PropertyField>, other: Vec<PropertyField>) {
    let other: BTreeMap<_, _> = other.into_iter().map(|field| (field.name.clone(), field)).collect();
    properties.retain_mut(|field| {
        let Some(other) = other.get(&field.name) else { return false; };
        if field.kind != other.kind || field.options != other.options { return false; }
        field.mixed |= field.authored != other.authored || field.effective != other.effective;
        field.editable &= other.editable;
        field.can_reset = field.editable && (field.can_reset || other.can_reset);
        field.can_bind = false;
        field.can_promote = false;
        field.can_edit_brush = false;
        field.can_record &= other.can_record;
        field.can_trace = false;
        field.range = None;
        field.canvas_text = None;
        match (&mut field.components, &other.components) {
            (Some(left), Some(right)) if left.shape == right.shape && left.labels == right.labels => {
                if field.mixed {
                    left.values = None;
                    left.percent = false;
                }
            }
            _ => field.components = None,
        }
        if field.mixed {
            field.authored = None;
            field.effective = None;
            field.origin = Some("Mixed selection".into());
        }
        true
    });
}

pub(crate) fn registry() -> &'static PropertyRegistry {
    static REGISTRY: OnceLock<PropertyRegistry> = OnceLock::new();
    REGISTRY.get_or_init(PropertyRegistry::built_in)
}

pub(crate) fn property_fields(
    design: &DesignDocument<'_>,
    node: &Node,
    effective: Vec<ferroui_inspect::PropertyInfo>,
    recordable: impl Fn(&str) -> bool,
) -> Vec<PropertyField> {
    if node.kind != NodeKind::Element {
        return Vec::new();
    }
    let effective: BTreeMap<_, _> = effective
        .into_iter()
        .map(|info| (info.name.clone(), info))
        .collect();
    let mut schema_fields = design.schema().properties(node.local_name(), node.namespace_uri.as_deref());
    let descriptors: BTreeMap<_, _> = registry()
        .descriptors(&design.xaml, node.id)
        .unwrap_or_default()
        .into_iter()
        .map(|descriptor| (descriptor.name.clone(), descriptor))
        .collect();
    for name in descriptors.keys().filter(|name| name.contains('.')) {
        if let Some(info) = member(design, node, name) {
            schema_fields.insert(name.clone(), info);
        }
    }
    for attribute in node.attributes.iter().filter(|attr| !attr.is_namespace()) {
        schema_fields
            .entry(attribute.name.clone())
            .or_insert_with(|| member(design, node, &attribute.name).unwrap_or_default());
    }
    let element_values = object_fields(design, node);
    for name in element_values.keys() {
        schema_fields.entry(name.clone()).or_default();
    }
    let rsx = design.rsx_node(node.id).map(|(_, node)| node);
    schema_fields
        .into_iter()
        .filter_map(|(name, info)| {
            if info.event
                || (name == "Name"
                    && node.xaml_name().is_some()
                    && node.attribute_info("Name").is_none())
            {
                return None;
            }
            let attribute = node.attribute_info(&name);
            let expression = rsx.and_then(|node| node.expressions.get(&name));
            let object = element_values.get(&name);
            let (kind, options) = editor_kind(&name, &info, descriptors.get(&name));
            let addable = can_add(design, node, &name, &info, kind);
            let can_bind = design.rsx.is_none() && object.is_none()
                && name != "Name" && !name.contains(':') && !info.read_only && !info.name.is_empty()
                && (addable || attribute.is_some_and(|attr| attr.namespace_uri.is_none()));
            if attribute.is_none()
                && object.is_none()
                && expression.is_none()
                && !addable
                && !common_readable(&name, &info)
            {
                return None;
            }
            let literal = editable_attribute(design, node, &name);
            let editable = object.is_none() && expression.is_none() && (literal || addable);
            let can_promote = design.rsx.is_none()
                && literal
                && ferroui_designer_tools::component_property_extractable(&design.xaml, node.id, &name);
            let can_edit_brush = design.rsx.is_none() && !info.read_only
                && info.type_name.contains("IBrush") && (object.is_some() || editable);
            let can_record = design.rsx.is_none() && object.is_none() && (editable || can_bind)
                && recordable(&name);
            let runtime = effective.get(&name);
            let origin = if expression.is_some() {
                Some("Rust expression".into())
            } else if object.is_some() {
                Some("Property element".into())
            } else if attribute.is_some() && !literal {
                Some("Source value".into())
            } else {
                runtime.map(|info| info.priority_name())
            };
            let span = expression
                .copied()
                .or_else(|| rsx.and_then(|node| node.properties.get(&name).copied()))
                .or_else(|| attribute.map(|attr| attr.value_span))
                .or_else(|| object.copied());
            let authored = expression
                .and_then(|span| design.source.get(span.range()).map(str::to_owned))
                .or_else(|| attribute.map(|attr| attr.value.clone()));
            let canvas_text = (editable && literal && kind == "text")
                .then(|| canvas_text(design, &info, attribute?, rsx, runtime))
                .flatten();
            let effective = runtime.and_then(|info| ferroui_inspect::display_property_value(&info.value));
            let components = editable.then(|| {
                PropertyComponentType::for_type(&info.type_name)?
                    .describe_components(authored.as_deref(), effective.as_deref())
            }).flatten();
            Some(PropertyField {
                group: category(&name, descriptors.get(&name)),
                name,
                kind,
                options,
                authored,
                canvas_text,
                effective,
                range: span.and_then(|span| design.range(span).ok()),
                origin,
                editable,
                can_reset: editable && literal,
                can_bind,
                can_promote,
                can_edit_brush,
                can_record,
                can_trace: runtime.is_some(),
                mixed: false,
                components,
            })
        })
        .collect()
}

fn canvas_text(
    design: &DesignDocument<'_>,
    info: &PropertyInfo,
    attribute: &Attribute,
    rsx: Option<&RsxNode>,
    runtime: Option<&ferroui_inspect::PropertyInfo>,
) -> Option<String> {
    let name = attribute.name.as_str();
    let text_property = matches!(
        (name, info.type_name.as_str()),
        ("Text" | "Content" | "Header" | "Title", "String" | "Option<String>")
            | ("Content" | "Header", "Option<BoxedValue>")
    );
    if !text_property || info.attached || info.read_only || attribute.value.starts_with("\\{") {
        return None;
    }
    if runtime.is_some_and(|property| {
        property.has_binding
            || property.read_only
            || ValueTypes::normalize(property.value.clone())
                .is_some_and(|value| !value.is::<String>())
    }) {
        return None;
    }
    if design.rsx.is_some() {
        let span = rsx?.properties.get(name)?;
        // The RSX parser already mapped an individual literal operand. Check its
        // token kind so a numeric or boolean codec cannot be edited as text.
        let token = design.source.get(span.range())?;
        let string = token.starts_with('"')
            || token.strip_prefix('r')
                .is_some_and(|raw| raw.trim_start_matches('#').starts_with('"'));
        if !string {
            return None;
        }
    }
    match attribute.markup().ok()? {
        MarkupValue::Literal(text) => Some(text),
        MarkupValue::Extension(_) => None,
    }
}

pub(crate) fn can_add_property(design: &DesignDocument<'_>, node: &Node, name: &str) -> bool {
    let Some(info) = member(design, node, name) else {
        return false;
    };
    let descriptor = if name.contains('.') {
        let Some(descriptor) = registry()
            .descriptors(&design.xaml, node.id)
            .unwrap_or_default()
            .into_iter()
            .find(|field| field.name == name)
        else {
            return false;
        };
        Some(descriptor)
    } else {
        None
    };
    let (kind, _) = editor_kind(name, &info, descriptor.as_ref());
    !object_fields(design, node).contains_key(name) && can_add(design, node, name, &info, kind)
}

fn can_add(
    design: &DesignDocument<'_>,
    node: &Node,
    name: &str,
    info: &PropertyInfo,
    kind: &str,
) -> bool {
    node.kind == NodeKind::Element
        && !info.name.is_empty()
        && !info.event
        && !info.read_only
        && kind != "object"
        && node.attribute_info(name).is_none()
        && !(name == "Name" && node.xaml_name().is_some())
        && !(name == "Content"
            && node
                .children
                .iter()
                .filter_map(|id| design.xaml.ast().node(*id))
                .any(|child| {
                    matches!(child.kind, NodeKind::Element | NodeKind::CData)
                        || child.kind == NodeKind::Text
                            && child
                                .text
                                .as_ref()
                                .is_some_and(|text| !text.trim().is_empty())
                }))
        && design.rsx_node(node.id).is_none_or(|(_, node)| {
            node.supports_literal(name) && !node.expressions.contains_key(name)
        })
}

fn member(design: &DesignDocument<'_>, node: &Node, name: &str) -> Option<PropertyInfo> {
    design.schema().property(node.local_name(), node.namespace_uri.as_deref(), name)
}

pub(crate) fn validate_property_components(design: &DesignDocument<'_>, node: &Node, name: &str, value: &str) -> Result<(), String> {
    if let Some(shape) = member(design, node, name)
        .and_then(|info| PropertyComponentType::for_type(&info.type_name))
    {
        shape.validate_markup(name, value).map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn object_fields(design: &DesignDocument<'_>, node: &Node) -> BTreeMap<String, SourceSpan> {
    node.children
        .iter()
        .filter_map(|child| {
            let child = design.xaml.ast().node(*child)?;
            if child.kind != NodeKind::PropertyElement {
                return None;
            }
            let (owner, name) = child.local_name().split_once('.')?;
            let name = if owner == node.local_name() || member(design, node, name).is_some() {
                name
            } else {
                child.local_name()
            };
            Some((name.to_owned(), child.name_span))
        })
        .collect()
}

fn editor_kind(
    name: &str,
    info: &PropertyInfo,
    descriptor: Option<&PropertyDescriptor>,
) -> (&'static str, Vec<String>) {
    let plain = |kind| (kind, Vec::new());
    match descriptor.map(|descriptor| &descriptor.kind) {
        Some(PropertyKind::Boolean) => plain("boolean"),
        Some(PropertyKind::Number { .. } | PropertyKind::Integer { .. }) => plain("number"),
        Some(PropertyKind::Enum(values)) => ("enum", values.clone()),
        Some(PropertyKind::Color) => plain("color"),
        Some(PropertyKind::Thickness) => plain("thickness"),
        Some(PropertyKind::GridDefinitions | PropertyKind::GridLength) => plain("text"),
        _ => match info.type_name.as_str() {
            "bool" | "Option<bool>" => plain("boolean"),
            "f64" | "f32" | "i32" | "u32" | "i64" | "u64" | "usize" => plain("number"),
            "Color" | "Option<Rc<dyn IBrush>>" => plain("color"),
            "Thickness" | "CornerRadius" => plain("thickness"),
            "String" | "Option<String>" | "FontFamily" | "FontWeight" | "GridLength"
            | "BoxShadows" => plain("text"),
            "Option<BoxedValue>" if matches!(name, "Content" | "Header") => plain("text"),
            "Option<Rc<dyn IImage>>" => plain("text"),
            _ if !info.values.is_empty() => ("enum", info.values.clone()),
            _ if PropertyComponentType::for_type(&info.type_name).is_some() => plain("text"),
            _ => plain("object"),
        },
    }
}

fn category(name: &str, descriptor: Option<&PropertyDescriptor>) -> String {
    if matches!(
        name,
        "Text"
            | "FontFamily"
            | "FontSize"
            | "FontWeight"
            | "FontStyle"
            | "TextAlignment"
            | "TextWrapping"
            | "Foreground"
            | "LetterSpacing"
            | "LineHeight"
    ) {
        return "Typography".into();
    }
    if matches!(
        name,
        "Background"
            | "BorderBrush"
            | "BorderThickness"
            | "CornerRadius"
            | "BoxShadow"
            | "Fill"
            | "Stroke"
            | "StrokeThickness"
    ) {
        return "Appearance".into();
    }
    descriptor
        .map_or("Control", |descriptor| descriptor.category.as_str())
        .into()
}

fn common_readable(name: &str, info: &PropertyInfo) -> bool {
    !info.name.is_empty()
        && matches!(
            name,
            "Width"
                | "Height"
                | "Margin"
                | "Padding"
                | "HorizontalAlignment"
                | "VerticalAlignment"
                | "Background"
                | "BorderBrush"
                | "Fill"
                | "Stroke"
                | "Opacity"
                | "Text"
                | "Content"
                | "FontSize"
                | "Foreground"
                | "Spacing"
        )
}

#[cfg(test)]
#[path = "property_fields_tests.rs"]
mod tests;

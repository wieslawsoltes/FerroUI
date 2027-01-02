//! Sub-millisecond transactional in-place XAML control-tree patching.
//!
//! When a XAML edit only changes literal attributes or leaf text on an unchanged
//! element topology, this module maps each XML element unambiguously to its live
//! `StyledElement`, validates and converts every updated property value up front,
//! and applies only the minimal local-value mutations with full rollback support.
//! Live controls, signals, scroll offsets, text selection, caret positions,
//! item selection, DataContext, NameScopes, and GPU resources survive untouched.

use crate::{PreparedReload, ReloadError};
use ferroui_base::data::core::{TargetTypeConverter, ValueType};
use ferroui_base::data::BindingPriority;
use ferroui_base::media::effects::{Effect, IEffect};
use ferroui_base::media::transformation::TransformOperations;
use ferroui_base::media::{Brush, Color, IBrush, ITransform};
use ferroui_base::utilities::CultureInfo;
use ferroui_base::{
    BoxedValue, CornerRadius, FerroObject, FerroProperty, FerroPropertyRegistry, Ref,
    StyledElement, Thickness, TypeInfo,
};
use ferroui_controls::{ContentControl, ContentPage, Decorator, ItemsControl, Panel, TextBlock};
use ferroui_markup_xaml::diagnostics::XamlSourceInfo;
use ferroui_markup_xaml::FromXamlObject;
use std::any::TypeId;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

const FERROUI_NS: &str = "https://github.com/ferroui";
const XAML_NS: &str = "http://schemas.microsoft.com/winfx/2006/xaml";

/// Configuration for planning an in-place patch against a live root element.
pub(crate) struct PatchContext<'a> {
    /// Allowed root attribute names for component/panel roots, or `None` when
    /// the whole root element is owned (e.g. `ContentReloadTarget`).
    pub owned_root_properties: Option<&'a [&'a str]>,
    /// Owned child slice `(start, len)` on a `Panel` root so application sibling
    /// children outside the XAML-owned range remain untouched.
    pub panel_child_slice: Option<(usize, usize)>,
    /// Whether the root element is a class component (subclass of the XAML tag).
    pub allow_root_subclass: bool,
}

#[derive(Clone)]
enum PatchValue {
    Set(BoxedValue),
    Clear,
}

struct PropertyOp {
    target: Ref<FerroObject>,
    property: &'static FerroProperty,
    next: PatchValue,
    had_local: bool,
    previous: Option<BoxedValue>,
    committed: bool,
}

struct SourceInfoOp {
    target: BoxedValue,
    before: Option<XamlSourceInfo>,
    after: XamlSourceInfo,
    committed: bool,
}

pub(crate) struct InPlaceXamlChange {
    ops: Vec<PropertyOp>,
    source_infos: Vec<SourceInfoOp>,
    source_slot: Rc<RefCell<String>>,
    new_source: String,
}

impl PreparedReload for InPlaceXamlChange {
    fn commit(&mut self) -> Result<(), ReloadError> {
        for op in &mut self.ops {
            let had_local =
                op.property.is_direct() || op.target.value_priority(op.property) == BindingPriority::LocalValue;
            op.had_local = had_local;
            op.previous = had_local.then(|| op.target.get_value_untyped(op.property));
            match &op.next {
                PatchValue::Set(value) => {
                    op.target
                        .set_value_untyped(op.property, value.as_any(), BindingPriority::LocalValue);
                }
                PatchValue::Clear => {
                    op.target.clear_value_untyped(op.property);
                }
            }
            op.committed = true;
        }
        for info in &mut self.source_infos {
            XamlSourceInfo::set_xaml_source_info(&info.target, Some(info.after.clone()));
            info.committed = true;
        }
        crate::note_in_place_patch();
        Ok(())
    }

    fn rollback(&mut self) {
        for info in self.source_infos.iter_mut().rev() {
            if info.committed {
                XamlSourceInfo::set_xaml_source_info(&info.target, info.before.clone());
                info.committed = false;
            }
        }
        for op in self.ops.iter_mut().rev() {
            if !op.committed {
                continue;
            }
            if op.had_local {
                if let Some(previous) = &op.previous {
                    op.target.set_value_untyped(
                        op.property,
                        previous.as_any(),
                        BindingPriority::LocalValue,
                    );
                }
            } else {
                op.target.clear_value_untyped(op.property);
            }
            op.committed = false;
        }
    }

    fn finish(&mut self) {
        *self.source_slot.borrow_mut() = self.new_source.clone();
    }
}

/// Attempts to build a transactional in-place patch for `before_source -> after_source`.
///
/// Returns:
/// - `Ok(Some(change))` when the edit is 100% expressible as validated local-value
///   property patches on the existing live tree.
/// - `Ok(None)` when the edit changes topology, markup extensions, styles/resources,
///   templates, bindings, or unknown/invalid values and should fall back to the full
///   XAML reload pipeline.
/// - `Err(error)` for XML syntax errors or ownership violations (e.g. unowned root edits).
pub(crate) fn try_prepare_in_place(
    live_root: &Ref<StyledElement>,
    before_source: &str,
    after_source: &str,
    source_slot: Rc<RefCell<String>>,
    context: &PatchContext<'_>,
) -> Result<Option<Box<dyn PreparedReload>>, ReloadError> {
    if before_source.is_empty() {
        return Ok(None);
    }
    let after_doc = roxmltree::Document::parse(after_source)
        .map_err(|error| ReloadError::Failed(error.to_string()))?;
    let Ok(before_doc) = roxmltree::Document::parse(before_source) else {
        return Ok(None);
    };

    let old_root = before_doc.root_element();
    let new_root = after_doc.root_element();
    if old_root.tag_name() != new_root.tag_name() {
        return Ok(None);
    }

    let mut ops = Vec::new();
    let mut source_infos = Vec::new();
    let after_stripped = after_source.strip_prefix('\u{feff}').unwrap_or(after_source);
    let bom_offset = after_source.len() - after_stripped.len();
    let revision = ferroui_reload_protocol::fingerprint(after_stripped.as_bytes());
    let mut planner = Planner {
        before_source,
        after_source,
        after_stripped,
        bom_offset,
        revision,
        context,
        ops: &mut ops,
        source_infos: &mut source_infos,
    };

    let admitted = planner.diff_element(live_root, old_root, new_root, true)?;

    if !admitted {
        return Ok(None);
    }

    Ok(Some(Box::new(InPlaceXamlChange {
        ops,
        source_infos,
        source_slot,
        new_source: after_source.to_owned(),
    })))
}

struct Planner<'a> {
    before_source: &'a str,
    after_source: &'a str,
    after_stripped: &'a str,
    bom_offset: usize,
    revision: u64,
    context: &'a PatchContext<'a>,
    ops: &'a mut Vec<PropertyOp>,
    source_infos: &'a mut Vec<SourceInfoOp>,
}

impl<'a> Planner<'a> {
    fn diff_element(
        &mut self,
        live: &Ref<StyledElement>,
        old_node: roxmltree::Node<'_, '_>,
        new_node: roxmltree::Node<'_, '_>,
        is_root: bool,
    ) -> Result<bool, ReloadError> {
        if old_node.tag_name() != new_node.tag_name() {
            return Ok(false);
        }

        let tag_name = old_node.tag_name().name();
        if is_non_patchable_element(tag_name) {
            return Ok(self.before_source[old_node.range()] == self.after_source[new_node.range()]);
        }

        // Verify that the live control matches the XML element's type and declared Name.
        if !matches_live_type(live, tag_name, is_root && self.context.allow_root_subclass) {
            return Ok(false);
        }
        if let Some(expected_name) = declared_name(old_node) {
            if live.name().as_deref() != Some(expected_name) {
                return Ok(false);
            }
        }

        // Compare attributes.
        let old_attrs = collect_attributes(old_node);
        let new_attrs = collect_attributes(new_node);

        let live_obj: Ref<FerroObject> = live.clone().upcast();

        if let Some(existing_info) = XamlSourceInfo::for_object(&live_obj) {
            let offset = new_node.range().start.saturating_sub(self.bom_offset);
            let (line, col) = xml_line_col_after_lt(self.after_stripped, offset);
            let updated = existing_info
                .clone()
                .with_location_and_revision(line, col, self.revision);
            if updated != existing_info {
                self.source_infos.push(SourceInfoOp {
                    target: Rc::new(live_obj.clone()),
                    before: Some(existing_info),
                    after: updated,
                    committed: false,
                });
            }
        }

        // Modified and added attributes.
        for ((ns, name), new_val) in &new_attrs {
            let old_val = old_attrs.get(&(*ns, *name));
            if old_val == Some(new_val) {
                continue;
            }
            if ns.is_some() {
                // Namespace-qualified directives (x:Class, x:Name, x:DataType, hr:Key, d:*, etc.).
                return Ok(false);
            }
            if is_root {
                if let Some(owned) = self.context.owned_root_properties {
                    if !owned.contains(name) {
                        return Err(ReloadError::RestartRequired(
                            "Root assignment changes require an ownership-aware adapter".into(),
                        ));
                    }
                }
            }
            if is_structural_attribute(name) {
                return Ok(false);
            }
            if is_markup_extension(new_val) || old_val.is_some_and(|v| is_markup_extension(v)) {
                return Ok(false);
            }
            let Some(property) = resolve_property(&live_obj, name) else {
                return Ok(false);
            };
            if live_obj.has_local_value_binding(property)
                || live_obj.value_priority(property) == BindingPriority::Animation
            {
                return Ok(false);
            }
            if is_root && self.context.owned_root_properties.is_some() {
                let matches_baseline = match old_val {
                    Some(old) => {
                        live_obj.is_set(property)
                            && convert_xaml_literal(property, unescape_xaml_literal(old))
                                .is_some_and(|expected| expected == live_obj.get_value_untyped(property))
                    }
                    None => !live_obj.is_set(property),
                };
                if !matches_baseline {
                    return Ok(false);
                }
            }
            let literal = unescape_xaml_literal(new_val);
            let Some(converted) = convert_xaml_literal(property, literal) else {
                // Fall back to the full XAML compiler so invalid literals produce canonical diagnostics.
                return Ok(false);
            };
            self.ops.push(PropertyOp {
                target: live_obj.clone(),
                property,
                next: PatchValue::Set(converted),
                had_local: false,
                previous: None,
                committed: false,
            });
        }

        // Removed attributes.
        for ((ns, name), old_val) in &old_attrs {
            if new_attrs.contains_key(&(*ns, *name)) {
                continue;
            }
            if ns.is_some() {
                return Ok(false);
            }
            if is_root {
                if let Some(owned) = self.context.owned_root_properties {
                    if !owned.contains(name) {
                        return Err(ReloadError::RestartRequired(
                            "Root assignment changes require an ownership-aware adapter".into(),
                        ));
                    }
                }
            }
            if is_structural_attribute(name) || is_markup_extension(old_val) {
                return Ok(false);
            }
            let Some(property) = resolve_property(&live_obj, name) else {
                return Ok(false);
            };
            if live_obj.has_local_value_binding(property)
                || live_obj.value_priority(property) == BindingPriority::Animation
            {
                return Ok(false);
            }
            if is_root && self.context.owned_root_properties.is_some() {
                let matches_baseline = live_obj.is_set(property)
                    && convert_xaml_literal(property, unescape_xaml_literal(old_val))
                        .is_some_and(|expected| expected == live_obj.get_value_untyped(property));
                if !matches_baseline {
                    return Ok(false);
                }
            }
            self.ops.push(PropertyOp {
                target: live_obj.clone(),
                property,
                next: PatchValue::Clear,
                had_local: false,
                previous: None,
                committed: false,
            });
        }

        // Partition element children into property elements (`Owner.Member`) vs content elements.
        let (old_props, old_content_children) = partition_children(old_node, tag_name);
        let (new_props, new_content_children) = partition_children(new_node, tag_name);

        // Every non-content property element (Resources, Styles, Templates, Triggers, Effects, etc.)
        // must be byte-identical; otherwise fall back to full reload.
        if old_props.len() != new_props.len() {
            return Ok(false);
        }
        for (old_prop, new_prop) in old_props.iter().zip(&new_props) {
            if self.before_source[old_prop.range()] != self.after_source[new_prop.range()] {
                return Ok(false);
            }
        }

        // Leaf text content check when there are no child elements.
        if old_content_children.is_empty() && new_content_children.is_empty() {
            let old_text = direct_text_content(old_node);
            let new_text = direct_text_content(new_node);
            if old_text != new_text {
                // If `Text` or `Content` is already set via attribute, let full compiler handle conflict.
                if new_attrs.contains_key(&(None, "Text")) || new_attrs.contains_key(&(None, "Content")) {
                    return Ok(false);
                }
                if !plan_leaf_text_op(live, &live_obj, new_text.as_deref(), self.ops) {
                    return Ok(false);
                }
            }
            return Ok(true);
        }

        // Structural change in child element count -> fall back.
        if old_content_children.len() != new_content_children.len() {
            return Ok(false);
        }

        // If mixed text changed around child elements -> fall back.
        if direct_text_content(old_node) != direct_text_content(new_node) {
            return Ok(false);
        }

        // Resolve live children and recurse in lock-step.
        let slice = if is_root { self.context.panel_child_slice } else { None };
        let Some(live_children) = resolve_live_children(live, old_content_children.len(), slice) else {
            if let Some(items_control) = live.cast::<ItemsControl>() {
                if items_control.items().count() == old_content_children.len()
                    && old_content_children
                        .iter()
                        .zip(&new_content_children)
                        .all(|(old_c, new_c)| {
                            self.before_source[old_c.range()] == self.after_source[new_c.range()]
                        })
                {
                    return Ok(true);
                }
            }
            return Ok(false);
        };
        if live_children.len() != old_content_children.len() {
            return Ok(false);
        }

        for ((live_child, old_child), new_child) in live_children
            .iter()
            .zip(old_content_children)
            .zip(new_content_children)
        {
            if !self.diff_element(live_child, old_child, new_child, false)? {
                return Ok(false);
            }
        }

        Ok(true)
    }
}

/// Computes 1-based XML line and UTF-16 column immediately after `<` for an element start byte offset.
fn xml_line_col_after_lt(source: &str, element_start: usize) -> (i32, i32) {
    let target = (element_start + 1).min(source.len());
    let mut line: i32 = 1;
    let mut col: i32 = 1;
    let bytes = source.as_bytes();
    let mut i = 0;
    while i < target {
        if bytes[i] == b'\r' {
            line += 1;
            col = 1;
            if i + 1 < target && bytes[i + 1] == b'\n' {
                i += 2;
            } else {
                i += 1;
            }
        } else if bytes[i] == b'\n' {
            line += 1;
            col = 1;
            i += 1;
        } else {
            let ch = source[i..].chars().next().unwrap();
            col += ch.len_utf16() as i32;
            i += ch.len_utf8();
        }
    }
    (line, col)
}

fn is_non_patchable_element(tag: &str) -> bool {
    matches!(
        tag,
        "ControlTemplate"
            | "DataTemplate"
            | "TreeDataTemplate"
            | "ItemsPanelTemplate"
            | "Style"
            | "Styles"
            | "ControlTheme"
            | "ResourceDictionary"
            | "StyleInclude"
            | "ResourceInclude"
            | "MergeResourceInclude"
            | "Setter"
            | "KeyFrame"
            | "Animation"
            | "VisualState"
            | "VisualStateGroup"
    )
}

fn is_structural_attribute(name: &str) -> bool {
    matches!(
        name,
        "Name"
            | "Classes"
            | "Theme"
            | "Template"
            | "DataContext"
            | "ItemsSource"
            | "ItemTemplate"
            | "ContentTemplate"
            | "ItemsPanel"
    ) || name.starts_with("Classes.")
}

fn is_markup_extension(value: &str) -> bool {
    let trimmed = value.trim_start();
    trimmed.starts_with('{') && !trimmed.starts_with("{}")
}

fn unescape_xaml_literal(value: &str) -> &str {
    value.strip_prefix("{}").unwrap_or(value)
}

fn declared_name<'a, 'input>(node: roxmltree::Node<'a, 'input>) -> Option<&'a str> {
    node.attribute((XAML_NS, "Name"))
        .or_else(|| node.attribute("Name"))
}

fn collect_attributes<'a, 'input>(
    node: roxmltree::Node<'a, 'input>,
) -> BTreeMap<(Option<&'a str>, &'a str), &'a str> {
    let mut map = BTreeMap::new();
    for attr in node.attributes() {
        map.insert((attr.namespace(), attr.name()), attr.value());
    }
    map
}

fn matches_live_type(live: &Ref<StyledElement>, xml_tag: &str, allow_subclass: bool) -> bool {
    let ty = live.get_type();
    if ty.name() == xml_tag {
        return true;
    }
    if allow_subclass {
        let mut current = ty.base_type();
        while let Some(base) = current {
            if base.name() == xml_tag {
                return true;
            }
            current = base.base_type();
        }
    }
    false
}

/// Splits element children into non-content property elements vs content child elements.
/// Explicit `*.Content`, `*.Child`, and `*.Children` property elements with no attributes
/// are unwrapped directly into the content child stream.
fn partition_children<'a, 'input>(
    node: roxmltree::Node<'a, 'input>,
    owner_tag: &str,
) -> (Vec<roxmltree::Node<'a, 'input>>, Vec<roxmltree::Node<'a, 'input>>) {
    let mut property_elements = Vec::new();
    let mut content_children = Vec::new();
    for child in node.children().filter(|n| n.is_element()) {
        let name = child.tag_name().name();
        if let Some((owner, member)) = name.split_once('.') {
            let is_content_wrapper = matches!(member, "Content" | "Child" | "Children")
                && child.attributes().len() == 0
                && child.tag_name().namespace() == Some(FERROUI_NS)
                && (owner == owner_tag
                    || matches!(
                        owner,
                        "ContentControl" | "UserControl" | "ContentPage" | "Decorator" | "Border" | "Panel"
                    ));
            if is_content_wrapper {
                for inner in child.children().filter(|n| n.is_element()) {
                    content_children.push(inner);
                }
            } else {
                property_elements.push(child);
            }
        } else {
            content_children.push(child);
        }
    }
    (property_elements, content_children)
}

fn direct_text_content(node: roxmltree::Node<'_, '_>) -> Option<String> {
    let mut combined = String::new();
    for child in node.children() {
        if child.is_text() {
            if let Some(text) = child.text() {
                combined.push_str(text);
            }
        }
    }
    let trimmed = combined.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn plan_leaf_text_op(
    live: &Ref<StyledElement>,
    live_obj: &Ref<FerroObject>,
    new_text: Option<&str>,
    ops: &mut Vec<PropertyOp>,
) -> bool {
    if live.cast::<TextBlock>().is_some() {
        let prop = TextBlock::text_property().as_property();
        if live_obj.has_local_value_binding(prop) {
            return false;
        }
        let next = match new_text {
            Some(text) => PatchValue::Set(Rc::new(Some(text.to_owned()))),
            None => PatchValue::Clear,
        };
        ops.push(PropertyOp {
            target: live_obj.clone(),
            property: prop,
            next,
            had_local: false,
            previous: None,
            committed: false,
        });
        return true;
    }
    if live.cast::<ContentControl>().is_some() {
        let prop = ContentControl::content_property().as_property();
        if live_obj.has_local_value_binding(prop) {
            return false;
        }
        let next = match new_text {
            Some(text) => {
                let boxed: Option<BoxedValue> = Some(Rc::new(text.to_owned()));
                PatchValue::Set(Rc::new(boxed))
            }
            None => PatchValue::Clear,
        };
        ops.push(PropertyOp {
            target: live_obj.clone(),
            property: prop,
            next,
            had_local: false,
            previous: None,
            committed: false,
        });
        return true;
    }
    false
}

fn resolve_live_children(
    live: &Ref<StyledElement>,
    expected_count: usize,
    panel_slice: Option<(usize, usize)>,
) -> Option<Vec<Ref<StyledElement>>> {
    if let Some(panel) = live.cast::<Panel>() {
        let children = panel.children().to_vec();
        let slice = match panel_slice {
            Some((start, len)) => children.get(start..start + len)?,
            None => children.as_slice(),
        };
        if slice.len() == expected_count {
            return Some(slice.iter().map(|c| c.clone().upcast()).collect());
        }
        return None;
    }
    if let Some(decorator) = live.cast::<Decorator>() {
        let child = decorator.child().map(|c| c.upcast::<StyledElement>());
        let list: Vec<_> = child.into_iter().collect();
        return (list.len() == expected_count).then_some(list);
    }
    if let Some(content_control) = live.cast::<ContentControl>() {
        let child = content_control
            .content()
            .and_then(|value| Ref::<StyledElement>::from_xaml_object(&value));
        let list: Vec<_> = child.into_iter().collect();
        return (list.len() == expected_count).then_some(list);
    }
    if let Some(content_page) = live.cast::<ContentPage>() {
        let child = content_page
            .content()
            .and_then(|value| Ref::<StyledElement>::from_xaml_object(&value));
        let list: Vec<_> = child.into_iter().collect();
        return (list.len() == expected_count).then_some(list);
    }
    if let Some(items_control) = live.cast::<ItemsControl>() {
        let items: Vec<Ref<StyledElement>> = items_control
            .items()
            .to_vec()
            .into_iter()
            .filter_map(|item| item.and_then(|value| Ref::<StyledElement>::from_xaml_object(&value)))
            .collect();
        if items.len() == expected_count {
            return Some(items);
        }
    }
    let logical = live.logical_children().to_vec();
    (logical.len() == expected_count).then_some(logical)
}

/// Resolves a direct/styled property or attached `Owner.Property` on `target`.
pub(crate) fn resolve_property(
    target: &FerroObject,
    attr_name: &str,
) -> Option<&'static FerroProperty> {
    let registry = FerroPropertyRegistry::instance();
    if let Some((owner_name, prop_name)) = attr_name.split_once('.') {
        let owner_type = TypeInfo::find_by_name(owner_name)?;
        let mut current = Some(owner_type);
        while let Some(ty) = current {
            if let Some(prop) = registry
                .get_registered_attached(ty)
                .iter()
                .copied()
                .find(|p| p.name() == prop_name)
            {
                return Some(prop);
            }
            if let Some(prop) = registry
                .get_registered(ty)
                .iter()
                .copied()
                .find(|p| p.name() == prop_name)
            {
                return Some(prop);
            }
            current = ty.base_type();
        }
        return None;
    }
    registry.find_registered_for(target, attr_name)
}

/// Resolves a property on a known `TypeInfo` (supports attached `Owner.Property`).
pub(crate) fn resolve_property_for_type(
    target_type: &'static TypeInfo,
    attr_name: &str,
) -> Option<&'static FerroProperty> {
    let registry = FerroPropertyRegistry::instance();
    if let Some((owner_name, prop_name)) = attr_name.split_once('.') {
        let owner_type = TypeInfo::find_by_name(owner_name)?;
        let mut current = Some(owner_type);
        while let Some(ty) = current {
            if let Some(prop) = registry
                .get_registered_attached(ty)
                .iter()
                .copied()
                .find(|p| p.name() == prop_name)
            {
                return Some(prop);
            }
            if let Some(prop) = registry
                .get_registered(ty)
                .iter()
                .copied()
                .find(|p| p.name() == prop_name)
            {
                return Some(prop);
            }
            current = ty.base_type();
        }
        return None;
    }
    registry.find_registered(target_type, attr_name)
}

/// Converts a XAML literal string into the exact `BoxedValue` storage type of `property`.
pub(crate) fn convert_xaml_literal(
    property: &'static FerroProperty,
    raw: &str,
) -> Option<BoxedValue> {
    let ty = property.property_type();
    let trimmed = raw.trim();

    if ty == TypeId::of::<f64>() {
        if trimmed.eq_ignore_ascii_case("auto") {
            return Some(Rc::new(f64::NAN));
        }
        return trimmed.parse::<f64>().ok().map(|v| Rc::new(v) as BoxedValue);
    }
    if ty == TypeId::of::<f32>() {
        if trimmed.eq_ignore_ascii_case("auto") {
            return Some(Rc::new(f32::NAN));
        }
        return trimmed.parse::<f32>().ok().map(|v| Rc::new(v) as BoxedValue);
    }
    if ty == TypeId::of::<Option<f64>>() {
        if trimmed.eq_ignore_ascii_case("auto") {
            return Some(Rc::new(Some(f64::NAN)));
        }
        return trimmed
            .parse::<f64>()
            .ok()
            .map(|v| Rc::new(Some(v)) as BoxedValue);
    }
    if ty == TypeId::of::<i32>() {
        return trimmed.parse::<i32>().ok().map(|v| Rc::new(v) as BoxedValue);
    }
    if ty == TypeId::of::<u32>() {
        return trimmed.parse::<u32>().ok().map(|v| Rc::new(v) as BoxedValue);
    }
    if ty == TypeId::of::<usize>() {
        return trimmed.parse::<usize>().ok().map(|v| Rc::new(v) as BoxedValue);
    }
    if ty == TypeId::of::<bool>() {
        if trimmed.eq_ignore_ascii_case("true") {
            return Some(Rc::new(true));
        }
        if trimmed.eq_ignore_ascii_case("false") {
            return Some(Rc::new(false));
        }
        return None;
    }
    if ty == TypeId::of::<Option<bool>>() {
        if trimmed.eq_ignore_ascii_case("true") {
            return Some(Rc::new(Some(true)));
        }
        if trimmed.eq_ignore_ascii_case("false") {
            return Some(Rc::new(Some(false)));
        }
        return None;
    }
    if ty == TypeId::of::<String>() {
        return Some(Rc::new(raw.to_owned()));
    }
    if ty == TypeId::of::<Option<String>>() {
        return Some(Rc::new(Some(raw.to_owned())));
    }
    if ty == TypeId::of::<Option<BoxedValue>>() {
        let boxed: Option<BoxedValue> = Some(Rc::new(raw.to_owned()));
        return Some(Rc::new(boxed));
    }
    if ty == TypeId::of::<Thickness>() {
        return Thickness::parse(trimmed).ok().map(|v| Rc::new(v) as BoxedValue);
    }
    if ty == TypeId::of::<CornerRadius>() {
        return CornerRadius::parse(trimmed)
            .ok()
            .map(|v| Rc::new(v) as BoxedValue);
    }
    if ty == TypeId::of::<Color>() {
        return Color::parse(trimmed).ok().map(|v| Rc::new(v) as BoxedValue);
    }
    if ty == TypeId::of::<Option<Rc<dyn IBrush>>>() {
        return Brush::parse(trimmed)
            .ok()
            .map(|b| Rc::new(Some(b)) as BoxedValue);
    }
    if ty == TypeId::of::<Option<Rc<dyn IEffect>>>() {
        return Effect::parse(trimmed)
            .ok()
            .map(|e| Rc::new(Some(e)) as BoxedValue);
    }
    if ty == TypeId::of::<Option<Rc<dyn ITransform>>>() {
        return TransformOperations::parse(trimmed)
            .ok()
            .map(|t| Rc::new(Some(t as Rc<dyn ITransform>)) as BoxedValue);
    }

    // Fallback to FerroUI's registered TargetTypeConverter (enums, GridLength,
    // ColumnDefinitions, RowDefinitions, FontFamily, FontWeight, Cursor, etc.).
    let text: BoxedValue = Rc::new(raw.to_owned());
    let target = ValueType::new(ty, property.property_type_name());
    TargetTypeConverter::get_default_converter()
        .try_convert(Some(&text), target, &CultureInfo::invariant_culture())
        .flatten()
}

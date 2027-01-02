//! Sub-millisecond stateful in-place artboard patching and fallback state restoration
//! for Designer Studio main artboards, comparison stages, and headless IDE previews.
//!
//! Runs identically in debug and release builds without requiring a competing
//! `HotReloadSession` source overlay.

use ferroui_base::data::core::{TargetTypeConverter, ValueType};
use ferroui_base::data::BindingPriority;
use ferroui_base::media::effects::{Effect, IEffect};
use ferroui_base::media::transformation::TransformOperations;
use ferroui_base::media::{Brush, Color, IBrush, ITransform};
use ferroui_base::utilities::{CultureInfo, Decimal};
use ferroui_base::{
    BoxedValue, CornerRadius, FerroObject, FerroProperty, FerroPropertyRegistry, Ref,
    StyledElement, Thickness, TypeInfo, Vector, Visual,
};
use ferroui_controls::primitives::{RangeBase, SelectingItemsControl, ToggleButton};
use ferroui_controls::{
    ComboBox, ContentControl, ContentPage, Decorator, Expander, ItemsControl, NumericUpDown,
    Panel, ScrollViewer, Slider, SplitView, TextBlock, TextBox, TreeViewItem,
};
use ferroui_designer_core::{Document, Node, NodeId, NodeKind};
use ferroui_markup_xaml::diagnostics::XamlSourceInfo;
use ferroui_markup_xaml::FromXamlObject;
use std::any::TypeId;
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;

const XAML_NS: &str = "http://schemas.microsoft.com/winfx/2006/xaml";

#[derive(Clone)]
enum PatchValue {
    Set(BoxedValue),
    Clear,
}

struct PropertyOp {
    target: Ref<FerroObject>,
    property: &'static FerroProperty,
    next: PatchValue,
}

struct SourceInfoOp {
    target: BoxedValue,
    after: XamlSourceInfo,
}

/// Attempts to patch the live control tree hosted inside `host` in place for
/// `before_source -> after_source`.
///
/// Returns `true` when the edit was applied directly to the existing live controls
/// (preserving control identity, scroll offsets, text/selection state, signals, and
/// GPU buffers). Returns `false` when the edit changes topology, markup extensions,
/// styles/resources/templates, structural attributes, or contains an unconvertible
/// literal so the caller can run the canonical full-load pipeline.
pub(crate) fn try_patch_live_tree(
    host: &Ref<ContentControl>,
    before_source: &str,
    after_source: &str,
) -> bool {
    if before_source.is_empty() || before_source == after_source {
        return before_source == after_source && !before_source.is_empty();
    }
    let Some(live_root) = host
        .content()
        .as_ref()
        .and_then(Ref::<StyledElement>::from_xaml_object)
    else {
        return false;
    };
    let Ok(before_doc) = Document::new(before_source) else {
        return false;
    };
    let Ok(after_doc) = Document::new(after_source) else {
        return false;
    };
    if !before_doc.is_valid() || !after_doc.is_valid() {
        return false;
    }

    let after_stripped = after_source.strip_prefix('\u{feff}').unwrap_or(after_source);
    let bom_offset = after_source.len() - after_stripped.len();
    let revision = fnv1a_64(after_stripped.as_bytes());

    let mut ops = Vec::new();
    let mut source_infos = Vec::new();
    let mut planner = Planner {
        before_doc: &before_doc,
        after_doc: &after_doc,
        before_source,
        after_source,
        after_stripped,
        bom_offset,
        revision,
        ops: &mut ops,
        source_infos: &mut source_infos,
    };

    if !planner.diff_node(&live_root, before_doc.ast().root(), after_doc.ast().root()) {
        return false;
    }

    for op in ops {
        match op.next {
            PatchValue::Set(value) => {
                op.target
                    .set_value_untyped(op.property, value.as_any(), BindingPriority::LocalValue);
            }
            PatchValue::Clear => {
                op.target.clear_value_untyped(op.property);
            }
        }
    }
    for info in source_infos {
        XamlSourceInfo::set_xaml_source_info(&info.target, Some(info.after));
    }
    host.invalidate_measure();
    host.invalidate_visual();
    true
}

struct Planner<'a> {
    before_doc: &'a Document,
    after_doc: &'a Document,
    before_source: &'a str,
    after_source: &'a str,
    after_stripped: &'a str,
    bom_offset: usize,
    revision: u64,
    ops: &'a mut Vec<PropertyOp>,
    source_infos: &'a mut Vec<SourceInfoOp>,
}

impl<'a> Planner<'a> {
    fn diff_node(&mut self, live: &Ref<StyledElement>, old_id: NodeId, new_id: NodeId) -> bool {
        let (Some(old_node), Some(new_node)) = (
            self.before_doc.ast().node(old_id),
            self.after_doc.ast().node(new_id),
        ) else {
            return false;
        };
        if old_node.kind != NodeKind::Element
            || new_node.kind != NodeKind::Element
            || old_node.local_name() != new_node.local_name()
            || old_node.namespace_uri != new_node.namespace_uri
        {
            return false;
        }
        let tag = old_node.local_name();
        if is_non_patchable_element(tag) {
            return slice_of(self.before_source, old_node) == slice_of(self.after_source, new_node);
        }
        if live.get_type().name() != tag {
            return false;
        }
        if let Some(expected_name) = old_node.xaml_name() {
            if live.name().as_deref() != Some(expected_name) {
                return false;
            }
        }

        let live_obj: Ref<FerroObject> = live.clone().upcast();
        if let Some(existing_info) = XamlSourceInfo::for_object(&live_obj) {
            let offset = new_node.span.start.saturating_sub(self.bom_offset);
            let (line, col) = xml_line_col_after_lt(self.after_stripped, offset);
            let updated = existing_info
                .clone()
                .with_location_and_revision(line, col, self.revision);
            if updated != existing_info {
                self.source_infos.push(SourceInfoOp {
                    target: Rc::new(live_obj.clone()),
                    after: updated,
                });
            }
        }

        let old_attrs = collect_attributes(old_node);
        let new_attrs = collect_attributes(new_node);

        for ((ns, name), new_val) in &new_attrs {
            let old_val = old_attrs.get(&(ns.clone(), *name));
            if old_val == Some(new_val) {
                continue;
            }
            if ns.is_some()
                || is_structural_attribute(name)
                || is_markup_extension(new_val)
                || old_val.is_some_and(|v| is_markup_extension(v))
            {
                return false;
            }
            let Some(property) = resolve_property(&live_obj, name) else {
                return false;
            };
            if live_obj.has_local_value_binding(property)
                || live_obj.value_priority(property) == BindingPriority::Animation
            {
                return false;
            }
            let literal = unescape_xaml_literal(new_val);
            let Some(converted) = convert_xaml_literal(property, literal) else {
                return false;
            };
            self.ops.push(PropertyOp {
                target: live_obj.clone(),
                property,
                next: PatchValue::Set(converted),
            });
        }

        for ((ns, name), old_val) in &old_attrs {
            if new_attrs.contains_key(&(ns.clone(), *name)) {
                continue;
            }
            if ns.is_some() || is_structural_attribute(name) || is_markup_extension(old_val) {
                return false;
            }
            let Some(property) = resolve_property(&live_obj, name) else {
                return false;
            };
            if live_obj.has_local_value_binding(property)
                || live_obj.value_priority(property) == BindingPriority::Animation
            {
                return false;
            }
            self.ops.push(PropertyOp {
                target: live_obj.clone(),
                property,
                next: PatchValue::Clear,
            });
        }

        let (old_props, old_children) = partition_children(self.before_doc, old_node, tag);
        let (new_props, new_children) = partition_children(self.after_doc, new_node, tag);

        if old_props.len() != new_props.len() {
            return false;
        }
        for (old_prop, new_prop) in old_props.iter().zip(&new_props) {
            if slice_of(self.before_source, old_prop) != slice_of(self.after_source, new_prop) {
                return false;
            }
        }

        if old_children.is_empty() && new_children.is_empty() {
            let old_text = direct_text_content(self.before_doc, old_node);
            let new_text = direct_text_content(self.after_doc, new_node);
            if old_text != new_text {
                if new_attrs.contains_key(&(None, "Text"))
                    || new_attrs.contains_key(&(None, "Content"))
                {
                    return false;
                }
                if !plan_leaf_text_op(live, &live_obj, new_text.as_deref(), self.ops) {
                    return false;
                }
            }
            return true;
        }

        if old_children.len() != new_children.len() {
            return false;
        }
        if direct_text_content(self.before_doc, old_node)
            != direct_text_content(self.after_doc, new_node)
        {
            return false;
        }

        let Some(live_children) = resolve_live_children(live, old_children.len()) else {
            if let Some(items_control) = live.cast::<ItemsControl>() {
                if items_control.items().count() == old_children.len()
                    && old_children.iter().zip(&new_children).all(|(o, n)| {
                        self.before_doc
                            .ast()
                            .node(*o)
                            .zip(self.after_doc.ast().node(*n))
                            .is_some_and(|(on, nn)| {
                                slice_of(self.before_source, on) == slice_of(self.after_source, nn)
                            })
                    })
                {
                    return true;
                }
            }
            return false;
        };

        for ((live_child, old_child), new_child) in live_children
            .iter()
            .zip(old_children)
            .zip(new_children)
        {
            if !self.diff_node(live_child, old_child, new_child) {
                return false;
            }
        }
        true
    }
}

fn slice_of<'a>(source: &'a str, node: &Node) -> &'a str {
    source
        .get(node.span.start..node.span.end)
        .unwrap_or("")
}

fn collect_attributes(node: &Node) -> BTreeMap<(Option<String>, &str), &str> {
    let mut map = BTreeMap::new();
    for attr in &node.attributes {
        if attr.is_namespace() {
            continue;
        }
        let ns = attr
            .namespace_uri
            .as_ref()
            .filter(|uri| !uri.is_empty())
            .cloned();
        let local = attr.name.rsplit(':').next().unwrap_or(&attr.name);
        // Keep prefixed non-default attributes namespace-qualified so directives like x:*, d:* reject cleanly.
        let key_ns = if ns.as_deref() == Some(XAML_NS) || attr.name.contains(':') {
            ns.or_else(|| Some(attr.name.split(':').next().unwrap_or("").to_owned()))
        } else {
            None
        };
        map.insert((key_ns, local), attr.value.as_str());
    }
    map
}

fn partition_children<'a>(
    doc: &'a Document,
    node: &'a Node,
    owner_tag: &str,
) -> (Vec<&'a Node>, Vec<NodeId>) {
    let mut props = Vec::new();
    let mut content = Vec::new();
    for child_id in &node.children {
        let Some(child) = doc.ast().node(*child_id) else {
            continue;
        };
        match child.kind {
            NodeKind::PropertyElement => {
                let local = child.local_name();
                if let Some((owner, member)) = local.split_once('.') {
                    let is_content_wrapper = matches!(member, "Content" | "Child" | "Children")
                        && child.attributes.is_empty()
                        && (owner == owner_tag
                            || matches!(
                                owner,
                                "ContentControl"
                                    | "UserControl"
                                    | "ContentPage"
                                    | "Decorator"
                                    | "Border"
                                    | "Panel"
                            ));
                    if is_content_wrapper {
                        for inner_id in &child.children {
                            if doc
                                .ast()
                                .node(*inner_id)
                                .is_some_and(|n| n.kind == NodeKind::Element)
                            {
                                content.push(*inner_id);
                            }
                        }
                        continue;
                    }
                }
                props.push(child);
            }
            NodeKind::Element => content.push(*child_id),
            _ => {}
        }
    }
    (props, content)
}

fn direct_text_content(doc: &Document, node: &Node) -> Option<String> {
    let mut combined = String::new();
    for child_id in &node.children {
        if let Some(child) = doc.ast().node(*child_id) {
            if matches!(child.kind, NodeKind::Text | NodeKind::CData) {
                if let Some(text) = &child.text {
                    combined.push_str(text);
                }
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
        });
        return true;
    }
    false
}

fn resolve_live_children(
    live: &Ref<StyledElement>,
    expected_count: usize,
) -> Option<Vec<Ref<StyledElement>>> {
    if let Some(panel) = live.cast::<Panel>() {
        let children = panel.children().to_vec();
        if children.len() == expected_count {
            return Some(children.into_iter().map(|c| c.upcast()).collect());
        }
        return None;
    }
    if let Some(decorator) = live.cast::<Decorator>() {
        let list: Vec<_> = decorator
            .child()
            .map(|c| c.upcast::<StyledElement>())
            .into_iter()
            .collect();
        return (list.len() == expected_count).then_some(list);
    }
    if let Some(content_control) = live.cast::<ContentControl>() {
        let list: Vec<_> = content_control
            .content()
            .and_then(|value| Ref::<StyledElement>::from_xaml_object(&value))
            .into_iter()
            .collect();
        return (list.len() == expected_count).then_some(list);
    }
    if let Some(content_page) = live.cast::<ContentPage>() {
        let list: Vec<_> = content_page
            .content()
            .and_then(|value| Ref::<StyledElement>::from_xaml_object(&value))
            .into_iter()
            .collect();
        return (list.len() == expected_count).then_some(list);
    }
    if let Some(items_control) = live.cast::<ItemsControl>() {
        let items: Vec<Ref<StyledElement>> = items_control
            .items()
            .to_vec()
            .into_iter()
            .filter_map(|item| item.and_then(|v| Ref::<StyledElement>::from_xaml_object(&v)))
            .collect();
        if items.len() == expected_count {
            return Some(items);
        }
    }
    let logical = live.logical_children().to_vec();
    (logical.len() == expected_count).then_some(logical)
}

fn resolve_property(target: &FerroObject, attr_name: &str) -> Option<&'static FerroProperty> {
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
    registry.find_registered(target.get_type(), attr_name)
}

fn convert_xaml_literal(property: &'static FerroProperty, text: &str) -> Option<BoxedValue> {
    let ty = property.property_type();
    let trimmed = text.trim();

    if ty == TypeId::of::<Option<String>>() {
        return Some(Rc::new(Some(text.to_owned())));
    }
    if ty == TypeId::of::<String>() {
        return Some(Rc::new(text.to_owned()));
    }
    if ty == TypeId::of::<Option<BoxedValue>>() {
        let boxed: Option<BoxedValue> = Some(Rc::new(text.to_owned()));
        return Some(Rc::new(boxed));
    }
    if ty == TypeId::of::<Option<Rc<dyn IBrush>>>() {
        let brush = Brush::parse(trimmed).ok()?;
        return Some(Rc::new(Some(brush)));
    }
    if ty == TypeId::of::<Rc<dyn IBrush>>() {
        let brush = Brush::parse(trimmed).ok()?;
        return Some(Rc::new(brush));
    }
    if ty == TypeId::of::<Color>() {
        return Some(Rc::new(Color::parse(trimmed).ok()?));
    }
    if ty == TypeId::of::<Option<Color>>() {
        return Some(Rc::new(Some(Color::parse(trimmed).ok()?)));
    }
    if ty == TypeId::of::<Thickness>() {
        return Some(Rc::new(Thickness::parse(trimmed).ok()?));
    }
    if ty == TypeId::of::<CornerRadius>() {
        return Some(Rc::new(CornerRadius::parse(trimmed).ok()?));
    }
    if ty == TypeId::of::<Option<Rc<dyn ITransform>>>() {
        let transform = TransformOperations::parse(trimmed).ok()?;
        let iface: Rc<dyn ITransform> = transform;
        return Some(Rc::new(Some(iface)));
    }
    if ty == TypeId::of::<Option<Rc<dyn IEffect>>>() {
        let effect = Effect::parse(trimmed).ok()?;
        return Some(Rc::new(Some(effect)));
    }

    let boxed_str: BoxedValue = Rc::new(trimmed.to_owned());
    let target = ValueType::new(ty, property.property_type_name());
    let converted = TargetTypeConverter::get_default_converter()
        .try_convert(Some(&boxed_str), target, &CultureInfo::invariant_culture())
        .flatten()?;
    if property.is_valid_value(converted.as_any()) {
        Some(converted)
    } else {
        None
    }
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

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Snapshot of live runtime interactive state captured from an artboard before a
/// structural rebuild and restored onto the replacement tree (without overwriting
/// newly authored attributes or local bindings).
#[derive(Default)]
pub(crate) struct ArtboardStateSnapshot {
    entries: BTreeMap<String, Option<SavedControlState>>,
}

struct SavedControlState {
    kind: &'static TypeInfo,
    scroll: Option<Vector>,
    template_scroll: Option<Vector>,
    text: Option<(Option<String>, i32, i32, i32)>,
    selected_index: Option<i32>,
    is_checked: Option<Option<bool>>,
    slider_value: Option<f64>,
    numeric_value: Option<Option<Decimal>>,
    expander_expanded: Option<bool>,
    split_pane_open: Option<bool>,
    combo_drop_down_open: Option<bool>,
    tree_expanded: Option<bool>,
}

impl ArtboardStateSnapshot {
    pub(crate) fn capture(host: &Ref<ContentControl>) -> Self {
        let Some(root) = host
            .content()
            .as_ref()
            .and_then(Ref::<StyledElement>::from_xaml_object)
        else {
            return Self::default();
        };
        let mut snapshot = Self::default();
        for (key, is_named, element) in collect_artboard_controls(&root) {
            let saved = SavedControlState {
                kind: element.get_type(),
                scroll: element.cast::<ScrollViewer>().map(|sv| sv.offset()),
                template_scroll: is_named
                    .then(|| find_template_scroll_viewer(&element).map(|sv| sv.offset()))
                    .flatten(),
                text: is_named
                    .then(|| {
                        element.cast::<TextBox>().map(|tb| {
                            (
                                tb.text(),
                                tb.caret_index(),
                                tb.selection_start(),
                                tb.selection_end(),
                            )
                        })
                    })
                    .flatten(),
                selected_index: is_named
                    .then(|| {
                        element
                            .cast::<SelectingItemsControl>()
                            .map(|sic| sic.selected_index())
                    })
                    .flatten(),
                is_checked: is_named
                    .then(|| element.cast::<ToggleButton>().map(|tb| tb.is_checked()))
                    .flatten(),
                slider_value: is_named
                    .then(|| element.cast::<Slider>().map(|s| s.value()))
                    .flatten(),
                numeric_value: is_named
                    .then(|| element.cast::<NumericUpDown>().map(|n| n.value()))
                    .flatten(),
                expander_expanded: is_named
                    .then(|| element.cast::<Expander>().map(|e| e.is_expanded()))
                    .flatten(),
                split_pane_open: is_named
                    .then(|| element.cast::<SplitView>().map(|sv| sv.is_pane_open()))
                    .flatten(),
                combo_drop_down_open: is_named
                    .then(|| element.cast::<ComboBox>().map(|cb| cb.is_drop_down_open()))
                    .flatten(),
                tree_expanded: is_named
                    .then(|| element.cast::<TreeViewItem>().map(|t| t.is_expanded()))
                    .flatten(),
            };
            snapshot
                .entries
                .entry(key)
                .and_modify(|slot| *slot = None)
                .or_insert(Some(saved));
        }
        snapshot
    }

    pub(crate) fn restore(&self, host: &Ref<ContentControl>) {
        if self.entries.is_empty() {
            return;
        }
        let Some(root) = host
            .content()
            .as_ref()
            .and_then(Ref::<StyledElement>::from_xaml_object)
        else {
            return;
        };
        let controls = collect_artboard_controls(&root);
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for (key, _, _) in &controls {
            *counts.entry(key.clone()).or_insert(0) += 1;
        }
        for (key, _, element) in controls {
            if counts.get(&key) != Some(&1) {
                continue;
            }
            let Some(Some(saved)) = self.entries.get(&key) else {
                continue;
            };
            if !std::ptr::eq(saved.kind, element.get_type()) {
                continue;
            }
            if let (Some(sv), Some(offset)) = (element.cast::<ScrollViewer>(), saved.scroll) {
                if offset != Vector::ZERO
                    && !sv.is_set(ScrollViewer::offset_property())
                    && !sv.has_local_value_binding(ScrollViewer::offset_property())
                {
                    sv.set_offset(offset);
                }
            }
            if let Some(offset) = saved.template_scroll {
                if offset != Vector::ZERO {
                    if let Some(sv) = find_template_scroll_viewer(&element) {
                        if !sv.is_set(ScrollViewer::offset_property())
                            && !sv.has_local_value_binding(ScrollViewer::offset_property())
                        {
                            sv.set_offset(offset);
                        }
                    }
                }
            }
            if let (Some(tb), Some((text, caret, start, end))) =
                (element.cast::<TextBox>(), &saved.text)
            {
                if !tb.is_set(TextBox::text_property())
                    && !tb.has_local_value_binding(TextBox::text_property())
                {
                    tb.set_text(text.as_deref());
                }
                if tb.text() == *text
                    && !tb.is_set(TextBox::caret_index_property())
                    && !tb.is_set(TextBox::selection_start_property())
                    && !tb.is_set(TextBox::selection_end_property())
                {
                    tb.set_caret_index(*caret);
                    tb.set_selection_start(*start);
                    tb.set_selection_end(*end);
                }
            }
            if let (Some(sic), Some(idx)) = (
                element.cast::<SelectingItemsControl>(),
                saved.selected_index,
            ) {
                if idx >= 0
                    && !sic.is_set(SelectingItemsControl::selected_index_property())
                    && !sic.has_local_value_binding(SelectingItemsControl::selected_index_property())
                    && idx < sic.item_count()
                {
                    sic.set_selected_index(idx);
                }
            }
            if let (Some(toggle), Some(checked)) =
                (element.cast::<ToggleButton>(), saved.is_checked)
            {
                let prop = ToggleButton::is_checked_property();
                if !toggle.is_set(prop) && !toggle.has_local_value_binding(prop) {
                    toggle.set_is_checked(checked);
                }
            }
            if let (Some(slider), Some(value)) = (element.cast::<Slider>(), saved.slider_value) {
                let prop = RangeBase::value_property();
                if !slider.is_set(prop) && !slider.has_local_value_binding(prop) {
                    slider.set_value(prop, value);
                }
            }
            if let (Some(nud), Some(value)) =
                (element.cast::<NumericUpDown>(), saved.numeric_value)
            {
                let prop = NumericUpDown::value_property();
                if !nud.is_set(prop) && !nud.has_local_value_binding(prop) {
                    nud.set_value(prop, value);
                }
            }
            if let (Some(exp), Some(expanded)) =
                (element.cast::<Expander>(), saved.expander_expanded)
            {
                let prop = Expander::is_expanded_property();
                if !exp.is_set(prop) && !exp.has_local_value_binding(prop) {
                    exp.set_is_expanded(expanded);
                }
            }
            if let (Some(sv), Some(open)) = (element.cast::<SplitView>(), saved.split_pane_open) {
                let prop = SplitView::is_pane_open_property();
                if !sv.is_set(prop) && !sv.has_local_value_binding(prop) {
                    sv.set_is_pane_open(open);
                }
            }
            if let (Some(cb), Some(open)) =
                (element.cast::<ComboBox>(), saved.combo_drop_down_open)
            {
                let prop = ComboBox::is_drop_down_open_property();
                if !cb.is_set(prop) && !cb.has_local_value_binding(prop) {
                    cb.set_is_drop_down_open(open);
                }
            }
            if let (Some(item), Some(expanded)) =
                (element.cast::<TreeViewItem>(), saved.tree_expanded)
            {
                let prop = TreeViewItem::is_expanded_property();
                if !item.is_set(prop) && !item.has_local_value_binding(prop) {
                    item.set_is_expanded(expanded);
                }
            }
        }
    }
}

fn collect_artboard_controls(root: &Ref<StyledElement>) -> Vec<(String, bool, Ref<StyledElement>)> {
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    let mut stack = vec![root.clone()];
    while let Some(element) = stack.pop() {
        let addr = &*element as *const StyledElement as usize;
        if !seen.insert(addr) {
            continue;
        }
        if element.templated_parent().is_none() {
            if let Some(name) = element.name().filter(|n| !n.is_empty()) {
                result.push((format!("name:{name}"), true, element.clone()));
            } else if element.cast::<ScrollViewer>().is_some() {
                result.push(("anon:ScrollViewer".to_owned(), false, element.clone()));
            }
        }
        for child in element.logical_children().to_vec() {
            stack.push(child);
        }
    }
    result
}

fn find_template_scroll_viewer(element: &Ref<StyledElement>) -> Option<Ref<ScrollViewer>> {
    if element.cast::<ScrollViewer>().is_some() {
        return None;
    }
    let visual = element.cast::<Visual>()?;
    let mut found = None;
    let mut stack = visual.visual_children().to_vec();
    while let Some(child) = stack.pop() {
        if let Some(styled) = child.cast::<StyledElement>() {
            let owned_by_element = styled
                .templated_parent()
                .is_some_and(|parent| parent.ptr_eq(&element.clone().upcast::<FerroObject>()));
            if !owned_by_element {
                continue;
            }
            if let Some(sv) = styled.cast::<ScrollViewer>() {
                if found.is_some() {
                    return None;
                }
                found = Some(sv);
                continue;
            }
        }
        stack.extend(child.visual_children().to_vec());
    }
    found
}

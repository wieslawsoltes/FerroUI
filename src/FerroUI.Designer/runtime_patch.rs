//! Sub-millisecond stateful in-place artboard patching and fallback state restoration
//! for Designer Studio main artboards, comparison stages, and headless IDE previews.
//!
//! Runs identically in debug and release builds without requiring a competing
//! `HotReloadSession` source overlay.

use ferroui_base::data::core::{TargetTypeConverter, ValueType};
use ferroui_base::data::BindingPriority;
use ferroui_base::media::effects::{Effect, IEffect};
use ferroui_base::media::imaging::Bitmap;
use ferroui_base::media::transformation::TransformOperations;
use ferroui_base::media::{Brush, Color, IBrush, IImage, ITransform};
use ferroui_base::utilities::{CultureInfo, Decimal};
use ferroui_base::{
    AnyValue, BoxedValue, CornerRadius, FerroObject, FerroProperty, FerroPropertyRegistry, Ref,
    StyledElement, Thickness, TypeInfo, Vector, Visual,
};
use ferroui_controls::primitives::{
    HeaderedContentControl, RangeBase, SelectingItemsControl, ToggleButton,
};
use ferroui_controls::{
    ComboBox, ContentControl, ContentPage, Decorator, Expander, ItemsControl, NumericUpDown, Panel,
    ScrollViewer, SelectionMode, Slider, SplitView, TextBlock, TextBox, TreeView, TreeViewItem,
    WindowIcon,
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

/// Attempts to patch the live control tree hosted inside `host` in place for
/// `before_source -> after_source`.
///
/// Returns `true` when the edit was applied directly to the existing live controls
/// (preserving control identity, scroll offsets, text/selection state, signals, and
/// GPU buffers). Returns `false` when the sources are identical (so explicit asset or
/// initialization reloads rebuild), or when the edit changes topology, markup
/// extensions, styles/resources/templates, asset image properties, structural
/// attributes, or contains an unconvertible literal so the caller can run the
/// canonical full-load pipeline.
pub(crate) fn try_patch_live_tree(
    host: &Ref<ContentControl>,
    before_source: &str,
    after_source: &str,
) -> bool {
    // Identical source must NOT short-circuit as an in-place no-op: callers reload
    // unchanged source explicitly when external assets (images, fonts, includes) or
    // fixtures changed on disk.
    if before_source.is_empty() || before_source == after_source {
        return false;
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

    let root_obj: Ref<FerroObject> = live_root.clone().upcast();
    let root_info = XamlSourceInfo::for_object(&root_obj);
    let root_source_uri = root_info
        .as_ref()
        .and_then(|info| info.source_uri().map(|u| u.as_str().to_owned()));
    let root_loader_uri = root_info
        .as_ref()
        .and_then(|info| info.loader_uri().map(str::to_owned));

    let after_stripped = after_source.strip_prefix('\u{feff}').unwrap_or(after_source);
    let bom_offset = after_source.len() - after_stripped.len();
    let revision = fnv1a_64(after_stripped.as_bytes());

    let mut clear_ops = Vec::new();
    let mut set_ops = Vec::new();
    let mut source_infos = Vec::new();
    let mut planner = Planner {
        before_doc: &before_doc,
        after_doc: &after_doc,
        before_source,
        after_source,
        after_stripped,
        bom_offset,
        revision,
        root_source_uri: root_source_uri.as_deref(),
        root_loader_uri: root_loader_uri.as_deref(),
        clear_ops: &mut clear_ops,
        set_ops: &mut set_ops,
        source_infos: &mut source_infos,
    };

    if !planner.diff_node(&live_root, before_doc.ast().root(), after_doc.ast().root(), false) {
        return false;
    }

    // Apply `Clear` ops before `Set` ops so interdependent properties match fresh XAML load order.
    let mut ops = clear_ops;
    ops.extend(set_ops);

    let applied = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        crate::preview_stages::with_runtime_errors("in-place artboard patch", || {
            for op in &mut ops {
                let had_local = op.property.is_direct()
                    || op.target.value_priority(op.property) == BindingPriority::LocalValue;
                op.had_local = had_local;
                op.previous = had_local.then(|| op.target.get_value_untyped(op.property));
                match &op.next {
                    PatchValue::Set(value) => {
                        let inner: &dyn AnyValue = &**value;
                        op.target.set_value_untyped(
                            op.property,
                            inner.as_any(),
                            BindingPriority::LocalValue,
                        );
                    }
                    PatchValue::Clear => {
                        op.target.clear_value_untyped(op.property);
                    }
                }
                op.committed = true;
            }
            for info in &mut source_infos {
                XamlSourceInfo::set_xaml_source_info(&info.target, Some(info.after.clone()));
                info.committed = true;
            }
            Ok(())
        })
    }));

    match applied {
        Ok(Ok(())) => {
            host.invalidate_measure();
            host.invalidate_visual();
            true
        }
        _ => {
            rollback_ops(&ops, &source_infos);
            false
        }
    }
}

fn rollback_ops(ops: &[PropertyOp], source_infos: &[SourceInfoOp]) {
    for info in source_infos.iter().rev() {
        if info.committed {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                XamlSourceInfo::set_xaml_source_info(&info.target, info.before.clone());
            }));
        }
    }
    for op in ops.iter().rev() {
        if !op.committed {
            continue;
        }
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if let Some(prev) = &op.previous {
                let inner: &dyn AnyValue = &**prev;
                op.target.set_value_untyped(
                    op.property,
                    inner.as_any(),
                    BindingPriority::LocalValue,
                );
            } else if !op.property.is_direct() {
                op.target.clear_value_untyped(op.property);
            }
        }));
    }
}

struct Planner<'a> {
    before_doc: &'a Document,
    after_doc: &'a Document,
    before_source: &'a str,
    after_source: &'a str,
    after_stripped: &'a str,
    bom_offset: usize,
    revision: u64,
    root_source_uri: Option<&'a str>,
    root_loader_uri: Option<&'a str>,
    clear_ops: &'a mut Vec<PropertyOp>,
    set_ops: &'a mut Vec<PropertyOp>,
    source_infos: &'a mut Vec<SourceInfoOp>,
}

impl<'a> Planner<'a> {
    fn diff_node(
        &mut self,
        live: &Ref<StyledElement>,
        old_id: NodeId,
        new_id: NodeId,
        inherited_preserve_space: bool,
    ) -> bool {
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
        if collect_namespaces(old_node) != collect_namespaces(new_node) {
            return false;
        }
        let tag = old_node.local_name();
        if is_non_patchable_element(tag) {
            // Require both identical bytes AND identical byte offset so embedded
            // templates/styles never retain stale XamlSourceInfo coordinates.
            return old_node.span.start == new_node.span.start
                && slice_of(self.before_source, old_node)
                    == slice_of(self.after_source, new_node);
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
            if existing_info.source_uri().map(|u| u.as_str()) == self.root_source_uri
                && existing_info.loader_uri() == self.root_loader_uri
            {
                let offset = new_node.span.start.saturating_sub(self.bom_offset);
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
        }

        let old_attrs = collect_attributes(old_node);
        let new_attrs = collect_attributes(new_node);

        let old_preserve = resolve_xml_space(old_node, inherited_preserve_space);
        let new_preserve = resolve_xml_space(new_node, inherited_preserve_space);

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
            if property.is_read_only()
                || is_asset_image_property(property)
                || live_obj.has_local_value_binding(property)
                || live_obj.value_priority(property) == BindingPriority::Animation
            {
                return false;
            }
            let literal = unescape_xaml_literal(new_val);
            let Some(converted) = convert_xaml_literal(property, literal) else {
                return false;
            };
            self.set_ops.push(PropertyOp {
                target: live_obj.clone(),
                property,
                next: PatchValue::Set(converted),
                had_local: false,
                previous: None,
                committed: false,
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
            if property.is_read_only()
                || is_asset_image_property(property)
                || live_obj.has_local_value_binding(property)
                || live_obj.value_priority(property) == BindingPriority::Animation
            {
                return false;
            }
            self.clear_ops.push(PropertyOp {
                target: live_obj.clone(),
                property,
                next: PatchValue::Clear,
                had_local: false,
                previous: None,
                committed: false,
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
            let old_text = direct_text_content(self.before_doc, old_node, old_preserve);
            let new_text = direct_text_content(self.after_doc, new_node, new_preserve);
            if old_text != new_text {
                if new_attrs.contains_key(&(None, "Text"))
                    || new_attrs.contains_key(&(None, "Content"))
                {
                    return false;
                }
                if !plan_leaf_text_op(
                    live,
                    &live_obj,
                    new_text.as_deref(),
                    self.clear_ops,
                    self.set_ops,
                ) {
                    return false;
                }
            }
            return true;
        }

        if old_children.len() != new_children.len() {
            return false;
        }
        if direct_text_content(self.before_doc, old_node, old_preserve)
            != direct_text_content(self.after_doc, new_node, new_preserve)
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
                                on.span.start == nn.span.start
                                    && slice_of(self.before_source, on)
                                        == slice_of(self.after_source, nn)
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
            if !self.diff_node(live_child, old_child, new_child, new_preserve) {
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

fn collect_namespaces(node: &Node) -> BTreeMap<&str, &str> {
    node.attributes
        .iter()
        .filter(|attr| attr.is_namespace())
        .map(|attr| (attr.name.as_str(), attr.value.as_str()))
        .collect()
}

fn resolve_xml_space(node: &Node, inherited: bool) -> bool {
    for attr in &node.attributes {
        if attr.name == "xml:space" {
            return match attr.value.trim() {
                "preserve" => true,
                "default" => false,
                _ => inherited,
            };
        }
    }
    inherited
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
        // Keep prefixed non-default attributes namespace-qualified so directives like x:*, d:*, xml:* reject cleanly.
        let key_ns = if ns.as_deref() == Some(XAML_NS) || attr.name.contains(':') {
            ns.or_else(|| Some(attr.name.split(':').next().unwrap_or("").to_owned()))
        } else {
            None
        };
        map.insert((key_ns, local), attr.value.as_str());
    }
    map
}

fn node_has_non_whitespace_text(doc: &Document, node: &Node) -> bool {
    node.children.iter().any(|child_id| {
        doc.ast().node(*child_id).is_some_and(|child| {
            matches!(child.kind, NodeKind::Text | NodeKind::CData)
                && child.text.as_deref().is_some_and(|t| !t.trim().is_empty())
        })
    })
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
                        && !node_has_non_whitespace_text(doc, child)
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
                        let inner_elements: Vec<NodeId> = child
                            .children
                            .iter()
                            .copied()
                            .filter(|inner_id| {
                                doc.ast()
                                    .node(*inner_id)
                                    .is_some_and(|n| n.kind == NodeKind::Element)
                            })
                            .collect();
                        if !inner_elements.is_empty() {
                            content.extend(inner_elements);
                            continue;
                        }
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

fn normalize_xaml_whitespace(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut pending_space = false;
    for ch in raw.chars() {
        if matches!(ch, ' ' | '\t' | '\r' | '\n') {
            if !out.is_empty() {
                pending_space = true;
            }
        } else {
            if pending_space {
                out.push(' ');
                pending_space = false;
            }
            out.push(ch);
        }
    }
    out
}

fn direct_text_content(doc: &Document, node: &Node, preserve_space: bool) -> Option<String> {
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
    if preserve_space {
        (!combined.is_empty()).then_some(combined)
    } else {
        let normalized = normalize_xaml_whitespace(&combined);
        (!normalized.is_empty()).then_some(normalized)
    }
}

fn plan_leaf_text_op(
    live: &Ref<StyledElement>,
    live_obj: &Ref<FerroObject>,
    new_text: Option<&str>,
    clear_ops: &mut Vec<PropertyOp>,
    set_ops: &mut Vec<PropertyOp>,
) -> bool {
    if live.cast::<TextBlock>().is_some() {
        let prop = TextBlock::text_property().as_property();
        if live_obj.has_local_value_binding(prop)
            || live_obj.value_priority(prop) == BindingPriority::Animation
        {
            return false;
        }
        match new_text {
            Some(text) => set_ops.push(PropertyOp {
                target: live_obj.clone(),
                property: prop,
                next: PatchValue::Set(Rc::new(Some(text.to_owned()))),
                had_local: false,
                previous: None,
                committed: false,
            }),
            None => clear_ops.push(PropertyOp {
                target: live_obj.clone(),
                property: prop,
                next: PatchValue::Clear,
                had_local: false,
                previous: None,
                committed: false,
            }),
        }
        return true;
    }
    if live.cast::<ContentControl>().is_some() {
        let prop = ContentControl::content_property().as_property();
        if live_obj.has_local_value_binding(prop)
            || live_obj.value_priority(prop) == BindingPriority::Animation
        {
            return false;
        }
        match new_text {
            Some(text) => {
                let boxed: Option<BoxedValue> = Some(Rc::new(text.to_owned()));
                set_ops.push(PropertyOp {
                    target: live_obj.clone(),
                    property: prop,
                    next: PatchValue::Set(Rc::new(boxed)),
                    had_local: false,
                    previous: None,
                    committed: false,
                });
            }
            None => clear_ops.push(PropertyOp {
                target: live_obj.clone(),
                property: prop,
                next: PatchValue::Clear,
                had_local: false,
                previous: None,
                committed: false,
            }),
        }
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
        let raw_items = items_control.items().to_vec();
        if raw_items.len() != expected_count {
            return None;
        }
        let items: Vec<Ref<StyledElement>> = raw_items
            .into_iter()
            .filter_map(|item| item.and_then(|v| Ref::<StyledElement>::from_xaml_object(&v)))
            .collect();
        return (items.len() == expected_count).then_some(items);
    }
    let logical = live.logical_children().to_vec();
    (logical.len() == expected_count).then_some(logical)
}

fn is_asset_image_property(property: &'static FerroProperty) -> bool {
    let ty = property.property_type();
    if ty == TypeId::of::<Option<Rc<dyn IImage>>>()
        || ty == TypeId::of::<Rc<dyn IImage>>()
        || ty == TypeId::of::<Option<Rc<Bitmap>>>()
        || ty == TypeId::of::<Rc<Bitmap>>()
        || ty == TypeId::of::<Option<Rc<WindowIcon>>>()
        || ty == TypeId::of::<Rc<WindowIcon>>()
    {
        return true;
    }
    let name = property.property_type_name();
    name.contains("IImage") || name.contains("Bitmap") || name.contains("WindowIcon")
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
            current = ty.base_type();
        }
        if owner_type.is_assignable_from(target.get_type()) {
            let mut current = Some(owner_type);
            while let Some(ty) = current {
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
        }
        return None;
    }
    registry.find_registered(target.get_type(), attr_name)
}

fn parse_xaml_f64(trimmed: &str) -> Option<f64> {
    if trimmed.eq_ignore_ascii_case("NaN") {
        return Some(f64::NAN);
    }
    let (sign, body) = match trimmed.as_bytes().first() {
        Some(b'-') => (-1.0, &trimmed[1..]),
        Some(b'+') => (1.0, &trimmed[1..]),
        _ => (1.0, trimmed),
    };
    if body.eq_ignore_ascii_case("Infinity") || body == "\u{221E}" {
        return Some(sign * f64::INFINITY);
    }
    if body.is_empty()
        || !body
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-'))
    {
        return None;
    }
    trimmed.parse::<f64>().ok()
}

fn convert_xaml_literal(property: &'static FerroProperty, text: &str) -> Option<BoxedValue> {
    let ty = property.property_type();
    let trimmed = text.trim();

    let boxed: BoxedValue = if ty == TypeId::of::<Option<String>>() {
        Rc::new(Some(text.to_owned()))
    } else if ty == TypeId::of::<String>() {
        Rc::new(text.to_owned())
    } else if ty == TypeId::of::<Option<BoxedValue>>() {
        let boxed: Option<BoxedValue> = Some(Rc::new(text.to_owned()));
        Rc::new(boxed)
    } else if ty == TypeId::of::<f64>() {
        Rc::new(parse_xaml_f64(trimmed)?)
    } else if ty == TypeId::of::<Option<f64>>() {
        Rc::new(Some(parse_xaml_f64(trimmed)?))
    } else if ty == TypeId::of::<f32>() {
        Rc::new(parse_xaml_f64(trimmed)? as f32)
    } else if ty == TypeId::of::<Option<f32>>() {
        Rc::new(Some(parse_xaml_f64(trimmed)? as f32))
    } else if ty == TypeId::of::<Option<Rc<dyn IBrush>>>() {
        let brush = Brush::parse(trimmed).ok()?;
        Rc::new(Some(brush))
    } else if ty == TypeId::of::<Rc<dyn IBrush>>() {
        let brush = Brush::parse(trimmed).ok()?;
        Rc::new(brush)
    } else if ty == TypeId::of::<Color>() {
        Rc::new(Color::parse(trimmed).ok()?)
    } else if ty == TypeId::of::<Option<Color>>() {
        Rc::new(Some(Color::parse(trimmed).ok()?))
    } else if ty == TypeId::of::<Thickness>() {
        Rc::new(Thickness::parse(trimmed).ok()?)
    } else if ty == TypeId::of::<CornerRadius>() {
        Rc::new(CornerRadius::parse(trimmed).ok()?)
    } else if ty == TypeId::of::<Option<Rc<dyn ITransform>>>() {
        let transform = TransformOperations::parse(trimmed).ok()?;
        let iface: Rc<dyn ITransform> = transform;
        Rc::new(Some(iface))
    } else if ty == TypeId::of::<Option<Rc<dyn IEffect>>>() {
        let effect = Effect::parse(trimmed).ok()?;
        Rc::new(Some(effect))
    } else {
        let boxed_str: BoxedValue = Rc::new(trimmed.to_owned());
        let target = ValueType::new(ty, property.property_type_name());
        TargetTypeConverter::get_default_converter()
            .try_convert(Some(&boxed_str), target, &CultureInfo::invariant_culture())
            .flatten()?
    };

    let inner: &dyn AnyValue = &*boxed;
    if property.is_valid_value(inner.as_any()) {
        Some(boxed)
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
    value.trim_start().strip_prefix("{}").unwrap_or(value)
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

fn has_runtime_property_write(object: &FerroObject, property: &'static FerroProperty) -> bool {
    object.value_priority(property) == BindingPriority::LocalValue
        || object.value_is_overridden(property)
}

fn unique_index(items: &[Option<BoxedValue>], value: &Option<BoxedValue>) -> Option<i32> {
    let mut matches = items.iter().enumerate().filter(|(_, item)| *item == value);
    let index = matches.next()?.0;
    if matches.next().is_some() {
        None
    } else {
        i32::try_from(index).ok()
    }
}

fn control_item_label(element: &Ref<StyledElement>) -> Option<String> {
    if let Some(name) = element.name().filter(|n| !n.is_empty()) {
        return Some(name);
    }
    if let Some(headered) = element.cast::<HeaderedContentControl>() {
        if let Some(s) = headered
            .header()
            .and_then(|v| v.downcast_ref::<String>().cloned())
        {
            return Some(s);
        }
    }
    if let Some(tvi) = element.cast::<TreeViewItem>() {
        if let Some(s) = tvi
            .header()
            .and_then(|v| v.downcast_ref::<String>().cloned())
        {
            return Some(s);
        }
    }
    if let Some(content) = element.cast::<ContentControl>() {
        if let Some(s) = content
            .content()
            .and_then(|v| v.downcast_ref::<String>().cloned())
        {
            return Some(s);
        }
    }
    None
}

fn item_element_type(item: &Option<BoxedValue>) -> Option<&'static TypeInfo> {
    item.as_ref()
        .and_then(Ref::<StyledElement>::from_xaml_object)
        .map(|el| el.get_type())
}

enum SelectionItemKey {
    Value(Option<BoxedValue>),
    Control {
        type_info: &'static TypeInfo,
        label: Option<String>,
        index: usize,
        total: usize,
        all_types: Vec<Option<&'static TypeInfo>>,
    },
}

impl SelectionItemKey {
    fn capture(items: &[Option<BoxedValue>], target: &Option<BoxedValue>) -> Option<Self> {
        if let Some(boxed) = target {
            if let Some(el) = Ref::<StyledElement>::from_xaml_object(boxed) {
                let index = items.iter().position(|it| it == target)?;
                let type_info = el.get_type();
                let label = control_item_label(&el);
                if let Some(ref lbl) = label {
                    let count = items
                        .iter()
                        .filter(|it| {
                            it.as_ref()
                                .and_then(Ref::<StyledElement>::from_xaml_object)
                                .is_some_and(|other| {
                                    std::ptr::eq(other.get_type(), type_info)
                                        && control_item_label(&other).as_deref()
                                            == Some(lbl.as_str())
                                })
                        })
                        .count();
                    if count == 1 {
                        return Some(Self::Control {
                            type_info,
                            label,
                            index,
                            total: items.len(),
                            all_types: items.iter().map(item_element_type).collect(),
                        });
                    }
                }
                return Some(Self::Control {
                    type_info,
                    label: None,
                    index,
                    total: items.len(),
                    all_types: items.iter().map(item_element_type).collect(),
                });
            }
        }
        unique_index(items, target)?;
        Some(Self::Value(target.clone()))
    }

    fn resolve_index(&self, items: &[Option<BoxedValue>]) -> Option<i32> {
        match self {
            Self::Value(value) => unique_index(items, value),
            Self::Control {
                type_info,
                label,
                index,
                total,
                all_types,
            } => {
                if let Some(lbl) = label {
                    let mut matches = items.iter().enumerate().filter(|(_, it)| {
                        it.as_ref()
                            .and_then(Ref::<StyledElement>::from_xaml_object)
                            .is_some_and(|el| {
                                std::ptr::eq(el.get_type(), *type_info)
                                    && control_item_label(&el).as_deref() == Some(lbl.as_str())
                            })
                    });
                    let found = matches.next()?.0;
                    if matches.next().is_some() {
                        return None;
                    }
                    return i32::try_from(found).ok();
                }
                if items.len() == *total
                    && items.iter().zip(all_types).all(|(item, expected)| {
                        match (item_element_type(item), expected) {
                            (Some(a), Some(b)) => std::ptr::eq(a, *b),
                            (None, None) => true,
                            _ => false,
                        }
                    })
                    && *index < items.len()
                {
                    return i32::try_from(*index).ok();
                }
                None
            }
        }
    }
}

struct SavedSelectionState {
    items: Vec<SelectionItemKey>,
    anchor: Option<SelectionItemKey>,
    mode: SelectionMode,
}

impl SavedSelectionState {
    fn capture(control: &SelectingItemsControl) -> Option<Self> {
        let model = control.selection();
        model.as_internal_selection_model()?;
        let items: Vec<_> = control.items_view().iter().collect();
        let selected: Vec<SelectionItemKey> = model
            .selected_items()
            .iter()
            .filter_map(|item| SelectionItemKey::capture(&items, &item))
            .collect();
        if selected.is_empty() {
            return None;
        }
        let anchor = usize::try_from(model.anchor_index())
            .ok()
            .and_then(|index| items.get(index))
            .and_then(|item| SelectionItemKey::capture(&items, item));
        Some(Self {
            items: selected,
            anchor,
            mode: control.selection_mode(),
        })
    }

    fn restore(
        &self,
        control: &SelectingItemsControl,
        before: Option<&Document>,
        after: Option<&Document>,
        name: &str,
    ) {
        let model = control.selection();
        if model.as_internal_selection_model().is_none() || self.mode != control.selection_mode() {
            return;
        }
        let default_always_selected = self.mode.contains(SelectionMode::ALWAYS_SELECTED)
            && model.count() == 1
            && model.selected_index() == 0;
        if model.count() != 0 && !default_always_selected {
            return;
        }
        let properties = [
            SelectingItemsControl::selected_index_property().as_property(),
            SelectingItemsControl::selected_item_property().as_property(),
            SelectingItemsControl::selected_items_property().as_property(),
            SelectingItemsControl::selection_property().as_property(),
            SelectingItemsControl::selected_value_property().as_property(),
            SelectingItemsControl::selected_value_binding_property().as_property(),
        ];
        for property in properties {
            let allow_auto_set = default_always_selected
                && (std::ptr::eq(
                    property,
                    SelectingItemsControl::selected_index_property().as_property(),
                ) || std::ptr::eq(
                    property,
                    SelectingItemsControl::selected_item_property().as_property(),
                ) || std::ptr::eq(
                    property,
                    SelectingItemsControl::selected_value_property().as_property(),
                ));
            if control.has_local_value_binding(property)
                || (!allow_auto_set && control.is_set(property))
                || authored_attr(after, name, property.name()).is_some()
                || !authored_unchanged_unbound(before, after, name, property.name())
            {
                return;
            }
        }
        if let Some(combo) = control.to_ref().cast::<ComboBox>() {
            let text_prop = ComboBox::text_property();
            if combo.has_local_value_binding(text_prop)
                || authored_attr(after, name, "Text").is_some()
                || !authored_unchanged_unbound(before, after, name, "Text")
            {
                return;
            }
        }
        let items: Vec<_> = control.items_view().iter().collect();
        let indexes: Vec<_> = self
            .items
            .iter()
            .filter_map(|item| item.resolve_index(&items))
            .collect();
        if indexes.is_empty() {
            return;
        }
        struct EndBatch(Rc<dyn ferroui_controls::selection::ISelectionModel>);
        impl Drop for EndBatch {
            fn drop(&mut self) {
                self.0.end_batch_update();
            }
        }
        model.begin_batch_update();
        let _batch = EndBatch(model.clone());
        if default_always_selected {
            model.clear();
        }
        for index in indexes {
            model.select(index);
        }
        if let Some(index) = self
            .anchor
            .as_ref()
            .and_then(|anchor| anchor.resolve_index(&items))
        {
            model.set_anchor_index(index);
        }
    }
}

fn collect_tree_items(tree: &TreeView) -> Vec<Option<BoxedValue>> {
    let mut out = Vec::new();
    let mut visited = HashSet::new();
    let mut stack: Vec<Option<BoxedValue>> = tree.items_view().iter().collect();
    stack.reverse();
    while let Some(item) = stack.pop() {
        if let Some(ref boxed) = item {
            if let Some(tvi) = Ref::<TreeViewItem>::from_xaml_object(boxed) {
                let ptr = &*tvi as *const TreeViewItem as usize;
                if !visited.insert(ptr) {
                    continue;
                }
                let children: Vec<Option<BoxedValue>> = tvi.items_view().iter().collect();
                for child in children.into_iter().rev() {
                    stack.push(child);
                }
            }
        }
        out.push(item);
    }
    out
}

struct SavedTreeSelectionState {
    mode: SelectionMode,
    selected_item: Option<SelectionItemKey>,
    selected_items: Vec<SelectionItemKey>,
}

impl SavedTreeSelectionState {
    fn capture(tree: &TreeView) -> Option<Self> {
        let selected_item = tree.selected_item();
        let selected_items: Vec<Option<BoxedValue>> = tree.selected_items().to_vec();
        if selected_item.is_none() && selected_items.is_empty() {
            return None;
        }
        let items = collect_tree_items(tree);
        let captured_items: Vec<SelectionItemKey> = selected_items
            .iter()
            .filter_map(|item| SelectionItemKey::capture(&items, item))
            .collect();
        let captured_single =
            selected_item.and_then(|item| SelectionItemKey::capture(&items, &Some(item)));
        if captured_single.is_none() && captured_items.is_empty() {
            return None;
        }
        Some(Self {
            mode: tree.selection_mode(),
            selected_item: captured_single,
            selected_items: captured_items,
        })
    }

    fn restore(
        &self,
        tree: &TreeView,
        before: Option<&Document>,
        after: Option<&Document>,
        name: &str,
    ) {
        for property in [
            TreeView::selected_item_property().as_property(),
            TreeView::selected_items_property().as_property(),
        ] {
            if tree.has_local_value_binding(property)
                || authored_attr(after, name, property.name()).is_some()
                || !authored_unchanged_unbound(before, after, name, property.name())
            {
                return;
            }
        }
        if tree.selection_mode() != self.mode
            || tree.selected_item().is_some()
            || !tree.selected_items().is_empty()
        {
            return;
        }
        let items = collect_tree_items(tree);
        if self.mode.contains(SelectionMode::MULTIPLE) || self.selected_items.len() > 1 {
            let list = tree.selected_items();
            for key in &self.selected_items {
                if let Some(idx) = key
                    .resolve_index(&items)
                    .and_then(|i| usize::try_from(i).ok())
                {
                    if let Some(item) = items.get(idx) {
                        list.add(item.clone());
                    }
                }
            }
            return;
        }
        if let Some(key) = self
            .selected_item
            .as_ref()
            .or_else(|| self.selected_items.first())
        {
            if let Some(idx) = key
                .resolve_index(&items)
                .and_then(|i| usize::try_from(i).ok())
            {
                if let Some(Some(item)) = items.get(idx) {
                    tree.set_selected_item(Some(item.clone()));
                }
            }
        }
    }
}

fn authored_attr<'a>(doc: Option<&'a Document>, name: &str, attr_name: &str) -> Option<&'a str> {
    if name.is_empty() {
        return None;
    }
    let doc = doc?;
    let mut matches = doc
        .ast()
        .elements()
        .filter(|node| node.xaml_name() == Some(name));
    let node = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    node.attributes
        .iter()
        .find(|attr| !attr.is_namespace() && attr.name == attr_name)
        .map(|attr| attr.value.as_str())
}

fn authored_unchanged_unbound(
    before: Option<&Document>,
    after: Option<&Document>,
    name: &str,
    attr_name: &str,
) -> bool {
    let old = authored_attr(before, name, attr_name);
    let new = authored_attr(after, name, attr_name);
    old == new && !new.is_some_and(is_markup_extension)
}

fn anonymous_scroll_offset_unchanged_unbound(
    before: Option<&Document>,
    after: Option<&Document>,
) -> bool {
    fn extract<'a>(doc: Option<&'a Document>) -> Option<Option<&'a str>> {
        let doc = doc?;
        let mut found = Vec::new();
        for node in doc.ast().elements() {
            if node.local_name() != "ScrollViewer" || node.xaml_name().is_some() {
                continue;
            }
            let offset = node
                .attributes
                .iter()
                .find(|a| !a.is_namespace() && a.name == "Offset")
                .map(|a| a.value.as_str());
            found.push(offset);
        }
        if found.len() <= 1 {
            Some(found.into_iter().next().flatten())
        } else {
            None
        }
    }
    let (Some(old), Some(new)) = (extract(before), extract(after)) else {
        return false;
    };
    old == new && !new.is_some_and(is_markup_extension)
}

/// Snapshot of live runtime interactive state captured from an artboard before a
/// structural rebuild and restored onto the replacement tree (without overwriting
/// newly authored attributes, local bindings, or stamping untouched styled controls).
#[derive(Default)]
pub(crate) struct ArtboardStateSnapshot {
    before_source: String,
    entries: BTreeMap<String, Option<SavedControlState>>,
}

struct SavedControlState {
    kind: &'static TypeInfo,
    name: String,
    scroll: Option<Vector>,
    template_scroll: Option<Vector>,
    text: Option<(Option<String>, i32, i32, i32)>,
    selection: Option<SavedSelectionState>,
    tree_selection: Option<SavedTreeSelectionState>,
    is_checked: Option<Option<bool>>,
    slider_value: Option<f64>,
    numeric_value: Option<Option<Decimal>>,
    expander_expanded: Option<bool>,
    split_pane_open: Option<bool>,
    combo_drop_down_open: Option<bool>,
    tree_expanded: Option<bool>,
}

impl ArtboardStateSnapshot {
    pub(crate) fn capture(host: &Ref<ContentControl>, before_source: &str) -> Self {
        if before_source.is_empty() {
            return Self::default();
        }
        let Some(root) = host
            .content()
            .as_ref()
            .and_then(Ref::<StyledElement>::from_xaml_object)
        else {
            return Self::default();
        };
        let mut snapshot = Self {
            before_source: before_source.to_owned(),
            entries: BTreeMap::new(),
        };
        for (key, name, element) in collect_artboard_controls(&root) {
            let is_named = !name.is_empty();
            let saved = SavedControlState {
                kind: element.get_type(),
                name,
                scroll: element.cast::<ScrollViewer>().and_then(|sv| {
                    let offset = sv.offset();
                    (offset != Vector::ZERO
                        || has_runtime_property_write(
                            sv.upcast_ref(),
                            ScrollViewer::offset_property(),
                        ))
                    .then_some(offset)
                }),
                template_scroll: is_named
                    .then(|| {
                        find_template_scroll_viewer(&element).and_then(|sv| {
                            let offset = sv.offset();
                            (offset != Vector::ZERO
                                || has_runtime_property_write(
                                    sv.upcast_ref(),
                                    ScrollViewer::offset_property(),
                                ))
                            .then_some(offset)
                        })
                    })
                    .flatten(),
                text: is_named
                    .then(|| {
                        element.cast::<TextBox>().and_then(|tb| {
                            let written = has_runtime_property_write(
                                tb.upcast_ref(),
                                TextBox::text_property(),
                            ) || tb.caret_index() != 0
                                || tb.selection_start() != 0
                                || tb.selection_end() != 0;
                            written.then(|| {
                                (
                                    tb.text(),
                                    tb.caret_index(),
                                    tb.selection_start(),
                                    tb.selection_end(),
                                )
                            })
                        })
                    })
                    .flatten(),
                selection: is_named
                    .then(|| {
                        element
                            .cast::<SelectingItemsControl>()
                            .and_then(|sic| SavedSelectionState::capture(&sic))
                    })
                    .flatten(),
                tree_selection: is_named
                    .then(|| {
                        element
                            .cast::<TreeView>()
                            .and_then(|tree| SavedTreeSelectionState::capture(&tree))
                    })
                    .flatten(),
                is_checked: is_named
                    .then(|| {
                        element.cast::<ToggleButton>().and_then(|tb| {
                            has_runtime_property_write(
                                tb.upcast_ref(),
                                ToggleButton::is_checked_property(),
                            )
                            .then(|| tb.is_checked())
                        })
                    })
                    .flatten(),
                slider_value: is_named
                    .then(|| {
                        element.cast::<Slider>().and_then(|s| {
                            has_runtime_property_write(
                                s.upcast_ref(),
                                RangeBase::value_property(),
                            )
                            .then(|| s.value())
                        })
                    })
                    .flatten(),
                numeric_value: is_named
                    .then(|| {
                        element.cast::<NumericUpDown>().and_then(|n| {
                            has_runtime_property_write(
                                n.upcast_ref(),
                                NumericUpDown::value_property(),
                            )
                            .then(|| n.value())
                        })
                    })
                    .flatten(),
                expander_expanded: is_named
                    .then(|| {
                        element.cast::<Expander>().and_then(|e| {
                            has_runtime_property_write(
                                e.upcast_ref(),
                                Expander::is_expanded_property(),
                            )
                            .then(|| e.is_expanded())
                        })
                    })
                    .flatten(),
                split_pane_open: is_named
                    .then(|| {
                        element.cast::<SplitView>().and_then(|sv| {
                            has_runtime_property_write(
                                sv.upcast_ref(),
                                SplitView::is_pane_open_property(),
                            )
                            .then(|| sv.is_pane_open())
                        })
                    })
                    .flatten(),
                combo_drop_down_open: is_named
                    .then(|| {
                        element.cast::<ComboBox>().and_then(|cb| {
                            has_runtime_property_write(
                                cb.upcast_ref(),
                                ComboBox::is_drop_down_open_property(),
                            )
                            .then(|| cb.is_drop_down_open())
                        })
                    })
                    .flatten(),
                tree_expanded: is_named
                    .then(|| {
                        element.cast::<TreeViewItem>().and_then(|t| {
                            has_runtime_property_write(
                                t.upcast_ref(),
                                TreeViewItem::is_expanded_property(),
                            )
                            .then(|| t.is_expanded())
                        })
                    })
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

    pub(crate) fn restore(&self, host: &Ref<ContentControl>, after_source: &str) {
        if self.entries.is_empty() || after_source.is_empty() {
            return;
        }
        let Some(root) = host
            .content()
            .as_ref()
            .and_then(Ref::<StyledElement>::from_xaml_object)
        else {
            return;
        };
        let before_doc = Document::new(&self.before_source).ok();
        let after_doc = Document::new(after_source).ok();
        let before = before_doc.as_ref().filter(|d| d.is_valid());
        let after = after_doc.as_ref().filter(|d| d.is_valid());
        if before.is_none() || after.is_none() {
            return;
        }

        let controls = collect_artboard_controls(&root);
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for (key, _, _) in &controls {
            *counts.entry(key.clone()).or_insert(0) += 1;
        }
        let mut matched: Vec<(Ref<StyledElement>, &SavedControlState)> = Vec::new();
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
            matched.push((element, saved));
        }

        let mut needs_layout_refresh = false;

        // Pass 1: scalars, direct ScrollViewer offsets, and Expander/TreeViewItem expansion.
        for (element, saved) in &matched {
            let name = saved.name.as_str();
            if let (Some(sv), Some(offset)) = (element.cast::<ScrollViewer>(), saved.scroll) {
                let prop = ScrollViewer::offset_property();
                let authored_ok = if name.is_empty() {
                    anonymous_scroll_offset_unchanged_unbound(before, after)
                } else {
                    authored_unchanged_unbound(before, after, name, "Offset")
                };
                if sv.get_local_value(prop).is_none()
                    && !sv.has_local_value_binding(prop)
                    && authored_ok
                {
                    sv.set_offset(offset);
                }
            }
            if let (Some(tb), Some((text, caret, start, end))) =
                (element.cast::<TextBox>(), &saved.text)
            {
                let text_prop = TextBox::text_property();
                if !tb.is_set(text_prop)
                    && !tb.has_local_value_binding(text_prop)
                    && authored_unchanged_unbound(before, after, name, "Text")
                {
                    tb.set_text(text.as_deref());
                }
                if tb.text() == *text
                    && !tb.is_set(TextBox::caret_index_property())
                    && !tb.is_set(TextBox::selection_start_property())
                    && !tb.is_set(TextBox::selection_end_property())
                    && !tb.has_local_value_binding(TextBox::caret_index_property())
                    && !tb.has_local_value_binding(TextBox::selection_start_property())
                    && !tb.has_local_value_binding(TextBox::selection_end_property())
                    && authored_unchanged_unbound(before, after, name, "CaretIndex")
                    && authored_unchanged_unbound(before, after, name, "SelectionStart")
                    && authored_unchanged_unbound(before, after, name, "SelectionEnd")
                {
                    tb.set_caret_index(*caret);
                    tb.set_selection_start(*start);
                    tb.set_selection_end(*end);
                }
            }
            if let (Some(toggle), Some(checked)) =
                (element.cast::<ToggleButton>(), saved.is_checked)
            {
                let prop = ToggleButton::is_checked_property();
                if toggle.get_local_value(prop).is_none()
                    && !toggle.has_local_value_binding(prop)
                    && authored_unchanged_unbound(before, after, name, "IsChecked")
                {
                    toggle.set_is_checked(checked);
                }
            }
            if let (Some(slider), Some(value)) = (element.cast::<Slider>(), saved.slider_value) {
                let prop = RangeBase::value_property();
                if slider.get_local_value(prop).is_none()
                    && !slider.has_local_value_binding(prop)
                    && authored_unchanged_unbound(before, after, name, "Value")
                {
                    slider.set_value(prop, value);
                }
            }
            if let (Some(nud), Some(value)) =
                (element.cast::<NumericUpDown>(), saved.numeric_value)
            {
                let val_prop = NumericUpDown::value_property();
                let text_prop = NumericUpDown::text_property();
                if nud.get_local_value(val_prop).is_none()
                    && !nud.has_local_value_binding(val_prop)
                    && nud.get_local_value(text_prop).is_none()
                    && !nud.has_local_value_binding(text_prop)
                    && authored_unchanged_unbound(before, after, name, "Value")
                    && authored_unchanged_unbound(before, after, name, "Text")
                {
                    nud.set_value(val_prop, value);
                }
            }
            if let (Some(exp), Some(expanded)) =
                (element.cast::<Expander>(), saved.expander_expanded)
            {
                let prop = Expander::is_expanded_property();
                if exp.get_local_value(prop).is_none()
                    && !exp.has_local_value_binding(prop)
                    && authored_unchanged_unbound(before, after, name, "IsExpanded")
                {
                    exp.set_is_expanded(expanded);
                    needs_layout_refresh = true;
                }
            }
            if let (Some(sv), Some(open)) = (element.cast::<SplitView>(), saved.split_pane_open) {
                let prop = SplitView::is_pane_open_property();
                if sv.get_local_value(prop).is_none()
                    && !sv.has_local_value_binding(prop)
                    && authored_unchanged_unbound(before, after, name, "IsPaneOpen")
                {
                    sv.set_is_pane_open(open);
                }
            }
            if let (Some(item), Some(expanded)) =
                (element.cast::<TreeViewItem>(), saved.tree_expanded)
            {
                let prop = TreeViewItem::is_expanded_property();
                if item.get_local_value(prop).is_none()
                    && !item.has_local_value_binding(prop)
                    && authored_unchanged_unbound(before, after, name, "IsExpanded")
                {
                    item.set_is_expanded(expanded);
                    needs_layout_refresh = true;
                }
            }
        }

        if needs_layout_refresh {
            host.update_layout();
        }

        // Pass 2: selection, template scroll, and ComboBox dropdown open state.
        for (element, saved) in &matched {
            let name = saved.name.as_str();
            if let (Some(sic), Some(selection)) =
                (element.cast::<SelectingItemsControl>(), &saved.selection)
            {
                selection.restore(&sic, before, after, name);
            }
            if let (Some(tree), Some(selection)) =
                (element.cast::<TreeView>(), &saved.tree_selection)
            {
                selection.restore(&tree, before, after, name);
            }
            if let Some(offset) = saved.template_scroll {
                if offset != Vector::ZERO {
                    if let Some(sv) = find_template_scroll_viewer(element) {
                        let prop = ScrollViewer::offset_property();
                        if sv.get_local_value(prop).is_none() && !sv.has_local_value_binding(prop) {
                            sv.set_offset(offset);
                        }
                    }
                }
            }
            if let (Some(cb), Some(open)) =
                (element.cast::<ComboBox>(), saved.combo_drop_down_open)
            {
                let prop = ComboBox::is_drop_down_open_property();
                let text_prop = ComboBox::text_property();
                if cb.get_local_value(prop).is_none()
                    && !cb.has_local_value_binding(prop)
                    && cb.get_local_value(text_prop).is_none()
                    && !cb.has_local_value_binding(text_prop)
                    && authored_unchanged_unbound(before, after, name, "IsDropDownOpen")
                    && authored_unchanged_unbound(before, after, name, "Text")
                {
                    cb.set_is_drop_down_open(open);
                }
            }
        }
    }
}

fn collect_artboard_controls(root: &Ref<StyledElement>) -> Vec<(String, String, Ref<StyledElement>)> {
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
                result.push((format!("name:{name}"), name, element.clone()));
            } else if element.cast::<ScrollViewer>().is_some() {
                result.push(("anon:ScrollViewer".to_owned(), String::new(), element.clone()));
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

//! Sub-millisecond literal ResourceDictionary / ThemeDictionaries / Style builders
//! and StaticResource dependency pruning for hot reload.

use crate::xaml_patch::{convert_xaml_literal, resolve_property_for_type};
use ferroui_base::controls::{ResourceDictionary, ResourceKey, ResourceValue};
use ferroui_base::media::{Color, SolidColorBrush};
use ferroui_base::styling::{IStyle, Selector, Selectors, Setter, Style, Styles, ThemeVariant};
use ferroui_base::{CornerRadius, Ref, Thickness, TypeInfo};
use ferroui_controls::GridLength;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::rc::Rc;

const FERROUI_NS: &str = "https://github.com/ferroui";
const XAML_NS: &str = "http://schemas.microsoft.com/winfx/2006/xaml";

/// Fast-path builder for pure literal `<ResourceDictionary>` documents
/// (including `<ResourceDictionary.ThemeDictionaries>`).
///
/// Bypasses XamlX AST compilation and interpreter setup when every resource is
/// a self-contained literal, returning a fresh `Ref<ResourceDictionary>` in
/// well under a millisecond. Returns `None` for any markup extensions,
/// includes, templates, `ControlTheme`s, `x:Shared`, or invalid values so the
/// full XAML compiler produces canonical runtime objects and diagnostics.
pub(crate) fn try_build_fast_resource_dictionary(source: &str) -> Option<Ref<ResourceDictionary>> {
    let doc = roxmltree::Document::parse(source).ok()?;
    let root = doc.root_element();
    if root.tag_name().name() != "ResourceDictionary"
        || root.tag_name().namespace() != Some(FERROUI_NS)
        || root.attributes().len() != 0
    {
        return None;
    }
    let dict = ResourceDictionary::new();
    populate_literal_dictionary(root, &dict, true)?;
    Some(dict)
}

fn has_non_whitespace_text(node: roxmltree::Node<'_, '_>) -> bool {
    node.children()
        .any(|c| c.is_text() && c.text().is_some_and(|t| !t.trim().is_empty()))
}

fn populate_literal_dictionary(
    parent: roxmltree::Node<'_, '_>,
    dict: &Ref<ResourceDictionary>,
    allow_theme_dictionaries: bool,
) -> Option<()> {
    if has_non_whitespace_text(parent) {
        return None;
    }
    let mut seen_keys: HashSet<String> = HashSet::new();
    let mut seen_variants: HashSet<ThemeVariant> = HashSet::new();

    for child in parent.children().filter(|n| n.is_element()) {
        let tag = child.tag_name().name();
        let ns = child.tag_name().namespace();
        if allow_theme_dictionaries
            && ns == Some(FERROUI_NS)
            && tag == "ResourceDictionary.ThemeDictionaries"
        {
            if child.attributes().len() != 0 || has_non_whitespace_text(child) {
                return None;
            }
            for theme_node in child.children().filter(|n| n.is_element()) {
                if theme_node.tag_name().name() != "ResourceDictionary"
                    || theme_node.tag_name().namespace() != Some(FERROUI_NS)
                {
                    return None;
                }
                let variant = parse_theme_variant_attr(theme_node)?;
                if !seen_variants.insert(variant.clone()) {
                    return None;
                }
                let child_dict = ResourceDictionary::new();
                child_dict.set_key(Some(variant.clone()));
                populate_literal_dictionary(theme_node, &child_dict, false)?;
                dict.set_theme_dictionary(variant, child_dict);
            }
            continue;
        }

        let (key_str, value) = parse_literal_resource_node(child)?;
        if !seen_keys.insert(key_str.clone()) {
            return None;
        }
        dict.add(ResourceKey::from(key_str), value);
    }

    Some(())
}

fn parse_theme_variant_attr(node: roxmltree::Node<'_, '_>) -> Option<ThemeVariant> {
    if node.attributes().len() != 1 {
        return None;
    }
    let key = node.attribute((XAML_NS, "Key"))?;
    match key {
        "Default" => Some(ThemeVariant::default()),
        "Light" => Some(ThemeVariant::light()),
        "Dark" => Some(ThemeVariant::dark()),
        _ => None,
    }
}

fn is_markup_extension(value: &str) -> bool {
    let trimmed = value.trim_start();
    trimmed.starts_with('{') && !trimmed.starts_with("{}")
}

fn unescape(value: &str) -> &str {
    if let Some(rest) = value.trim_start().strip_prefix("{}") {
        rest
    } else {
        value
    }
}

fn leaf_text(node: roxmltree::Node<'_, '_>) -> Option<String> {
    if node.children().any(|c| c.is_element()) {
        return None;
    }
    let mut text = String::new();
    for child in node.children() {
        if child.is_text() {
            if let Some(part) = child.text() {
                text.push_str(part);
            }
        }
    }
    Some(text)
}

fn parse_literal_resource_node(node: roxmltree::Node<'_, '_>) -> Option<(String, ResourceValue)> {
    let mut key: Option<String> = None;
    for attr in node.attributes() {
        if attr.namespace() == Some(XAML_NS) && attr.name() == "Key" {
            if is_markup_extension(attr.value()) {
                return None;
            }
            key = Some(unescape(attr.value()).to_owned());
        } else if (attr.namespace() == Some(XAML_NS) && attr.name() == "Shared")
            || is_markup_extension(attr.value())
        {
            return None;
        }
    }
    let key = key?;
    let tag = node.tag_name().name();
    let ns = node.tag_name().namespace();

    match (ns, tag) {
        (Some(FERROUI_NS), "Color") => {
            if node.attributes().len() != 1 {
                return None;
            }
            let text = leaf_text(node)?;
            let color = Color::parse(text.trim()).ok()?;
            Some((key, Some(Rc::new(color))))
        }
        (Some(FERROUI_NS), "SolidColorBrush") => {
            if node.children().any(|c| c.is_element()) {
                return None;
            }
            let mut color: Option<Color> = None;
            let mut opacity: f64 = 1.0;
            for attr in node.attributes() {
                if attr.namespace() == Some(XAML_NS) && attr.name() == "Key" {
                    continue;
                }
                if attr.namespace().is_some() {
                    return None;
                }
                match attr.name() {
                    "Color" => {
                        color = Some(Color::parse(unescape(attr.value()).trim()).ok()?);
                    }
                    "Opacity" => {
                        opacity = unescape(attr.value()).trim().parse::<f64>().ok()?;
                    }
                    _ => return None,
                }
            }
            let color = match color {
                Some(c) => {
                    if has_non_whitespace_text(node) {
                        return None;
                    }
                    c
                }
                None => {
                    let text = leaf_text(node)?;
                    Color::parse(text.trim()).ok()?
                }
            };
            let brush = SolidColorBrush::with_color_and_opacity(color, opacity);
            Some((key, Some(Rc::new(brush))))
        }
        (Some(FERROUI_NS), "Thickness") => {
            if node.attributes().len() != 1 {
                return None;
            }
            let text = leaf_text(node)?;
            let thickness = Thickness::parse(text.trim()).ok()?;
            Some((key, Some(Rc::new(thickness))))
        }
        (Some(FERROUI_NS), "CornerRadius") => {
            if node.attributes().len() != 1 {
                return None;
            }
            let text = leaf_text(node)?;
            let radius = CornerRadius::parse(text.trim()).ok()?;
            Some((key, Some(Rc::new(radius))))
        }
        (Some(FERROUI_NS), "GridLength") => {
            if node.attributes().len() != 1 {
                return None;
            }
            let text = leaf_text(node)?;
            let length = GridLength::parse(text.trim()).ok()?;
            Some((key, Some(Rc::new(length))))
        }
        (Some(XAML_NS), "Double") => {
            if node.attributes().len() != 1 {
                return None;
            }
            let text = leaf_text(node)?;
            let value = text.trim().parse::<f64>().ok()?;
            Some((key, Some(Rc::new(value))))
        }
        (Some(XAML_NS), "Single") => {
            if node.attributes().len() != 1 {
                return None;
            }
            let text = leaf_text(node)?;
            let value = text.trim().parse::<f32>().ok()?;
            Some((key, Some(Rc::new(value))))
        }
        (Some(XAML_NS), "Int32") => {
            if node.attributes().len() != 1 {
                return None;
            }
            let text = leaf_text(node)?;
            let value = text.trim().parse::<i32>().ok()?;
            Some((key, Some(Rc::new(value))))
        }
        (Some(XAML_NS), "UInt32") => {
            if node.attributes().len() != 1 {
                return None;
            }
            let text = leaf_text(node)?;
            let value = text.trim().parse::<u32>().ok()?;
            Some((key, Some(Rc::new(value))))
        }
        (Some(XAML_NS), "Boolean") => {
            if node.attributes().len() != 1 {
                return None;
            }
            let text = leaf_text(node)?;
            let trimmed = text.trim();
            let value = if trimmed.eq_ignore_ascii_case("true") {
                true
            } else if trimmed.eq_ignore_ascii_case("false") {
                false
            } else {
                return None;
            };
            Some((key, Some(Rc::new(value))))
        }
        (Some(XAML_NS), "String") => {
            if node.attributes().len() != 1 {
                return None;
            }
            let text = leaf_text(node)?;
            Some((key, Some(Rc::new(text))))
        }
        _ => None,
    }
}

/// Fast-path builder for pure literal `<Styles>` or `<Style>` documents.
///
/// Bypasses XamlX compilation when all styles use standard selectors, literal
/// setters, and optional literal `<Styles.Resources>` / `<Style.Resources>`.
pub(crate) fn try_build_fast_styles(source: &str) -> Option<Rc<dyn IStyle>> {
    let doc = roxmltree::Document::parse(source).ok()?;
    let root = doc.root_element();
    if root.tag_name().namespace() != Some(FERROUI_NS) || has_non_whitespace_text(root) {
        return None;
    }
    match root.tag_name().name() {
        "Styles" => {
            if root.attributes().len() != 0 {
                return None;
            }
            let styles = Styles::new();
            for child in root.children().filter(|n| n.is_element()) {
                if child.tag_name().namespace() != Some(FERROUI_NS) {
                    return None;
                }
                match child.tag_name().name() {
                    "Styles.Resources" => {
                        if child.attributes().len() != 0 {
                            return None;
                        }
                        populate_style_resources(child, &styles.resources())?;
                    }
                    "Style" => {
                        let style = build_fast_style(child, None)?;
                        let erased: Rc<dyn IStyle> = style.into();
                        styles.add(erased);
                    }
                    _ => return None,
                }
            }
            Some(styles.into())
        }
        "Style" => {
            let style = build_fast_style(root, None)?;
            Some(style.into())
        }
        _ => None,
    }
}

fn populate_style_resources(
    resources_prop_node: roxmltree::Node<'_, '_>,
    target: &Ref<ResourceDictionary>,
) -> Option<()> {
    if has_non_whitespace_text(resources_prop_node) {
        return None;
    }
    let children: Vec<_> = resources_prop_node
        .children()
        .filter(|n| n.is_element())
        .collect();
    if children.len() == 1
        && children[0].tag_name().name() == "ResourceDictionary"
        && children[0].tag_name().namespace() == Some(FERROUI_NS)
        && children[0].attributes().len() == 0
    {
        populate_literal_dictionary(children[0], target, true)
    } else {
        populate_literal_dictionary(resources_prop_node, target, false)
    }
}

fn build_fast_style(
    node: roxmltree::Node<'_, '_>,
    parent_target: Option<&'static TypeInfo>,
) -> Option<Ref<Style>> {
    if node.tag_name().name() != "Style"
        || node.tag_name().namespace() != Some(FERROUI_NS)
        || has_non_whitespace_text(node)
    {
        return None;
    }
    let mut selector_text: Option<&str> = None;
    for attr in node.attributes() {
        if attr.namespace().is_none() && attr.name() == "Selector" {
            selector_text = Some(attr.value());
        } else {
            return None;
        }
    }
    let (selector, target_type) = match selector_text {
        Some(text) => {
            let (sel, ty) = parse_fast_selector(text, parent_target)?;
            (Some(sel), ty)
        }
        None => (None, parent_target),
    };

    let style = match selector {
        Some(sel) => {
            let s = Style::with_selector(sel);
            if crate::in_place_patching_enabled() {
                s.enable_selector_index();
            }
            s
        }
        None => Style::new(),
    };

    let mut seen_props: HashSet<u32> = HashSet::new();
    for child in node.children().filter(|n| n.is_element()) {
        if child.tag_name().namespace() != Some(FERROUI_NS) {
            return None;
        }
        match child.tag_name().name() {
            "Style.Resources" => {
                if child.attributes().len() != 0 {
                    return None;
                }
                populate_style_resources(child, &style.resources())?;
            }
            "Setter" => {
                if child.children().any(|c| c.is_element()) || has_non_whitespace_text(child) {
                    return None;
                }
                let mut prop_name: Option<&str> = None;
                let mut val_raw: Option<&str> = None;
                for attr in child.attributes() {
                    if attr.namespace().is_some() {
                        return None;
                    }
                    match attr.name() {
                        "Property" => prop_name = Some(attr.value()),
                        "Value" => val_raw = Some(attr.value()),
                        _ => return None,
                    }
                }
                let prop_name = prop_name?;
                let val_raw = val_raw?;
                if is_markup_extension(val_raw) {
                    return None;
                }
                let prop = if prop_name.contains('.') {
                    let owner_type = target_type.unwrap_or(ferroui_base::StyledElement::TYPE);
                    resolve_property_for_type(owner_type, prop_name)?
                } else {
                    let owner_type = target_type?;
                    resolve_property_for_type(owner_type, prop_name)?
                };
                if prop.is_read_only() || !seen_props.insert(prop.id()) {
                    return None;
                }
                let boxed = convert_xaml_literal(prop, unescape(val_raw))?;
                if !prop.is_valid_value((&*boxed).as_any()) {
                    return None;
                }
                style.setters().add(Setter::new_untyped(prop, boxed));
            }
            "Style" => {
                let nested = build_fast_style(child, target_type)?;
                let erased: Rc<dyn IStyle> = nested.into();
                style.children().add(erased);
            }
            _ => return None,
        }
    }

    Some(style)
}

fn parse_fast_selector(
    text: &str,
    parent_target: Option<&'static TypeInfo>,
) -> Option<(Selector, Option<&'static TypeInfo>)> {
    let trimmed = text.trim();
    if trimmed.is_empty()
        || trimmed.contains('[')
        || trimmed.contains(']')
        || trimmed.contains('/')
        || trimmed.contains('|')
        || trimmed.contains(":not(")
        || trimmed.contains(":nth-")
    {
        return None;
    }

    let branches: Vec<&str> = trimmed.split(',').collect();
    if branches.len() > 1 {
        let mut parsed_branches = Vec::with_capacity(branches.len());
        let mut first = true;
        let mut common_target: Option<&'static TypeInfo> = None;
        for branch in branches {
            let (sel, ty) = parse_fast_selector_chain(branch.trim(), parent_target)?;
            if first {
                common_target = ty;
                first = false;
            } else if let (Some(a), Some(b)) = (common_target, ty) {
                if !std::ptr::eq(a, b) {
                    common_target = None;
                }
            } else {
                common_target = None;
            }
            parsed_branches.push(sel);
        }
        return Some((Selectors::or(parsed_branches), common_target));
    }

    parse_fast_selector_chain(trimmed, parent_target)
}

fn parse_fast_selector_chain(
    chain: &str,
    parent_target: Option<&'static TypeInfo>,
) -> Option<(Selector, Option<&'static TypeInfo>)> {
    // Normalize `>` surrounded by arbitrary spaces into explicit combinator tokens.
    let mut tokens: Vec<String> = Vec::new();
    let mut current = String::new();
    for ch in chain.chars() {
        if ch == '>' {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
            tokens.push(">".into());
        } else if ch.is_whitespace() {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    if tokens.is_empty() {
        return None;
    }

    let mut selector: Option<Selector> = None;
    let mut target_type: Option<&'static TypeInfo> = None;
    let mut pending_child = false;

    for token in &tokens {
        if token == ">" {
            if selector.is_none() || pending_child {
                return None;
            }
            pending_child = true;
            continue;
        }
        if let Some(prev) = selector.take() {
            selector = Some(if pending_child {
                pending_child = false;
                Selectors::child(Some(prev))
            } else {
                Selectors::descendant(Some(prev))
            });
        }
        let (next_sel, next_type) = parse_fast_selector_segment(token, selector, parent_target)?;
        selector = Some(next_sel);
        target_type = next_type;
    }

    if pending_child {
        return None;
    }
    Some((selector?, target_type))
}

fn parse_fast_selector_segment(
    segment: &str,
    mut prev: Option<Selector>,
    parent_target: Option<&'static TypeInfo>,
) -> Option<(Selector, Option<&'static TypeInfo>)> {
    let mut rest = segment;
    let mut target_type: Option<&'static TypeInfo> = None;

    if let Some(after) = rest.strip_prefix('^') {
        if prev.is_some() {
            return None;
        }
        prev = Some(Selectors::nesting(None));
        target_type = parent_target;
        rest = after;
    } else if let Some(after_is) = rest.strip_prefix(":is(") {
        let close = after_is.find(')')?;
        let type_name = &after_is[..close];
        let ty = TypeInfo::find_by_name(type_name)?;
        prev = Some(Selectors::is_type_info(prev, ty));
        target_type = Some(ty);
        rest = &after_is[close + 1..];
    } else if !rest.starts_with('.') && !rest.starts_with(':') && !rest.starts_with('#') {
        let end = rest
            .find(['.', ':', '#'])
            .unwrap_or(rest.len());
        let type_name = &rest[..end];
        if type_name.is_empty() {
            return None;
        }
        let ty = TypeInfo::find_by_name(type_name)?;
        prev = Some(Selectors::of_type_info(prev, ty));
        target_type = Some(ty);
        rest = &rest[end..];
    }

    while !rest.is_empty() {
        let prefix = rest.chars().next()?;
        let body = &rest[prefix.len_utf8()..];
        let end = body.find(['.', ':', '#']).unwrap_or(body.len());
        let ident = &body[..end];
        if ident.is_empty() || ident.contains('(') || ident.contains(')') {
            return None;
        }
        match prefix {
            '.' => {
                prev = Some(Selectors::class(prev, ident));
            }
            ':' => {
                let pseudo = format!(":{ident}");
                prev = Some(Selectors::class(prev, &pseudo));
            }
            '#' => {
                prev = Some(Selectors::name(prev, ident));
            }
            _ => return None,
        }
        rest = &body[end..];
    }

    Some((prev?, target_type))
}

/// Computes the exact set of string `x:Key`s added, removed, or changed between
/// two `<ResourceDictionary>` documents.
///
/// Returns `None` if either document contains includes, `ControlTheme`s,
/// type-keyed resources, non-keyed entries, duplicate keys/variants, or a
/// non-`ResourceDictionary` root, signaling the caller to conservatively reload
/// all dependent consumers.
pub(crate) fn diff_literal_resource_keys(before: &str, after: &str) -> Option<BTreeSet<String>> {
    let before_map = collect_resource_key_slices(before)?;
    let after_map = collect_resource_key_slices(after)?;
    let mut changed = BTreeSet::new();
    for (scope_and_key, slice) in &after_map {
        if before_map.get(scope_and_key) != Some(slice) {
            changed.insert(scope_and_key.1.clone());
        }
    }
    for scope_and_key in before_map.keys() {
        if !after_map.contains_key(scope_and_key) {
            changed.insert(scope_and_key.1.clone());
        }
    }
    Some(changed)
}

/// Expands `changed_keys` to its transitive closure across all resource dictionaries
/// in `sources`: if key `B` depends on key `A` via `StaticResource` and `A` changed,
/// then `B` also changes for any downstream `StaticResource` consumer.
///
/// Returns `false` if any dictionary contains an unanalyzable resource entry (in
/// which case callers must conservatively reload dependent consumers).
pub(crate) fn expand_transitive_resource_keys(
    changed_keys: &mut BTreeSet<String>,
    sources: &ferroui_markup_xaml::source_overlay::Sources,
) -> bool {
    if changed_keys.is_empty() {
        return true;
    }
    // Each entry is `(defined_key, referenced_static_keys)` where `None` means the
    // entry contains an unanalyzable/dynamic StaticResource reference.
    let mut keyed_refs: Vec<(String, Option<BTreeSet<String>>)> = Vec::new();
    for (uri, src) in sources {
        if crate::is_wgsl_document(uri) {
            continue;
        }
        let Ok(doc) = roxmltree::Document::parse(src) else {
            continue;
        };
        let root = doc.root_element();
        if root.tag_name().namespace() != Some(FERROUI_NS)
            || root.tag_name().name() != "ResourceDictionary"
        {
            continue;
        }
        for node in doc.descendants().filter(|n| n.is_element()) {
            if let Some(key) = node.attribute((XAML_NS, "Key")) {
                if node.tag_name().name() == "ResourceDictionary" {
                    continue;
                }
                if is_markup_extension(key) {
                    return false;
                }
                keyed_refs.push((unescape(key).to_owned(), collect_static_resource_refs(node)));
            }
        }
    }
    loop {
        let mut grew = false;
        for (key, refs) in &keyed_refs {
            if changed_keys.contains(key) {
                continue;
            }
            let depends_on_changed = match refs {
                Some(keys) => !keys.is_disjoint(changed_keys),
                None => true,
            };
            if depends_on_changed {
                changed_keys.insert(key.clone());
                grew = true;
            }
        }
        if !grew {
            break;
        }
    }
    true
}

fn collect_static_resource_refs(root: roxmltree::Node<'_, '_>) -> Option<BTreeSet<String>> {
    let mut out = BTreeSet::new();
    for node in root.descendants().filter(|n| n.is_element()) {
        let tag = node.tag_name().name();
        if matches!(tag, "StaticResource" | "StaticResourceExtension") {
            let key = node
                .attribute("ResourceKey")
                .or_else(|| node.attribute("Key"))?;
            if is_markup_extension(key) {
                return None;
            }
            out.insert(unescape(key).to_owned());
        }
        for attr in node.attributes() {
            collect_value_static_resource_refs(attr.value(), &mut out)?;
        }
    }
    Some(out)
}

fn collect_value_static_resource_refs(value: &str, out: &mut BTreeSet<String>) -> Option<()> {
    if !value.contains("StaticResource") {
        return Some(());
    }
    let mut rest = value;
    while let Some(idx) = rest.find("StaticResource") {
        let after = &rest[idx + "StaticResource".len()..];
        let after = after.strip_prefix("Extension").unwrap_or(after);
        let trimmed = after.trim_start();
        if trimmed.is_empty() {
            return None;
        }
        let arg_start = trimmed
            .strip_prefix("ResourceKey")
            .or_else(|| trimmed.strip_prefix("Key"))
            .and_then(|s| s.trim_start().strip_prefix('='))
            .map(str::trim_start)
            .unwrap_or(trimmed);
        let (key, consumed) =
            if let Some(quote) = arg_start.chars().next().filter(|&c| c == '\'' || c == '"') {
                let body = &arg_start[quote.len_utf8()..];
                let close = body.find(quote)?;
                (&body[..close], quote.len_utf8() + close + quote.len_utf8())
            } else {
                let end = arg_start.find(['}', ',']).unwrap_or(arg_start.len());
                (arg_start[..end].trim(), end)
            };
        if key.is_empty() || key.contains('{') {
            return None;
        }
        out.insert(key.to_owned());
        rest = &arg_start[consumed..];
    }
    Some(())
}

fn collect_resource_key_slices(source: &str) -> Option<BTreeMap<(String, String), String>> {
    let doc = roxmltree::Document::parse(source).ok()?;
    let root = doc.root_element();
    if root.tag_name().name() != "ResourceDictionary"
        || root.tag_name().namespace() != Some(FERROUI_NS)
        || root.attributes().len() != 0
        || has_non_whitespace_text(root)
    {
        return None;
    }
    let mut entries = BTreeMap::new();
    collect_dict_entries(root, source, "", true, &mut entries)?;
    Some(entries)
}

fn collect_dict_entries(
    parent: roxmltree::Node<'_, '_>,
    source: &str,
    scope: &str,
    allow_themes: bool,
    entries: &mut BTreeMap<(String, String), String>,
) -> Option<()> {
    if has_non_whitespace_text(parent) {
        return None;
    }
    let mut seen_variants: HashSet<String> = HashSet::new();
    for child in parent.children().filter(|n| n.is_element()) {
        let tag = child.tag_name().name();
        let ns = child.tag_name().namespace();
        if allow_themes && ns == Some(FERROUI_NS) && tag == "ResourceDictionary.ThemeDictionaries" {
            if has_non_whitespace_text(child) {
                return None;
            }
            for theme_node in child.children().filter(|n| n.is_element()) {
                if theme_node.tag_name().name() != "ResourceDictionary"
                    || theme_node.tag_name().namespace() != Some(FERROUI_NS)
                {
                    return None;
                }
                let variant = theme_node.attribute((XAML_NS, "Key"))?;
                if !seen_variants.insert(variant.to_owned()) {
                    return None;
                }
                collect_dict_entries(theme_node, source, variant, false, entries)?;
            }
            continue;
        }
        if matches!(
            tag,
            "ResourceDictionary.MergedDictionaries"
                | "ResourceInclude"
                | "MergeResourceInclude"
                | "ControlTheme"
        ) {
            return None;
        }
        let key = child.attribute((XAML_NS, "Key"))?;
        if is_markup_extension(key) {
            return None;
        }
        if entries
            .insert(
                (scope.to_owned(), unescape(key).to_owned()),
                source[child.range()].to_owned(),
            )
            .is_some()
        {
            return None;
        }
    }
    Some(())
}

/// Returns `true` if `source` references any key in `changed_keys` through
/// `StaticResource` (or if `source` cannot be safely analyzed statically).
pub(crate) fn document_references_any_static_resource(
    source: &str,
    changed_keys: &BTreeSet<String>,
) -> bool {
    let Ok(doc) = roxmltree::Document::parse(source) else {
        return true;
    };
    for node in doc.descendants().filter(|n| n.is_element()) {
        let tag = node.tag_name().name();
        if matches!(tag, "StaticResource" | "StaticResourceExtension") {
            let key = node
                .attribute("ResourceKey")
                .or_else(|| node.attribute("Key"));
            match key {
                Some(k) if !is_markup_extension(k) => {
                    if changed_keys.contains(unescape(k)) {
                        return true;
                    }
                }
                _ => return true,
            }
        }
        for attr in node.attributes() {
            if value_references_any_static_resource(attr.value(), changed_keys) {
                return true;
            }
        }
    }
    false
}

fn value_references_any_static_resource(value: &str, changed_keys: &BTreeSet<String>) -> bool {
    if !value.contains("StaticResource") {
        return false;
    }
    let mut rest = value;
    while let Some(idx) = rest.find("StaticResource") {
        let after = &rest[idx + "StaticResource".len()..];
        let after = after.strip_prefix("Extension").unwrap_or(after);
        let trimmed = after.trim_start();
        if trimmed.is_empty() {
            return true;
        }
        // Strip optional `ResourceKey=` or `Key=` named argument prefix before extracting value.
        let arg_start = trimmed
            .strip_prefix("ResourceKey")
            .or_else(|| trimmed.strip_prefix("Key"))
            .and_then(|s| s.trim_start().strip_prefix('='))
            .map(str::trim_start)
            .unwrap_or(trimmed);
        let (key, consumed) = if let Some(quote) = arg_start.chars().next().filter(|&c| c == '\'' || c == '"') {
            let body = &arg_start[quote.len_utf8()..];
            let Some(close) = body.find(quote) else {
                return true;
            };
            (&body[..close], quote.len_utf8() + close + quote.len_utf8())
        } else {
            let end = arg_start.find(['}', ',']).unwrap_or(arg_start.len());
            (arg_start[..end].trim(), end)
        };
        if key.is_empty() || key.contains('{') || changed_keys.contains(key) {
            return true;
        }
        rest = &arg_start[consumed..];
    }
    false
}

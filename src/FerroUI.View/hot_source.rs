//! Describe the compiled shape and live-patchable element topology of a source file.
//! The RSX parser (`ferroui-view-syntax`) is the single authority for hot literal
//! indices, element anchors, and literal attribute snapshots.
use ferroui_view_syntax::{
    collect_hot_value_indices, count_literal_tokens, is_hot_literal, is_hot_literal_token,
    is_hot_neg_numeric_literal, is_hot_numeric_tuple, macro_path_start, parse_with_hot_styles,
    style_hot_literal_indices, tokens_to_string, Attribute, Node,
};
use proc_macro2::{Delimiter, TokenStream, TokenTree};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};
use syn::ext::IdentExt;
use syn::spanned::Spanned;

type Position = (usize, usize);

/// Canonical attribute key on an RSX element (`name` or `Owner.name`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct AttrKey {
    pub(super) owner: Option<String>,
    pub(super) name: String,
}

/// Patchable literal attribute value extracted from an RSX attribute expression.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum AttrLiteralValue {
    /// Single literal or unary-negated numeric literal (`"Hi"`, `12.0`, `-4.0`, `true`).
    Single(String),
    /// 2 to 4 numeric literals in a tuple (`(12.0, 6.0)`, `(8.0, 8.0, 0.0, 0.0)`).
    Tuple(Vec<String>),
    /// Qualified PascalCase enum variant (`Orientation::Horizontal`, `HorizontalAlignment::Center`).
    EnumVariant { variant: String },
}

/// Patchable literal style rule extracted from `styles: [style("...").set(Prop, lit)...]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct StyleRuleSnapshot {
    pub(super) selector: String,
    pub(super) setters: Vec<(String, AttrLiteralValue)>,
    pub(super) nested: Vec<StyleRuleSnapshot>,
}

/// Authored literal attribute snapshot for direct live patching of mounted controls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ElementLiteralSnapshot {
    pub(super) type_name: String,
    pub(super) attrs: BTreeMap<AttrKey, AttrLiteralValue>,
    /// Literal `class:` / `classes:` tokens split by whitespace in authored order.
    pub(super) class_tokens: Vec<String>,
    /// `Some(text)` ONLY when the element's sole child is a single string literal.
    pub(super) single_text_child: Option<String>,
    /// Literal `styles: [...]` rules when every rule in the attribute is purely literal.
    pub(super) literal_styles: Option<Vec<StyleRuleSnapshot>>,
}

pub(super) struct Source {
    pub(super) rsx: Vec<Invocation>,
    pub(super) signature: String,
    pub(super) revision: u64,
}

pub(super) struct Invocation {
    pub(super) line: u32,
    pub(super) column: u32,
    pub(super) literals: Vec<String>,
    pub(super) hot_indices: BTreeSet<usize>,
    /// Hot literal indices that feed a `style("selector")` string argument,
    /// pre-validated with the selector parser before rerendering.
    pub(super) selector_hot_indices: BTreeSet<usize>,
    pub(super) shape: String,
    /// Structural topology of the invocation excluding patchable literal attributes,
    /// so adding/modifying/removing literal attributes or style setter literals on
    /// existing elements can be patched directly onto live mounted controls.
    pub(super) topology: String,
    pub(super) elements: Vec<Position>,
    pub(super) element_attrs: Vec<ElementLiteralSnapshot>,
}

pub(super) struct Locations {
    revision: u64,
    rsx: Vec<(Position, Vec<Position>)>,
}

impl Locations {
    pub(super) fn resolve(
        &self,
        built: &Source,
        compiled: crate::RsxSourceLocation,
    ) -> Option<crate::RsxSourceLocation> {
        if compiled.revision != Some(built.revision) {
            return None;
        }
        let index = compiled.index as usize;
        let invocation = built.rsx.iter().position(|invocation| {
            invocation.position() == compiled.invocation
                && invocation.elements.get(index) == Some(&compiled.element)
        })?;
        let (invocation, elements) = self.rsx.get(invocation)?;
        Some(crate::RsxSourceLocation {
            element: *elements.get(index)?,
            invocation: *invocation,
            revision: Some(self.revision),
            ..compiled
        })
    }
}

impl Invocation {
    pub(super) fn position(&self) -> Position {
        (self.line as usize, self.column as usize)
    }
}

fn is_rsx_macro_at(tokens: &[TokenTree], at: usize, group: &proc_macro2::Group) -> bool {
    at >= 2
        && matches!(&tokens[at - 1], TokenTree::Punct(p) if p.as_char() == '!')
        && matches!(&tokens[at - 2], TokenTree::Ident(ident) if ident == "rsx")
        && group.delimiter() != Delimiter::None
}

impl Source {
    pub(super) fn parse(text: &str, managed: bool) -> Result<Self, String> {
        let tokens = text
            .parse::<TokenStream>()
            .map_err(|error| error.to_string())?;
        let mut source = Self {
            rsx: Vec::new(),
            signature: String::new(),
            revision: ferroui_reload_protocol::fingerprint(text.as_bytes()),
        };
        source.signature = source.describe_file(tokens, managed)?;
        Ok(source)
    }

    pub(super) fn to_locations(&self) -> Locations {
        Locations {
            revision: self.revision,
            rsx: self
                .rsx
                .iter()
                .map(|invocation| (invocation.position(), invocation.elements.clone()))
                .collect(),
        }
    }

    fn parse_rsx_invocation(
        &mut self,
        location: proc_macro2::LineColumn,
        stream: TokenStream,
    ) -> Result<String, String> {
        let mut literals = Vec::new();
        let mut shape = String::new();
        let mut hot_indices = BTreeSet::new();
        let mut selector_hot_indices = BTreeSet::new();
        let mut elements = Vec::new();
        let mut element_attrs = Vec::new();
        let mut topology = String::new();
        let parsed = parse_with_hot_styles(stream.clone()).map_err(|error| error.to_string())?;
        let mut el_idx = 0usize;
        authored_nodes(
            &parsed.nodes,
            &parsed.style_literals,
            &mut el_idx,
            &mut hot_indices,
            &mut selector_hot_indices,
            &mut elements,
            &mut element_attrs,
            &mut topology,
        );
        describe_invocation(stream, &mut literals, &mut shape, Some(&hot_indices));
        let shape_copy = shape.clone();
        self.rsx.push(Invocation {
            line: location.line as u32,
            column: location.column as u32 + 1,
            literals,
            hot_indices,
            selector_hot_indices,
            shape,
            topology,
            elements,
            element_attrs,
        });
        Ok(shape_copy)
    }

    fn describe_file(&mut self, tokens: TokenStream, managed: bool) -> Result<String, String> {
        let tokens: Vec<_> = tokens.into_iter().collect();
        let mut signature = String::new();
        for (at, token) in tokens.iter().enumerate() {
            let TokenTree::Group(group) = token else {
                if managed {
                    describe_token(&mut signature, token);
                }
                continue;
            };
            let (open, close) = delimiters(group.delimiter());
            if is_rsx_macro_at(&tokens, at, group) {
                let location = tokens[macro_path_start(&tokens, at - 2)].span().start();
                let stream = group.stream();
                let shape = self.parse_rsx_invocation(location, stream.clone())?;
                if managed {
                    let _ = write!(signature, "{open}{shape}{close}");
                }
                // Scan nested expressions inside the RSX body for nested `rsx!` blocks
                // and fold their shapes into `signature` in managed mode so structural
                // edits inside nested `rsx!` still trigger rebuilds while literal edits don't.
                self.scan_nested_rsx(stream, managed, &mut signature)?;
            } else {
                let contents = self.describe_file(group.stream(), managed)?;
                if managed {
                    let _ = write!(signature, "{open}{contents}{close}");
                }
            }
        }
        Ok(signature)
    }

    fn scan_nested_rsx(
        &mut self,
        tokens: TokenStream,
        managed: bool,
        signature: &mut String,
    ) -> Result<(), String> {
        let tokens: Vec<_> = tokens.into_iter().collect();
        for (at, token) in tokens.iter().enumerate() {
            let TokenTree::Group(group) = token else {
                continue;
            };
            if is_rsx_macro_at(&tokens, at, group) {
                let location = tokens[macro_path_start(&tokens, at - 2)].span().start();
                let stream = group.stream();
                let shape = self.parse_rsx_invocation(location, stream.clone())?;
                if managed {
                    let (open, close) = delimiters(group.delimiter());
                    let _ = write!(signature, "NESTED{open}{shape}{close}");
                }
                self.scan_nested_rsx(stream, managed, signature)?;
            } else {
                self.scan_nested_rsx(group.stream(), managed, signature)?;
            }
        }
        Ok(())
    }
}

fn extract_attr_literal(expr: &syn::Expr) -> Option<AttrLiteralValue> {
    if is_hot_literal(expr) || is_hot_neg_numeric_literal(expr) {
        return Some(AttrLiteralValue::Single(
            tokens_to_string(expr).replace(" ", ""),
        ));
    }
    if let syn::Expr::Tuple(tuple) = expr {
        if is_hot_numeric_tuple(expr) {
            let parts = tuple
                .elems
                .iter()
                .map(|elem| tokens_to_string(elem).replace(" ", ""))
                .collect();
            return Some(AttrLiteralValue::Tuple(parts));
        }
    }
    if let syn::Expr::Path(path) = expr {
        if path.attrs.is_empty()
            && path.qself.is_none()
            && path.path.segments.len() >= 2
            && path
                .path
                .segments
                .iter()
                .all(|seg| matches!(seg.arguments, syn::PathArguments::None))
        {
            let segs = &path.path.segments;
            let enum_seg = segs[segs.len() - 2].ident.unraw().to_string();
            let variant_seg = segs[segs.len() - 1].ident.unraw().to_string();
            let enum_upper = enum_seg.chars().next().is_some_and(|c| c.is_ascii_uppercase());
            let variant_pascal = variant_seg
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_uppercase())
                && variant_seg.chars().any(|c| c.is_ascii_lowercase());
            if enum_upper && variant_pascal {
                return Some(AttrLiteralValue::EnumVariant {
                    variant: variant_seg,
                });
            }
        }
    }
    None
}

fn extract_string_literal(expr: &syn::Expr) -> Option<String> {
    match expr {
        syn::Expr::Lit(lit) if lit.attrs.is_empty() => match &lit.lit {
            syn::Lit::Str(s) => Some(s.value()),
            _ => None,
        },
        _ => None,
    }
}

fn parse_tokens(text: String) -> TokenStream {
    text.parse::<TokenStream>().unwrap_or_default()
}

fn collect_selector_hot_indices(
    expr: &syn::Expr,
    cursor: &mut u32,
    out: &mut BTreeSet<usize>,
) {
    match expr {
        syn::Expr::Array(array) => {
            for attr in &array.attrs {
                *cursor += count_literal_tokens(parse_tokens(tokens_to_string(attr)));
            }
            for elem in &array.elems {
                collect_selector_hot_indices(elem, cursor, out);
            }
        }
        syn::Expr::Reference(r) => {
            for attr in &r.attrs {
                *cursor += count_literal_tokens(parse_tokens(tokens_to_string(attr)));
            }
            collect_selector_hot_indices(&r.expr, cursor, out);
        }
        syn::Expr::Paren(p) => {
            for attr in &p.attrs {
                *cursor += count_literal_tokens(parse_tokens(tokens_to_string(attr)));
            }
            collect_selector_hot_indices(&p.expr, cursor, out);
        }
        syn::Expr::Group(g) => {
            for attr in &g.attrs {
                *cursor += count_literal_tokens(parse_tokens(tokens_to_string(attr)));
            }
            collect_selector_hot_indices(&g.expr, cursor, out);
        }
        syn::Expr::Call(call)
            if matches!(
                call.func.as_ref(),
                syn::Expr::Path(p) if p.path.segments.last().is_some_and(|s| s.ident == "style")
            ) && call.args.len() == 1 =>
        {
            for attr in &call.attrs {
                *cursor += count_literal_tokens(parse_tokens(tokens_to_string(attr)));
            }
            *cursor += count_literal_tokens(parse_tokens(tokens_to_string(&call.func)));
            let arg = &call.args[0];
            if extract_string_literal(arg).is_some() {
                out.insert(*cursor as usize);
                *cursor += 1;
            } else {
                *cursor += count_literal_tokens(parse_tokens(tokens_to_string(arg)));
            }
        }
        syn::Expr::MethodCall(call) => {
            for attr in &call.attrs {
                *cursor += count_literal_tokens(parse_tokens(tokens_to_string(attr)));
            }
            collect_selector_hot_indices(&call.receiver, cursor, out);
            if let Some(turbofish) = &call.turbofish {
                *cursor += count_literal_tokens(parse_tokens(tokens_to_string(turbofish)));
            }
            let method = call.method.to_string();
            if method == "nested" && call.args.len() == 1 {
                collect_selector_hot_indices(&call.args[0], cursor, out);
            } else {
                for arg in &call.args {
                    *cursor += count_literal_tokens(parse_tokens(tokens_to_string(arg)));
                }
            }
        }
        _ => {
            *cursor += count_literal_tokens(parse_tokens(tokens_to_string(expr)));
        }
    }
}

/// Extracts a literal style rule tree (when every call in `expr` is `style("...")`,
/// `.set(Type::prop_property(), lit)`, or `.nested(...)`) and hashes ALL non-literal
/// style structure into `topology`.
fn describe_styles_expr(
    expr: &syn::Expr,
    topology: &mut String,
) -> Option<Vec<StyleRuleSnapshot>> {
    match expr {
        syn::Expr::Array(array) if array.attrs.is_empty() => {
            topology.push_str("SA[");
            let mut rules = Vec::with_capacity(array.elems.len());
            let mut all_literal = true;
            for elem in &array.elems {
                match describe_single_style_rule(elem, topology) {
                    Some(rule) => rules.push(rule),
                    None => all_literal = false,
                }
                topology.push(',');
            }
            topology.push(']');
            all_literal.then_some(rules)
        }
        syn::Expr::Reference(r) if r.attrs.is_empty() => describe_styles_expr(&r.expr, topology),
        syn::Expr::Paren(p) if p.attrs.is_empty() => describe_styles_expr(&p.expr, topology),
        syn::Expr::Group(g) if g.attrs.is_empty() => describe_styles_expr(&g.expr, topology),
        _ => {
            let _ = write!(topology, "SR({})", tokens_to_string(expr));
            None
        }
    }
}

fn describe_single_style_rule(
    expr: &syn::Expr,
    topology: &mut String,
) -> Option<StyleRuleSnapshot> {
    match expr {
        syn::Expr::Paren(p) if p.attrs.is_empty() => describe_single_style_rule(&p.expr, topology),
        syn::Expr::Group(g) if g.attrs.is_empty() => describe_single_style_rule(&g.expr, topology),
        syn::Expr::Call(call)
            if call.attrs.is_empty()
                && matches!(
                    call.func.as_ref(),
                    syn::Expr::Path(p) if p.path.segments.last().is_some_and(|s| s.ident == "style")
                )
                && call.args.len() == 1 =>
        {
            if let Some(selector) = extract_string_literal(&call.args[0]) {
                topology.push_str("style($)");
                Some(StyleRuleSnapshot {
                    selector,
                    setters: Vec::new(),
                    nested: Vec::new(),
                })
            } else {
                let _ = write!(topology, "style({})", tokens_to_string(&call.args[0]));
                None
            }
        }
        syn::Expr::MethodCall(call) if call.attrs.is_empty() && call.turbofish.is_none() => {
            let mut rule = describe_single_style_rule(&call.receiver, topology);
            let method = call.method.unraw().to_string();
            if method == "set" && call.args.len() == 2 {
                let prop_str = tokens_to_string(&call.args[0]);
                if let Some(lit_val) = extract_attr_literal(&call.args[1]) {
                    let _ = write!(topology, ".set({prop_str},$)");
                    if let Some(r) = rule.as_mut() {
                        r.setters.push((prop_str, lit_val));
                    }
                    return rule;
                }
                let _ = write!(
                    topology,
                    ".set({prop_str},{})",
                    tokens_to_string(&call.args[1])
                );
                return None;
            }
            if method == "nested" && call.args.len() == 1 {
                topology.push_str(".nested(");
                let child = describe_single_style_rule(&call.args[0], topology);
                topology.push(')');
                if let (Some(r), Some(c)) = (rule.as_mut(), child) {
                    r.nested.push(c);
                    return rule;
                }
                return None;
            }
            let _ = write!(
                topology,
                ".{method}({})",
                call.args
                    .iter()
                    .map(tokens_to_string)
                    .collect::<Vec<_>>()
                    .join(",")
            );
            None
        }
        _ => {
            let _ = write!(topology, "{}", tokens_to_string(expr));
            None
        }
    }
}

/// Replaces any nested `rsx! { ... }` macro bodies inside an expression with a
/// stable `<RSX>` placeholder so literal/attribute edits inside nested `rsx!`
/// blocks (such as `for_each` / `show` / `dynamic`) do not invalidate the outer
/// invocation's topology.
fn describe_expr_without_nested_rsx(tokens: TokenStream, out: &mut String) {
    let tokens: Vec<_> = tokens.into_iter().collect();
    for (at, token) in tokens.iter().enumerate() {
        match token {
            TokenTree::Group(group) => {
                if is_rsx_macro_at(&tokens, at, group) {
                    out.push_str("<RSX>");
                } else {
                    let (open, close) = delimiters(group.delimiter());
                    out.push(open);
                    describe_expr_without_nested_rsx(group.stream(), out);
                    out.push(close);
                }
            }
            other => describe_token(out, other),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn authored_nodes(
    nodes: &[Node],
    style_bases: &[(usize, usize, u32)],
    element_index: &mut usize,
    hot: &mut BTreeSet<usize>,
    selector_hot: &mut BTreeSet<usize>,
    elements: &mut Vec<Position>,
    element_attrs: &mut Vec<ElementLiteralSnapshot>,
    topology: &mut String,
) {
    for node in nodes {
        match node {
            Node::Text(_, index) => {
                hot.insert(*index as usize);
                topology.push_str("T;");
            }
            Node::Element(element) => {
                let current_el = *element_index;
                *element_index += 1;
                let position = element.path.span().start();
                elements.push((position.line, position.column + 1));
                let type_name = element
                    .path
                    .segments
                    .last()
                    .map(|seg| seg.ident.unraw().to_string())
                    .unwrap_or_default();
                let path_str = tokens_to_string(&element.path);
                let _ = write!(topology, "E({path_str}{{");
                let mut literal_attrs = BTreeMap::new();
                let mut class_tokens = Vec::new();
                let mut literal_styles: Option<Vec<StyleRuleSnapshot>> = None;
                let mut saw_styles_attr = false;
                for (attr_idx, attribute) in element.attributes.iter().enumerate() {
                    match attribute {
                        Attribute::Value {
                            owner,
                            name,
                            value,
                            hot: Some(index),
                        } => {
                            for idx in collect_hot_value_indices(value, *index) {
                                hot.insert(idx as usize);
                            }
                            let unraw_name = name.unraw().to_string();
                            if owner.is_none() && matches!(unraw_name.as_str(), "class" | "classes")
                            {
                                if let Some(s) = extract_string_literal(value) {
                                    class_tokens.extend(s.split_whitespace().map(str::to_owned));
                                    continue;
                                }
                            }
                            if let Some(lit_val) = extract_attr_literal(value) {
                                let key = AttrKey {
                                    owner: owner.as_ref().map(|o| o.unraw().to_string()),
                                    name: unraw_name,
                                };
                                literal_attrs.insert(key, lit_val);
                            } else {
                                let owner_name = owner
                                    .as_ref()
                                    .map(|o| o.unraw().to_string())
                                    .unwrap_or_default();
                                let _ = write!(
                                    topology,
                                    "A({owner_name}.{unraw_name}={});",
                                    tokens_to_string(value.as_ref())
                                );
                            }
                        }
                        Attribute::Value {
                            owner,
                            name,
                            value,
                            hot: None,
                        } => {
                            let unraw_name = name.unraw().to_string();
                            if let Some(&(_, _, base)) = style_bases
                                .iter()
                                .find(|&&(el, a, _)| el == current_el && a == attr_idx)
                            {
                                for idx in style_hot_literal_indices(value, base) {
                                    hot.insert(idx as usize);
                                }
                                let mut sel_cursor = base;
                                collect_selector_hot_indices(value, &mut sel_cursor, selector_hot);
                                topology.push_str("S(");
                                let parsed_rules = describe_styles_expr(value, topology);
                                topology.push_str(");");
                                if !saw_styles_attr {
                                    saw_styles_attr = true;
                                    literal_styles = parsed_rules;
                                } else {
                                    // Multiple `styles:` attrs on one element fall back conservatively.
                                    literal_styles = None;
                                }
                            } else if owner.is_none() && unraw_name == "styles" {
                                topology.push_str("S(");
                                let parsed_rules = describe_styles_expr(value, topology);
                                topology.push_str(");");
                                if !saw_styles_attr {
                                    saw_styles_attr = true;
                                    literal_styles = parsed_rules;
                                } else {
                                    literal_styles = None;
                                }
                            } else if let Some(lit_val) = extract_attr_literal(value) {
                                let key = AttrKey {
                                    owner: owner.as_ref().map(|o| o.unraw().to_string()),
                                    name: unraw_name,
                                };
                                literal_attrs.insert(key, lit_val);
                            } else {
                                let owner_name = owner
                                    .as_ref()
                                    .map(|o| o.unraw().to_string())
                                    .unwrap_or_default();
                                let _ = write!(topology, "A({owner_name}.{unraw_name}=");
                                describe_expr_without_nested_rsx(
                                    parse_tokens(tokens_to_string(value.as_ref())),
                                    topology,
                                );
                                topology.push_str(");");
                            }
                        }
                        Attribute::Call { name, arguments } => {
                            let _ = write!(topology, "C({}(", name.unraw());
                            describe_expr_without_nested_rsx(
                                parse_tokens(tokens_to_string(arguments)),
                                topology,
                            );
                            topology.push_str("));");
                        }
                    }
                }
                let single_text_child = if element.children.len() == 1 {
                    match &element.children[0] {
                        Node::Text(lit, _) => Some(lit.value()),
                        _ => None,
                    }
                } else {
                    None
                };
                element_attrs.push(ElementLiteralSnapshot {
                    type_name,
                    attrs: literal_attrs,
                    class_tokens,
                    single_text_child,
                    literal_styles,
                });
                topology.push('|');
                authored_nodes(
                    &element.children,
                    style_bases,
                    element_index,
                    hot,
                    selector_hot,
                    elements,
                    element_attrs,
                    topology,
                );
                topology.push_str("});");
            }
            Node::If(condition, then, otherwise, _) => {
                topology.push_str("IF(");
                describe_expr_without_nested_rsx(
                    parse_tokens(tokens_to_string(condition.as_ref())),
                    topology,
                );
                topology.push('{');
                authored_nodes(
                    then,
                    style_bases,
                    element_index,
                    hot,
                    selector_hot,
                    elements,
                    element_attrs,
                    topology,
                );
                topology.push_str("}ELSE{");
                if let Some(otherwise) = otherwise {
                    authored_nodes(
                        otherwise,
                        style_bases,
                        element_index,
                        hot,
                        selector_hot,
                        elements,
                        element_attrs,
                        topology,
                    );
                }
                topology.push_str("});");
            }
            Node::For(pattern, items, body, _) => {
                let pat = tokens_to_string(pattern.as_ref());
                let _ = write!(topology, "FOR({pat} in ");
                describe_expr_without_nested_rsx(
                    parse_tokens(tokens_to_string(items.as_ref())),
                    topology,
                );
                topology.push('{');
                authored_nodes(
                    body,
                    style_bases,
                    element_index,
                    hot,
                    selector_hot,
                    elements,
                    element_attrs,
                    topology,
                );
                topology.push_str("});");
            }
            Node::Expr(expr, _) => {
                topology.push_str("X(");
                describe_expr_without_nested_rsx(
                    parse_tokens(tokens_to_string(expr)),
                    topology,
                );
                topology.push_str(");");
            }
        }
    }
}

fn describe_invocation(
    tokens: TokenStream,
    literals: &mut Vec<String>,
    shape: &mut String,
    hot: Option<&BTreeSet<usize>>,
) {
    let tokens: Vec<_> = tokens.into_iter().collect();
    for (at, token) in tokens.iter().enumerate() {
        match token {
            TokenTree::Group(group) => {
                if is_rsx_macro_at(&tokens, at, group) {
                    // Preserve exact literal index alignment for any outer literals
                    // that appear after this nested `rsx!` block, without embedding
                    // the inner block's literals into the outer block's `shape`.
                    let skipped = count_literal_tokens(group.stream()) as usize;
                    literals.extend(std::iter::repeat_n(String::new(), skipped));
                    shape.push_str("<RSX> ");
                } else {
                    let (open, close) = delimiters(group.delimiter());
                    shape.push(open);
                    describe_invocation(group.stream(), literals, shape, hot);
                    shape.push(close);
                }
            }
            other if is_hot_literal_token(other) => {
                let text = other.to_string();
                if hot.is_none() {
                    shape.push_str("$ ");
                } else if hot.is_some_and(|indices| indices.contains(&literals.len())) {
                    let _ = write!(shape, "hot:{} ", literal_kind(&text));
                } else {
                    describe_token(shape, other);
                }
                literals.push(text);
            }
            _ => describe_token(shape, token),
        }
    }
}

fn literal_kind(text: &str) -> String {
    if text == "true" || text == "false" {
        return "bool".into();
    }
    match syn::parse_str::<syn::Lit>(text) {
        Ok(syn::Lit::Int(value)) => format!("int:{}", value.suffix()),
        Ok(syn::Lit::Float(value)) => format!("float:{}", value.suffix()),
        Ok(syn::Lit::Str(_)) => "str".into(),
        Ok(syn::Lit::Char(_)) => "char".into(),
        Ok(syn::Lit::Bool(_)) => "bool".into(),
        _ => text.to_owned(),
    }
}

fn describe_token(out: &mut String, token: &TokenTree) {
    let text = token.to_string();
    let _ = write!(out, "{}:{text}", text.len());
    if let TokenTree::Punct(punct) = token {
        let _ = write!(out, "{:?}", punct.spacing());
    }
    out.push(' ');
}

fn delimiters(delimiter: Delimiter) -> (char, char) {
    match delimiter {
        Delimiter::Brace => ('{', '}'),
        Delimiter::Bracket => ('[', ']'),
        Delimiter::Parenthesis => ('(', ')'),
        Delimiter::None => ('\u{1e}', '\u{1f}'),
    }
}

#[cfg(test)]
mod tests {
    use super::Source;

    #[test]
    fn distinguishes_hot_literals_from_compiled_expressions_and_structure() {
        let base =
            r#"fn view() { rsx! { Button { width: 10.0, is_enabled: true, on_click: |_| count(1), "Saved" } }; }"#;
        let signature = |text: &str| Source::parse(text, true).unwrap().signature;
        assert_eq!(
            signature(base),
            signature(
                &base
                    .replace("10.0", "20.0")
                    .replace("true", "false")
                    .replace("Saved", "Done")
            )
        );
        for (old, new) in [
            ("count(1)", "count(2)"),
            ("Button", "TextBlock"),
            ("10.0", "10u32"),
            ("fn view", "fn other"),
        ] {
            assert_ne!(signature(base), signature(&base.replace(old, new)));
        }
        assert!(Source::parse(&base.replace("width: 10.0", "width:"), true).is_err());
    }

    #[test]
    fn style_setter_literals_are_hot_and_preserve_signature() {
        let base = r#"fn view() { rsx! { StackPanel { styles: [style("TextBlock.accent").set(TextBlock::font_size_property(), 14.0)], TextBlock { class: "accent", text: "Hi" } } }; }"#;
        let edited = base
            .replace("14.0", "22.0")
            .replace("TextBlock.accent", "TextBlock.hero");
        let a = Source::parse(base, true).unwrap();
        let b = Source::parse(&edited, true).unwrap();
        assert_eq!(a.signature, b.signature);
        assert_eq!(a.rsx[0].shape, b.rsx[0].shape);
    }

    #[test]
    fn topology_matches_across_added_and_removed_literal_attributes() {
        let base = r#"fn view() { rsx! { StackPanel { spacing: 4.0, TextBlock { text: "A" } } }; }"#;
        let added = r#"fn view() { rsx! { StackPanel { spacing: 4.0, margin: 8.0, opacity: 0.5, TextBlock { text: "B" } } }; }"#;
        let structural = r#"fn view() { rsx! { StackPanel { spacing: 4.0, Button { text: "A" } } }; }"#;
        let a = Source::parse(base, false).unwrap();
        let b = Source::parse(added, false).unwrap();
        let c = Source::parse(structural, false).unwrap();
        assert_eq!(a.rsx[0].topology, b.rsx[0].topology);
        assert_ne!(a.rsx[0].topology, c.rsx[0].topology);
    }

    #[test]
    fn maps_exact_compiler_anchors_inside_multiple_rsx_blocks() {
        let before = "fn first() { rsx! { TextBlock { text: \"first\" } }; }\r\n\
                      fn view() { ::ferroui_view::rsx! { StackPanel {\r\n\
                      if cond { Button { \"yes\" } } else { TextBox { text: \"no\" } }\r\n\
                      for row in rows { TextBlock { text: row.title } }\r\n\
                      } }; }";
        let after = before.replace("Button { \"yes\" }", "Button { \"👋\" }\r\n");
        let built = Source::parse(before, true).unwrap();
        let next = Source::parse(&after, true).unwrap();
        assert_eq!(built.signature, next.signature);
        let expected = next.rsx[1].elements[2];
        let locations = next.to_locations();
        let anchor = crate::RsxSourceLocation {
            element: built.rsx[1].elements[2],
            invocation: built.rsx[1].position(),
            index: 2,
            revision: Some(built.revision),
        };
        let mapped = locations.resolve(&built, anchor).unwrap();
        assert_eq!(mapped.element, expected);
        assert_eq!(mapped.element.0, anchor.element.0 + 1);
        assert_eq!(
            mapped.revision,
            Some(ferroui_reload_protocol::fingerprint(after.as_bytes()))
        );
        assert!(locations
            .resolve(
                &built,
                crate::RsxSourceLocation {
                    revision: Some(0),
                    ..anchor
                }
            )
            .is_none());
        assert!(locations
            .resolve(&built, crate::RsxSourceLocation { index: 1, ..anchor })
            .is_none());
    }
}

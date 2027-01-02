//! Describe the compiled shape and live-patchable element topology of a source file.
//! The RSX parser (`ferroui-view-syntax`) is the single authority for hot literal
//! indices, element anchors, and literal attribute snapshots.
use ferroui_view_syntax::{
    Attribute, Node, is_hot_literal_token, macro_path_start, parse_with_hot_styles,
    style_hot_literal_indices, tokens_to_string,
};
use proc_macro2::{Delimiter, TokenStream, TokenTree};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};
use syn::spanned::Spanned;

type Position = (usize, usize);

/// Canonical attribute key on an RSX element (`name` or `Owner.name`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct AttrKey {
    pub(super) owner: Option<String>,
    pub(super) name: String,
}

/// Authored literal attribute snapshot for direct live patching of mounted controls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ElementLiteralSnapshot {
    pub(super) type_name: String,
    pub(super) attrs: BTreeMap<AttrKey, String>,
    pub(super) text_children: Vec<String>,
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
    pub(super) shape: String,
    /// Structural topology of the invocation excluding literal attributes, so
    /// adding/modifying/removing literal attributes on existing elements can be
    /// patched directly onto live mounted controls without rebuilding.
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
            let is_rsx = at >= 2
                && matches!(&tokens[at - 1], TokenTree::Punct(p) if p.as_char() == '!')
                && matches!(&tokens[at - 2], TokenTree::Ident(ident) if ident == "rsx")
                && group.delimiter() != Delimiter::None;
            if is_rsx {
                let location = tokens[macro_path_start(&tokens, at - 2)].span().start();
                let mut literals = Vec::new();
                let mut shape = String::new();
                let mut hot_indices = BTreeSet::new();
                let mut elements = Vec::new();
                let mut element_attrs = Vec::new();
                let mut topology = String::new();
                let stream = group.stream();
                match parse_with_hot_styles(stream.clone()) {
                    Ok(parsed) => {
                        let mut el_idx = 0usize;
                        authored_nodes(
                            &parsed.nodes,
                            &parsed.style_literals,
                            &mut el_idx,
                            &mut hot_indices,
                            &mut elements,
                            &mut element_attrs,
                            &mut topology,
                        );
                    }
                    Err(error) => {
                        if managed {
                            return Err(error.to_string());
                        }
                    }
                }
                describe_invocation(
                    stream.clone(),
                    &mut literals,
                    &mut shape,
                    Some(&hot_indices),
                );
                if managed {
                    let _ = write!(signature, "{open}{shape}{close}");
                }
                self.rsx.push(Invocation {
                    line: location.line as u32,
                    column: location.column as u32 + 1,
                    literals,
                    hot_indices,
                    shape,
                    topology,
                    elements,
                    element_attrs,
                });
                // Scan nested expressions inside the RSX body for nested `rsx!` blocks
                // without building a discarded signature string.
                self.scan_nested_rsx(stream, managed)?;
            } else {
                let contents = self.describe_file(group.stream(), managed)?;
                if managed {
                    let _ = write!(signature, "{open}{contents}{close}");
                }
            }
        }
        Ok(signature)
    }

    fn scan_nested_rsx(&mut self, tokens: TokenStream, managed: bool) -> Result<(), String> {
        let tokens: Vec<_> = tokens.into_iter().collect();
        for (at, token) in tokens.iter().enumerate() {
            let TokenTree::Group(group) = token else {
                continue;
            };
            let is_rsx = at >= 2
                && matches!(&tokens[at - 1], TokenTree::Punct(p) if p.as_char() == '!')
                && matches!(&tokens[at - 2], TokenTree::Ident(ident) if ident == "rsx")
                && group.delimiter() != Delimiter::None;
            if is_rsx {
                let location = tokens[macro_path_start(&tokens, at - 2)].span().start();
                let mut literals = Vec::new();
                let mut shape = String::new();
                let mut hot_indices = BTreeSet::new();
                let mut elements = Vec::new();
                let mut element_attrs = Vec::new();
                let mut topology = String::new();
                let stream = group.stream();
                match parse_with_hot_styles(stream.clone()) {
                    Ok(parsed) => {
                        let mut el_idx = 0usize;
                        authored_nodes(
                            &parsed.nodes,
                            &parsed.style_literals,
                            &mut el_idx,
                            &mut hot_indices,
                            &mut elements,
                            &mut element_attrs,
                            &mut topology,
                        );
                    }
                    Err(error) => {
                        if managed {
                            return Err(error.to_string());
                        }
                    }
                }
                describe_invocation(
                    stream.clone(),
                    &mut literals,
                    &mut shape,
                    Some(&hot_indices),
                );
                self.rsx.push(Invocation {
                    line: location.line as u32,
                    column: location.column as u32 + 1,
                    literals,
                    hot_indices,
                    shape,
                    topology,
                    elements,
                    element_attrs,
                });
                self.scan_nested_rsx(stream, managed)?;
            } else {
                self.scan_nested_rsx(group.stream(), managed)?;
            }
        }
        Ok(())
    }
}

fn authored_nodes(
    nodes: &[Node],
    style_bases: &[(usize, usize, u32)],
    element_index: &mut usize,
    hot: &mut BTreeSet<usize>,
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
                    .map(|seg| seg.ident.to_string())
                    .unwrap_or_default();
                let path_str = tokens_to_string(&element.path);
                let _ = write!(topology, "E({path_str}{{");
                let mut literal_attrs = BTreeMap::new();
                for (attr_idx, attribute) in element.attributes.iter().enumerate() {
                    match attribute {
                        Attribute::Value {
                            owner,
                            name,
                            value,
                            hot: Some(index),
                        } => {
                            hot.insert(*index as usize);
                            let key = AttrKey {
                                owner: owner.as_ref().map(|o| o.to_string()),
                                name: name.to_string(),
                            };
                            literal_attrs.insert(key, tokens_to_string(value.as_ref()));
                        }
                        Attribute::Value {
                            owner,
                            name,
                            value,
                            hot: None,
                        } => {
                            if let Some(&(_, _, base)) = style_bases
                                .iter()
                                .find(|&&(el, a, _)| el == current_el && a == attr_idx)
                            {
                                for idx in style_hot_literal_indices(value, base) {
                                    hot.insert(idx as usize);
                                }
                                let _ = write!(topology, "S({name});");
                            } else {
                                let owner_name =
                                    owner.as_ref().map(|o| o.to_string()).unwrap_or_default();
                                let expr_str = tokens_to_string(value.as_ref());
                                let _ = write!(topology, "A({owner_name}.{name}={expr_str});");
                            }
                        }
                        Attribute::Call { name, arguments } => {
                            let args_str = tokens_to_string(arguments);
                            let _ = write!(topology, "C({name}({args_str}));");
                        }
                    }
                }
                let mut text_children = Vec::new();
                for child in &element.children {
                    if let Node::Text(lit, _) = child {
                        text_children.push(lit.value());
                    }
                }
                element_attrs.push(ElementLiteralSnapshot {
                    type_name,
                    attrs: literal_attrs,
                    text_children,
                });
                topology.push('|');
                authored_nodes(
                    &element.children,
                    style_bases,
                    element_index,
                    hot,
                    elements,
                    element_attrs,
                    topology,
                );
                topology.push_str("});");
            }
            Node::If(condition, then, otherwise, _) => {
                let cond = tokens_to_string(condition.as_ref());
                let _ = write!(topology, "IF({cond}{{");
                authored_nodes(
                    then,
                    style_bases,
                    element_index,
                    hot,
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
                        elements,
                        element_attrs,
                        topology,
                    );
                }
                topology.push_str("});");
            }
            Node::For(pattern, items, body, _) => {
                let pat = tokens_to_string(pattern.as_ref());
                let it = tokens_to_string(items.as_ref());
                let _ = write!(topology, "FOR({pat} in {it}{{");
                authored_nodes(
                    body,
                    style_bases,
                    element_index,
                    hot,
                    elements,
                    element_attrs,
                    topology,
                );
                topology.push_str("});");
            }
            Node::Expr(expr, _) => {
                let expr_str = tokens_to_string(expr);
                let _ = write!(topology, "X({expr_str});");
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
    for token in tokens {
        match &token {
            TokenTree::Group(group) => {
                let (open, close) = delimiters(group.delimiter());
                shape.push(open);
                describe_invocation(group.stream(), literals, shape, hot);
                shape.push(close);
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
            _ => describe_token(shape, &token),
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

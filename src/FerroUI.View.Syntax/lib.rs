//! The grammar of `ferroui_view::rsx!` shared by macro expansion and source tools.

use proc_macro2::{extra::DelimSpan, Span, TokenStream};
use quote::ToTokens;
use syn::ext::IdentExt;
use syn::parse::{Parse, ParseStream, Parser};
use syn::{braced, token, Expr, Ident, LitStr, Pat, Path, Token};

mod macro_path;

pub use macro_path::macro_path_start;

/// Formats a parsed Rust expression into its canonical token string.
pub fn expr_to_string(expr: &Expr) -> String {
    expr.to_token_stream().to_string()
}

/// Formats any `ToTokens` syntax node (such as `Path` or `Pat`) into its canonical token string.
pub fn tokens_to_string(node: &impl ToTokens) -> String {
    node.to_token_stream().to_string()
}

/// Parses the body of an RSX invocation while retaining original token spans.
pub fn parse(tokens: TokenStream) -> syn::Result<Vec<Node>> {
    parse_with_hot_styles(tokens).map(|parsed| parsed.nodes)
}

/// Parsed RSX body together with the starting literal-token index of every
/// `styles: [...]` attribute so macro expansion and hot reload stay aligned.
pub struct ParsedRsx {
    pub nodes: Vec<Node>,
    /// `(element_index, attribute_index, starting_literal_index)` for each
    /// `styles: [...]` attribute that contains hot-reloadable style literals.
    pub style_literals: Vec<(usize, usize, u32)>,
}

/// Parses the body of an RSX invocation and records the base literal-token
/// indices for `styles: [...]` attributes.
pub fn parse_with_hot_styles(tokens: TokenStream) -> syn::Result<ParsedRsx> {
    let counter = Counter::default();
    let style_literals = std::cell::RefCell::new(Vec::new());
    let element_counter = std::cell::Cell::new(0usize);
    let nodes = (|input: ParseStream| {
        parse_nodes(input, &counter, &element_counter, &style_literals)
    })
    .parse2(tokens)?;
    Ok(ParsedRsx {
        nodes,
        style_literals: style_literals.into_inner(),
    })
}

/// Whether a single token counts as a literal slot in RSX hot-reload indexing:
/// all `TokenTree::Literal` tokens plus boolean `true` / `false` identifiers.
pub fn is_hot_literal_token(token: &proc_macro2::TokenTree) -> bool {
    match token {
        proc_macro2::TokenTree::Literal(_) => true,
        proc_macro2::TokenTree::Ident(ident) => ident == "true" || ident == "false",
        _ => false,
    }
}

/// Numbers the literal tokens of an `rsx!` in the order of the source: the
/// key of a literal for hot reload (`ferroui_view::hot`), which the runtime
/// finds again by counting the literal tokens of the macro in the file.
#[derive(Default)]
struct Counter(std::cell::Cell<u32>);

impl Counter {
    /// Current literal-token index without advancing.
    fn current(&self) -> u32 {
        self.0.get()
    }

    /// The number of the next literal, which this one takes.
    fn take(&self) -> u32 {
        let index = self.0.get();
        self.0.set(index + 1);
        index
    }

    /// Skips the literals of tokens that are not hot literals.
    fn skip(&self, tokens: TokenStream) {
        self.0.set(self.0.get() + count_literal_tokens(tokens));
    }
}

/// Counts literal slots in `tokens` using the exact rule of [`is_hot_literal_token`].
pub fn count_literal_tokens(tokens: TokenStream) -> u32 {
    tokens
        .into_iter()
        .map(|token| match token {
            proc_macro2::TokenTree::Group(group) => count_literal_tokens(group.stream()),
            other if is_hot_literal_token(&other) => 1,
            _ => 0,
        })
        .sum()
}

/// Whether a `syn::Expr` is a unary-negated numeric literal (`-12.0`, `-4`)
/// whose single numeric literal token is hot-reloadable without signed-MIN overflow.
pub fn is_hot_neg_numeric_literal(expr: &Expr) -> bool {
    let Expr::Unary(unary) = expr else {
        return false;
    };
    if !matches!(unary.op, syn::UnOp::Neg(_)) || !unary.attrs.is_empty() {
        return false;
    }
    let Expr::Lit(lit) = unary.expr.as_ref() else {
        return false;
    };
    if !lit.attrs.is_empty() {
        return false;
    }
    match &lit.lit {
        syn::Lit::Float(_) => true,
        syn::Lit::Int(int) => {
            let Ok(mag) = int.base10_parse::<u128>() else {
                return false;
            };
            let max_pos = match int.suffix() {
                "i8" => i8::MAX as u128,
                "i16" => i16::MAX as u128,
                "i32" | "" => i32::MAX as u128,
                "i64" => i64::MAX as u128,
                "i128" => i128::MAX as u128,
                "isize" => i32::MAX as u128,
                _ => return false,
            };
            mag <= max_pos
        }
        _ => false,
    }
}

/// Whether `expr` is a tuple of 2 to 4 numeric literals (e.g. `(12.0, 6.0)`
/// for `Thickness` or `(8.0, 8.0, 0.0, 0.0)` for `CornerRadius`) where every
/// element is a positive or unary-negated numeric literal.
pub fn is_hot_numeric_tuple(expr: &Expr) -> bool {
    match expr {
        Expr::Tuple(tuple)
            if tuple.attrs.is_empty() && (2..=4).contains(&tuple.elems.len()) =>
        {
            tuple.elems.iter().all(|elem| {
                matches!(
                    elem,
                    Expr::Lit(lit)
                        if lit.attrs.is_empty()
                            && matches!(lit.lit, syn::Lit::Int(_) | syn::Lit::Float(_))
                ) || is_hot_neg_numeric_literal(elem)
            })
        }
        _ => false,
    }
}

/// Collects the hot-reloadable literal-token indices inside a `styles: [...]`
/// expression, starting at `base_index` in exact source token order.
pub fn style_hot_literal_indices(expr: &Expr, base_index: u32) -> Vec<u32> {
    let mut cursor = base_index;
    let mut out = Vec::new();
    collect_style_literals(expr, &mut cursor, &mut out);
    out
}

/// Rewrites hot-reloadable literal arguments inside a `styles: [...]` expression
/// (`style("Selector")`, `.set(Prop, lit)`, `.nested(...)`) by passing each
/// `(literal_index, literal_tokens)` to `wrap`.
pub fn rewrite_style_hot_literals(
    expr: &Expr,
    base_index: u32,
    wrap: &impl Fn(u32, &TokenStream) -> TokenStream,
) -> TokenStream {
    let mut cursor = base_index;
    rewrite_style_expr(expr, &mut cursor, wrap)
}

/// Rewrites a hot-reloadable literal value expression (plain literal, unary
/// negated numeric literal, or 2-4 numeric tuple literal) starting at `base_index`.
pub fn rewrite_hot_value_expr(
    expr: &Expr,
    base_index: u32,
    wrap: &impl Fn(u32, &TokenStream) -> TokenStream,
) -> Option<TokenStream> {
    let mut cursor = base_index;
    rewrite_single_hot_value(expr, &mut cursor, wrap)
}

/// Collects all hot-reloadable literal-token indices of a value expression
/// (plain literal, unary negated numeric literal, or 2-4 numeric tuple literal).
pub fn collect_hot_value_indices(expr: &Expr, base_index: u32) -> Vec<u32> {
    let mut cursor = base_index;
    let mut out = Vec::new();
    collect_single_hot_value(expr, &mut cursor, &mut out);
    out
}

fn collect_single_hot_value(expr: &Expr, cursor: &mut u32, out: &mut Vec<u32>) -> bool {
    if is_hot_literal(expr) {
        out.push(*cursor);
        *cursor += 1;
        return true;
    }
    if is_hot_neg_numeric_literal(expr) {
        out.push(*cursor);
        *cursor += 1;
        return true;
    }
    if is_hot_numeric_tuple(expr) {
        if let Expr::Tuple(tuple) = expr {
            for _ in &tuple.elems {
                out.push(*cursor);
                *cursor += 1;
            }
            return true;
        }
    }
    false
}

fn rewrite_single_hot_value(
    expr: &Expr,
    cursor: &mut u32,
    wrap: &impl Fn(u32, &TokenStream) -> TokenStream,
) -> Option<TokenStream> {
    if is_hot_literal(expr) {
        let idx = *cursor;
        *cursor += 1;
        return Some(wrap(idx, &expr.to_token_stream()));
    }
    if let Expr::Unary(unary) = expr {
        if is_hot_neg_numeric_literal(expr) {
            let idx = *cursor;
            *cursor += 1;
            let inner = wrap(idx, &unary.expr.to_token_stream());
            return Some(quote::quote! { -(#inner) });
        }
    }
    if let Expr::Tuple(tuple) = expr {
        if is_hot_numeric_tuple(expr) {
            let elems: Vec<TokenStream> = tuple
                .elems
                .iter()
                .map(|elem| {
                    rewrite_single_hot_value(elem, cursor, wrap)
                        .expect("numeric tuple elements are hot numeric literals")
                })
                .collect();
            return Some(quote::quote! { (#(#elems),*) });
        }
    }
    None
}

fn skip_attrs(attrs: &[syn::Attribute], cursor: &mut u32) {
    for attr in attrs {
        *cursor += count_literal_tokens(attr.to_token_stream());
    }
}

fn is_style_call(func: &Expr) -> bool {
    matches!(
        func,
        Expr::Path(path) if path.path.segments.last().is_some_and(|seg| seg.ident == "style")
    )
}

fn collect_style_literals(expr: &Expr, cursor: &mut u32, out: &mut Vec<u32>) {
    match expr {
        Expr::Array(array) => {
            skip_attrs(&array.attrs, cursor);
            for elem in &array.elems {
                collect_style_literals(elem, cursor, out);
            }
        }
        Expr::Reference(reference) => {
            skip_attrs(&reference.attrs, cursor);
            collect_style_literals(&reference.expr, cursor, out);
        }
        Expr::Paren(paren) => {
            skip_attrs(&paren.attrs, cursor);
            collect_style_literals(&paren.expr, cursor, out);
        }
        Expr::Group(group) => {
            skip_attrs(&group.attrs, cursor);
            collect_style_literals(&group.expr, cursor, out);
        }
        Expr::Call(call) if is_style_call(&call.func) && call.args.len() == 1 => {
            skip_attrs(&call.attrs, cursor);
            *cursor += count_literal_tokens(call.func.to_token_stream());
            let arg = &call.args[0];
            if !collect_single_hot_value(arg, cursor, out) {
                *cursor += count_literal_tokens(arg.to_token_stream());
            }
        }
        Expr::MethodCall(call) => {
            skip_attrs(&call.attrs, cursor);
            collect_style_literals(&call.receiver, cursor, out);
            if let Some(turbofish) = &call.turbofish {
                *cursor += count_literal_tokens(turbofish.to_token_stream());
            }
            let method = call.method.to_string();
            if method == "set" && call.args.len() == 2 {
                *cursor += count_literal_tokens(call.args[0].to_token_stream());
                let val = &call.args[1];
                if !collect_single_hot_value(val, cursor, out) {
                    *cursor += count_literal_tokens(val.to_token_stream());
                }
            } else if method == "nested" && call.args.len() == 1 {
                collect_style_literals(&call.args[0], cursor, out);
            } else {
                for arg in &call.args {
                    *cursor += count_literal_tokens(arg.to_token_stream());
                }
            }
        }
        _ => {
            *cursor += count_literal_tokens(expr.to_token_stream());
        }
    }
}

fn rewrite_style_expr(
    expr: &Expr,
    cursor: &mut u32,
    wrap: &impl Fn(u32, &TokenStream) -> TokenStream,
) -> TokenStream {
    match expr {
        Expr::Array(array) => {
            let attrs = &array.attrs;
            skip_attrs(attrs, cursor);
            let elems: Vec<TokenStream> = array
                .elems
                .iter()
                .map(|elem| rewrite_style_expr(elem, cursor, wrap))
                .collect();
            quote::quote! { #(#attrs)* [#(#elems),*] }
        }
        Expr::Reference(reference) => {
            let attrs = &reference.attrs;
            skip_attrs(attrs, cursor);
            let mutability = &reference.mutability;
            let inner = rewrite_style_expr(&reference.expr, cursor, wrap);
            quote::quote! { #(#attrs)* &#mutability #inner }
        }
        Expr::Paren(paren) => {
            let attrs = &paren.attrs;
            skip_attrs(attrs, cursor);
            let inner = rewrite_style_expr(&paren.expr, cursor, wrap);
            quote::quote! { #(#attrs)* (#inner) }
        }
        Expr::Group(group) => {
            let attrs = &group.attrs;
            skip_attrs(attrs, cursor);
            let inner = rewrite_style_expr(&group.expr, cursor, wrap);
            quote::quote! { #(#attrs)* #inner }
        }
        Expr::Call(call) if is_style_call(&call.func) && call.args.len() == 1 => {
            let attrs = &call.attrs;
            skip_attrs(attrs, cursor);
            let func = &call.func;
            *cursor += count_literal_tokens(func.to_token_stream());
            let arg = &call.args[0];
            let arg_tokens = rewrite_single_hot_value(arg, cursor, wrap).unwrap_or_else(|| {
                let tokens = arg.to_token_stream();
                *cursor += count_literal_tokens(tokens.clone());
                tokens
            });
            quote::quote! { #(#attrs)* #func(#arg_tokens) }
        }
        Expr::MethodCall(call) => {
            let attrs = &call.attrs;
            skip_attrs(attrs, cursor);
            let receiver = rewrite_style_expr(&call.receiver, cursor, wrap);
            let method = &call.method;
            let turbofish = &call.turbofish;
            if let Some(turbofish) = turbofish {
                *cursor += count_literal_tokens(turbofish.to_token_stream());
            }
            let method_name = method.to_string();
            let args: Vec<TokenStream> = if method_name == "set" && call.args.len() == 2 {
                let prop = call.args[0].to_token_stream();
                *cursor += count_literal_tokens(prop.clone());
                let val = &call.args[1];
                let val_tokens =
                    rewrite_single_hot_value(val, cursor, wrap).unwrap_or_else(|| {
                        let tokens = val.to_token_stream();
                        *cursor += count_literal_tokens(tokens.clone());
                        tokens
                    });
                vec![prop, val_tokens]
            } else if method_name == "nested" && call.args.len() == 1 {
                vec![rewrite_style_expr(&call.args[0], cursor, wrap)]
            } else {
                call.args
                    .iter()
                    .map(|arg| {
                        let tokens = arg.to_token_stream();
                        *cursor += count_literal_tokens(tokens.clone());
                        tokens
                    })
                    .collect()
            };
            quote::quote! { #(#attrs)* #receiver.#method #turbofish (#(#args),*) }
        }
        _ => {
            let tokens = expr.to_token_stream();
            *cursor += count_literal_tokens(tokens.clone());
            tokens
        }
    }
}

fn parse_nodes(
    input: ParseStream,
    counter: &Counter,
    element_counter: &std::cell::Cell<usize>,
    style_literals: &std::cell::RefCell<Vec<(usize, usize, u32)>>,
) -> syn::Result<Vec<Node>> {
    let mut nodes = Vec::new();
    while !input.is_empty() {
        nodes.push(parse_node(input, counter, element_counter, style_literals)?);
        if input.peek(Token![,]) {
            input.parse::<Token![,]>()?;
        }
    }
    Ok(nodes)
}

/// A parsed child or root of an RSX tree. Literal indices match hot reload.
pub enum Node {
    Element(ElementNode),
    Text(LitStr, u32),
    Expr(Expr, Span),
    If(Box<Expr>, Vec<Node>, Option<Vec<Node>>, Span),
    For(Box<Pat>, Box<Expr>, Vec<Node>, Span),
}

/// A control or component invocation, with the braces retained for source edits.
pub struct ElementNode {
    pub path: Path,
    pub braces: DelimSpan,
    pub attributes: Vec<Attribute>,
    pub children: Vec<Node>,
}

/// A builder call in a control or component body.
pub enum Attribute {
    /// `name: value` or `Owner.name: value`.
    Value {
        /// `Owner` of `Owner.name`.
        owner: Option<Ident>,
        name: Ident,
        value: Box<Expr>,
        /// The number of the literal when the value is one that hot reload
        /// can change.
        hot: Option<u32>,
    },
    /// `name(arguments)`: a method of the builder with several arguments.
    Call {
        name: Ident,
        arguments: syn::punctuated::Punctuated<Expr, Token![,]>,
    },
}

fn parse_children(
    input: ParseStream,
    counter: &Counter,
    element_counter: &std::cell::Cell<usize>,
    style_literals: &std::cell::RefCell<Vec<(usize, usize, u32)>>,
) -> syn::Result<Vec<Node>> {
    let content;
    braced!(content in input);
    parse_nodes(&content, counter, element_counter, style_literals)
}

/// Whether a value is a literal that hot reload can change: text, a number,
/// a character, or a boolean.
pub fn is_hot_literal(value: &Expr) -> bool {
    matches!(
        value,
        Expr::Lit(lit)
            if lit.attrs.is_empty()
                && matches!(
                    lit.lit,
                    syn::Lit::Str(_)
                        | syn::Lit::Int(_)
                        | syn::Lit::Float(_)
                        | syn::Lit::Char(_)
                        | syn::Lit::Bool(_)
                )
    )
}

fn parse_node(
    input: ParseStream,
    counter: &Counter,
    element_counter: &std::cell::Cell<usize>,
    style_literals: &std::cell::RefCell<Vec<(usize, usize, u32)>>,
) -> syn::Result<Node> {
    {
        if input.peek(LitStr) {
            let text: LitStr = input.parse()?;
            return Ok(Node::Text(text, counter.take()));
        }
        if input.peek(token::Brace) {
            let span = input.span();
            let content;
            braced!(content in input);
            let expr: Expr = content.parse()?;
            counter.skip(expr.to_token_stream());
            return Ok(Node::Expr(expr, span));
        }
        if input.peek(Token![if]) {
            let span = input.span();
            input.parse::<Token![if]>()?;
            let condition = Expr::parse_without_eager_brace(input)?;
            counter.skip(condition.to_token_stream());
            let then = parse_children(input, counter, element_counter, style_literals)?;
            let otherwise = if input.peek(Token![else]) {
                input.parse::<Token![else]>()?;
                if input.peek(Token![if]) {
                    Some(vec![parse_node(input, counter, element_counter, style_literals)?])
                } else {
                    Some(parse_children(input, counter, element_counter, style_literals)?)
                }
            } else {
                None
            };
            return Ok(Node::If(Box::new(condition), then, otherwise, span));
        }
        if input.peek(Token![for]) {
            let span = input.span();
            input.parse::<Token![for]>()?;
            let pattern = Pat::parse_single(input)?;
            counter.skip(pattern.to_token_stream());
            input.parse::<Token![in]>()?;
            let items = Expr::parse_without_eager_brace(input)?;
            counter.skip(items.to_token_stream());
            let body = parse_children(input, counter, element_counter, style_literals)?;
            return Ok(Node::For(Box::new(pattern), Box::new(items), body, span));
        }
        let path: Path = input.call(Path::parse_mod_style)?;
        let element_index = element_counter.get();
        element_counter.set(element_index + 1);
        let content;
        let braces = braced!(content in input).span;
        let mut attributes = Vec::new();
        let mut children = Vec::new();
        while !content.is_empty() {
            if content.peek(Ident::peek_any) && content.peek2(token::Paren) {
                let name = content.call(Ident::parse_any)?;
                let arguments;
                syn::parenthesized!(arguments in content);
                let arguments = arguments.parse_terminated(Expr::parse, Token![,])?;
                counter.skip(arguments.to_token_stream());
                attributes.push(Attribute::Call { name, arguments });
            } else if content.peek(Ident::peek_any)
                && (content.peek2(Token![,]) || is_last_token(&content))
            {
                // `name` alone: the setter of the name with the variable of
                // the name, as a field of a struct is given.
                let name = content.call(Ident::parse_any)?;
                let value: Expr = syn::parse_quote!(#name);
                attributes.push(Attribute::Value {
                    owner: None,
                    name,
                    value: Box::new(value),
                    hot: None,
                });
            } else if is_attribute(&content) {
                let owner = if content.peek2(Token![.]) {
                    let owner = content.call(Ident::parse_any)?;
                    content.parse::<Token![.]>()?;
                    Some(owner)
                } else {
                    None
                };
                let name = content.call(Ident::parse_any)?;
                content.parse::<Token![:]>()?;
                let value: Expr = content.parse()?;
                let attr_index = attributes.len();
                let hot = if is_hot_literal(&value) {
                    Some(counter.take())
                } else if is_hot_neg_numeric_literal(&value) || is_hot_numeric_tuple(&value) {
                    let base = counter.current();
                    counter.skip(value.to_token_stream());
                    Some(base)
                } else {
                    let base = counter.current();
                    if owner.is_none() && name == "styles" {
                        let indices = style_hot_literal_indices(&value, base);
                        if !indices.is_empty() {
                            style_literals
                                .borrow_mut()
                                .push((element_index, attr_index, base));
                        }
                    }
                    counter.skip(value.to_token_stream());
                    None
                };
                attributes.push(Attribute::Value {
                    owner,
                    name,
                    value: Box::new(value),
                    hot,
                });
            } else {
                children.push(parse_node(&content, counter, element_counter, style_literals)?);
            }
            if content.peek(Token![,]) {
                content.parse::<Token![,]>()?;
            }
        }
        Ok(Node::Element(ElementNode {
            path,
            braces,
            attributes,
            children,
        }))
    }
}

/// Whether the next token is the last one of the stream.
fn is_last_token(input: ParseStream) -> bool {
    let fork = input.fork();
    fork.parse::<proc_macro2::TokenTree>().is_ok() && fork.is_empty()
}

/// `name: ...` or `Owner.name: ...`, as opposed to a child element
/// (`Name { ... }`, `module::Name { ... }`).
fn is_attribute(input: ParseStream) -> bool {
    let fork = input.fork();
    if fork.call(Ident::parse_any).is_err() {
        return false;
    }
    if fork.peek(Token![.]) {
        let _ = fork.parse::<Token![.]>();
        if fork.call(Ident::parse_any).is_err() {
            return false;
        }
    }
    fork.peek(Token![:]) && !fork.peek(Token![::])
}

/// `StackPanel` as `stack_panel`.
pub fn snake_case(name: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = name.chars().collect();
    for (index, &char) in chars.iter().enumerate() {
        if char.is_uppercase() {
            let previous_lower =
                index > 0 && (chars[index - 1].is_lowercase() || chars[index - 1].is_ascii_digit());
            let next_lower = chars.get(index + 1).is_some_and(|next| next.is_lowercase());
            let previous_upper = index > 0 && chars[index - 1].is_uppercase();
            if index > 0 && (previous_lower || (previous_upper && next_lower)) {
                out.push('_');
            }
            out.extend(char.to_lowercase());
        } else {
            out.push(char);
        }
    }
    out
}

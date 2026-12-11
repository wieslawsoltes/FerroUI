use proc_macro2::{Ident, Spacing, TokenTree};

/// Finds the first token of a macro path given its final identifier.
pub fn macro_path_start(tokens: &[TokenTree], mut identifier: usize) -> usize {
    let separator = |end: usize| {
        end >= 2
            && matches!(&tokens[end - 2], TokenTree::Punct(p) if p.as_char() == ':' && p.spacing() == Spacing::Joint)
            && matches!(&tokens[end - 1], TokenTree::Punct(p) if p.as_char() == ':')
    };
    while separator(identifier)
        && identifier >= 3
        && matches!(&tokens[identifier - 3], TokenTree::Ident(segment) if is_path_segment(segment))
    {
        identifier -= 3;
    }
    if separator(identifier) {
        identifier - 2
    } else {
        identifier
    }
}

fn is_path_segment(segment: &Ident) -> bool {
    let name = segment.to_string();
    matches!(name.as_str(), "crate" | "self" | "super" | "Self")
        || syn::parse_str::<syn::Ident>(&name).is_ok()
}

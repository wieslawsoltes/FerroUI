//! Keep the lifted Rust expressions and comments at the original wrapper slot.
use crate::blocks::{comment_spans, comment_starts};
use crate::wrap_edits::{line_indent, token_starts};
use crate::{RsxNode, RsxProjection};
use ferroui_designer_core::{SourceSpan, TextPatch};
use proc_macro2::TokenStream;
use std::collections::{BTreeMap, BTreeSet};

impl RsxProjection<'_> {
    pub(super) fn lift_wrapper_source(
        &self,
        parent: usize,
        wrapper: &RsxNode,
        mut values: BTreeMap<usize, Vec<TextPatch>>,
    ) -> Result<TextPatch, String> {
        let span = wrapper.child_span();
        let original = &self.source[span.range()];
        let tokens = original
            .parse()
            .map_err(|_| "The Rust wrapper span is ambiguous")?;
        let mut comments = comment_spans(original, tokens).into_iter().peekable();
        let within_collection = self.nodes[parent].child_collection.is_some();
        let indent = line_indent(self.source, span.start);
        let separator = lift_separator(self.source, span, indent);
        let mut parts = Vec::new();
        let mut end = 0;
        for (position, &index) in wrapper.child_indices.iter().enumerate() {
            let child = self.nodes[index].child_span();
            if child.start < span.start + end || child.end > span.end {
                return Err("The mapped Rust children overlap or leave the wrapper span".into());
            }
            let relative = SourceSpan::new(child.start - span.start, child.end - span.start);
            while comments
                .peek()
                .is_some_and(|comment| comment.end <= relative.start)
            {
                parts.push(original[comments.next().unwrap().range()].trim().to_owned());
            }
            while comments
                .peek()
                .is_some_and(|comment| comment.start < relative.end)
            {
                let comment = comments.next().unwrap();
                if comment.start < relative.start || comment.end > relative.end {
                    return Err("A comment crosses a lifted Rust child boundary".into());
                }
            }
            let element =
                self.moved_child(index, parent, values.remove(&index).unwrap_or_default())?;
            let mut element = dedent_child(element, line_indent(self.source, child.start), indent)?;
            if within_collection && position + 1 != wrapper.child_indices.len() {
                element.push(',');
            }
            parts.push(element);
            end = relative.end;
        }
        let trailing_comments = comments.peek().is_some();
        parts.extend(comments.map(|comment| original[comment.range()].trim().to_owned()));
        let mut replacement = parts.join(&separator);
        if trailing_comments
            && !self.source[span.end..]
                .trim_start_matches([' ', '\t'])
                .starts_with(['\r', '\n'])
        {
            // End a line comment before the parent's original comma or closing delimiter.
            replacement.push_str(&separator);
        }
        Ok(TextPatch { span, replacement })
    }
}

fn lift_separator(source: &str, span: SourceSpan, indent: Option<&str>) -> String {
    let wrapper = &source[span.range()];
    if indent.is_none() && !wrapper.contains('\n') {
        return " ".into();
    }
    let newline = if wrapper.contains("\r\n")
        || source[..span.start]
            .rsplit_once('\n')
            .is_some_and(|(before, _)| before.ends_with('\r'))
    {
        "\r\n"
    } else {
        "\n"
    };
    let indent = indent.unwrap_or_else(|| {
        let line = source[..span.start].rsplit('\n').next().unwrap_or_default();
        &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
    });
    format!("{newline}{indent}")
}

fn dedent_child(
    source: String,
    original: Option<&str>,
    destination: Option<&str>,
) -> Result<String, String> {
    let Some((destination, original)) = destination.zip(original) else {
        return Ok(source);
    };
    if original.len() <= destination.len() || !original.starts_with(destination) {
        return Ok(source);
    }
    let tokens: TokenStream = source
        .parse()
        .map_err(|_| "A lifted Rust child has incomplete tokens")?;
    let mut offsets = BTreeSet::new();
    offsets.extend(comment_starts(&source, tokens.clone()));
    token_starts(tokens, &mut offsets);
    // Only token-leading whitespace moves. Raw strings and block comment interiors are untouched.
    let patches = offsets
        .into_iter()
        .filter(|&offset| offset > 0)
        .filter_map(|offset| {
            let line = line_indent(&source, offset)?;
            if !line.starts_with(original) {
                return None;
            }
            let line_start = offset - line.len();
            Some(TextPatch {
                span: SourceSpan::new(line_start + destination.len(), line_start + original.len()),
                replacement: String::new(),
            })
        })
        .collect();
    TextPatch::apply_all(&source, patches).map_err(|error| error.to_string())
}

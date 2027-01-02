//! Regular expressions.

use super::{Evaluator, Outcome, Scalar};
use crate::calc::value::{text, Array, Value};
use crate::value::{CellValue, ErrorKind};
use std::sync::Arc;

#[cfg(feature = "regex")]
pub(in crate::calc) type Expression = fancy_regex::Regex;
/// Without the feature `regex` there are no regular expressions.
#[cfg(not(feature = "regex"))]
pub(in crate::calc) enum Expression {}

#[cfg(feature = "regex")]
fn compile(pattern: &str, ignores_case: bool) -> Option<Expression> {
    fancy_regex::RegexBuilder::new(pattern).case_insensitive(ignores_case).build().ok()
}

#[cfg(not(feature = "regex"))]
fn compile(_: &str, _: bool) -> Option<Expression> {
    None
}

/// The places of a match and of its groups.
type Match = Vec<Option<(usize, usize)>>;

/// The first matches, at most `limit`. A pattern that takes too long is an error.
#[cfg(feature = "regex")]
fn matches(expression: &Expression, text: &str, limit: usize) -> Result<Vec<Match>, ErrorKind> {
    expression
        .captures_iter(text)
        .take(limit)
        .map(|captures| {
            let captures = captures.map_err(|_| ErrorKind::Value)?;
            Ok(captures.iter().map(|group| group.map(|group| (group.start(), group.end()))).collect())
        })
        .collect()
}

#[cfg(not(feature = "regex"))]
fn matches(expression: &Expression, _: &str, _: usize) -> Result<Vec<Match>, ErrorKind> {
    match *expression {}
}

fn expression_of(e: &mut Evaluator, pattern: &CellValue, ignores_case: f64) -> Result<Arc<Expression>, ErrorKind> {
    if !cfg!(feature = "regex") {
        return Err(ErrorKind::Name);
    }
    if ignores_case != 0.0 && ignores_case != 1.0 {
        return Err(ErrorKind::Value);
    }
    let key = (text(pattern)?, ignores_case == 1.0);
    let expressions = &mut e.shared.expressions;
    if let Some(expression) = expressions.get(&key) {
        return expression.clone().ok_or(ErrorKind::Value);
    }
    let expression = compile(&key.0, key.1).map(Arc::new);
    expressions.insert(key, expression.clone());
    expression.ok_or(ErrorKind::Value)
}

pub(super) fn test(e: &mut Evaluator, a: &[CellValue]) -> Scalar {
    let ignores_case = e.number_or(a, 2, 0.0)?;
    let expression = expression_of(e, &a[1], ignores_case)?;
    Ok((!matches(&expression, &text(&a[0])?, 1)?.is_empty()).into())
}

pub(super) fn extract(e: &mut Evaluator, a: &[Value]) -> Outcome {
    let (source, pattern) = (e.one(a[0].clone()), e.one(a[1].clone()));
    let (mode, ignores_case) = (e.number_of(a, 2, 0.0)?.trunc(), e.number_of(a, 3, 0.0)?);
    let expression = expression_of(e, &pattern, ignores_case)?;
    let source = text(&source)?;
    let part = |place: &Option<(usize, usize)>| CellValue::text(place.map_or("", |(begin, end)| &source[begin..end]));
    let found = matches(&expression, &source, if mode == 1.0 { usize::MAX } else { 1 })?;
    let first = found.first().ok_or(ErrorKind::NotAvailable)?;
    match mode as i64 {
        0 => Ok(Value::Single(part(&first[0]))),
        1 => Ok(Array::column(found.iter().map(|found| part(&found[0])).collect()).into()),
        2 if first.len() > 1 => Ok(Array::row(first[1..].iter().map(part).collect()).into()),
        2 => Err(ErrorKind::NotAvailable),
        _ => Err(ErrorKind::Value),
    }
}

pub(super) fn replace(e: &mut Evaluator, a: &[CellValue]) -> Scalar {
    let (occurrence, ignores_case) = (e.number_or(a, 3, 0.0)?.trunc(), e.number_or(a, 4, 0.0)?);
    let expression = expression_of(e, &a[1], ignores_case)?;
    let (source, replacement) = (text(&a[0])?, text(&a[2])?);
    let found = matches(&expression, &source, usize::MAX)?;
    let chosen = match occurrence {
        0.0 => 0..found.len(),
        number => {
            let index = if number > 0.0 { number - 1.0 } else { found.len() as f64 + number };
            if index < 0.0 || index >= found.len() as f64 {
                return Ok(CellValue::Text(source));
            }
            index as usize..index as usize + 1
        }
    };
    let mut result = String::new();
    let mut end = 0;
    for groups in &found[chosen] {
        let Some((begin, next)) = groups[0] else { continue };
        result.push_str(&source[end..begin]);
        expand(&replacement, &source, groups, &mut result)?;
        end = next;
    }
    result.push_str(&source[end..]);
    super::text::limited(result)
}

/// Writes a replacement: `$1` and `${1}` are groups, `$$` is the sign itself.
fn expand(replacement: &str, source: &str, groups: &Match, out: &mut String) -> Result<(), ErrorKind> {
    let mut rest = replacement;
    while let Some(at) = rest.find(['$', '\\']) {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        if let Some(after) = after.strip_prefix('$').filter(|_| rest[at..].starts_with('$')) {
            out.push('$');
            rest = after;
            continue;
        }
        let (inner, has_braces) = after.strip_prefix('{').map_or((after, false), |inner| (inner, true));
        let digits = inner.bytes().take_while(u8::is_ascii_digit).count();
        let is_closed = !has_braces || inner[digits..].starts_with('}');
        if digits == 0 || !is_closed {
            out.push_str(&rest[at..=at]);
            rest = after;
            continue;
        }
        let group: usize = inner[..digits].parse().map_err(|_| ErrorKind::Value)?;
        if let Some((begin, end)) = groups.get(group).ok_or(ErrorKind::Value)? {
            out.push_str(&source[*begin..*end]);
        }
        rest = &inner[digits + usize::from(has_braces)..];
    }
    out.push_str(rest);
    Ok(())
}

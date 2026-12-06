//! The autolinks extension of GitHub Flavored Markdown: web addresses (`https://`, `http://`,
//! `www.`) and mail addresses in text become links without angle brackets. The parser has only
//! the angle bracket form of CommonMark, so the control finds these in the text it is given.
//!
//! The rules follow the extension: an address starts at the start of the text, after white space
//! or after one of `*`, `_`, `~` and `(`; it ends before white space or `<`; trailing punctuation
//! and a closing parenthesis without its opening one are not part of it; and its domain has at
//! least one period, with no underscore in its last two segments.

/// An address found in text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Autolink {
    /// The bytes of the text the link covers.
    pub start: usize,
    pub end: usize,
    /// The address the link opens.
    pub address: String,
}

const PREFIXES: &[&str] = &["https://", "http://", "www."];

fn starts_link(text: &str, index: usize) -> bool {
    match text[..index].chars().next_back() {
        None => true,
        Some(c) => c.is_whitespace() || matches!(c, '*' | '_' | '~' | '('),
    }
}

/// Whether `domain` is a valid domain of the extension.
fn is_valid_domain(domain: &str) -> bool {
    if domain.is_empty() || !domain.contains('.') {
        return false;
    }
    if !domain.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.')) {
        return false;
    }
    let segments: Vec<&str> = domain.split('.').collect();
    if segments.iter().any(|segment| segment.is_empty()) {
        return false;
    }
    !segments.iter().rev().take(2).any(|segment| segment.contains('_'))
}

/// The end of an address that starts at `start` and whose candidate text ends at `end`, without
/// its trailing punctuation.
fn trim_end(text: &str, start: usize, mut end: usize) -> usize {
    loop {
        let candidate = &text[start..end];
        let Some(last) = candidate.chars().next_back() else { return end };
        if matches!(last, '?' | '!' | '.' | ',' | ':' | '*' | '_' | '~' | '\'' | '"') {
            end -= last.len_utf8();
        } else if last == ')' && candidate.matches(')').count() > candidate.matches('(').count() {
            end -= 1;
        } else if last == ';' {
            // An entity reference at the end (`&amp;`) is not part of the address.
            match candidate.rfind('&') {
                Some(ampersand)
                    if candidate[ampersand + 1..candidate.len() - 1].chars().all(|c| c.is_ascii_alphanumeric())
                        && ampersand + 1 < candidate.len() - 1 =>
                {
                    end = start + ampersand;
                }
                _ => return end,
            }
        } else {
            return end;
        }
    }
}

fn web_link_at(text: &str, start: usize) -> Option<Autolink> {
    let rest = &text[start..];
    let prefix = PREFIXES.iter().find(|prefix| {
        rest.len() >= prefix.len() && rest.is_char_boundary(prefix.len()) && rest[..prefix.len()].eq_ignore_ascii_case(prefix)
    })?;
    if !starts_link(text, start) {
        return None;
    }
    let length = rest.find(|c: char| c.is_whitespace() || c == '<').unwrap_or(rest.len());
    let end = trim_end(text, start, start + length);
    let after_scheme = if *prefix == "www." { start } else { start + prefix.len() };
    if end <= after_scheme {
        return None;
    }
    let host = &text[after_scheme..end];
    let domain_end = host.find(['/', '?', '#']).unwrap_or(host.len());
    if !is_valid_domain(&host[..domain_end]) {
        return None;
    }
    let label = &text[start..end];
    let address = if *prefix == "www." { format!("http://{label}") } else { label.to_owned() };
    Some(Autolink { start, end, address })
}

fn mail_link_at(text: &str, at: usize) -> Option<Autolink> {
    let is_local = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-' | '_');
    // The local part: the characters of an address before the `@`.
    let start = text[..at].char_indices().rev().take_while(|(_, c)| is_local(*c)).last().map(|(index, _)| index)?;
    let domain_length = text[at + 1..]
        .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')))
        .unwrap_or(text.len() - at - 1);
    let mut end = at + 1 + domain_length;
    while text[..end].ends_with('.') {
        end -= 1;
    }
    let domain = &text[at + 1..end];
    if !domain.contains('.') || domain.ends_with(['-', '_']) || !is_valid_domain(domain) {
        return None;
    }
    let label = &text[start..end];
    Some(Autolink { start, end, address: format!("mailto:{label}") })
}

/// The first address in `text`.
pub(crate) fn find_autolink(text: &str) -> Option<Autolink> {
    let mut best: Option<Autolink> = None;
    for (index, c) in text.char_indices() {
        if best.as_ref().is_some_and(|found| index >= found.start) {
            break;
        }
        let found = match c {
            'h' | 'H' | 'w' | 'W' => web_link_at(text, index),
            '@' => mail_link_at(text, index),
            _ => None,
        };
        if let Some(found) = found {
            if best.as_ref().is_none_or(|current| found.start < current.start) {
                best = Some(found);
            }
        }
    }
    best
}

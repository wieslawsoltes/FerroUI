//! Composable, expressive element selectors (`by::id`, `by::role`, `by::text`, `by::css`, etc.).

use serde::{Deserialize, Serialize};
use std::fmt;

/// Attribute matching operator for CSS `[attr op val]` predicates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttrMatchOp {
    /// `[attr]` — attribute is present and non-empty (or boolean true).
    Exists,
    /// `[attr="val"]` — exact match.
    Equals,
    /// `[attr*="val"]` — substring match (empty pattern never matches).
    Contains,
    /// `[attr^="val"]` — prefix match (empty pattern never matches).
    StartsWith,
    /// `[attr$="val"]` — suffix match (empty pattern never matches).
    EndsWith,
    /// `[attr~="val"]` — whitespace-separated word match.
    WordMatch,
    /// `[attr|="val"]` — exact or `val-` hyphen-prefix match.
    DashMatch,
}

/// A composable query for locating elements in a FerroUI visual, logical, or automation tree.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Selector {
    /// Matches any element.
    Any,
    /// Matches by `AutomationProperties.AutomationId` or `StyledElement.Name`.
    Id { value: String },
    /// Matches by exact `StyledElement.Name`.
    Name { value: String },
    /// Matches by exact automation name or visible text.
    Text { value: String },
    /// Matches by case-insensitive substring in text, automation name, or control name.
    TextContains { value: String },
    /// Matches by `AutomationControlType` or WAI-ARIA role (e.g., `"button"`, `"heading"`, `"Slider"`).
    Role { value: String },
    /// Matches by FerroUI control type name (e.g., `"Button"`, `"TextBox"`, `"NavigationViewItem"`).
    Type { value: String },
    /// Matches by presence of a FerroUI style class or pseudo-class (e.g., `"accent"`, `":checked"`).
    Class { value: String },
    /// Matches using the native FerroUI CSS-like selector parser (e.g., `"Button.accent:pointerover"`).
    Css { value: String },
    /// Matches CSS attribute predicates (`[attr]`, `[attr="val"]`, `^=`, `$=`, `*=`, `~=`, `|=`, `i`/`s`).
    Attr {
        name: String,
        attr_op: AttrMatchOp,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<String>,
        #[serde(default)]
        case_insensitive: bool,
    },
    /// Matches elements whose effective visibility equals `value`.
    Visible { value: bool },
    /// Matches elements whose effective enabled state equals `value`.
    Enabled { value: bool },
    /// Matches elements whose toggle/check state equals `value`.
    Checked { value: bool },
    /// Matches elements that currently hold keyboard focus.
    Focused { value: bool },
    /// Matches elements whose center is directly hit-testable (not occluded).
    Hittable { value: bool },
    /// Logical conjunction: all sub-selectors must match.
    And { terms: Vec<Selector> },
    /// Logical disjunction: at least one sub-selector must match.
    Or { terms: Vec<Selector> },
    /// Negation: sub-selector must not match.
    Not { inner: Box<Selector> },
    /// Descendant combinator: `child` must match an element inside a node matching `ancestor`.
    Descendant {
        ancestor: Box<Selector>,
        child: Box<Selector>,
    },
    /// Direct child combinator (`parent > child`).
    Child {
        parent: Box<Selector>,
        child: Box<Selector>,
    },
    /// Adjacent sibling combinator (`prev + next`).
    AdjacentSibling {
        prev: Box<Selector>,
        next: Box<Selector>,
    },
    /// General sibling combinator (`prev ~ next`).
    GeneralSibling {
        prev: Box<Selector>,
        next: Box<Selector>,
    },
    /// Selects the 0-based `index`-th match of `inner`.
    Nth { inner: Box<Selector>, index: usize },
}

impl Selector {
    /// Combines `self` and `other` with logical AND, flattening nested `And` terms.
    pub fn and(self, other: Selector) -> Selector {
        let mut terms = match self {
            Selector::And { terms } => terms,
            Selector::Any => return other,
            single => vec![single],
        };
        match other {
            Selector::And { terms: more } => terms.extend(more),
            Selector::Any => {}
            single => terms.push(single),
        }
        Selector::And { terms }
    }

    /// Combines `self` and `other` with logical OR, flattening nested `Or` terms.
    pub fn or(self, other: Selector) -> Selector {
        let mut terms = match self {
            Selector::Or { terms } => terms,
            single => vec![single],
        };
        match other {
            Selector::Or { terms: more } => terms.extend(more),
            single => terms.push(single),
        }
        Selector::Or { terms }
    }

    /// Requires that this element is a descendant of an element matching `ancestor`.
    pub fn within(self, ancestor: Selector) -> Selector {
        Selector::Descendant {
            ancestor: Box::new(ancestor),
            child: Box::new(self),
        }
    }

    /// Requires that this element is a direct child of an element matching `parent`.
    pub fn child_of(self, parent: Selector) -> Selector {
        Selector::Child {
            parent: Box::new(parent),
            child: Box::new(self),
        }
    }

    /// Requires that this element immediately follows a sibling matching `prev` (`prev + self`).
    pub fn adjacent_after(self, prev: Selector) -> Selector {
        Selector::AdjacentSibling {
            prev: Box::new(prev),
            next: Box::new(self),
        }
    }

    /// Requires that this element follows any earlier sibling matching `prev` (`prev ~ self`).
    pub fn sibling_after(self, prev: Selector) -> Selector {
        Selector::GeneralSibling {
            prev: Box::new(prev),
            next: Box::new(self),
        }
    }

    /// Negates this selector.
    pub fn negate(self) -> Selector {
        Selector::Not {
            inner: Box::new(self),
        }
    }

    /// Picks the 0-based `index`-th matching element.
    pub fn nth(self, index: usize) -> Selector {
        Selector::Nth {
            inner: Box::new(self),
            index,
        }
    }

    /// Requires visibility.
    pub fn visible(self) -> Selector {
        self.and(by::visible())
    }

    /// Requires enabled state.
    pub fn enabled(self) -> Selector {
        self.and(by::enabled())
    }

    /// Requires hittable state.
    pub fn hittable(self) -> Selector {
        self.and(by::hittable())
    }

    /// Adds a text-contains filter.
    pub fn with_text(self, substring: impl Into<String>) -> Selector {
        self.and(by::text_contains(substring))
    }

    /// Adds a class filter.
    pub fn with_class(self, class: impl Into<String>) -> Selector {
        self.and(by::class(class))
    }

    /// Parses a concise human-readable selector string or standard CSS selector (`A B`, `A > B`,
    /// `A + B`, `A ~ B`, `A, B`, `#id`, `.class`, `[attr="val"]`, `:disabled`, `:checked`,
    /// `:focus`, `:not(...)`).
    pub fn parse(input: &str) -> crate::Result<Selector> {
        if input.len() > MAX_SELECTOR_LEN {
            return Err(crate::AutomationError::invalid_input(format!(
                "selector exceeds {MAX_SELECTOR_LEN} byte limit"
            )));
        }
        Self::parse_depth(input, 0)
    }

    fn parse_depth(input: &str, depth: usize) -> crate::Result<Selector> {
        if depth > MAX_SELECTOR_DEPTH {
            return Err(crate::AutomationError::invalid_input(format!(
                "selector nesting exceeds maximum depth of {MAX_SELECTOR_DEPTH}"
            )));
        }
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Err(crate::AutomationError::invalid_input("empty selector"));
        }

        // CSS selector list (`A, B`) at top level (outside quotes, brackets, and parens).
        let list_parts = split_top_level(trimmed, ",");
        if list_parts.len() > 1 {
            let mut terms = Vec::with_capacity(list_parts.len());
            for part in list_parts {
                if part.is_empty() {
                    return Err(crate::AutomationError::invalid_input(format!(
                        "empty selector in list '{trimmed}'"
                    )));
                }
                terms.push(Self::parse_depth(part, depth + 1)?);
            }
            return Ok(Selector::Or { terms });
        }

        // FerroUI descendant chains `ancestor >> child` left-to-right.
        let parts = split_top_level(trimmed, ">>");
        if parts.len() > 1 {
            let mut iter = parts.into_iter();
            let first = Self::parse_depth(iter.next().unwrap_or_default(), depth + 1)?;
            let mut acc = first;
            for part in iter {
                let child = Self::parse_depth(part, depth + 1)?;
                acc = child.within(acc);
            }
            return Ok(acc);
        }

        // FerroUI conjunctions `a & b`.
        let conj = split_top_level(trimmed, "&");
        if conj.len() > 1 {
            let mut terms = Vec::with_capacity(conj.len());
            for part in conj {
                terms.push(Self::parse_combinator_chain_depth(part, depth + 1)?);
            }
            return Ok(Selector::And { terms });
        }

        Self::parse_combinator_chain_depth(trimmed, depth)
    }

    fn parse_combinator_chain_depth(input: &str, depth: usize) -> crate::Result<Selector> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Err(crate::AutomationError::invalid_input("empty selector"));
        }
        // Check for CSS child (`>`), sibling (`+`, `~`), and whitespace descendant combinators.
        let segments = split_css_combinators(trimmed)?;
        if segments.len() == 1 {
            return Self::parse_atom_depth(segments[0].1, depth);
        }
        let mut iter = segments.into_iter();
        let (_, first_raw) = iter.next().unwrap();
        let mut acc = Self::parse_atom_depth(first_raw, depth)?;
        for (comb, seg_raw) in iter {
            let next = Self::parse_atom_depth(seg_raw, depth)?;
            acc = match comb {
                CssCombinator::Child => next.child_of(acc),
                CssCombinator::Descendant => next.within(acc),
                CssCombinator::AdjacentSibling => next.adjacent_after(acc),
                CssCombinator::GeneralSibling => next.sibling_after(acc),
            };
        }
        Ok(acc)
    }

    fn parse_atom_depth(raw: &str, depth: usize) -> crate::Result<Selector> {
        if depth > MAX_SELECTOR_DEPTH {
            return Err(crate::AutomationError::invalid_input(format!(
                "selector nesting exceeds maximum depth of {MAX_SELECTOR_DEPTH}"
            )));
        }
        let mut s = raw.trim();
        if s.is_empty() {
            return Err(crate::AutomationError::invalid_input("empty selector atom"));
        }
        // Optional trailing `[index]` (only when bracket content is purely digits).
        let mut nth: Option<usize> = None;
        if s.ends_with(']') {
            if let Some(open) = s.rfind('[') {
                let idx_str = s[open + 1..s.len() - 1].trim();
                if !idx_str.is_empty() && idx_str.bytes().all(|b| b.is_ascii_digit()) {
                    if let Ok(idx) = idx_str.parse::<usize>() {
                        nth = Some(idx);
                        s = s[..open].trim();
                        if s.is_empty() {
                            return Err(crate::AutomationError::invalid_input(format!(
                                "empty selector before '[{idx_str}]'"
                            )));
                        }
                    }
                }
            }
        }
        let base = if let Some(rest) = s.strip_prefix('!') {
            Self::parse_atom_depth(rest, depth + 1)?.negate()
        } else if s == "*" {
            Selector::Any
        } else if s.eq_ignore_ascii_case("visible") {
            by::visible()
        } else if s.eq_ignore_ascii_case("enabled") {
            by::enabled()
        } else if s.eq_ignore_ascii_case("focused") {
            by::focused()
        } else if s.eq_ignore_ascii_case("hittable") {
            by::hittable()
        } else if (s.starts_with('"') && s.ends_with('"') && s.len() >= 2)
            || (s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2)
        {
            // Quoted literal must be checked before `=` splitting so `"a=b"` matches text `a=b`.
            by::text(unquote(s))
        } else if let Some(key_sel) = try_parse_key_value_atom(s)? {
            key_sel
        } else if s.contains('[')
            || s.contains(':')
            || s.contains('#')
            || s.contains('.')
            || s.contains('\\')
        {
            parse_css_compound_depth(s, depth)?
        } else {
            by::control_type(s)
        };
        Ok(match nth {
            Some(index) => base.nth(index),
            None => base,
        })
    }
}

const MAX_SELECTOR_LEN: usize = 16 * 1024;
const MAX_SELECTOR_DEPTH: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CssCombinator {
    Descendant,
    Child,
    AdjacentSibling,
    GeneralSibling,
}

fn explicit_combinator(b: u8) -> Option<CssCombinator> {
    match b {
        b'>' => Some(CssCombinator::Child),
        b'+' => Some(CssCombinator::AdjacentSibling),
        b'~' => Some(CssCombinator::GeneralSibling),
        _ => None,
    }
}

fn split_css_combinators(input: &str) -> crate::Result<Vec<(CssCombinator, &str)>> {
    let bytes = input.as_bytes();
    let mut out: Vec<(CssCombinator, &str)> = Vec::new();
    let mut quote: Option<u8> = None;
    let mut bracket_depth: usize = 0;
    let mut paren_depth: usize = 0;
    let mut pending_comb = CssCombinator::Descendant;
    let mut has_explicit_pending = false;
    let mut i = 0usize;

    // Skip leading whitespace.
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let mut seg_start = i;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        match b {
            b'"' | b'\'' => {
                quote = Some(b);
                i += 1;
            }
            b'[' => {
                bracket_depth += 1;
                i += 1;
            }
            b']' => {
                bracket_depth = bracket_depth.saturating_sub(1);
                i += 1;
            }
            b'(' => {
                paren_depth += 1;
                i += 1;
            }
            b')' => {
                paren_depth = paren_depth.saturating_sub(1);
                i += 1;
            }
            b if bracket_depth == 0 && paren_depth == 0 && explicit_combinator(b).is_some() => {
                let comb = explicit_combinator(b).unwrap();
                let left = input[seg_start..i].trim();
                if left.is_empty() {
                    return Err(crate::AutomationError::invalid_input(format!(
                        "invalid combinator '{}' in selector '{input}'",
                        b as char
                    )));
                }
                out.push((pending_comb, left));
                pending_comb = comb;
                has_explicit_pending = true;
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                seg_start = i;
            }
            b if b.is_ascii_whitespace() && bracket_depth == 0 && paren_depth == 0 => {
                let ws_start = i;
                while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                if i >= bytes.len() {
                    break;
                }
                if let Some(comb) = explicit_combinator(bytes[i]) {
                    let left = input[seg_start..ws_start].trim();
                    if left.is_empty() {
                        return Err(crate::AutomationError::invalid_input(format!(
                            "invalid combinator '{}' in selector '{input}'",
                            bytes[i] as char
                        )));
                    }
                    out.push((pending_comb, left));
                    pending_comb = comb;
                    has_explicit_pending = true;
                    i += 1;
                    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                        i += 1;
                    }
                    seg_start = i;
                } else {
                    let left = input[seg_start..ws_start].trim();
                    if !left.is_empty() {
                        out.push((pending_comb, left));
                        pending_comb = CssCombinator::Descendant;
                        has_explicit_pending = false;
                    }
                    seg_start = i;
                }
            }
            _ => {
                i += 1;
            }
        }
    }
    let tail = input[seg_start..].trim();
    if tail.is_empty() {
        if !out.is_empty() && has_explicit_pending {
            return Err(crate::AutomationError::invalid_input(format!(
                "dangling combinator in selector '{input}'"
            )));
        }
    } else {
        out.push((pending_comb, tail));
    }
    if out.is_empty() {
        return Err(crate::AutomationError::invalid_input("empty selector"));
    }
    Ok(out)
}

fn try_parse_key_value_atom(s: &str) -> crate::Result<Option<Selector>> {
    // Only treat `key=value` as a FerroUI shorthand when the prefix before `=` is a plain ASCII
    // identifier (no `[`, `.`, `#`, `:`).
    let Some((k, v)) = s.split_once('=') else {
        return Ok(None);
    };
    let key_raw = k.trim();
    if key_raw.is_empty()
        || !key_raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Ok(None);
    }
    let key = key_raw.to_ascii_lowercase();
    let val = unquote(v.trim());
    let sel = match key.as_str() {
        "id" => by::id(val),
        "name" => by::name(val),
        "text" => by::text(val),
        "contains" | "text_contains" => by::text_contains(val),
        "role" => by::role(val),
        "type" | "control" => by::control_type(val),
        "class" => by::class(val),
        "css" => by::css(val),
        "visible" => Selector::Visible { value: parse_bool(&val)? },
        "enabled" => Selector::Enabled { value: parse_bool(&val)? },
        "checked" => Selector::Checked { value: parse_bool(&val)? },
        "focused" => Selector::Focused { value: parse_bool(&val)? },
        "hittable" => Selector::Hittable { value: parse_bool(&val)? },
        _ => {
            return Err(crate::AutomationError::invalid_input(format!(
                "unknown selector key '{key}'"
            )));
        }
    };
    Ok(Some(sel))
}

fn scan_css_ident(s: &str, i: &mut usize) -> String {
    let bytes = s.as_bytes();
    let start = *i;
    while *i < bytes.len() {
        if bytes[*i] == b'\\' && *i + 1 < bytes.len() {
            *i += 2;
            continue;
        }
        if matches!(bytes[*i], b'#' | b'.' | b'[' | b':' | b'(') {
            break;
        }
        *i += 1;
    }
    unescape_css_ident(s[start..*i].trim())
}

fn unescape_css_ident(raw: &str) -> String {
    if !raw.contains('\\') {
        return raw.to_owned();
    }
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(next) = chars.next() {
                out.push(next);
            } else {
                out.push('\\');
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn parse_css_compound_depth(s: &str, depth: usize) -> crate::Result<Selector> {
    let mut terms = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0usize;

    // Optional leading type / `*` token before `#`, `.`, `[`, or `:`.
    if i < bytes.len() && !matches!(bytes[i], b'#' | b'.' | b'[' | b':') {
        let tag = scan_css_ident(s, &mut i);
        if !tag.is_empty() && tag != "*" {
            terms.push(by::control_type(tag));
        } else if tag == "*" && i == bytes.len() {
            terms.push(Selector::Any);
        }
    }

    while i < bytes.len() {
        match bytes[i] {
            b'#' => {
                i += 1;
                let id = unquote(&scan_css_ident(s, &mut i));
                if id.is_empty() {
                    return Err(crate::AutomationError::invalid_input(format!(
                        "empty id selector in '{s}'"
                    )));
                }
                terms.push(by::id(id));
            }
            b'.' => {
                i += 1;
                let cls = unquote(&scan_css_ident(s, &mut i));
                if cls.is_empty() {
                    return Err(crate::AutomationError::invalid_input(format!(
                        "empty class selector in '{s}'"
                    )));
                }
                terms.push(by::class(cls));
            }
            b'[' => {
                i += 1;
                let start = i;
                let mut quote: Option<u8> = None;
                while i < bytes.len() {
                    let b = bytes[i];
                    if let Some(q) = quote {
                        if b == b'\\' && i + 1 < bytes.len() {
                            i += 2;
                            continue;
                        }
                        if b == q {
                            quote = None;
                        }
                    } else if b == b'"' || b == b'\'' {
                        quote = Some(b);
                    } else if b == b']' {
                        break;
                    }
                    i += 1;
                }
                if i >= bytes.len() || bytes[i] != b']' {
                    return Err(crate::AutomationError::invalid_input(format!(
                        "unterminated CSS attribute selector '{s}'"
                    )));
                }
                let inner = s[start..i].trim();
                i += 1;
                terms.push(parse_css_attribute_predicate(inner)?);
            }
            b':' => {
                i += 1;
                // Skip optional `::` pseudo-element double colon.
                if i < bytes.len() && bytes[i] == b':' {
                    i += 1;
                }
                let start = i;
                while i < bytes.len() && !matches!(bytes[i], b'#' | b'.' | b'[' | b':' | b'(') {
                    i += 1;
                }
                let pseudo = s[start..i].trim();
                if i < bytes.len() && bytes[i] == b'(' {
                    i += 1;
                    let arg_start = i;
                    let mut paren_depth = 1usize;
                    let mut quote: Option<u8> = None;
                    while i < bytes.len() && paren_depth > 0 {
                        let b = bytes[i];
                        if let Some(q) = quote {
                            if b == b'\\' && i + 1 < bytes.len() {
                                i += 2;
                                continue;
                            }
                            if b == q {
                                quote = None;
                            }
                        } else if b == b'"' || b == b'\'' {
                            quote = Some(b);
                        } else if b == b'(' {
                            paren_depth += 1;
                        } else if b == b')' {
                            paren_depth -= 1;
                            if paren_depth == 0 {
                                break;
                            }
                        }
                        i += 1;
                    }
                    if paren_depth != 0 || i >= bytes.len() {
                        return Err(crate::AutomationError::invalid_input(format!(
                            "unterminated pseudo-class ':{pseudo}(' in '{s}'"
                        )));
                    }
                    let arg = s[arg_start..i].trim();
                    i += 1;
                    match pseudo.to_ascii_lowercase().as_str() {
                        "not" => {
                            terms.push(Selector::parse_depth(arg, depth + 1)?.negate());
                        }
                        "is" | "where" | "matches" => {
                            terms.push(Selector::parse_depth(arg, depth + 1)?);
                        }
                        "contains" => {
                            terms.push(by::text_contains(unquote(arg)));
                        }
                        _ => {
                            return Err(crate::AutomationError::invalid_input(format!(
                                "unsupported pseudo-class ':{pseudo}({arg})'"
                            )));
                        }
                    }
                } else {
                    terms.push(parse_css_pseudo_class(pseudo)?);
                }
            }
            _ => {
                return Err(crate::AutomationError::invalid_input(format!(
                    "invalid CSS selector '{s}'"
                )));
            }
        }
    }

    if terms.is_empty() {
        Ok(Selector::Any)
    } else {
        combine_terms(terms)
    }
}

fn parse_css_pseudo_class(pseudo: &str) -> crate::Result<Selector> {
    match pseudo.to_ascii_lowercase().as_str() {
        "disabled" => Ok(Selector::Enabled { value: false }),
        "enabled" => Ok(Selector::Enabled { value: true }),
        "checked" => Ok(Selector::Checked { value: true }),
        "unchecked" => Ok(Selector::Checked { value: false }),
        "focus" | "focused" | "focus-visible" => Ok(Selector::Focused { value: true }),
        "visible" => Ok(Selector::Visible { value: true }),
        "hidden" => Ok(Selector::Visible { value: false }),
        other => Ok(by::class(format!(":{other}"))),
    }
}

/// Quote-aware CSS attribute predicate splitter so `[aria-label="a*=b"]` parses `=` rather than `*=`.
fn split_css_attr_op(inner: &str) -> (&str, Option<(AttrMatchOp, &str)>) {
    let bytes = inner.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' || b == b'\'' {
            break;
        }
        if b == b'=' {
            return (inner[..i].trim(), Some((AttrMatchOp::Equals, inner[i + 1..].trim())));
        }
        if i + 1 < bytes.len() && bytes[i + 1] == b'=' {
            let op = match b {
                b'*' => Some(AttrMatchOp::Contains),
                b'^' => Some(AttrMatchOp::StartsWith),
                b'$' => Some(AttrMatchOp::EndsWith),
                b'~' => Some(AttrMatchOp::WordMatch),
                b'|' => Some(AttrMatchOp::DashMatch),
                _ => None,
            };
            if let Some(op) = op {
                return (inner[..i].trim(), Some((op, inner[i + 2..].trim())));
            }
        }
        i += 1;
    }
    (inner.trim(), None)
}

fn parse_css_attribute_predicate(inner: &str) -> crate::Result<Selector> {
    let (raw_key, op_and_val) = split_css_attr_op(inner);
    let key = unescape_css_ident(raw_key).to_ascii_lowercase();
    if key.is_empty() {
        return Err(crate::AutomationError::invalid_input(format!(
            "empty CSS attribute name in '[{inner}]'"
        )));
    }
    let (attr_op, raw_val, case_insensitive) = match op_and_val {
        None => (AttrMatchOp::Exists, None, false),
        Some((op, rhs)) => {
            let (val, ci) = strip_attr_flags_and_unquote(rhs)?;
            (op, Some(val), ci)
        }
    };

    match (key.as_str(), attr_op, raw_val.as_deref()) {
        // Presence predicates
        ("disabled", AttrMatchOp::Exists, None) => Ok(Selector::Enabled { value: false }),
        ("disabled", AttrMatchOp::Equals, Some(val)) => {
            let low = val.trim().to_ascii_lowercase();
            match low.as_str() {
                "" | "disabled" | "true" | "1" | "yes" => Ok(Selector::Enabled { value: false }),
                "false" | "0" | "no" => Ok(Selector::Enabled { value: true }),
                _ => Err(crate::AutomationError::invalid_input(format!(
                    "invalid disabled attribute value '{val}'"
                ))),
            }
        }
        ("aria-disabled", AttrMatchOp::Exists, None) => Ok(Selector::Enabled { value: false }),
        ("aria-disabled", AttrMatchOp::Equals, Some(val)) => Ok(Selector::Enabled {
            value: !parse_bool(val)?,
        }),
        ("checked", AttrMatchOp::Exists, None) => Ok(Selector::Checked { value: true }),
        ("checked", AttrMatchOp::Equals, Some(val)) => {
            let low = val.trim().to_ascii_lowercase();
            match low.as_str() {
                "" | "checked" | "true" | "1" | "yes" => Ok(Selector::Checked { value: true }),
                "false" | "0" | "no" => Ok(Selector::Checked { value: false }),
                _ => Err(crate::AutomationError::invalid_input(format!(
                    "invalid checked attribute value '{val}'"
                ))),
            }
        }
        ("aria-checked", AttrMatchOp::Exists, None) => Ok(Selector::Checked { value: true }),
        ("aria-checked", AttrMatchOp::Equals, Some(val)) => Ok(Selector::Checked {
            value: parse_bool(val)?,
        }),
        // Keep exact-match fast paths for existing selector shapes when case-sensitive `=` is used.
        ("id" | "data-testid" | "resource-id" | "accessibility-id", AttrMatchOp::Equals, Some(val))
            if !case_insensitive =>
        {
            Ok(by::id(val))
        }
        ("name", AttrMatchOp::Equals, Some(val)) if !case_insensitive => Ok(Selector::Or {
            terms: vec![by::name(val), by::id(val)],
        }),
        ("aria-label" | "label" | "text", AttrMatchOp::Equals, Some(val)) if !case_insensitive => {
            Ok(by::text(val))
        }
        ("role", AttrMatchOp::Equals, Some(val)) => Ok(by::role(val)),
        ("type" | "data-ferroui-type", AttrMatchOp::Equals, Some(val)) => Ok(by::control_type(val)),
        // Supported general CSS attributes with exact operator + case sensitivity + presence semantics.
        (
            "id"
            | "data-testid"
            | "resource-id"
            | "accessibility-id"
            | "name"
            | "aria-label"
            | "label"
            | "text"
            | "role"
            | "type"
            | "data-ferroui-type"
            | "class"
            | "value"
            | "aria-disabled"
            | "aria-checked"
            | "aria-selected"
            | "aria-expanded"
            | "disabled"
            | "checked",
            op,
            _,
        ) => Ok(Selector::Attr {
            name: key,
            attr_op: op,
            value: raw_val,
            case_insensitive,
        }),
        _ => Err(crate::AutomationError::invalid_input(format!(
            "unsupported CSS attribute predicate '[{inner}]'"
        ))),
    }
}

fn strip_attr_flags_and_unquote(raw: &str) -> crate::Result<(String, bool)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(crate::AutomationError::invalid_input(
            "missing value in CSS attribute selector",
        ));
    }
    let bytes = trimmed.as_bytes();
    let mut case_insensitive = false;
    let value_part = if bytes[0] == b'"' || bytes[0] == b'\'' {
        let quote = bytes[0];
        let mut i = 1usize;
        let mut closed_at = None;
        while i < bytes.len() {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if bytes[i] == quote {
                closed_at = Some(i);
                break;
            }
            i += 1;
        }
        let Some(end) = closed_at else {
            return Err(crate::AutomationError::invalid_input(format!(
                "unterminated quoted string in CSS attribute selector '{raw}'"
            )));
        };
        let rest = trimmed[end + 1..].trim();
        if !rest.is_empty() {
            match rest {
                "i" | "I" => case_insensitive = true,
                "s" | "S" => case_insensitive = false,
                _ => {
                    return Err(crate::AutomationError::invalid_input(format!(
                        "unsupported CSS attribute modifier '{rest}'"
                    )));
                }
            }
        }
        &trimmed[..=end]
    } else if let Some((head, flag)) = trimmed.rsplit_once(char::is_whitespace) {
        match flag.trim() {
            "i" | "I" => {
                case_insensitive = true;
                head.trim()
            }
            "s" | "S" => {
                case_insensitive = false;
                head.trim()
            }
            _ => {
                return Err(crate::AutomationError::invalid_input(format!(
                    "unexpected trailing token '{flag}' in CSS attribute selector '{raw}'"
                )));
            }
        }
    } else {
        trimmed
    };
    Ok((unquote(value_part), case_insensitive))
}

fn combine_terms(mut terms: Vec<Selector>) -> crate::Result<Selector> {
    match terms.len() {
        0 => Err(crate::AutomationError::invalid_input("empty selector")),
        1 => Ok(terms.remove(0)),
        _ => Ok(Selector::And { terms }),
    }
}

fn parse_bool(value: &str) -> crate::Result<bool> {
    match value.to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" => Ok(true),
        "false" | "0" | "no" => Ok(false),
        _ => Err(crate::AutomationError::invalid_input(format!(
            "expected boolean value, got '{value}'"
        ))),
    }
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        let inner = &s[1..s.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                if let Some(next) = chars.next() {
                    out.push(next);
                } else {
                    out.push('\\');
                }
            } else {
                out.push(c);
            }
        }
        out
    } else {
        s.to_owned()
    }
}

fn split_top_level<'a>(input: &'a str, sep: &str) -> Vec<&'a str> {
    let mut parts = Vec::new();
    let bytes = input.as_bytes();
    let sep_bytes = sep.as_bytes();
    let mut quote: Option<u8> = None;
    let mut bracket_depth: usize = 0;
    let mut paren_depth: usize = 0;
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' | b'\'' => {
                quote = Some(b);
                i += 1;
                continue;
            }
            b'[' => {
                bracket_depth += 1;
                i += 1;
                continue;
            }
            b']' => {
                bracket_depth = bracket_depth.saturating_sub(1);
                i += 1;
                continue;
            }
            b'(' => {
                paren_depth += 1;
                i += 1;
                continue;
            }
            b')' => {
                paren_depth = paren_depth.saturating_sub(1);
                i += 1;
                continue;
            }
            _ => {}
        }
        if bracket_depth == 0 && paren_depth == 0 && bytes[i..].starts_with(sep_bytes) {
            parts.push(input[start..i].trim());
            i += sep_bytes.len();
            start = i;
            continue;
        }
        i += 1;
    }
    parts.push(input[start..].trim());
    parts
}

impl fmt::Display for Selector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Any => write!(f, "*"),
            Self::Id { value } => write!(f, "#{value}"),
            Self::Name { value } => write!(f, "name={value:?}"),
            Self::Text { value } => write!(f, "text={value:?}"),
            Self::TextContains { value } => write!(f, "contains={value:?}"),
            Self::Role { value } => write!(f, "role={value}"),
            Self::Type { value } => write!(f, "type={value}"),
            Self::Class { value } => write!(f, ".{value}"),
            Self::Css { value } => write!(f, "css={value:?}"),
            Self::Attr {
                name,
                attr_op,
                value,
                case_insensitive,
            } => match attr_op {
                AttrMatchOp::Exists => write!(f, "[{name}]"),
                _ => {
                    let op_s = match attr_op {
                        AttrMatchOp::Exists => "",
                        AttrMatchOp::Equals => "=",
                        AttrMatchOp::Contains => "*=",
                        AttrMatchOp::StartsWith => "^=",
                        AttrMatchOp::EndsWith => "$=",
                        AttrMatchOp::WordMatch => "~=",
                        AttrMatchOp::DashMatch => "|=",
                    };
                    let val = value.as_deref().unwrap_or("");
                    if *case_insensitive {
                        write!(f, "[{name}{op_s}{val:?} i]")
                    } else {
                        write!(f, "[{name}{op_s}{val:?}]")
                    }
                }
            },
            Self::Visible { value } => write!(f, "visible={value}"),
            Self::Enabled { value } => write!(f, "enabled={value}"),
            Self::Checked { value } => write!(f, "checked={value}"),
            Self::Focused { value } => write!(f, "focused={value}"),
            Self::Hittable { value } => write!(f, "hittable={value}"),
            Self::And { terms } => {
                for (i, t) in terms.iter().enumerate() {
                    if i > 0 {
                        write!(f, " & ")?;
                    }
                    write!(f, "{t}")?;
                }
                Ok(())
            }
            Self::Or { terms } => {
                write!(f, "(")?;
                for (i, t) in terms.iter().enumerate() {
                    if i > 0 {
                        write!(f, " | ")?;
                    }
                    write!(f, "{t}")?;
                }
                write!(f, ")")
            }
            Self::Not { inner } => write!(f, "!{inner}"),
            Self::Descendant { ancestor, child } => write!(f, "{ancestor} >> {child}"),
            Self::Child { parent, child } => write!(f, "{parent} > {child}"),
            Self::AdjacentSibling { prev, next } => write!(f, "{prev} + {next}"),
            Self::GeneralSibling { prev, next } => write!(f, "{prev} ~ {next}"),
            Self::Nth { inner, index } => write!(f, "{inner}[{index}]"),
        }
    }
}

/// Concise constructor helpers for building selectors fluently.
pub mod by {
    use super::Selector;

    pub fn any() -> Selector {
        Selector::Any
    }

    pub fn id(value: impl Into<String>) -> Selector {
        Selector::Id { value: value.into() }
    }

    pub fn name(value: impl Into<String>) -> Selector {
        Selector::Name { value: value.into() }
    }

    pub fn text(value: impl Into<String>) -> Selector {
        Selector::Text { value: value.into() }
    }

    pub fn contains(value: impl Into<String>) -> Selector {
        Selector::TextContains { value: value.into() }
    }

    pub fn type_name(value: impl Into<String>) -> Selector {
        Selector::Type { value: value.into() }
    }

    pub fn text_contains(value: impl Into<String>) -> Selector {
        Selector::TextContains { value: value.into() }
    }

    pub fn role(value: impl Into<String>) -> Selector {
        Selector::Role { value: value.into() }
    }

    pub fn control_type(value: impl Into<String>) -> Selector {
        Selector::Type { value: value.into() }
    }

    pub fn class(value: impl Into<String>) -> Selector {
        Selector::Class { value: value.into() }
    }

    pub fn css(value: impl Into<String>) -> Selector {
        Selector::Css { value: value.into() }
    }

    pub fn visible() -> Selector {
        Selector::Visible { value: true }
    }

    pub fn enabled() -> Selector {
        Selector::Enabled { value: true }
    }

    pub fn checked(value: bool) -> Selector {
        Selector::Checked { value }
    }

    pub fn focused() -> Selector {
        Selector::Focused { value: true }
    }

    pub fn hittable() -> Selector {
        Selector::Hittable { value: true }
    }
}

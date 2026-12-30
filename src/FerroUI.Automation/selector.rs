//! Composable, expressive element selectors (`by::id`, `by::role`, `by::text`, `by::css`, etc.).

use serde::{Deserialize, Serialize};
use std::fmt;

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
    /// Matches by `AutomationControlType` (e.g., `"Button"`, `"CheckBox"`, `"Edit"`, `"Slider"`).
    Role { value: String },
    /// Matches by FerroUI control type name (e.g., `"Button"`, `"TextBox"`, `"NavigationViewItem"`).
    Type { value: String },
    /// Matches by presence of a FerroUI style class or pseudo-class (e.g., `"accent"`, `":checked"`).
    Class { value: String },
    /// Matches using the native FerroUI CSS-like selector parser (e.g., `"Button.accent:pointerover"`).
    Css { value: String },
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
    /// `A, B`, `#id`, `.class`, `[attr="val"]`, `:disabled`, `:checked`, `:focus`, `:not(...)`).
    pub fn parse(input: &str) -> crate::Result<Selector> {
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
                terms.push(Self::parse(part)?);
            }
            return Ok(Selector::Or { terms });
        }

        // FerroUI descendant chains `ancestor >> child` left-to-right.
        let parts = split_top_level(trimmed, ">>");
        if parts.len() > 1 {
            let mut iter = parts.into_iter();
            let first = Self::parse(iter.next().unwrap_or_default())?;
            let mut acc = first;
            for part in iter {
                let child = Self::parse(part)?;
                acc = child.within(acc);
            }
            return Ok(acc);
        }

        // FerroUI conjunctions `a & b`.
        let conj = split_top_level(trimmed, "&");
        if conj.len() > 1 {
            let mut terms = Vec::with_capacity(conj.len());
            for part in conj {
                terms.push(Self::parse_combinator_chain(part)?);
            }
            return Ok(Selector::And { terms });
        }

        Self::parse_combinator_chain(trimmed)
    }

    fn parse_combinator_chain(input: &str) -> crate::Result<Selector> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Err(crate::AutomationError::invalid_input("empty selector"));
        }
        // Check for CSS child (`>`) and whitespace descendant combinators outside quotes/brackets/parens.
        let segments = split_css_combinators(trimmed)?;
        if segments.len() == 1 {
            return Self::parse_atom(segments[0].1);
        }
        let mut iter = segments.into_iter();
        let (_, first_raw) = iter.next().unwrap();
        let mut acc = Self::parse_atom(first_raw)?;
        for (comb, seg_raw) in iter {
            let next = Self::parse_atom(seg_raw)?;
            acc = match comb {
                CssCombinator::Child => next.child_of(acc),
                CssCombinator::Descendant => next.within(acc),
            };
        }
        Ok(acc)
    }

    fn parse_atom(raw: &str) -> crate::Result<Selector> {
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
                    }
                }
            }
        }
        let base = if let Some(rest) = s.strip_prefix('!') {
            Self::parse_atom(rest)?.negate()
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
        } else if s.contains('[') || s.contains(':') || s.starts_with('#') || s.starts_with('.') || s.contains('#') || s.contains('.') {
            parse_css_compound(s)?
        } else {
            by::control_type(s)
        };
        Ok(match nth {
            Some(index) => base.nth(index),
            None => base,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CssCombinator {
    Descendant,
    Child,
}

fn split_css_combinators(input: &str) -> crate::Result<Vec<(CssCombinator, &str)>> {
    let bytes = input.as_bytes();
    let mut out: Vec<(CssCombinator, &str)> = Vec::new();
    let mut quote: Option<u8> = None;
    let mut bracket_depth: usize = 0;
    let mut paren_depth: usize = 0;
    let mut pending_comb = CssCombinator::Descendant;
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
            b'>' if bracket_depth == 0 && paren_depth == 0 => {
                let left = input[seg_start..i].trim();
                if left.is_empty() {
                    return Err(crate::AutomationError::invalid_input(format!(
                        "invalid child combinator '>' in selector '{input}'"
                    )));
                }
                out.push((pending_comb, left));
                pending_comb = CssCombinator::Child;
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
                if bytes[i] == b'>' {
                    let left = input[seg_start..ws_start].trim();
                    if left.is_empty() {
                        return Err(crate::AutomationError::invalid_input(format!(
                            "invalid child combinator '>' in selector '{input}'"
                        )));
                    }
                    out.push((pending_comb, left));
                    pending_comb = CssCombinator::Child;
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
        if !out.is_empty() && pending_comb == CssCombinator::Child {
            return Err(crate::AutomationError::invalid_input(format!(
                "dangling child combinator '>' in selector '{input}'"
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

fn parse_css_compound(s: &str) -> crate::Result<Selector> {
    let mut terms = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0usize;

    // Optional leading type / `*` token before `#`, `.`, `[`, or `:`.
    if i < bytes.len() && !matches!(bytes[i], b'#' | b'.' | b'[' | b':') {
        let start = i;
        while i < bytes.len() && !matches!(bytes[i], b'#' | b'.' | b'[' | b':') {
            i += 1;
        }
        let tag = s[start..i].trim();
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
                let start = i;
                while i < bytes.len() && !matches!(bytes[i], b'#' | b'.' | b'[' | b':') {
                    i += 1;
                }
                let id = unquote(s[start..i].trim());
                if id.is_empty() {
                    return Err(crate::AutomationError::invalid_input(format!(
                        "empty id selector in '{s}'"
                    )));
                }
                terms.push(by::id(id));
            }
            b'.' => {
                i += 1;
                let start = i;
                while i < bytes.len() && !matches!(bytes[i], b'#' | b'.' | b'[' | b':') {
                    i += 1;
                }
                let cls = unquote(s[start..i].trim());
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
                    let mut depth = 1usize;
                    let mut quote: Option<u8> = None;
                    while i < bytes.len() && depth > 0 {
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
                            depth += 1;
                        } else if b == b')' {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        i += 1;
                    }
                    if depth != 0 || i >= bytes.len() {
                        return Err(crate::AutomationError::invalid_input(format!(
                            "unterminated pseudo-class ':{pseudo}(' in '{s}'"
                        )));
                    }
                    let arg = s[arg_start..i].trim();
                    i += 1;
                    match pseudo.to_ascii_lowercase().as_str() {
                        "not" => {
                            terms.push(Selector::parse(arg)?.negate());
                        }
                        "is" | "where" | "matches" => {
                            terms.push(Selector::parse(arg)?);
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

fn parse_css_attribute_predicate(inner: &str) -> crate::Result<Selector> {
    let (raw_key, op, raw_val) = if let Some((k, v)) = inner.split_once("*=") {
        (k.trim(), "*=", Some(strip_attr_flags_and_unquote(v)))
    } else if let Some((k, v)) = inner.split_once("~=") {
        (k.trim(), "~=", Some(strip_attr_flags_and_unquote(v)))
    } else if let Some((k, v)) = inner.split_once("^=") {
        (k.trim(), "^=", Some(strip_attr_flags_and_unquote(v)))
    } else if let Some((k, v)) = inner.split_once("$=") {
        (k.trim(), "$=", Some(strip_attr_flags_and_unquote(v)))
    } else if let Some((k, v)) = inner.split_once("|=") {
        (k.trim(), "|=", Some(strip_attr_flags_and_unquote(v)))
    } else if let Some((k, v)) = inner.split_once('=') {
        (k.trim(), "=", Some(strip_attr_flags_and_unquote(v)))
    } else {
        (inner.trim(), "", None)
    };
    let key = raw_key.to_ascii_lowercase();
    match (key.as_str(), op, raw_val) {
        ("id" | "data-testid" | "resource-id" | "accessibility-id", "=", Some(val)) => Ok(by::id(val)),
        ("id" | "data-testid" | "resource-id" | "accessibility-id", "*=" | "^=" | "$=" | "|=", Some(val)) => {
            Ok(by::text_contains(val))
        }
        ("name", "=", Some(val)) => Ok(Selector::Or {
            terms: vec![by::name(val.clone()), by::id(val)],
        }),
        ("aria-label" | "label" | "text", "=", Some(val)) => Ok(by::text(val)),
        ("aria-label" | "label" | "text", "*=" | "^=" | "$=" | "|=", Some(val)) => {
            Ok(by::text_contains(val))
        }
        ("role", "=", Some(val)) => Ok(by::role(val)),
        ("type" | "data-ferroui-type", "=", Some(val)) => Ok(by::control_type(val)),
        ("class", "=" | "~=" | "*=" | "^=" | "$=" | "|=", Some(val)) => Ok(by::class(val)),
        ("disabled" | "aria-disabled", "", None) => Ok(Selector::Enabled { value: false }),
        ("disabled" | "aria-disabled", "=", Some(val)) => Ok(Selector::Enabled {
            value: !parse_bool(&val)?,
        }),
        ("checked" | "aria-checked", "", None) => Ok(Selector::Checked { value: true }),
        ("checked" | "aria-checked", "=", Some(val)) => Ok(Selector::Checked {
            value: parse_bool(&val)?,
        }),
        _ => Err(crate::AutomationError::invalid_input(format!(
            "unsupported CSS attribute predicate '[{inner}]'"
        ))),
    }
}

fn strip_attr_flags_and_unquote(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 3 {
        let last = trimmed.as_bytes()[trimmed.len() - 1];
        let prev = trimmed.as_bytes()[trimmed.len() - 2];
        if (last == b'i' || last == b'I' || last == b's' || last == b'S')
            && prev.is_ascii_whitespace()
        {
            return unquote(trimmed[..trimmed.len() - 1].trim());
        }
    }
    unquote(trimmed)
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

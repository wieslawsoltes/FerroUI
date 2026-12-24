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

    /// Parses a concise human-readable selector string used by `.fauto` scripts and CLI flags.
    ///
    /// Examples:
    /// - `#SearchBox` -> `by::id("SearchBox")`
    /// - `role=Button` -> `by::role("Button")`
    /// - `type=TextBox` -> `by::control_type("TextBox")`
    /// - `text="Save"` -> `by::text("Save")`
    /// - `contains="Submit"` -> `by::text_contains("Submit")`
    /// - `.accent` -> `by::class("accent")`
    /// - `css="Button.primary"` -> `by::css("Button.primary")`
    /// - `role=CheckBox[0]` -> `by::role("CheckBox").nth(0)`
    /// - `#Panel >> role=Button & visible` -> descendant + conjunction
    pub fn parse(input: &str) -> crate::Result<Selector> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Err(crate::AutomationError::invalid_input("empty selector"));
        }
        // Handle descendant chains `ancestor >> child` left-to-right.
        let parts = split_outside_quotes(trimmed, ">>");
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

        // Handle conjunctions `a & b`.
        let conj = split_outside_quotes(trimmed, "&");
        if conj.len() > 1 {
            let mut terms = Vec::with_capacity(conj.len());
            for part in conj {
                terms.push(Self::parse_atom(part)?);
            }
            return Ok(Selector::And { terms });
        }

        Self::parse_atom(trimmed)
    }

    fn parse_atom(raw: &str) -> crate::Result<Selector> {
        let mut s = raw.trim();
        if s.is_empty() {
            return Err(crate::AutomationError::invalid_input("empty selector atom"));
        }
        // Optional trailing `[index]`.
        let mut nth: Option<usize> = None;
        if s.ends_with(']') {
            if let Some(open) = s.rfind('[') {
                let idx_str = s[open + 1..s.len() - 1].trim();
                if let Ok(idx) = idx_str.parse::<usize>() {
                    nth = Some(idx);
                    s = s[..open].trim();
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
        } else if let Some(id) = s.strip_prefix('#') {
            by::id(unquote(id))
        } else if let Some(cls) = s.strip_prefix('.') {
            by::class(unquote(cls))
        } else if let Some((k, v)) = s.split_once('=') {
            let key = k.trim().to_ascii_lowercase();
            let val = unquote(v.trim());
            match key.as_str() {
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
            }
        } else if (s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')) {
            by::text(unquote(s))
        } else {
            by::control_type(s)
        };
        Ok(match nth {
            Some(index) => base.nth(index),
            None => base,
        })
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
    if s.len() >= 2 && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\''))) {
        s[1..s.len() - 1]
            .replace("\\\"", "\"")
            .replace("\\'", "'")
            .replace("\\\\", "\\")
    } else {
        s.to_owned()
    }
}

fn split_outside_quotes<'a>(input: &'a str, sep: &str) -> Vec<&'a str> {
    let mut parts = Vec::new();
    let bytes = input.as_bytes();
    let sep_bytes = sep.as_bytes();
    let mut quote: Option<u8> = None;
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
        if b == b'"' || b == b'\'' {
            quote = Some(b);
            i += 1;
            continue;
        }
        if bytes[i..].starts_with(sep_bytes) {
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

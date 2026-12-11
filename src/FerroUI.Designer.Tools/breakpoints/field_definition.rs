//! The editable native breakpoint fields and their literal vocabulary.
use super::{fields::BreakpointFieldKind, BreakpointKind};
use crate::{Result, ToolError};

use BreakpointFieldKind::{Class, Number, Operator, Toggle};
const COMPARISONS: &[&str] = &[
    "GreaterThanOrEqual",
    "GreaterThan",
    "LessThanOrEqual",
    "LessThan",
    "Equal",
    "NotEqual",
];
const BOOL: &[&str] = &["True", "False"];

#[derive(Clone, Copy)]
pub(super) struct Definition {
    pub(super) key: &'static str,
    pub(super) label: &'static str,
    pub(super) kind: BreakpointFieldKind,
    pub(super) default: Option<&'static str>,
}

const fn field(
    key: &'static str,
    label: &'static str,
    kind: BreakpointFieldKind,
    default: &'static str,
) -> Definition {
    Definition {
        key,
        label,
        kind,
        default: Some(default),
    }
}

pub(super) const CLASS: Definition = Definition {
    key: "ClassName",
    label: "Class",
    kind: Class,
    default: None,
};
pub(super) const PSEUDO: Definition = field("IsPseudoClass", "Pseudo-class", Toggle, "False");
const WINDOW: &[Definition] = &[
    field("MinWindowWidth", "Minimum window width", Number, "-1"),
    field("MinWindowHeight", "Minimum window height", Number, "-1"),
];
const SIZE: &[Definition] = &[
    field("MinWidth", "Minimum width", Number, "0"),
    field(
        "MinWidthOperator",
        "Minimum width comparison",
        Operator,
        "GreaterThanOrEqual",
    ),
    field("MaxWidth", "Maximum width", Number, "Infinity"),
    field(
        "MaxWidthOperator",
        "Maximum width comparison",
        Operator,
        "LessThan",
    ),
    field("MinHeight", "Minimum height", Number, "0"),
    field(
        "MinHeightOperator",
        "Minimum height comparison",
        Operator,
        "GreaterThanOrEqual",
    ),
    field("MaxHeight", "Maximum height", Number, "Infinity"),
    field(
        "MaxHeightOperator",
        "Maximum height comparison",
        Operator,
        "LessThan",
    ),
    CLASS,
    PSEUDO,
];
const RATIO: &[Definition] = &[
    field("MinRatio", "Minimum ratio", Number, "0"),
    field(
        "MinRatioOperator",
        "Minimum ratio comparison",
        Operator,
        "GreaterThanOrEqual",
    ),
    field("MaxRatio", "Maximum ratio", Number, "Infinity"),
    field(
        "MaxRatioOperator",
        "Maximum ratio comparison",
        Operator,
        "LessThan",
    ),
    CLASS,
    PSEUDO,
];

pub(super) fn definitions(kind: BreakpointKind) -> &'static [Definition] {
    match kind {
        BreakpointKind::AdaptiveTrigger => WINDOW,
        BreakpointKind::AdaptiveClass => SIZE,
        BreakpointKind::AspectRatioClass => RATIO,
    }
}

impl Definition {
    pub(super) fn choices(self) -> &'static [&'static str] {
        match self.kind {
            Operator => COMPARISONS,
            Toggle => BOOL,
            Number | Class => &[],
        }
    }

    pub(super) fn normalize(self, value: &str) -> Result<String> {
        let value = value.trim();
        let parsed = match self.kind {
            Number
                if self.default == Some("Infinity") && value.eq_ignore_ascii_case("Infinity") =>
            {
                Some("Infinity".into())
            }
            Number => value
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite() && (*value >= 0.0 || self.default == Some("-1")))
                .map(|value| {
                    if value == 0.0 {
                        "0".into()
                    } else {
                        value.to_string()
                    }
                }),
            Operator | Toggle => self
                .choices()
                .iter()
                .find(|valid| value.eq_ignore_ascii_case(valid))
                .map(|valid| (*valid).to_owned()),
            Class => {
                let token = value.strip_prefix(':').unwrap_or(value);
                (!token.is_empty()
                    && token
                        .chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-')))
                .then(|| value.to_owned())
            }
        };
        parsed.ok_or_else(|| ToolError(format!("Enter a valid literal for {}", self.label)))
    }
}

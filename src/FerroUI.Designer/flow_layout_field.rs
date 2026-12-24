//! Validated source values for one native flow property.
use super::{
    FlowLayoutChoice as Choice, FlowLayoutField, FlowLayoutGroup as Group, FlowLayoutKind as Kind,
};
use crate::flow_layout_review::is_reviewed_flow_field;
use crate::layout_property::LayoutTarget;
use ferroui_base::FerroProperty;
use ferroui_designer_core::{Edit, NodeId};

pub(super) mod options {
    use super::Choice;
    macro_rules! choices {
        ($name:ident, $( $value:literal => $label:literal ),+ $(,)?) => {
            pub(in crate::flow_layout) const $name: &[Choice] = &[$(Choice { value: $value, label: $label }),+];
        };
    }
    choices!(ORIENTATION, "Horizontal" => "Horizontal", "Vertical" => "Vertical");
    choices!(TOGGLE, "False" => "Off", "True" => "On");
    choices!(DIRECTION, "Row" => "Row", "RowReverse" => "Row reverse",
        "Column" => "Column", "ColumnReverse" => "Column reverse");
    choices!(WRAP, "NoWrap" => "No wrap", "Wrap" => "Wrap", "WrapReverse" => "Wrap reverse");
    choices!(JUSTIFY, "FlexStart" => "Start", "FlexEnd" => "End", "Center" => "Center",
        "SpaceBetween" => "Space between", "SpaceAround" => "Space around", "SpaceEvenly" => "Space evenly");
    choices!(ALIGN_CONTENT, "FlexStart" => "Start", "FlexEnd" => "End", "Center" => "Center",
        "Stretch" => "Stretch", "SpaceBetween" => "Space between", "SpaceAround" => "Space around",
        "SpaceEvenly" => "Space evenly");
    choices!(ALIGN_ITEMS, "FlexStart" => "Start", "FlexEnd" => "End", "Center" => "Center", "Stretch" => "Stretch");
    choices!(ALIGN_SELF, "Auto" => "Use panel", "FlexStart" => "Start", "FlexEnd" => "End",
        "Center" => "Center", "Stretch" => "Stretch");
    choices!(HORIZONTAL, "Left" => "Left", "Center" => "Center", "Right" => "Right", "Stretch" => "Stretch");
    choices!(VERTICAL, "Top" => "Top", "Center" => "Center", "Bottom" => "Bottom", "Stretch" => "Stretch");
    choices!(WRAP_ALIGNMENT, "Start" => "Start", "Center" => "Center", "End" => "End",
        "Justify" => "Justify", "Stretch" => "Stretch", "StretchAll" => "Stretch all lines");
    choices!(WRAP_STRETCH, "None" => "None", "Last" => "Fill final item");
    choices!(DOCK_EDGE, "Left" => "Left", "Top" => "Top", "Right" => "Right", "Bottom" => "Bottom");
}

pub(super) struct Field<'a, 'b> {
    target: &'a LayoutTarget<'b>,
    property: &'static FerroProperty,
    key: &'static str,
    label: &'static str,
    group: Group,
    kind: Kind,
    value: String,
    choices: &'static [Choice],
    minimum: Option<f64>,
    allow_auto: bool,
    unavailable: Option<&'static str>,
}

impl<'a, 'b> Field<'a, 'b> {
    pub(super) fn choice(
        target: &'a LayoutTarget<'b>,
        property: &'static FerroProperty,
        label: &'static str,
        group: Group,
        value: impl std::fmt::Debug,
        choices: &'static [Choice],
    ) -> Self {
        Self {
            target,
            property,
            key: property.name(),
            label,
            group,
            kind: Kind::Choice,
            value: format!("{value:?}"),
            choices,
            minimum: None,
            allow_auto: false,
            unavailable: None,
        }
    }

    pub(super) fn with_value(mut self, value: impl Into<String>) -> Self {
        self.value = value.into();
        self
    }

    pub(super) fn with_toggle(mut self, value: bool) -> Self {
        self.kind = Kind::Toggle;
        self.with_value(if value { "True" } else { "False" })
    }

    pub(super) fn unavailable(mut self, reason: &'static str) -> Self {
        self.unavailable = Some(reason);
        self
    }

    pub(super) fn number(
        target: &'a LayoutTarget<'b>,
        property: &'static FerroProperty,
        label: &'static str,
        group: Group,
        value: f64,
    ) -> Self {
        Self {
            target,
            property,
            key: property.name(),
            label,
            group,
            kind: Kind::Number,
            value: value.to_string(),
            choices: &[],
            minimum: Some(0.0),
            allow_auto: false,
            unavailable: None,
        }
    }

    pub(super) fn attached(mut self, key: &'static str) -> Self {
        self.key = key;
        self
    }

    pub(super) fn signed(mut self) -> Self {
        self.minimum = None;
        self
    }

    pub(super) fn automatic_dimension(mut self, is_automatic: bool) -> Self {
        self.allow_auto = self
            .target
            .rust
            .is_none_or(|(_, mapped)| mapped.supports_automatic_dimension(self.key));
        if is_automatic {
            self.value = "Auto".into();
        }
        self
    }

    pub(super) fn node(&self) -> NodeId {
        self.target.node
    }

    pub(super) fn key(&self) -> &'static str {
        self.key
    }

    pub(super) fn model(self) -> FlowLayoutField {
        let disabled_reason = self.guard(is_reviewed_flow_field(self.key)).err();
        FlowLayoutField {
            node: self.node(),
            key: self.key,
            label: self.label,
            group: self.group,
            value: self.value,
            authored: self.target.authored(self.property, self.key),
            choices: self.choices,
            kind: self.kind,
            minimum: self.minimum,
            allow_auto: self.allow_auto.then_some(true),
            enabled: disabled_reason.is_none(),
            disabled_reason,
        }
    }

    fn guard(&self, review: bool) -> Result<(), String> {
        if let Some(reason) = self.unavailable {
            return Err(reason.into());
        }
        if review {
            self.target.session.ensure_layer_manipulable(self.node())?;
        } else {
            self.target.guard()?;
        }
        self.target.check_property(self.property, self.key)
    }

    pub(super) fn plan(self, value: &str) -> Result<Vec<Edit>, String> {
        self.guard(true)?;
        let value = match self.kind {
            Kind::Choice | Kind::Toggle
                if self.choices.iter().any(|choice| choice.value == value) =>
            {
                value.into()
            }
            Kind::Choice | Kind::Toggle => {
                return Err(format!("Choose a supported value for {}", self.label));
            }
            Kind::Number if self.allow_auto && value.trim().eq_ignore_ascii_case("Auto") => {
                "Auto".into()
            }
            Kind::Number => self.numeric_value(value)?,
        };
        let attribute = self.target.writable_attribute(self.property)?;
        if self.key == "Flex.AlignSelf" && value == "Auto" {
            return Ok(attribute
                .map(|attribute| Edit::RemoveAttribute {
                    node: self.node(),
                    name: attribute.name.clone(),
                })
                .into_iter()
                .collect());
        }
        if self.value == value {
            return Ok(Vec::new());
        }
        let value = if self.allow_auto && value == "Auto" {
            "NaN".into()
        } else {
            value
        };
        if let Some(attribute) = attribute {
            return Ok(vec![Edit::SetAttribute {
                node: self.node(),
                name: attribute.name.clone(),
                value,
            }]);
        }
        ferroui_designer_tools::plan_layout_attributes(
            self.target.session.document(),
            self.node(),
            &[(self.key.into(), value)],
        )
        .map_err(|error| error.to_string())
    }

    fn numeric_value(&self, value: &str) -> Result<String, String> {
        let value = value
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .ok_or_else(|| format!("{} requires a finite number", self.label))?;
        if let Some(minimum) = self.minimum.filter(|&minimum| value < minimum) {
            return Err(format!("{} must be at least {minimum}", self.label));
        }
        Ok(if value == 0.0 {
            "0".into()
        } else {
            value.to_string()
        })
    }
}

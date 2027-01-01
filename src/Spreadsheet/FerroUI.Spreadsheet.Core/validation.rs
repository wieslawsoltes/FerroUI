//! What may be typed into cells.

use crate::address::RangeRef;
use crate::formula::Expression;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ValidationKind {
    #[default]
    Any,
    WholeNumber,
    Decimal,
    /// One of the items of a list: `"a,b,c"` or a range.
    List,
    Date,
    Time,
    TextLength,
    /// The formula is true.
    Custom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ComparisonOperator {
    #[default]
    Between,
    NotBetween,
    Equal,
    NotEqual,
    GreaterThan,
    LessThan,
    GreaterThanOrEqual,
    LessThanOrEqual,
}

impl ComparisonOperator {
    pub fn compare(self, value: f64, first: f64, second: f64) -> bool {
        match self {
            Self::Between => value >= first.min(second) && value <= first.max(second),
            Self::NotBetween => value < first.min(second) || value > first.max(second),
            Self::Equal => value == first,
            Self::NotEqual => value != first,
            Self::GreaterThan => value > first,
            Self::LessThan => value < first,
            Self::GreaterThanOrEqual => value >= first,
            Self::LessThanOrEqual => value <= first,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ErrorStyle {
    /// Another value is refused.
    #[default]
    Stop,
    /// The user is asked.
    Warning,
    /// The user is told.
    Information,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DataValidation {
    pub ranges: Vec<RangeRef>,
    pub kind: ValidationKind,
    pub operator: ComparisonOperator,
    /// Relative to the upper left cell of the first range.
    pub formula1: Option<Arc<Expression>>,
    pub formula2: Option<Arc<Expression>>,
    pub allow_blank: bool,
    pub show_drop_down: bool,
    pub show_input_message: bool,
    pub show_error_message: bool,
    pub error_style: ErrorStyle,
    pub prompt_title: Arc<str>,
    pub prompt: Arc<str>,
    pub error_title: Arc<str>,
    pub error: Arc<str>,
    /// How the input method for East Asian text is set while the cell is edited, such as `hiragana`.
    pub input_method: Option<Arc<str>>,
}

impl Default for DataValidation {
    fn default() -> Self {
        Self {
            ranges: Vec::new(),
            kind: ValidationKind::Any,
            operator: ComparisonOperator::Between,
            formula1: None,
            formula2: None,
            allow_blank: true,
            show_drop_down: true,
            show_input_message: true,
            show_error_message: true,
            error_style: ErrorStyle::Stop,
            prompt_title: "".into(),
            prompt: "".into(),
            error_title: "".into(),
            error: "".into(),
            input_method: None,
        }
    }
}

impl DataValidation {
    pub(crate) fn map_formulas(&mut self, map: &impl Fn(&Expression) -> Expression) {
        for formula in [&mut self.formula1, &mut self.formula2].into_iter().flatten() {
            *formula = Arc::new(map(formula));
        }
    }
}

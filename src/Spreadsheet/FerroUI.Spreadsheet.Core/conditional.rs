//! Formats that cells get while they fulfil a condition.

mod looks;

use crate::address::{CellRef, RangeRef};
use crate::formula::Expression;
use crate::style::{Color, StyleChange};
use crate::validation::ComparisonOperator;
use std::sync::Arc;

pub use looks::{Bar, Look, Looks, Prepared};

/// Where a scale, a bar or an icon set takes a threshold from.
#[derive(Clone, Debug, PartialEq)]
pub enum Threshold {
    Minimum,
    Maximum,
    /// The lowest value, but not above 0, and the highest, but not below 0, of a data bar.
    AutomaticMinimum,
    AutomaticMaximum,
    Number(f64),
    Percent(f64),
    Percentile(f64),
    Formula(Arc<Expression>),
}

/// Where the axis of a data bar is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BarAxis {
    #[default]
    Automatic,
    Middle,
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BarDirection {
    #[default]
    Context,
    LeftToRight,
    RightToLeft,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DataBar {
    pub minimum: Threshold,
    pub maximum: Threshold,
    pub color: Color,
    pub border_color: Option<Color>,
    /// The colors of bars of negative numbers, where they are not those of the others.
    pub negative_color: Option<Color>,
    pub negative_border_color: Option<Color>,
    pub axis_color: Option<Color>,
    pub is_gradient: bool,
    pub show_value: bool,
    /// The shortest and longest bar in percent of the cell.
    pub lengths: (u32, u32),
    pub axis: BarAxis,
    pub direction: BarDirection,
}

impl Default for DataBar {
    /// The blue bars that Excel makes.
    fn default() -> Self {
        Self {
            minimum: Threshold::AutomaticMinimum,
            maximum: Threshold::AutomaticMaximum,
            color: Color::rgb(0x63_8E_C6),
            border_color: None,
            negative_color: Some(Color::rgb(0xFF_00_00)),
            negative_border_color: None,
            axis_color: Some(Color::BLACK),
            is_gradient: true,
            show_value: true,
            lengths: (0, 100),
            axis: BarAxis::default(),
            direction: BarDirection::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IconSetKind {
    ThreeArrows,
    ThreeArrowsGray,
    ThreeFlags,
    ThreeTrafficLights1,
    ThreeTrafficLights2,
    ThreeSigns,
    ThreeSymbols,
    ThreeSymbols2,
    ThreeStars,
    ThreeTriangles,
    FourArrows,
    FourArrowsGray,
    FourRedToBlack,
    FourRating,
    FourTrafficLights,
    FiveArrows,
    FiveArrowsGray,
    FiveRating,
    FiveQuarters,
    FiveBoxes,
}

impl IconSetKind {
    pub const ALL: [(Self, &'static str); 20] = [
        (Self::ThreeArrows, "3Arrows"),
        (Self::ThreeArrowsGray, "3ArrowsGray"),
        (Self::ThreeFlags, "3Flags"),
        (Self::ThreeTrafficLights1, "3TrafficLights1"),
        (Self::ThreeTrafficLights2, "3TrafficLights2"),
        (Self::ThreeSigns, "3Signs"),
        (Self::ThreeSymbols, "3Symbols"),
        (Self::ThreeSymbols2, "3Symbols2"),
        (Self::ThreeStars, "3Stars"),
        (Self::ThreeTriangles, "3Triangles"),
        (Self::FourArrows, "4Arrows"),
        (Self::FourArrowsGray, "4ArrowsGray"),
        (Self::FourRedToBlack, "4RedToBlack"),
        (Self::FourRating, "4Rating"),
        (Self::FourTrafficLights, "4TrafficLights"),
        (Self::FiveArrows, "5Arrows"),
        (Self::FiveArrowsGray, "5ArrowsGray"),
        (Self::FiveRating, "5Rating"),
        (Self::FiveQuarters, "5Quarters"),
        (Self::FiveBoxes, "5Boxes"),
    ];

    /// The name in files.
    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|(kind, _)| *kind == self).map_or("", |(_, name)| name)
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, known)| *known == name).map(|(kind, _)| *kind)
    }

    pub fn icon_count(self) -> usize {
        usize::from(self.name().as_bytes()[0] - b'0')
    }
}

/// An icon of a set; 0 is the one for the lowest values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Icon {
    pub set: IconSetKind,
    pub index: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct IconSet {
    pub kind: IconSetKind,
    /// The value an icon begins at, and whether that value itself has the icon.
    pub thresholds: Vec<(Threshold, bool)>,
    pub show_value: bool,
    pub is_reversed: bool,
    /// The icons of a custom set, from the lowest values; `None` in it for no icon.
    pub custom: Option<Vec<Option<Icon>>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextCondition {
    Contains,
    NotContains,
    BeginsWith,
    EndsWith,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimePeriod {
    Yesterday,
    Today,
    Tomorrow,
    Last7Days,
    LastWeek,
    ThisWeek,
    NextWeek,
    LastMonth,
    ThisMonth,
    NextMonth,
}

/// The condition of a rule.
#[derive(Clone, Debug, PartialEq)]
pub enum ConditionKind {
    /// Two to three colors at their thresholds.
    ColorScale(Vec<(Threshold, Color)>),
    DataBar(Box<DataBar>),
    IconSet(Box<IconSet>),
    /// The value compared with one or two formulas.
    Value { operator: ComparisonOperator, first: Arc<Expression>, second: Option<Arc<Expression>> },
    Formula(Arc<Expression>),
    Top { rank: u32, is_percent: bool, is_bottom: bool },
    /// Above the average, or `deviations` standard deviations above it.
    Average { is_below: bool, includes_equal: bool, deviations: Option<u32> },
    Duplicates,
    Uniques,
    Text { condition: TextCondition, text: Arc<str>, formula: Option<Arc<Expression>> },
    Blanks { is_negated: bool },
    Errors { is_negated: bool },
    TimePeriod(TimePeriod),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConditionalFormat {
    /// The formulas are relative to the upper left cell of these ranges.
    pub ranges: Vec<RangeRef>,
    pub kind: ConditionKind,
    /// What changes in a cell that fulfils the condition.
    pub style: StyleChange,
    pub stop_if_true: bool,
    /// The cells are those of a field of a pivot table.
    pub is_pivot: bool,
}

impl ConditionalFormat {
    /// The cell the formulas are written for.
    pub fn origin(&self) -> CellRef {
        let row = self.ranges.iter().map(|range| range.start.row).min().unwrap_or_default();
        let column = self.ranges.iter().map(|range| range.start.column).min().unwrap_or_default();
        CellRef::new(row, column)
    }

    pub fn contains(&self, cell: CellRef) -> bool {
        self.ranges.iter().any(|range| range.contains(cell))
    }

    pub(crate) fn map_formulas(&mut self, map: &impl Fn(&Expression) -> Expression) {
        let threshold = |threshold: &mut Threshold| {
            if let Threshold::Formula(formula) = threshold {
                *formula = Arc::new(map(formula));
            }
        };
        match &mut self.kind {
            ConditionKind::ColorScale(stops) => stops.iter_mut().for_each(|(at, _)| threshold(at)),
            ConditionKind::DataBar(bar) => {
                threshold(&mut bar.minimum);
                threshold(&mut bar.maximum);
            }
            ConditionKind::IconSet(icons) => icons.thresholds.iter_mut().for_each(|(at, _)| threshold(at)),
            ConditionKind::Value { first, second, .. } => {
                *first = Arc::new(map(first));
                if let Some(second) = second {
                    *second = Arc::new(map(second));
                }
            }
            ConditionKind::Formula(formula) => *formula = Arc::new(map(formula)),
            ConditionKind::Text { formula: Some(formula), .. } => *formula = Arc::new(map(formula)),
            _ => {}
        }
    }
}

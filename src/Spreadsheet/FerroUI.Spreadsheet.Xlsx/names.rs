//! The names that files have for the values of enumerations.

use ferroui_spreadsheet_core::conditional::{BarAxis, BarDirection, TimePeriod};
use ferroui_spreadsheet_core::drawing::{AnchorBehavior, EmptyCells, SparklineKind};
use ferroui_spreadsheet_core::filter::{TableStyleElement, TotalsFunction, PIVOT_STYLE_ELEMENTS};
use ferroui_spreadsheet_core::page::{PrintComments, PrintErrors};
use ferroui_spreadsheet_core::pivot::DateUnit;
use ferroui_spreadsheet_core::style::{
    BorderStyle, FontPosition, FontScheme, HorizontalAlignment, PatternType, Underline, VerticalAlignment,
};
use ferroui_spreadsheet_core::validation::{ComparisonOperator, ErrorStyle, ValidationKind};
use ferroui_spreadsheet_core::workbook::CalculationMode;
use ferroui_spreadsheet_core::worksheet::{ViewMode, Visibility};

/// An enumeration with a name for each of its values.
pub(crate) trait Named: Sized + 'static {
    const NAMES: &'static [(Self, &'static str)];

    fn from_name(name: &str) -> Option<Self>
    where
        Self: Clone,
    {
        Self::NAMES.iter().find(|(_, known)| *known == name).map(|(value, _)| value.clone())
    }

    fn to_name(&self) -> &'static str
    where
        Self: PartialEq,
    {
        Self::NAMES.iter().find(|(value, _)| value == self).map_or("", |(_, name)| name)
    }
}

macro_rules! named {
    ($($type:ident { $($value:ident = $name:literal),* $(,)? })*) => {
        $(impl Named for $type {
            const NAMES: &'static [(Self, &'static str)] = &[$((Self::$value, $name)),*];
        })*
    };
}

named! {
    Underline {
        None = "none", Single = "single", Double = "double", SingleAccounting = "singleAccounting",
        DoubleAccounting = "doubleAccounting",
    }
    FontPosition { Baseline = "baseline", Superscript = "superscript", Subscript = "subscript" }
    FontScheme { None = "none", Major = "major", Minor = "minor" }
    PatternType {
        None = "none", Solid = "solid", Gray125 = "gray125", Gray0625 = "gray0625", LightGray = "lightGray",
        MediumGray = "mediumGray", DarkGray = "darkGray", DarkHorizontal = "darkHorizontal",
        DarkVertical = "darkVertical", DarkDown = "darkDown", DarkUp = "darkUp", DarkGrid = "darkGrid",
        DarkTrellis = "darkTrellis", LightHorizontal = "lightHorizontal", LightVertical = "lightVertical",
        LightDown = "lightDown", LightUp = "lightUp", LightGrid = "lightGrid", LightTrellis = "lightTrellis",
    }
    BorderStyle {
        None = "none", Hair = "hair", Dotted = "dotted", DashDotDot = "dashDotDot", DashDot = "dashDot",
        Dashed = "dashed", Thin = "thin", MediumDashDotDot = "mediumDashDotDot", SlantDashDot = "slantDashDot",
        MediumDashDot = "mediumDashDot", MediumDashed = "mediumDashed", Medium = "medium", Thick = "thick",
        Double = "double",
    }
    HorizontalAlignment {
        General = "general", Left = "left", Center = "center", Right = "right", Fill = "fill", Justify = "justify",
        CenterAcrossSelection = "centerContinuous", Distributed = "distributed",
    }
    VerticalAlignment {
        Top = "top", Center = "center", Bottom = "bottom", Justify = "justify", Distributed = "distributed",
    }
    Visibility { Visible = "visible", Hidden = "hidden", VeryHidden = "veryHidden" }
    ViewMode { Normal = "normal", PageBreakPreview = "pageBreakPreview", PageLayout = "pageLayout" }
    CalculationMode { Automatic = "auto", AutomaticExceptTables = "autoNoTable", Manual = "manual" }
    PrintComments { None = "none", AtEnd = "atEnd", AsDisplayed = "asDisplayed" }
    PrintErrors { Displayed = "displayed", Blank = "blank", Dash = "dash", NotAvailable = "NA" }
    ValidationKind {
        Any = "none", WholeNumber = "whole", Decimal = "decimal", List = "list", Date = "date", Time = "time",
        TextLength = "textLength", Custom = "custom",
    }
    ErrorStyle { Stop = "stop", Warning = "warning", Information = "information" }
    ComparisonOperator {
        Between = "between", NotBetween = "notBetween", Equal = "equal", NotEqual = "notEqual",
        GreaterThan = "greaterThan", LessThan = "lessThan", GreaterThanOrEqual = "greaterThanOrEqual",
        LessThanOrEqual = "lessThanOrEqual",
    }
    TimePeriod {
        Yesterday = "yesterday", Today = "today", Tomorrow = "tomorrow", Last7Days = "last7Days",
        LastWeek = "lastWeek", ThisWeek = "thisWeek", NextWeek = "nextWeek", LastMonth = "lastMonth",
        ThisMonth = "thisMonth", NextMonth = "nextMonth",
    }
    BarAxis { Automatic = "automatic", Middle = "middle", None = "none" }
    BarDirection { Context = "context", LeftToRight = "leftToRight", RightToLeft = "rightToLeft" }
    AnchorBehavior { MoveAndSize = "twoCell", Move = "oneCell", Fixed = "absolute" }
    SparklineKind { Line = "line", Column = "column", WinLoss = "stacked" }
    EmptyCells { Gap = "gap", Zero = "zero", Connect = "span" }
    DateUnit {
        Seconds = "seconds", Minutes = "minutes", Hours = "hours", Days = "days", Months = "months",
        Quarters = "quarters", Years = "years",
    }
    TotalsFunction {
        None = "none", Sum = "sum", Minimum = "min", Maximum = "max", Average = "average", Count = "count",
        CountNumbers = "countNums", StandardDeviation = "stdDev", Variance = "var",
    }
}

const TABLE_ELEMENTS: [(TableStyleElement, &str); 13] = [
    (TableStyleElement::WholeTable, "wholeTable"),
    (TableStyleElement::FirstColumnStripe, "firstColumnStripe"),
    (TableStyleElement::SecondColumnStripe, "secondColumnStripe"),
    (TableStyleElement::FirstRowStripe, "firstRowStripe"),
    (TableStyleElement::SecondRowStripe, "secondRowStripe"),
    (TableStyleElement::LastColumn, "lastColumn"),
    (TableStyleElement::FirstColumn, "firstColumn"),
    (TableStyleElement::HeaderRow, "headerRow"),
    (TableStyleElement::TotalRow, "totalRow"),
    (TableStyleElement::FirstHeaderCell, "firstHeaderCell"),
    (TableStyleElement::LastHeaderCell, "lastHeaderCell"),
    (TableStyleElement::FirstTotalCell, "firstTotalCell"),
    (TableStyleElement::LastTotalCell, "lastTotalCell"),
];

pub(crate) fn table_element(name: &str) -> Option<TableStyleElement> {
    let pivot = || Some(TableStyleElement::Pivot(PIVOT_STYLE_ELEMENTS.iter().position(|known| *known == name)? as u8));
    TABLE_ELEMENTS.iter().find(|(_, known)| *known == name).map(|(element, _)| *element).or_else(pivot)
}

pub(crate) fn table_element_name(element: TableStyleElement) -> &'static str {
    match element {
        TableStyleElement::Pivot(index) => PIVOT_STYLE_ELEMENTS.get(usize::from(index)).copied().unwrap_or("blankRow"),
        element => TABLE_ELEMENTS.iter().find(|(known, _)| *known == element).map_or("wholeTable", |(_, name)| name),
    }
}

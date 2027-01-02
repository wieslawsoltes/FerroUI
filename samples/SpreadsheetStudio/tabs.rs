//! What is on the ribbon: its tabs, their groups, and the commands of the editor in them.

use crate::host::{Excel, Switch as S};
use ferroui_controls_spreadsheet::EditorCommand as C;
use ferroui_controls_spreadsheet::EditorContext as Context;
use ferroui_controls_spreadsheet::EditorFlyout as F;
use ferroui_controls_spreadsheet::EditorNumber as N;
use studio_support::ribbon::Item::{
    Check, Color, Command, Flyout, Font, FontSize, Gallery, Joined, Number, Row, Split, Switch,
};
use studio_support::ribbon::Size::{Large, Medium, Small};
use studio_support::ribbon::{group, lines, tab, Group, Item, Tab, Table};

type Items = &'static [Item<Excel>];
type Groups = &'static [Group<Excel>];

const HOME: Groups = &[
    group(
        "Clipboard",
        "Paste",
        10,
        &[
            Split(C::Paste, F::PasteOptions, Large),
            Command(C::Cut, Medium),
            Split(C::Copy, F::CopyOptions, Medium),
            Command(C::FormatPainter, Medium),
        ],
    ),
    lines(
        "Font",
        "Font",
        60,
        &[
            Row(&[
                Font,
                FontSize,
                Joined(&[Command(C::GrowFont, Small), Command(C::ShrinkFont, Small)]),
            ]),
            Row(&[
                Joined(&[
                    Command(C::Bold, Small),
                    Command(C::Italic, Small),
                    Split(C::Underline, F::Underline, Small),
                    Command(C::Strikethrough, Small),
                ]),
                Flyout(F::Borders, Small),
                Color(F::FillColor, Small),
                Color(F::FontColor, Small),
            ]),
        ],
    )
    .more(C::FormatCells),
    lines(
        "Alignment",
        "AlignTextLeft",
        50,
        &[
            Row(&[
                Joined(&[
                    Command(C::AlignTop, Small),
                    Command(C::AlignMiddle, Small),
                    Command(C::AlignBottom, Small),
                ]),
                Flyout(F::Orientation, Small),
                Command(C::WrapText, Small),
            ]),
            Row(&[
                Joined(&[
                    Command(C::AlignLeft, Small),
                    Command(C::AlignCenter, Small),
                    Command(C::AlignRight, Small),
                ]),
                Joined(&[
                    Command(C::DecreaseIndent, Small),
                    Command(C::IncreaseIndent, Small),
                ]),
                Split(C::MergeAndCenter, F::MergeCells, Small),
            ]),
        ],
    )
    .more(C::FormatCells),
    lines(
        "Number",
        "FormatCells",
        40,
        &[
            Row(&[Flyout(F::NumberFormats, Medium)]),
            Row(&[
                Flyout(F::AccountingFormats, Small),
                Command(C::FormatPercentage, Small),
                Command(C::CommaStyle, Small),
                Joined(&[
                    Command(C::IncreaseDecimal, Small),
                    Command(C::DecreaseDecimal, Small),
                ]),
            ]),
        ],
    )
    .more(C::FormatCells),
    group(
        "Styles",
        "CellStyles",
        30,
        &[
            Flyout(F::ConditionalFormats, Large),
            Flyout(F::TableStyles, Large),
            Gallery(F::CellStyles),
        ],
    ),
    group(
        "Cells",
        "InsertCells",
        20,
        &[
            Split(C::InsertCells, F::InsertCells, Medium),
            Split(C::DeleteCells, F::DeleteCells, Medium),
            Flyout(F::FormatCells, Medium),
        ],
    ),
    group(
        "Editing",
        "AutoSum",
        25,
        &[
            Split(C::AutoSum, F::AutoSum, Medium),
            Flyout(F::Fill, Medium),
            Flyout(F::Clear, Medium),
            Flyout(F::SortAndFilter, Large),
            Flyout(F::FindAndSelect, Large),
        ],
    ),
];

const INSERT: Groups = &[
    group(
        "Tables",
        "Table",
        90,
        &[
            Command(C::InsertPivotTable, Large),
            Command(C::InsertTable, Large),
        ],
    ),
    group(
        "Illustrations",
        "InsertPicture",
        70,
        &[
            Command(C::InsertPicture, Large),
            Flyout(F::Shapes, Large),
            Flyout(F::InsertDiagram, Large),
        ],
    ),
    group(
        "Charts",
        "Chart",
        80,
        &[
            Command(C::InsertChart, Large),
            Flyout(F::InsertColumnChart, Medium),
            Flyout(F::InsertLineChart, Medium),
            Flyout(F::InsertPieChart, Medium),
            Flyout(F::InsertScatterChart, Medium),
            Flyout(F::InsertHierarchyChart, Medium),
            Flyout(F::InsertStatisticalChart, Medium),
            Flyout(F::InsertOtherChart, Medium),
            Flyout(F::InsertChart, Medium),
            Command(C::InsertChartSheet, Medium),
            Command(C::InsertPivotChart, Large),
        ],
    ),
    group(
        "Sparklines",
        "InsertSparklines",
        40,
        &[Command(C::InsertSparklines, Large)],
    ),
    group("Filters", "Filter", 45, &[Command(C::InsertSlicer, Large)]),
    group(
        "Links",
        "InsertLink",
        30,
        &[Split(C::InsertLink, F::Links, Large)],
    ),
    group("Notes", "NewComment", 20, &[Command(C::EditComment, Large)]),
    group(
        "Text",
        "TextBox",
        50,
        &[
            Command(C::InsertTextBox, Large),
            Command(C::HeaderFooter, Large),
            Flyout(F::Symbols, Large),
        ],
    ),
];

const PAGE: Groups = &[
    group(
        "Themes",
        "Themes",
        30,
        &[
            Flyout(F::Themes, Large),
            Flyout(F::ThemeColors, Medium),
            Flyout(F::ThemeFonts, Medium),
        ],
    ),
    group(
        "Page Setup",
        "PageSize",
        60,
        &[
            Flyout(F::Margins, Large),
            Flyout(F::PageOrientation, Large),
            Flyout(F::PaperSize, Large),
            Flyout(F::PrintArea, Large),
            Flyout(F::Breaks, Large),
        ],
    )
    .more(C::PageSetup),
    group(
        "Scale to Fit",
        "ZoomToFit",
        50,
        &[
            Flyout(F::FitWidth, Medium),
            Flyout(F::FitHeight, Medium),
            Number(N::PrintScale),
        ],
    )
    .more(C::PageSetup),
    group(
        "Sheet Options",
        "Gridlines",
        40,
        &[
            Check(C::ShowGridlines),
            Check(C::PrintGridlines),
            Check(C::RightToLeftSheet),
            Check(C::ShowHeadings),
            Check(C::PrintHeadings),
        ],
    ),
    group("Arrange", "Arrange", 10, ARRANGE),
];

const FORMULAS: Groups = &[
    group(
        "Function Library",
        "InsertFunction",
        60,
        &[
            Command(C::InsertFunction, Large),
            Split(C::AutoSum, F::AutoSum, Large),
            Flyout(F::RecentFunctions, Large),
            Flyout(F::FinancialFunctions, Medium),
            Flyout(F::LogicalFunctions, Medium),
            Flyout(F::TextFunctions, Medium),
            Flyout(F::DateFunctions, Medium),
            Flyout(F::LookupFunctions, Medium),
            Flyout(F::MathFunctions, Medium),
            Flyout(F::MoreFunctions, Large),
        ],
    ),
    group(
        "Defined Names",
        "NameManager",
        50,
        &[
            Command(C::NameManager, Large),
            Split(C::DefineName, F::DefineName, Medium),
            Flyout(F::UseInFormula, Medium),
            Command(C::CreateNames, Medium),
        ],
    ),
    group(
        "Formula Auditing",
        "TracePrecedents",
        40,
        &[
            Command(C::TracePrecedents, Medium),
            Command(C::TraceDependents, Medium),
            Split(C::RemoveArrows, F::RemoveArrows, Medium),
            Command(C::ShowFormulas, Medium),
            Split(C::ErrorChecking, F::ErrorChecking, Medium),
            Command(C::EvaluateFormula, Medium),
        ],
    ),
    group(
        "Calculation",
        "Calculate",
        30,
        &[
            Flyout(F::CalculationOptions, Large),
            Command(C::CalculateNow, Medium),
            Command(C::CalculateAll, Medium),
        ],
    ),
];

const DATA: Groups = &[
    group(
        "Queries & Connections",
        "Update",
        20,
        &[Command(C::RefreshAll, Large)],
    ),
    group(
        "Sort & Filter",
        "Filter",
        60,
        &[
            Command(C::SortAscending, Medium),
            Command(C::SortDescending, Medium),
            Command(C::CustomSort, Medium),
            Command(C::Filter, Large),
            Command(C::ClearFilter, Medium),
            Command(C::ReapplyFilter, Medium),
            Command(C::AdvancedFilter, Medium),
        ],
    ),
    group(
        "Data Tools",
        "TextToColumns",
        50,
        &[
            Command(C::TextToColumns, Large),
            Command(C::FlashFill, Medium),
            Command(C::RemoveDuplicates, Medium),
            Split(C::DataValidation, F::DataValidation, Medium),
            Command(C::Consolidate, Medium),
            Command(C::CreateNames, Medium),
        ],
    ),
    group("Forecast", "WhatIf", 30, &[Flyout(F::WhatIf, Large)]),
    group(
        "Outline",
        "GroupCells",
        40,
        &[
            Split(C::GroupCells, F::GroupCells, Large),
            Split(C::UngroupCells, F::UngroupCells, Large),
            Command(C::Subtotal, Medium),
            Command(C::ShowDetail, Medium),
            Command(C::HideDetail, Medium),
        ],
    ),
];

const REVIEW: Groups = &[
    group(
        "Proofing",
        "Spelling",
        60,
        &[
            Command(C::Spelling, Large),
            Command(C::WorkbookStatistics, Large),
        ],
    ),
    group(
        "Notes",
        "NewComment",
        50,
        &[
            Command(C::EditComment, Large),
            Command(C::DeleteComment, Large),
            Command(C::PreviousComment, Medium),
            Command(C::NextComment, Medium),
            Command(C::ShowComment, Medium),
            Command(C::ShowAllComments, Medium),
            Command(C::SelectComments, Medium),
        ],
    ),
    group(
        "Protect",
        "ProtectSheet",
        40,
        &[
            Command(C::ProtectSheet, Large),
            Command(C::ProtectWorkbook, Large),
            Command(C::EncryptWithPassword, Large),
            Check(C::LockCells),
        ],
    ),
];

const VIEW: Groups = &[
    group(
        "Workbook Views",
        "NormalView",
        50,
        &[
            Command(C::NormalView, Large),
            Command(C::PageBreakView, Large),
            Command(C::PageLayoutView, Large),
        ],
    ),
    group(
        "Show",
        "Gridlines",
        40,
        &[
            Check(C::ShowFormulaBar),
            Check(C::ShowGridlines),
            Check(C::ShowHeadings),
            Check(C::ShowZeros),
            Switch(S::Metric),
        ],
    ),
    group(
        "Zoom",
        "ZoomIn",
        30,
        &[
            Command(C::ZoomTo100, Large),
            Command(C::ZoomToSelection, Large),
            Command(C::ZoomIn, Medium),
            Command(C::ZoomOut, Medium),
        ],
    ),
    group(
        "Window",
        "FreezePanes",
        60,
        &[
            Flyout(F::FreezePanes, Large),
            Command(C::SplitWindow, Large),
            Flyout(F::SwitchWindows, Large),
        ],
    ),
    group(
        "Worksheets",
        "InsertSheet",
        20,
        &[
            Command(C::InsertSheet, Large),
            Command(C::MoveOrCopySheet, Medium),
            Command(C::HideSheet, Medium),
            Command(C::UnhideSheet, Medium),
        ],
    ),
    group("Macros", "Macros", 10, &[Flyout(F::Macros, Large)]),
];

const PIVOT_ANALYZE: Groups = &[
    group(
        "PivotTable",
        "PivotTable",
        30,
        &[
            Command(C::PivotOptions, Medium),
            Command(C::PivotFieldSettings, Medium),
            Check(C::PivotQueries),
        ],
    ),
    group(
        "Active Field",
        "Field",
        60,
        &[
            Command(C::ExpandField, Medium),
            Command(C::CollapseField, Medium),
            Command(C::PivotDetails, Medium),
        ],
    ),
    group(
        "Group",
        "GroupCells",
        40,
        &[
            Command(C::GroupCells, Medium),
            Command(C::UngroupCells, Medium),
        ],
    ),
    group(
        "Filter",
        "Filter",
        45,
        &[
            Command(C::InsertSlicer, Medium),
            Command(C::PivotConnections, Medium),
        ],
    ),
    group(
        "Data",
        "Update",
        90,
        &[
            Command(C::RefreshPivot, Large),
            Command(C::ChangePivotSource, Large),
        ],
    ),
    group(
        "Actions",
        "ClearFormatting",
        50,
        &[
            Command(C::ClearPivot, Medium),
            Command(C::ClearPivotFilters, Medium),
            Command(C::SelectPivot, Medium),
            Command(C::MovePivot, Medium),
            Command(C::DeletePivot, Medium),
        ],
    ),
    group(
        "Calculations",
        "InsertFunction",
        55,
        &[
            Command(C::CalculatedField, Medium),
            Flyout(F::PivotSummaries, Medium),
            Flyout(F::PivotShowAs, Medium),
        ],
    ),
    group(
        "Tools",
        "PivotChart",
        48,
        &[Command(C::InsertPivotChart, Large)],
    ),
    group(
        "Show",
        "NavigationPane",
        70,
        &[
            Command(C::PivotFields, Medium),
            Command(C::PivotButtons, Medium),
            Command(C::PivotHeaders, Medium),
        ],
    ),
];

const PIVOT_CHART: Groups = &[
    group(
        "PivotChart",
        "PivotChart",
        30,
        &[Command(C::PivotOptions, Large)],
    ),
    group(
        "Filter",
        "Filter",
        45,
        &[
            Command(C::InsertSlicer, Medium),
            Command(C::PivotConnections, Medium),
        ],
    ),
    group(
        "Data",
        "Update",
        90,
        &[
            Command(C::RefreshPivot, Large),
            Command(C::ChangePivotSource, Large),
        ],
    ),
    group(
        "Actions",
        "ClearFormatting",
        50,
        &[
            Command(C::ClearPivot, Medium),
            Command(C::ClearPivotFilters, Medium),
            Command(C::MoveChart, Medium),
        ],
    ),
    group(
        "Calculations",
        "InsertFunction",
        55,
        &[Command(C::CalculatedField, Large)],
    ),
    group(
        "Show/Hide",
        "NavigationPane",
        70,
        &[
            Command(C::PivotFields, Large),
            Command(C::PivotFieldButtons, Large),
        ],
    ),
];

const PIVOT_DESIGN: Groups = &[
    group(
        "Layout",
        "Layout",
        80,
        &[
            Flyout(F::PivotSubtotals, Large),
            Flyout(F::PivotGrandTotals, Large),
            Flyout(F::PivotLayouts, Large),
            Flyout(F::PivotBlankRows, Large),
        ],
    ),
    group(
        "PivotTable Style Options",
        "TableStyles",
        50,
        &[
            Check(C::PivotRowHeaders),
            Check(C::PivotColumnHeaders),
            Check(C::PivotBandedRows),
            Check(C::PivotBandedColumns),
        ],
    ),
    group(
        "PivotTable Styles",
        "TableStyles",
        90,
        &[Gallery(F::PivotStyles)],
    ),
];

const TABLE: Groups = &[
    group(
        "Properties",
        "TableProperties",
        30,
        &[
            Command(C::RenameTable, Medium),
            Command(C::ResizeTable, Medium),
        ],
    ),
    group(
        "Tools",
        "ConvertToRange",
        40,
        &[
            Command(C::RemoveDuplicates, Medium),
            Command(C::ConvertToRange, Medium),
            Command(C::InsertSlicer, Medium),
            Command(C::InsertChart, Medium),
        ],
    ),
    group(
        "Rows & Columns",
        "InsertRowAbove",
        20,
        &[
            Command(C::InsertTableRowAbove, Medium),
            Command(C::InsertTableColumnLeft, Medium),
            Command(C::DeleteTableRows, Medium),
            Command(C::DeleteTableColumns, Medium),
        ],
    ),
    group(
        "Table Style Options",
        "TableStyles",
        50,
        &[
            Check(C::TableHeaderRow),
            Check(C::TableTotalRow),
            Check(C::TableBandedRows),
            Check(C::TableFirstColumn),
            Check(C::TableLastColumn),
            Check(C::TableBandedColumns),
            Check(C::TableFilterButton),
        ],
    ),
    group(
        "Table Styles",
        "TableStyles",
        60,
        &[Gallery(F::TableStyles)],
    ),
];

const CHART_DESIGN: Groups = &[
    group(
        "Chart Layouts",
        "ChartLayout",
        50,
        &[
            Flyout(F::ChartElements, Large),
            Flyout(F::ChartLayouts, Large),
        ],
    ),
    group(
        "Labels",
        "ChartTitle",
        20,
        &[
            Command(C::ChartTitle, Medium),
            Command(C::ChartAxisTitles, Medium),
            Command(C::ChartLegend, Medium),
            Command(C::ChartDataLabels, Medium),
            Command(C::ChartGridlines, Medium),
        ],
    ),
    group(
        "Chart Styles",
        "ChartStyles",
        60,
        &[Flyout(F::ChartColors, Large), Gallery(F::ChartStyles)],
    ),
    group(
        "Data",
        "ChartSelectData",
        40,
        &[
            Command(C::SwitchRowsAndColumns, Large),
            Command(C::SelectChartData, Large),
        ],
    ),
    group(
        "Type",
        "ChartType",
        30,
        &[Split(C::ChangeChartType, F::ChartKinds, Large)],
    ),
    group(
        "Location",
        "MoveOrCopySheet",
        20,
        &[Command(C::MoveChart, Large)],
    ),
];

const ARRANGE: Items = &[
    Split(C::BringForward, F::BringForward, Medium),
    Split(C::SendBackward, F::SendBackward, Medium),
    Command(C::SelectionPane, Medium),
    Flyout(F::AlignDrawings, Medium),
    Flyout(F::GroupDrawings, Medium),
    Flyout(F::RotateDrawings, Medium),
];

const SIZE: Items = &[
    Number(N::DrawingHeight),
    Number(N::DrawingWidth),
    Number(N::DrawingRotation),
    Flyout(F::DrawingPlacement, Medium),
    Command(C::FormatObject, Medium),
];

const CHART_FORMAT: Groups = &[
    group(
        "Current Selection",
        "SelectObjects",
        50,
        &[
            Flyout(F::ChartParts, Medium),
            Command(C::EditDrawingText, Medium),
        ],
    ),
    group(
        "Shape Styles",
        "QuickStyles",
        30,
        &[
            Color(F::ShapeFill, Medium),
            Color(F::ShapeOutline, Medium),
            Flyout(F::ShapeEffects, Medium),
        ],
    ),
    group("Arrange", "Arrange", 10, ARRANGE),
    group("Size", "TableProperties", 40, SIZE),
];

const DIAGRAM_DESIGN: Groups = &[
    group(
        "Create Graphic",
        "Shapes",
        40,
        &[
            Split(C::AddNodeAfter, F::AddNode, Large),
            Command(C::DiagramTextPane, Medium),
            Command(C::ReverseDiagram, Medium),
            Flyout(F::DiagramBranch, Medium),
            Command(C::PromoteNode, Medium),
            Command(C::DemoteNode, Medium),
            Command(C::DiagramPicture, Medium),
            Command(C::MoveNodeUp, Medium),
            Command(C::MoveNodeDown, Medium),
        ],
    ),
    group("Layouts", "SmartArt", 50, &[Gallery(F::DiagramLayouts)]),
    group(
        "SmartArt Styles",
        "QuickStyles",
        60,
        &[Flyout(F::DiagramColors, Large), Gallery(F::DiagramStyles)],
    ),
    group(
        "Reset",
        "ResetSlide",
        20,
        &[
            Command(C::ResetDiagram, Large),
            Command(C::DiagramToShapes, Large),
        ],
    ),
];

const DIAGRAM_FORMAT: Groups = &[
    group(
        "Shape Styles",
        "QuickStyles",
        30,
        &[
            Color(F::ShapeFill, Medium),
            Color(F::ShapeOutline, Medium),
            Flyout(F::ShapeEffects, Medium),
        ],
    ),
    group("Arrange", "Arrange", 10, ARRANGE),
    group("Size", "TableProperties", 40, SIZE),
];

const SHAPE: Groups = &[
    group(
        "Insert Shapes",
        "Shapes",
        20,
        &[
            Flyout(F::Shapes, Large),
            Flyout(F::ChangeShape, Medium),
            Command(C::EditDrawingText, Medium),
            Command(C::InsertTextBox, Medium),
        ],
    ),
    group(
        "Shape Styles",
        "QuickStyles",
        30,
        &[
            Gallery(F::ShapeStyles),
            Color(F::ShapeFill, Medium),
            Color(F::ShapeOutline, Medium),
            Flyout(F::ShapeEffects, Medium),
        ],
    ),
    group("Arrange", "Arrange", 10, ARRANGE),
    group("Size", "TableProperties", 40, SIZE),
];

const PICTURE: Groups = &[
    group(
        "Adjust",
        "Corrections",
        20,
        &[
            Flyout(F::PictureCorrections, Large),
            Flyout(F::PictureColor, Large),
            Flyout(F::PictureTransparency, Large),
        ],
    ),
    group(
        "Picture Styles",
        "QuickStyles",
        30,
        &[
            Gallery(F::PictureStyles),
            Color(F::ShapeOutline, Medium),
            Flyout(F::ShapeEffects, Medium),
        ],
    ),
    group("Arrange", "Arrange", 10, ARRANGE),
    group("Size", "TableProperties", 40, SIZE),
];

const SPARKLINE: Groups = &[
    group(
        "Sparkline",
        "InsertSparklines",
        40,
        &[
            Command(C::InsertSparklines, Large),
            Flyout(F::SparklineMarkers, Large),
            Flyout(F::SparklineAxis, Large),
        ],
    ),
    group(
        "Style",
        "QuickStyles",
        50,
        &[
            Gallery(F::SparklineStyles),
            Flyout(F::SparklineColor, Large),
        ],
    ),
    group(
        "Group",
        "Delete",
        30,
        &[Command(C::RemoveSparklines, Large)],
    ),
];

const SLICER: Groups = &[
    group(
        "Slicer",
        "Filter",
        40,
        &[
            Command(C::SlicerSettings, Medium),
            Command(C::SlicerConnections, Medium),
            Command(C::SlicerMultiSelect, Medium),
            Command(C::ClearSlicer, Medium),
        ],
    ),
    group(
        "Slicer Styles",
        "QuickStyles",
        30,
        &[Gallery(F::SlicerStyles)],
    ),
    group("Arrange", "Arrange", 10, ARRANGE),
    group(
        "Buttons",
        "TextColumns",
        50,
        &[
            Number(N::SlicerColumns),
            Number(N::SlicerButtonHeight),
            Number(N::SlicerButtonWidth),
        ],
    ),
    group(
        "Size",
        "TableProperties",
        45,
        &[
            Number(N::DrawingHeight),
            Number(N::DrawingWidth),
            Flyout(F::DrawingPlacement, Medium),
            Command(C::FormatObject, Medium),
        ],
    ),
];

const DEVELOPER: Groups = &[
    group(
        "Code",
        "Macros",
        60,
        &[
            Command(C::VisualBasic, Large),
            Command(C::ShowMacros, Large),
            Command(C::RecordMacro, Medium),
            Command(C::StopRecording, Medium),
            Command(C::UseRelativeReferences, Medium),
            Command(C::MacroSecurity, Medium),
            Command(C::EnableMacros, Medium),
        ],
    ),
    group(
        "Controls",
        "FormControls",
        50,
        &[
            Flyout(F::FormControls, Large),
            Command(C::FormatControl, Large),
            Command(C::AssignMacro, Large),
            Command(C::ViewCode, Large),
        ],
    ),
    group(
        "Select",
        "SelectObjects",
        40,
        &[Command(C::SelectObjects, Large)],
    ),
    group("Arrange", "Arrange", 10, ARRANGE),
];

const TABS: &[Tab<Excel>] = &[
    tab("home", "Home", "H", HOME),
    tab("insert", "Insert", "N", INSERT),
    tab("page", "Page Layout", "P", PAGE),
    tab("formulas", "Formulas", "M", FORMULAS),
    tab("data", "Data", "A", DATA),
    tab("review", "Review", "R", REVIEW),
    tab("view", "View", "W", VIEW),
    tab("developer", "Developer", "L", DEVELOPER),
    tab("table", "Table Design", "JT", TABLE).of(Context::Table),
    tab("pivot-analyze", "PivotTable Analyze", "JY", PIVOT_ANALYZE).of(Context::PivotTable),
    tab("pivot-design", "Design", "JT", PIVOT_DESIGN).of(Context::PivotTable),
    tab("pivot-chart", "PivotChart Analyze", "JY", PIVOT_CHART).of(Context::PivotChart),
    tab("chart-design", "Chart Design", "JC", CHART_DESIGN).of(Context::Chart),
    tab("chart-format", "Format", "JA", CHART_FORMAT).of(Context::Chart),
    tab("diagram-design", "SmartArt Design", "JS", DIAGRAM_DESIGN).of(Context::Diagram),
    tab("diagram-format", "Format", "JA", DIAGRAM_FORMAT).of(Context::Diagram),
    tab("shape", "Shape Format", "JD", SHAPE).of(Context::Shape),
    tab("picture", "Picture Format", "JP", PICTURE).of(Context::Picture),
    tab("sparkline", "Sparkline", "JS", SPARKLINE).of(Context::Sparkline),
    tab("slicer", "Slicer", "JT", SLICER).of(Context::Slicer),
];

/// The ribbon of the application.
pub const RIBBON: Table<Excel> = Table {
    contexts: &[
        Context::Table,
        Context::PivotTable,
        Context::PivotChart,
        Context::Chart,
        Context::Diagram,
        Context::Shape,
        Context::Picture,
        Context::Sparkline,
        Context::Slicer,
    ],
    tabs: TABS,
    quick: &[C::Save, C::Undo, C::Redo],
};

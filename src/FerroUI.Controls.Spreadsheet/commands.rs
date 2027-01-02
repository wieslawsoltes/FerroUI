//! The commands of the spreadsheet editor: their names, what they are called, and their keys. A
//! ribbon, a menu and the keyboard all run the same ones.

use crate::grid::platform_keys;
use ferroui_base::input::platform::KeyGestureFormatInfo;
use ferroui_base::input::{KeyEventArgs, KeyGesture, KeyModifiers};
use std::rc::Rc;

/// Declares the commands: a name, a label, and the keys with `|` between several gestures.
macro_rules! commands {
    ($($(#[$doc:meta])* $name:ident, $label:literal, $keys:literal;)*) => {
        /// Something that the editor does when it is asked to, with what is selected.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum EditorCommand {
            $($(#[$doc])* $name,)*
        }

        impl EditorCommand {
            pub const ALL: &'static [Self] = &[$(Self::$name,)*];

            /// The name of the command, for markup and for the items of a ribbon.
            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$name => stringify!($name),)*
                }
            }

            /// What a menu calls the command.
            pub fn label(self) -> &'static str {
                match self {
                    $(Self::$name => $label,)*
                }
            }

            fn keys(self) -> &'static str {
                match self {
                    $(Self::$name => $keys,)*
                }
            }
        }
    };
}

commands! {
    // File
    NewWorkbook, "New Workbook", "Ctrl+N";
    CloseWorkbook, "Close", "Ctrl+W";
    Open, "Open…", "Ctrl+O";
    Save, "Save", "Ctrl+S";
    SaveAs, "Save As…", "Ctrl+Shift+S|F12";
    Print, "Print…", "Ctrl+P";
    ExportPdf, "Export as PDF…", "";

    // Steps and the clipboard
    Undo, "Undo", "Ctrl+Z";
    Redo, "Redo", "Ctrl+Y|Ctrl+Shift+Z";
    Cut, "Cut", "";
    Copy, "Copy", "";
    CopyAsPicture, "Copy as Picture", "";
    Paste, "Paste", "";
    PasteFormulas, "Formulas", "";
    PasteFormulasAndNumberFormats, "Formulas & Number Formatting", "";
    PasteValues, "Values", "Ctrl+Shift+V";
    PasteValuesAndNumberFormats, "Values & Number Formatting", "";
    PasteValuesAndFormats, "Values & Source Formatting", "";
    PasteFormats, "Formatting", "";
    PasteNoBorders, "No Borders", "";
    PasteColumnWidths, "Keep Source Column Widths", "";
    PasteTransposed, "Transpose", "";
    PasteLinks, "Paste Link", "";
    PasteSpecial, "Paste Special…", "Ctrl+Alt+V";
    InsertCopiedCells, "Insert Copied Cells…", "";
    FormatPainter, "Format Painter", "";
    /// The format painter stays until Escape.
    FormatPainterLocked, "Format Painter", "";

    // Characters
    Bold, "Bold", "Ctrl+B|Ctrl+D2";
    Italic, "Italic", "Ctrl+I|Ctrl+D3";
    Underline, "Underline", "Ctrl+U|Ctrl+D4";
    DoubleUnderline, "Double Underline", "";
    Strikethrough, "Strikethrough", "Ctrl+D5";
    Superscript, "Superscript", "";
    Subscript, "Subscript", "";
    GrowFont, "Increase Font Size", "";
    ShrinkFont, "Decrease Font Size", "";

    // Borders
    BorderBottom, "Bottom Border", "";
    BorderTop, "Top Border", "";
    BorderLeft, "Left Border", "";
    BorderRight, "Right Border", "";
    BorderNone, "No Border", "Ctrl+Shift+OemMinus";
    BorderAll, "All Borders", "";
    BorderOutside, "Outside Borders", "Ctrl+Shift+D7";
    BorderThickBox, "Thick Outside Borders", "";
    BorderBottomDouble, "Bottom Double Border", "";
    BorderBottomThick, "Thick Bottom Border", "";
    BorderTopAndBottom, "Top and Bottom Border", "";
    BorderTopAndThickBottom, "Top and Thick Bottom Border", "";
    BorderTopAndDoubleBottom, "Top and Double Bottom Border", "";

    // Alignment
    AlignTop, "Top Align", "";
    AlignMiddle, "Middle Align", "";
    AlignBottom, "Bottom Align", "";
    AlignLeft, "Align Left", "";
    AlignCenter, "Center", "";
    AlignRight, "Align Right", "";
    IncreaseIndent, "Increase Indent", "Ctrl+Alt+Tab";
    DecreaseIndent, "Decrease Indent", "Ctrl+Alt+Shift+Tab";
    WrapText, "Wrap Text", "";
    MergeAndCenter, "Merge & Center", "";
    MergeAcross, "Merge Across", "";
    MergeCells, "Merge Cells", "";
    UnmergeCells, "Unmerge Cells", "";
    AngleUp, "Angle Counterclockwise", "";
    AngleDown, "Angle Clockwise", "";
    VerticalText, "Vertical Text", "";
    RotateTextUp, "Rotate Text Up", "";
    RotateTextDown, "Rotate Text Down", "";
    LeftToRightText, "Left-to-Right", "";
    RightToLeftText, "Right-to-Left", "";

    // Numbers
    FormatGeneral, "General", "Ctrl+Shift+Oem3";
    FormatNumber, "Number", "Ctrl+Shift+D1";
    FormatCurrency, "Currency", "Ctrl+Shift+D4";
    FormatAccounting, "Accounting", "";
    FormatShortDate, "Short Date", "Ctrl+Shift+D3";
    FormatLongDate, "Long Date", "";
    FormatTime, "Time", "Ctrl+Shift+D2";
    FormatPercentage, "Percentage", "Ctrl+Shift+D5";
    FormatFraction, "Fraction", "";
    FormatScientific, "Scientific", "Ctrl+Shift+D6";
    FormatText, "Text", "";
    CommaStyle, "Comma Style", "";
    IncreaseDecimal, "Increase Decimal", "";
    DecreaseDecimal, "Decrease Decimal", "";

    // Cells, rows and columns
    InsertCells, "Insert…", "Ctrl+Shift+OemPlus|Ctrl+Add";
    InsertRows, "Insert Sheet Rows", "";
    InsertColumns, "Insert Sheet Columns", "";
    DeleteCells, "Delete…", "Ctrl+OemMinus|Ctrl+Subtract";
    DeleteRows, "Delete Sheet Rows", "";
    DeleteColumns, "Delete Sheet Columns", "";
    RowHeight, "Row Height…", "";
    AutoFitRows, "AutoFit Row Height", "";
    ColumnWidth, "Column Width…", "";
    AutoFitColumns, "AutoFit Column Width", "";
    DefaultWidth, "Default Width…", "";
    HideRows, "Hide Rows", "Ctrl+D9";
    UnhideRows, "Unhide Rows", "Ctrl+Shift+D9";
    HideColumns, "Hide Columns", "Ctrl+D0";
    UnhideColumns, "Unhide Columns", "Ctrl+Shift+D0";
    FormatCells, "Format Cells…", "Ctrl+D1";
    LockCells, "Lock Cell", "";

    // Worksheets
    InsertSheet, "Insert Sheet", "Shift+F11";
    DeleteSheet, "Delete Sheet", "";
    RenameSheet, "Rename Sheet", "";
    MoveOrCopySheet, "Move or Copy…", "";
    HideSheet, "Hide Sheet", "";
    UnhideSheet, "Unhide Sheet…", "";
    SelectAllSheets, "Select All Sheets", "";
    UngroupSheets, "Ungroup Sheets", "";
    SelectNextSheet, "Select Next Sheet, Too", "Ctrl+Shift+PageDown";
    SelectPreviousSheet, "Select Previous Sheet, Too", "Ctrl+Shift+PageUp";
    NextSheet, "Next Sheet", "Ctrl+PageDown";
    PreviousSheet, "Previous Sheet", "Ctrl+PageUp";
    ProtectSheet, "Protect Sheet…", "";
    EncryptWithPassword, "Encrypt with Password…", "";
    ProtectWorkbook, "Protect Workbook…", "";

    // Editing
    AutoSum, "Sum", "Alt+OemPlus";
    AutoAverage, "Average", "";
    AutoCount, "Count Numbers", "";
    AutoMaximum, "Max", "";
    AutoMinimum, "Min", "";
    FillDown, "Down", "Ctrl+D";
    FillRight, "Right", "Ctrl+R";
    FillUp, "Up", "";
    FillLeft, "Left", "";
    FillSeries, "Series…", "";
    FillAcrossSheets, "Across Worksheets…", "";
    FlashFill, "Flash Fill", "Ctrl+E";
    ClearAll, "Clear All", "";
    ClearFormats, "Clear Formats", "";
    ClearContents, "Clear Contents", "";
    ClearComments, "Clear Comments", "";
    ClearLinks, "Clear Hyperlinks", "";
    SortAscending, "Sort A to Z", "";
    SortDescending, "Sort Z to A", "";
    CustomSort, "Custom Sort…", "";
    Filter, "Filter", "Ctrl+Shift+L";
    ClearFilter, "Clear Filter", "";
    ReapplyFilter, "Reapply", "Ctrl+Alt+L";
    AdvancedFilter, "Advanced Filter…", "";
    Find, "Find…", "Ctrl+F";
    Replace, "Replace…", "Ctrl+H";
    FindNext, "Find Next", "Shift+F4";
    GoTo, "Go To…", "Ctrl+G|F5";
    GoToSpecial, "Go To Special…", "";
    SelectFormulas, "Formulas", "";
    SelectConstants, "Constants", "";
    SelectComments, "Notes", "Ctrl+Shift+O";
    SelectConditionalFormats, "Conditional Formatting", "";
    SelectValidations, "Data Validation", "";
    SelectVisibleCells, "Visible Cells Only", "Alt+OemSemicolon";
    SelectCurrentRegion, "Current Region", "Ctrl+Shift+D8|Ctrl+Multiply";
    SelectPrecedents, "Precedents", "Ctrl+OemOpenBrackets";
    SelectDependents, "Dependents", "Ctrl+OemCloseBrackets";
    SelectObjects, "Select Objects", "";
    SelectAll, "Select All", "";

    // Insert
    InsertPivotChart, "PivotChart", "";
    PivotFieldButtons, "Field Buttons", "";
    InsertPivotTable, "PivotTable…", "";
    InsertSlicer, "Slicer…", "";
    InsertTable, "Table…", "Ctrl+T|Ctrl+L";
    InsertPicture, "Pictures…", "";
    InsertChart, "Insert Chart…", "Alt+F1";
    InsertChartSheet, "Chart Sheet", "F11";
    InsertTextBox, "Text Box", "";
    InsertLink, "Link…", "Ctrl+K";
    OpenLink, "Open Hyperlink", "";
    RemoveLink, "Remove Hyperlink", "";
    InsertSparklines, "Sparklines…", "";
    RemoveSparklines, "Clear Sparklines", "";
    HeaderFooter, "Header & Footer…", "";

    // Formulas
    InsertFunction, "Insert Function…", "Shift+F3";
    NameManager, "Name Manager…", "Ctrl+F3";
    DefineName, "Define Name…", "";
    CreateNames, "Create from Selection…", "Ctrl+Shift+F3";
    ApplyNames, "Apply Names…", "";
    TracePrecedents, "Trace Precedents", "";
    TraceDependents, "Trace Dependents", "";
    TraceError, "Trace Error", "";
    RemoveArrows, "Remove Arrows", "";
    RemovePrecedentArrows, "Remove Precedent Arrows", "";
    RemoveDependentArrows, "Remove Dependent Arrows", "";
    ShowFormulas, "Show Formulas", "Ctrl+Oem3";
    ErrorChecking, "Error Checking…", "";
    ErrorCheckingOptions, "Error Checking Options…", "";
    EvaluateFormula, "Evaluate Formula…", "";
    Spelling, "Spelling…", "F7";
    WorkbookStatistics, "Workbook Statistics…", "Ctrl+Shift+G";
    CalculateNow, "Calculate Now", "F9";
    CalculateAll, "Calculate All Formulas", "Ctrl+Alt+F9";
    CalculateAutomatically, "Automatic", "";
    CalculateManually, "Manual", "";
    IterativeCalculation, "Enable Iterative Calculation", "";

    // Data
    TextToColumns, "Text to Columns…", "";
    RemoveDuplicates, "Remove Duplicates…", "";
    DataValidation, "Data Validation…", "";
    SelectInvalidCells, "Select Invalid Data", "";
    CircleInvalidData, "Circle Invalid Data", "";
    ClearValidationCircles, "Clear Validation Circles", "";
    Consolidate, "Consolidate…", "";
    ScenarioManager, "Scenario Manager…", "";
    GoalSeek, "Goal Seek…", "";
    DataTable, "Data Table…", "";
    GroupCells, "Group…", "Alt+Shift+Right";
    UngroupCells, "Ungroup…", "Alt+Shift+Left";
    AutoOutline, "Auto Outline", "";
    ClearOutline, "Clear Outline", "";
    ShowDetail, "Show Detail", "";
    HideDetail, "Hide Detail", "";
    Subtotal, "Subtotal…", "";

    // Conditional formatting
    NewFormatRule, "New Rule…", "";
    ManageFormatRules, "Manage Rules…", "";
    ClearFormatRules, "Clear Rules from Selected Cells", "";
    ClearSheetFormatRules, "Clear Rules from Entire Sheet", "";

    // Review
    EditComment, "Note…", "Shift+F2";
    DeleteComment, "Delete Note", "";
    PreviousComment, "Previous Note", "";
    NextComment, "Next Note", "";
    ShowComment, "Show/Hide Note", "";
    ShowAllComments, "Show All Notes", "";

    // Page layout
    PageSetup, "Page Setup…", "";
    Portrait, "Portrait", "";
    Landscape, "Landscape", "";
    SetPrintArea, "Set Print Area", "";
    ClearPrintArea, "Clear Print Area", "";
    InsertPageBreak, "Insert Page Break", "";
    RemovePageBreak, "Remove Page Break", "";
    ResetPageBreaks, "Reset All Page Breaks", "";
    PrintGridlines, "Print Gridlines", "";
    PrintHeadings, "Print Headings", "";

    // View
    NormalView, "Normal", "";
    PageBreakView, "Page Break Preview", "";
    PageLayoutView, "Page Layout", "";
    ShowGridlines, "Gridlines", "";
    ShowHeadings, "Headings", "";
    ShowFormulaBar, "Formula Bar", "Ctrl+Shift+U";
    ShowZeros, "Show Zero Values", "";
    RightToLeftSheet, "Sheet Right-to-Left", "";
    FreezePanes, "Freeze Panes", "";
    FreezeTopRow, "Freeze Top Row", "";
    FreezeFirstColumn, "Freeze First Column", "";
    SplitWindow, "Split", "";
    ZoomIn, "Zoom In", "Ctrl+Alt+OemPlus";
    ZoomOut, "Zoom Out", "Ctrl+Alt+OemMinus";
    ZoomTo100, "100%", "";
    ZoomToSelection, "Zoom to Selection", "";

    // Macros
    VisualBasic, "Visual Basic", "Alt+F11";
    ViewCode, "View Code", "";
    ShowMacros, "Macros…", "Alt+F8";
    RecordMacro, "Record Macro…", "";
    StopRecording, "Stop Recording", "";
    UseRelativeReferences, "Use Relative References", "";
    AssignMacro, "Assign Macro…", "";
    MacroSecurity, "Macro Security…", "";
    EnableMacros, "Enable Content", "";

    // Tables
    TableHeaderRow, "Header Row", "";
    TableTotalRow, "Total Row", "Ctrl+Shift+T";
    TableBandedRows, "Banded Rows", "";
    TableFirstColumn, "First Column", "";
    TableLastColumn, "Last Column", "";
    TableBandedColumns, "Banded Columns", "";
    TableFilterButton, "Filter Button", "";
    ResizeTable, "Resize Table…", "";
    RenameTable, "Rename Table…", "";
    ConvertToRange, "Convert to Range", "";
    InsertTableRowAbove, "Table Row Above", "";
    InsertTableColumnLeft, "Table Column to the Left", "";
    DeleteTableRows, "Table Rows", "";
    DeleteTableColumns, "Table Columns", "";

    // Pivot tables
    PivotFields, "Field List", "";
    PivotButtons, "+/- Buttons", "";
    PivotHeaders, "Field Headers", "";
    PivotQueries, "Generate GetPivotData", "";
    PivotFieldSettings, "Field Settings…", "";
    ExpandItem, "Expand", "";
    CollapseItem, "Collapse", "";
    ExpandField, "Expand Entire Field", "";
    CollapseField, "Collapse Entire Field", "";
    RefreshPivot, "Refresh", "Alt+F5";
    RefreshAll, "Refresh All", "Ctrl+Alt+F5";
    ChangePivotSource, "Change Data Source…", "";
    ClearPivot, "Clear All", "";
    ClearPivotFilters, "Clear Filters", "";
    SelectPivot, "Entire PivotTable", "";
    MovePivot, "Move PivotTable…", "";
    DeletePivot, "Delete PivotTable", "";
    CalculatedField, "Calculated Field…", "";
    PivotOptions, "PivotTable Options…", "";
    PivotDetails, "Show Details", "";
    NoSubtotals, "Do Not Show Subtotals", "";
    SubtotalsAtBottom, "Show all Subtotals at Bottom of Group", "";
    SubtotalsAtTop, "Show all Subtotals at Top of Group", "";
    NoGrandTotals, "Off for Rows and Columns", "";
    GrandTotals, "On for Rows and Columns", "";
    GrandTotalsOfRows, "On for Rows Only", "";
    GrandTotalsOfColumns, "On for Columns Only", "";
    CompactForm, "Show in Compact Form", "";
    OutlineForm, "Show in Outline Form", "";
    TabularForm, "Show in Tabular Form", "";
    RepeatItemLabels, "Repeat All Item Labels", "";
    DoNotRepeatItemLabels, "Do Not Repeat Item Labels", "";
    InsertBlankRows, "Insert Blank Line after Each Item", "";
    RemoveBlankRows, "Remove Blank Line after Each Item", "";
    PivotRowHeaders, "Row Headers", "";
    PivotColumnHeaders, "Column Headers", "";
    PivotBandedRows, "Banded Rows", "";
    PivotBandedColumns, "Banded Columns", "";
    PivotConnections, "Filter Connections…", "";

    // Slicers
    SlicerSettings, "Slicer Settings…", "";
    SlicerConnections, "Report Connections…", "";
    SlicerMultiSelect, "Multi-Select", "Alt+S";
    ClearSlicer, "Clear Filter from Slicer", "Alt+C";

    // Form controls
    FormatControl, "Format Control…", "";

    // Drawings
    BringToFront, "Bring to Front", "";
    BringForward, "Bring Forward", "";
    SendToBack, "Send to Back", "";
    SendBackward, "Send Backward", "";
    RotateRight, "Rotate Right 90°", "";
    RotateLeft, "Rotate Left 90°", "";
    FlipHorizontal, "Flip Horizontal", "";
    FlipVertical, "Flip Vertical", "";
    AlignDrawingsLeft, "Align Left", "";
    AlignDrawingsCenter, "Align Center", "";
    AlignDrawingsRight, "Align Right", "";
    AlignDrawingsTop, "Align Top", "";
    AlignDrawingsMiddle, "Align Middle", "";
    AlignDrawingsBottom, "Align Bottom", "";
    DistributeHorizontally, "Distribute Horizontally", "";
    DistributeVertically, "Distribute Vertically", "";
    GroupDrawings, "Group", "";
    UngroupDrawings, "Ungroup", "";
    EditDrawingText, "Edit Text…", "";
    FormatObject, "Format Object…", "";
    SaveAsPicture, "Save as Picture…", "";
    SelectionPane, "Selection Pane", "Alt+F10";
    DeleteDrawings, "Delete", "";
    MoveAndSizeWithCells, "Move and size with cells", "";
    MoveWithCells, "Move but don't size with cells", "";
    KeepPlace, "Don't move or size with cells", "";

    // SmartArt
    AddNodeAfter, "Add Shape After", "";
    AddNodeBefore, "Add Shape Before", "";
    AddNodeAbove, "Add Shape Above", "";
    AddNodeBelow, "Add Shape Below", "";
    AddAssistant, "Add Assistant", "";
    PromoteNode, "Promote", "";
    DemoteNode, "Demote", "";
    MoveNodeUp, "Move Up", "";
    MoveNodeDown, "Move Down", "";
    ReverseDiagram, "Right to Left", "";
    ResetDiagram, "Reset Graphic", "";
    DiagramToShapes, "Convert to Shapes", "";
    DiagramTextPane, "Text Pane", "";
    DiagramPicture, "Picture…", "";

    // Charts
    ChangeChartType, "Change Chart Type…", "";
    SelectChartData, "Select Data…", "";
    SwitchRowsAndColumns, "Switch Row/Column", "";
    ChartTitle, "Chart Title", "";
    ChartLegend, "Legend", "";
    ChartDataLabels, "Data Labels", "";
    ChartGridlines, "Gridlines", "";
    ChartAxisTitles, "Axis Titles…", "";
    SetAsTotal, "Set as Total", "";
    MoveChart, "Move Chart…", "";
}

/// A gesture of the table for this platform: where commands have another key, it is in the place of
/// Control.
fn gesture(keys: &str, command: KeyModifiers) -> Option<KeyGesture> {
    let gesture = KeyGesture::parse(keys).ok()?;
    let modifiers = gesture.key_modifiers();
    if !modifiers.contains(KeyModifiers::CONTROL) || command.contains(KeyModifiers::CONTROL) {
        return Some(gesture);
    }
    Some(KeyGesture::new(gesture.key(), (modifiers & !KeyModifiers::CONTROL) | command))
}

impl EditorCommand {
    /// The command with a name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|command| command.name() == name)
    }

    /// The name of the icon of the command, one of
    /// [`icon_text`](ferroui_controls_office::icon_text).
    pub fn icon(self) -> Option<&'static str> {
        use EditorCommand as C;
        let name = match self {
            C::NewWorkbook => "New",
            C::ViewCode => "VisualBasic",
            C::ShowMacros | C::EnableMacros => "Macros",
            C::AssignMacro => "AssignMacro",
            C::UseRelativeReferences => "RelativeReferences",
            C::MacroSecurity => "MacroSecurity",
            C::PasteValues => "PasteText",
            C::PasteFormats => "PasteSource",
            C::FormatPainterLocked => "FormatPainter",
            C::DoubleUnderline => "Underline",
            C::WrapText => "WrapCells",
            C::AlignTop => "TextTop",
            C::AlignMiddle => "TextMiddle",
            C::AlignBottom => "TextBottom",
            C::AlignLeft => "AlignTextLeft",
            C::AlignCenter => "AlignTextCenter",
            C::AlignRight => "AlignTextRight",
            C::MergeAndCenter | C::MergeAcross => "MergeCells",
            C::UnmergeCells => "SplitCells",
            C::AngleUp | C::AngleDown => "RotateText",
            C::VerticalText | C::RotateTextUp | C::RotateTextDown => "TextDirection",
            C::LeftToRightText => "LeftToRight",
            C::RightToLeftText | C::RightToLeftSheet => "RightToLeft",
            C::FormatAccounting => "FormatCurrency",
            C::FormatShortDate | C::FormatLongDate => "InsertDate",
            C::FormatTime => "Clock",
            C::InsertCopiedCells => "InsertCells",
            C::InsertRows | C::InsertTableRowAbove => "InsertRowAbove",
            C::InsertColumns | C::InsertTableColumnLeft => "InsertColumnLeft",
            C::DeleteTableRows => "DeleteRows",
            C::DeleteTableColumns => "DeleteColumns",
            C::AutoFitRows => "RowHeight",
            C::AutoFitColumns | C::DefaultWidth => "ColumnWidth",
            C::HideRows | C::HideColumns | C::HideSheet => "HideShape",
            C::LockCells | C::EncryptWithPassword => "LockShape",
            C::SelectComments => "Comments",
            C::RenameTable => "DefineName",
            C::MoveOrCopySheet => "Duplicate",
            C::UnhideSheet => "ShowSheet",
            C::RemoveSparklines => "ClearFormatting",
            C::FillDown => "Fill",
            C::ClearAll | C::ClearFormats => "ClearFormatting",
            C::ClearLinks => "RemoveLink",
            C::ClearComments => "DeleteComment",
            C::ClearFilter => "FilterClear",
            C::ReapplyFilter => "FilterReapply",
            C::AdvancedFilter => "FilterAdvanced",
            C::GoToSpecial => "GoTo",
            C::SelectPrecedents => "TracePrecedents",
            C::SelectDependents => "TraceDependents",
            C::SelectInvalidCells | C::CircleInvalidData | C::ErrorChecking | C::TraceError => "ErrorCheck",
            C::ErrorCheckingOptions => "Settings",
            C::RemovePrecedentArrows | C::RemoveDependentArrows => "RemoveArrows",
            C::EvaluateFormula => "Evaluate",
            C::InsertPivotTable => "PivotTable",
            C::InsertPivotChart => "PivotChart",
            C::PivotFieldButtons => "Field",
            C::InsertSlicer | C::PivotConnections => "Filter",
            C::SlicerSettings | C::FormatControl => "Settings",
            C::SlicerConnections => "PivotTable",
            C::SlicerMultiSelect => "SelectObjects",
            C::ClearSlicer => "FilterClear",
            C::PivotFields => "NavigationPane",
            C::PivotButtons | C::ExpandItem | C::ExpandField => "ShowDetail",
            C::CollapseItem | C::CollapseField => "HideDetail",
            C::PivotHeaders | C::PivotColumnHeaders => "Header",
            C::PivotFieldSettings => "Field",
            C::RefreshPivot | C::RefreshAll => "Update",
            C::ChangePivotSource => "PasteSource",
            C::ClearPivot => "ClearFormatting",
            C::ClearPivotFilters => "FilterClear",
            C::SelectPivot => "SelectTable",
            C::MovePivot => "ObjectPosition",
            C::DeletePivot => "DeleteTable",
            C::CalculatedField => "InsertFunction",
            C::PivotOptions => "Settings",
            C::PivotDetails => "Info",
            C::InsertTable => "Table",
            C::InsertChart | C::InsertChartSheet => "Chart",
            C::MoveChart => "MoveOrCopySheet",
            C::InsertTextBox | C::EditDrawingText => "TextBox",
            C::OpenLink => "InsertLink",
            C::CreateNames | C::ApplyNames => "DefineName",
            C::AutoOutline => "GroupCells",
            C::CalculateNow | C::CalculateAll => "Calculate",
            C::GoalSeek | C::DataTable | C::ScenarioManager => "WhatIf",
            C::NewFormatRule | C::ManageFormatRules => "ConditionalFormats",
            C::WorkbookStatistics => "Info",
            C::EditComment => "NewComment",
            C::ShowComment | C::ShowAllComments => "Comments",
            C::PageSetup => "Settings",
            C::Portrait => "Page",
            C::Landscape => "PageOrientation",
            C::SetPrintArea => "PrintArea",
            C::InsertPageBreak => "PageBreak",
            C::PageLayoutView => "NotesPage",
            C::ShowGridlines => "Gridlines",
            C::ShowHeadings => "Headings",
            C::ShowFormulaBar => "FormulaBar",
            C::ExportPdf => "Export",
            C::FreezeTopRow | C::FreezeFirstColumn => "FreezePanes",
            C::AlignDrawingsLeft => "AlignLeft",
            C::AlignDrawingsCenter => "AlignCenter",
            C::AlignDrawingsRight => "AlignRight",
            C::AlignDrawingsTop => "AlignTop",
            C::AlignDrawingsMiddle => "AlignMiddle",
            C::AlignDrawingsBottom => "AlignBottom",
            C::FormatObject => "FormatPane",
            C::AddNodeAfter | C::AddNodeBefore | C::AddNodeAbove | C::AddNodeBelow | C::AddAssistant => "Shapes",
            C::PromoteNode => "DecreaseIndent",
            C::DemoteNode => "IncreaseIndent",
            C::MoveNodeUp => "MoveUp",
            C::MoveNodeDown => "MoveDown",
            C::ReverseDiagram => "RightToLeft",
            C::ResetDiagram => "ResetSlide",
            C::DiagramToShapes => "Shapes",
            C::DiagramTextPane => "OutlineView",
            C::DiagramPicture => "InsertPicture",
            C::GroupDrawings => "Group",
            C::UngroupDrawings => "Ungroup",
            C::DeleteDrawings => "Delete",
            C::ChangeChartType => "ChartType",
            C::SelectChartData => "ChartSelectData",
            C::SwitchRowsAndColumns => "ChartSwitch",
            C::ChartDataLabels => "ChartLabels",
            C::SetAsTotal => "AutoSum",
            _ => self.name(),
        };
        ferroui_controls_office::icon_names().find(|icon| *icon == name)
    }

    /// The keys that run the command on this platform.
    pub fn gestures(self) -> Vec<KeyGesture> {
        let command = platform_keys().command_modifiers;
        // The grid has these keys itself.
        let keys = match self {
            Self::Cut => "Ctrl+X",
            Self::Copy => "Ctrl+C",
            Self::Paste => "Ctrl+V",
            Self::SelectAll => "Ctrl+A",
            _ => self.keys(),
        };
        keys.split('|').filter(|keys| !keys.is_empty()).filter_map(|keys| gesture(keys, command)).collect()
    }

    /// The keys as they are written in a menu and a tool tip.
    pub fn shortcut(self) -> Option<String> {
        let gesture = self.gestures().into_iter().next()?;
        Some(gesture.to_platform_string(None::<Rc<KeyGestureFormatInfo>>))
    }

    /// The command for keys that are pressed.
    pub fn for_keys(e: &KeyEventArgs) -> Option<Self> {
        let command = platform_keys().command_modifiers;
        let runs = |keys: &str| gesture(keys, command).is_some_and(|gesture| gesture.matches(Some(e)));
        Self::ALL.iter().copied().find(|command| {
            let keys = command.keys();
            !keys.is_empty() && keys.split('|').any(runs)
        })
    }

    /// Whether the command can be used while a cell is typed into, without ending it.
    pub(crate) fn is_for_typing(self) -> bool {
        use EditorCommand as C;
        matches!(
            self,
            C::Bold
                | C::Italic
                | C::Underline
                | C::DoubleUnderline
                | C::Strikethrough
                | C::Superscript
                | C::Subscript
                | C::GrowFont
                | C::ShrinkFont
                | C::ZoomIn
                | C::ZoomOut
                | C::ZoomTo100
                | C::ShowFormulaBar
                | C::NextSheet
                | C::PreviousSheet
                | C::Cut
                | C::Copy
                | C::Paste
                | C::Undo
                | C::Redo
                | C::InsertFunction
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_gesture_is_known_and_is_for_one_command() {
        let mut known: Vec<(KeyGesture, EditorCommand)> = Vec::new();
        for command in EditorCommand::ALL {
            assert_eq!(EditorCommand::from_name(command.name()), Some(*command));
            for keys in command.keys().split('|').filter(|keys| !keys.is_empty()) {
                let gesture = gesture(keys, KeyModifiers::CONTROL).unwrap_or_else(|| panic!("{keys} is not a gesture"));
                let other = known.iter().find(|(other, _)| *other == gesture);
                assert!(other.is_none(), "{keys} is for {command:?} and {other:?}");
                known.push((gesture, *command));
            }
        }
        let gesture = gesture("Ctrl+Shift+L", KeyModifiers::META).unwrap();
        assert_eq!(gesture.key_modifiers(), KeyModifiers::META | KeyModifiers::SHIFT);
    }
}

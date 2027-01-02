//! What commands can do now, and which of them are on. It is made once after a change, for all
//! items of a ribbon or a menu.

use super::pivots::ActivePivot;
use super::slicers::SlicerStatus;
use super::{EditorChrome, SpreadsheetEditor};
use crate::charts::{is_chart, is_control, is_diagram, is_picture, is_slicer};
use crate::commands::EditorCommand;
use crate::flyouts::EditorFlyout;
use crate::grid::{CellEditMode, SpreadsheetGrid};
use ferroui_openxml_charts::Part;
use ferroui_openxml_diagram::LayoutKind;
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::drawing::{Anchor, AnchorBehavior};
use ferroui_spreadsheet_core::filter::Table;
use ferroui_spreadsheet_core::page::PageSetup;
use ferroui_spreadsheet_core::pivot::{PivotTable, PivotTarget};
use ferroui_spreadsheet_core::style::{CellStyle, FontPosition, HorizontalAlignment, ReadingOrder, Underline, VerticalAlignment};
use ferroui_spreadsheet_core::workbook::{CalculationMode, CalculationSettings, PRINT_AREA};
use ferroui_spreadsheet_core::worksheet::{SheetKind, SheetProtection, SheetView, ViewMode};
use ferroui_spreadsheet_core::{SheetId, Visibility};
use std::sync::Arc;

/// The state of an editor for its commands.
#[derive(Clone, Debug)]
pub struct EditorStatus {
    /// What undo and redo are about.
    pub undo: Option<String>,
    pub redo: Option<String>,
    pub is_modified: bool,
    pub is_read_only: bool,
    /// The style of the active cell, and its number format in words.
    pub style: Arc<CellStyle>,
    pub number_category: &'static str,
    pub mode: Option<CellEditMode>,
    pub sheet: SheetId,
    pub is_worksheet: bool,
    pub active_cell: CellRef,
    pub selection: Vec<RangeRef>,
    pub view: SheetView,
    pub page: Arc<PageSetup>,
    pub protection: Arc<SheetProtection>,
    pub is_workbook_protected: bool,
    /// The file is encrypted with a password.
    pub has_password: bool,
    /// The worksheets that are shown, and those that can be shown again.
    pub shown_sheets: usize,
    pub hidden_sheets: usize,
    /// How many worksheets are selected, and edited at once.
    pub grouped: usize,
    /// The table of the active cell.
    pub table: Option<Table>,
    /// The pivot table of the active cell, or the one that the selected chart shows.
    pub pivot: Option<ActivePivot>,
    /// Whether the selected chart shows the buttons of its fields; `None` for one of no pivot table.
    pub chart_buttons: Option<bool>,
    pub has_pivots: bool,
    pub shows_pivot_fields: bool,
    /// Whether a click on a result of a pivot table writes `GETPIVOTDATA` into a formula.
    pub writes_pivot_queries: bool,
    pub has_filter: bool,
    /// Whether the filter hides something.
    pub is_filtered: bool,
    pub is_merged: bool,
    pub has_comment: bool,
    /// Whether the note of the active cell stays on the worksheet, and whether all notes do.
    pub shows_comment: bool,
    pub shows_comments: bool,
    pub comments: usize,
    pub has_link: bool,
    pub has_sparkline: bool,
    pub has_outline: bool,
    pub has_print_area: bool,
    /// Arrows between formulas and the cells that they read are shown.
    pub has_traces: bool,
    /// The macros of workbooks can run here.
    pub has_macros: bool,
    /// The editor for Visual Basic can be opened.
    pub has_visual_basic: bool,
    /// The macros of the workbook wait for the user to enable them.
    pub has_blocked_macros: bool,
    /// What the user does is recorded as a macro.
    pub is_recording: bool,
    /// Macros are recorded with cells by their distance from the active one.
    pub has_relative_references: bool,
    /// Circles around invalid values are shown.
    pub has_circles: bool,
    /// The active cell has a formula, and its result is an error.
    pub has_formula: bool,
    pub has_error: bool,
    pub has_copied: bool,
    pub has_format: bool,
    pub calculation: CalculationSettings,
    pub drawings: Vec<u32>,
    /// The selected drawing is one chart.
    pub has_chart: bool,
    /// The selected part of the chart.
    pub chart_part: Option<Part>,
    /// The selected part is a point of a waterfall chart, and whether that is a sum.
    pub chart_total: Option<bool>,
    /// The selected drawing is one SmartArt graphic.
    pub diagram: Option<DiagramStatus>,
    /// The selected drawing is one slicer.
    pub slicer: Option<SlicerStatus>,
    /// Slicers are among the selected drawings, which cannot be turned and not be grouped.
    pub has_slicer: bool,
    /// Form controls are among the selected drawings.
    pub has_control: bool,
    /// What is selected among the drawings has a text that can be formatted, which then has the style
    /// that is here in place of that of the active cell.
    pub has_drawing_text: bool,
    pub shows_format_pane: bool,
    pub shows_selection_pane: bool,
    pub shows_diagram_pane: bool,
    /// Pictures are among the selected drawings.
    pub has_picture: bool,
    /// Shapes, text boxes, lines or groups are among the selected drawings.
    pub has_shape: bool,
    pub anchor: Option<AnchorBehavior>,
    pub picks_drawings: bool,
    pub chrome: EditorChrome,
}

/// What the commands for SmartArt say of the selected graphic.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DiagramStatus {
    /// One of its nodes is selected.
    pub has_node: bool,
    pub is_reversed: bool,
    pub can_be_reversed: bool,
    pub is_organization_chart: bool,
    /// The layout has a place for a picture of the selected node.
    pub can_have_picture: bool,
}

impl DiagramStatus {
    fn of(grid: &SpreadsheetGrid) -> Option<Self> {
        let (diagram, node) = (grid.selected_diagram()?, grid.diagram_node());
        Some(Self {
            has_node: node.is_some(),
            is_reversed: diagram.is_reversed(),
            can_be_reversed: diagram.can_be_reversed(),
            is_organization_chart: LayoutKind::from_id(diagram.layout.id()) == Some(LayoutKind::OrganizationChart),
            can_have_picture: node.is_some_and(|node| diagram.can_have_picture(&node)),
        })
    }
}

/// Something that is selected and has commands of its own, for which a ribbon has tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EditorContext {
    Table,
    PivotTable,
    PivotChart,
    Chart,
    Diagram,
    Shape,
    Picture,
    Sparkline,
    Slicer,
}

/// The name of the kind of a number format, as the list of a ribbon has it.
pub(crate) fn number_category(code: &str) -> &'static str {
    use super::run::formats as f;
    let is_date = || ferroui_spreadsheet_core::number_format::NumberFormat::parse(code).is_date();
    match code {
        "General" => "General",
        "@" => "Text",
        f::SHORT_DATE => "Short Date",
        f::LONG_DATE => "Long Date",
        f::TIME => "Time",
        _ if code.contains('%') => "Percentage",
        _ if code.contains("?/") => "Fraction",
        _ if code.contains("E+") || code.contains("E-") => "Scientific",
        _ if code.starts_with("_(") || code.contains("* #") => "Accounting",
        _ if code.contains('$') || code.contains('€') || code.contains('£') || code.contains('¥') => "Currency",
        "0" | "0.00" | "#,##0" | "#,##0.00" => "Number",
        _ if is_date() => "Date",
        _ if code.starts_with(['0', '#']) => "Number",
        _ => "Custom",
    }
}

impl EditorStatus {
    pub(super) fn new(owner: &SpreadsheetEditor) -> Option<Self> {
        let session = owner.session()?;
        let grid = owner.grid();
        let drawings = grid.selected_drawings();
        let objects = (!drawings.is_empty()).then(|| owner.objects()).flatten();
        let (has_copied, has_format) = (session.copied_cells().is_some(), session.copied_format().is_some());
        let has_password = session.has_password();
        session.read(|document| {
            let workbook = document.workbook();
            let sheet = workbook.active()?;
            let cell = sheet.view.active_cell;
            let own = Arc::clone(workbook.styles.get(sheet.style(cell)));
            let drawn = objects.as_ref().and_then(|objects| objects.cell_style(CellStyle::clone(&own)));
            let has_drawing_text = drawn.is_some();
            let style = drawn.map_or(own, Arc::new);
            let table = sheet.table_at(cell).cloned();
            let filter = table.as_ref().and_then(|table| table.filter.as_ref()).or(sheet.auto_filter.as_deref());
            let chosen: Vec<_> = sheet.drawings.iter().filter(|drawing| drawings.contains(&drawing.id)).collect();
            let count = |is_shown: bool| {
                let wanted = if is_shown { Visibility::Visible } else { Visibility::Hidden };
                workbook.sheets().filter(|sheet| sheet.visibility == wanted).count()
            };
            let has_outline = |axis: &ferroui_spreadsheet_core::worksheet::Axis| axis.outline_depth() > 0;
            Some(Self {
                undo: document.undo_names().next().map(str::to_owned),
                redo: document.redo_names().next().map(str::to_owned),
                is_modified: document.is_modified(),
                is_read_only: owner.is_read_only(),
                number_category: number_category(&style.number_format),
                style,
                mode: grid.edit_mode(),
                sheet: sheet.id,
                is_worksheet: sheet.kind == SheetKind::Worksheet,
                active_cell: cell,
                selection: sheet.view.selection.clone(),
                view: sheet.view.clone(),
                page: Arc::clone(&sheet.page),
                protection: Arc::clone(&sheet.protection),
                is_workbook_protected: workbook.protection.structure,
                has_password,
                shown_sheets: count(true),
                hidden_sheets: count(false),
                grouped: workbook.grouped_sheets().len(),
                has_filter: filter.is_some(),
                is_filtered: sheet.filtered_list.is_some()
                    || filter.is_some_and(|filter| {
                        filter.sort.is_some() || filter.columns.iter().any(|column| column.criteria.is_some())
                    }),
                table,
                pivot: ActivePivot::current(workbook, &drawings),
                chart_buttons: owner.shows_chart_buttons(),
                has_pivots: workbook.sheets().any(|sheet| !sheet.pivots.is_empty()),
                shows_pivot_fields: owner.shows_pivot_fields(),
                writes_pivot_queries: owner.grid().writes_pivot_queries(),
                is_merged: sheet.merge_at(cell).is_some(),
                has_comment: sheet.comments.contains_key(&cell),
                shows_comment: sheet.comments.get(&cell).is_some_and(|comment| comment.is_visible),
                shows_comments: !sheet.comments.is_empty() && sheet.comments.values().all(|comment| comment.is_visible),
                comments: sheet.comments.len(),
                has_link: sheet.hyperlink_at(cell).is_some(),
                has_sparkline: sheet
                    .sparklines
                    .iter()
                    .any(|sparkline| sheet.view.selection.iter().any(|range| range.contains(sparkline.cell))),
                has_outline: has_outline(&sheet.rows) || has_outline(&sheet.columns),
                has_traces: !grid.traces().is_empty(),
                #[cfg(feature = "macros")]
                has_macros: owner.macros().is_some_and(|macros| !macros.runner().is_running()),
                #[cfg(not(feature = "macros"))]
                has_macros: false,
                #[cfg(feature = "visual-basic-editor")]
                has_visual_basic: owner.macros().is_some(),
                #[cfg(not(feature = "visual-basic-editor"))]
                has_visual_basic: false,
                #[cfg(feature = "macros")]
                has_blocked_macros: owner.macros().is_some_and(|macros| macros.is_blocked()),
                #[cfg(not(feature = "macros"))]
                has_blocked_macros: false,
                #[cfg(feature = "macros")]
                is_recording: owner.macros().is_some_and(|macros| macros.is_recording()),
                #[cfg(not(feature = "macros"))]
                is_recording: false,
                #[cfg(feature = "macros")]
                has_relative_references: owner.macros().is_some_and(|macros| macros.uses_relative_references()),
                #[cfg(not(feature = "macros"))]
                has_relative_references: false,
                has_circles: !grid.circled_cells().is_empty(),
                has_formula: sheet.cells.formula(cell).is_some(),
                has_error: matches!(sheet.cells.value(cell), ferroui_spreadsheet_core::CellValue::Error(_)),
                has_print_area: workbook.name_at(PRINT_AREA, Some(sheet.id)).is_some(),
                has_copied,
                has_format,
                calculation: workbook.calculation,
                has_chart: matches!(chosen[..], [drawing] if is_chart(drawing)),
                chart_part: grid.chart_part(),
                chart_total: grid.chart_total().map(|(.., is_total)| is_total),
                diagram: DiagramStatus::of(grid),
                slicer: SlicerStatus::of(grid, workbook),
                has_slicer: chosen.iter().any(|drawing| is_slicer(drawing)),
                has_control: chosen.iter().any(|drawing| is_control(drawing)),
                has_drawing_text,
                shows_format_pane: owner.shows_format_pane(),
                shows_selection_pane: owner.shows_selection_pane(),
                shows_diagram_pane: owner.shows_diagram_pane(),
                has_picture: chosen.iter().any(|drawing| is_picture(drawing)),
                has_shape: chosen.iter().any(|drawing| {
                    crate::charts::object_of(drawing).is_some()
                        && !is_picture(drawing)
                        && !is_chart(drawing)
                        && !is_diagram(drawing)
                }),
                anchor: chosen.first().map(|drawing| match drawing.anchor {
                    Anchor::TwoCells { behavior, .. } => behavior,
                    Anchor::OneCell { .. } => AnchorBehavior::Move,
                    Anchor::Absolute { .. } => AnchorBehavior::Fixed,
                }),
                drawings,
                picks_drawings: grid.picks_drawings(),
                chrome: owner.chrome(),
            })
        })
    }

    /// Whether the command turns something on and off.
    pub fn is_toggle(command: EditorCommand) -> bool {
        use EditorCommand as C;
        matches!(
            command,
            C::FormatPainter
                | C::UseRelativeReferences
                | C::SetAsTotal
                | C::Bold
                | C::Italic
                | C::Underline
                | C::DoubleUnderline
                | C::Strikethrough
                | C::Superscript
                | C::Subscript
                | C::AlignTop
                | C::AlignMiddle
                | C::AlignBottom
                | C::AlignLeft
                | C::AlignCenter
                | C::AlignRight
                | C::WrapText
                | C::MergeAndCenter
                | C::VerticalText
                | C::LeftToRightText
                | C::RightToLeftText
                | C::LockCells
                | C::ProtectSheet
                | C::ProtectWorkbook
                | C::EncryptWithPassword
                | C::Filter
                | C::SelectObjects
                | C::ShowFormulas
                | C::CalculateAutomatically
                | C::CalculateManually
                | C::IterativeCalculation
                | C::Portrait
                | C::Landscape
                | C::PrintGridlines
                | C::PrintHeadings
                | C::NormalView
                | C::PageBreakView
                | C::PageLayoutView
                | C::ShowGridlines
                | C::ShowHeadings
                | C::ShowFormulaBar
                | C::ShowZeros
                | C::RightToLeftSheet
                | C::FreezePanes
                | C::SplitWindow
                | C::TableHeaderRow
                | C::TableTotalRow
                | C::TableBandedRows
                | C::TableFirstColumn
                | C::TableLastColumn
                | C::TableBandedColumns
                | C::TableFilterButton
                | C::PivotFields
                | C::PivotButtons
                | C::PivotFieldButtons
                | C::PivotQueries
                | C::PivotHeaders
                | C::PivotRowHeaders
                | C::PivotColumnHeaders
                | C::PivotBandedRows
                | C::PivotBandedColumns
                | C::MoveAndSizeWithCells
                | C::MoveWithCells
                | C::KeepPlace
                | C::FormatObject
                | C::SelectionPane
                | C::DiagramTextPane
                | C::ReverseDiagram
                | C::SlicerMultiSelect
        )
    }

    /// Whether what the command turns on is on.
    pub fn is_checked(&self, command: EditorCommand) -> bool {
        use EditorCommand as C;
        let (font, alignment) = (&self.style.font, &self.style.alignment);
        let table = |has: fn(&Table) -> bool| self.table.as_ref().is_some_and(has);
        let pivot = |has: fn(&PivotTable) -> bool| self.pivot.as_ref().is_some_and(|pivot| has(pivot.table()));
        match command {
            C::FormatPainter => self.has_format,
            C::UseRelativeReferences => self.has_relative_references,
            C::SetAsTotal => self.chart_total == Some(true),
            C::Bold => font.bold,
            C::Italic => font.italic,
            C::Underline => font.underline != Underline::None,
            C::DoubleUnderline => matches!(font.underline, Underline::Double | Underline::DoubleAccounting),
            C::Strikethrough => font.strikethrough,
            C::Superscript => font.position == FontPosition::Superscript,
            C::Subscript => font.position == FontPosition::Subscript,
            C::AlignTop => alignment.vertical == VerticalAlignment::Top,
            C::AlignMiddle => alignment.vertical == VerticalAlignment::Center,
            C::AlignBottom => alignment.vertical == VerticalAlignment::Bottom,
            C::AlignLeft => alignment.horizontal == HorizontalAlignment::Left,
            C::AlignCenter => alignment.horizontal == HorizontalAlignment::Center,
            C::AlignRight => alignment.horizontal == HorizontalAlignment::Right,
            C::WrapText => alignment.wrap,
            C::MergeAndCenter => self.is_merged,
            C::VerticalText => alignment.is_stacked,
            C::LeftToRightText => alignment.reading_order == ReadingOrder::LeftToRight,
            C::RightToLeftText => alignment.reading_order == ReadingOrder::RightToLeft,
            C::LockCells => self.style.protection.locked,
            C::ProtectSheet => self.protection.is_enabled,
            C::ProtectWorkbook => self.is_workbook_protected,
            C::EncryptWithPassword => self.has_password,
            C::Filter => self.has_filter,
            C::SelectObjects => self.picks_drawings,
            C::ShowFormulas => self.view.show_formulas,
            C::CalculateAutomatically => self.calculation.mode == CalculationMode::Automatic,
            C::CalculateManually => self.calculation.mode == CalculationMode::Manual,
            C::IterativeCalculation => self.calculation.is_iterative,
            C::Portrait => !self.page.is_landscape,
            C::Landscape => self.page.is_landscape,
            C::PrintGridlines => self.page.print_grid_lines,
            C::PrintHeadings => self.page.print_headings,
            C::NormalView => self.view.mode == ViewMode::Normal,
            C::PageBreakView => self.view.mode == ViewMode::PageBreakPreview,
            C::PageLayoutView => self.view.mode == ViewMode::PageLayout,
            C::ShowGridlines => self.view.show_grid_lines,
            C::ShowHeadings => self.view.show_headings,
            C::ShowComment => self.shows_comment,
            C::ShowAllComments => self.shows_comments,
            C::ShowFormulaBar => self.chrome.formula_bar,
            C::ShowZeros => self.view.show_zeros,
            C::RightToLeftSheet => self.view.right_to_left,
            C::FreezePanes => self.view.frozen != (0, 0),
            C::SplitWindow => self.view.split.is_some(),
            C::TableHeaderRow => table(|table| table.has_header),
            C::TableTotalRow => table(|table| table.has_totals),
            C::TableBandedRows => table(|table| table.style.row_stripes),
            C::TableFirstColumn => table(|table| table.style.first_column),
            C::TableLastColumn => table(|table| table.style.last_column),
            C::TableBandedColumns => table(|table| table.style.column_stripes),
            C::TableFilterButton => table(|table| table.filter.is_some()),
            C::PivotFields => self.shows_pivot_fields,
            C::FormatObject => self.shows_format_pane,
            C::SelectionPane => self.shows_selection_pane,
            C::DiagramTextPane => self.shows_diagram_pane,
            C::ReverseDiagram => self.diagram.is_some_and(|diagram| diagram.is_reversed),
            C::SlicerMultiSelect => self.slicer.as_ref().is_some_and(|slicer| slicer.adds),
            C::PivotQueries => self.writes_pivot_queries,
            C::PivotButtons => pivot(|table| table.options.has_expand_buttons),
            C::PivotFieldButtons => self.chart_buttons == Some(true),
            C::PivotHeaders => pivot(|table| table.options.has_headers),
            C::PivotRowHeaders => pivot(|table| table.style.row_headers),
            C::PivotColumnHeaders => pivot(|table| table.style.column_headers),
            C::PivotBandedRows => pivot(|table| table.style.row_stripes),
            C::PivotBandedColumns => pivot(|table| table.style.column_stripes),
            C::MoveAndSizeWithCells => self.anchor == Some(AnchorBehavior::MoveAndSize),
            C::MoveWithCells => self.anchor == Some(AnchorBehavior::Move),
            C::KeepPlace => self.anchor == Some(AnchorBehavior::Fixed),
            _ => false,
        }
    }

    /// Whether the command only looks at the workbook.
    fn is_looking(command: EditorCommand) -> bool {
        use EditorCommand as C;
        matches!(
            command,
            C::NewWorkbook
                | C::CloseWorkbook
                | C::Open
                | C::Save
                | C::SaveAs
                | C::Print
                | C::ExportPdf
                | C::Copy
                | C::CopyAsPicture
                | C::SaveAsPicture
                | C::VisualBasic
                | C::ViewCode
                | C::ShowMacros
                | C::RecordMacro
                | C::StopRecording
                | C::UseRelativeReferences
                | C::MacroSecurity
                | C::EnableMacros
                | C::NextSheet
                | C::SelectAllSheets
                | C::UngroupSheets
                | C::SelectNextSheet
                | C::SelectPreviousSheet
                | C::PreviousSheet
                | C::Find
                | C::FindNext
                | C::GoTo
                | C::GoToSpecial
                | C::SelectFormulas
                | C::SelectConstants
                | C::SelectComments
                | C::SelectConditionalFormats
                | C::SelectValidations
                | C::SelectVisibleCells
                | C::SelectCurrentRegion
                | C::SelectPrecedents
                | C::TracePrecedents
                | C::TraceDependents
                | C::TraceError
                | C::RemoveArrows
                | C::RemovePrecedentArrows
                | C::RemoveDependentArrows
                | C::EvaluateFormula
                | C::WorkbookStatistics
                | C::SelectDependents
                | C::SelectObjects
                | C::SelectionPane
                | C::SelectAll
                | C::SelectInvalidCells
                | C::CircleInvalidData
                | C::ClearValidationCircles
                | C::OpenLink
                | C::ShowFormulas
                | C::PreviousComment
                | C::NextComment
                | C::NormalView
                | C::PageBreakView
                | C::PageLayoutView
                | C::ShowGridlines
                | C::ShowHeadings
                | C::ShowFormulaBar
                | C::ShowZeros
                | C::FreezePanes
                | C::FreezeTopRow
                | C::FreezeFirstColumn
                | C::SplitWindow
                | C::ZoomIn
                | C::ZoomOut
                | C::ZoomTo100
                | C::ZoomToSelection
        )
    }

    /// Whether the command changes what one worksheet has, such as its tables and drawings. It is not
    /// there while several are selected.
    fn is_for_one_sheet(command: EditorCommand) -> bool {
        use EditorCommand as C;
        matches!(
            command,
            C::InsertCopiedCells
                | C::ProtectSheet
                | C::ProtectWorkbook
                | C::FlashFill
                | C::SortAscending
                | C::SortDescending
                | C::CustomSort
                | C::Filter
                | C::ClearFilter
                | C::ReapplyFilter
                | C::AdvancedFilter
                | C::InsertPivotTable
                | C::InsertPivotChart
                | C::InsertSlicer
                | C::InsertTable
                | C::InsertPicture
                | C::InsertChart
                | C::InsertChartSheet
                | C::InsertTextBox
                | C::InsertLink
                | C::RemoveLink
                | C::InsertSparklines
                | C::RemoveSparklines
                | C::CreateNames
                | C::ApplyNames
                | C::AutoOutline
                | C::ErrorChecking
                | C::Spelling
                | C::TextToColumns
                | C::RemoveDuplicates
                | C::DataValidation
                | C::Consolidate
                | C::ScenarioManager
                | C::GoalSeek
                | C::DataTable
                | C::Subtotal
                | C::NewFormatRule
                | C::ManageFormatRules
                | C::ClearFormatRules
                | C::ClearSheetFormatRules
                | C::EditComment
                | C::DeleteComment
                | C::ShowComment
                | C::ShowAllComments
                | C::ResizeTable
                | C::RenameTable
                | C::ConvertToRange
                | C::InsertTableRowAbove
                | C::InsertTableColumnLeft
                | C::DeleteTableRows
                | C::DeleteTableColumns
                | C::GroupDrawings
                | C::UngroupDrawings
                | C::MoveChart
        )
    }

    /// Whether the command does something on a chart sheet, which has no cells and only one drawing.
    fn is_for_chart_sheet(&self, command: EditorCommand) -> bool {
        use EditorCommand as C;
        let is_for_text = matches!(
            command,
            C::Bold | C::Italic | C::Underline | C::DoubleUnderline | C::Strikethrough | C::GrowFont | C::ShrinkFont
        );
        matches!(
            command,
            C::NewWorkbook
                | C::CloseWorkbook
                | C::Open
                | C::Save
                | C::SaveAs
                | C::Print
                | C::ExportPdf
                | C::Undo
                | C::Redo
                | C::Copy
                | C::CopyAsPicture
                | C::SaveAsPicture
                | C::VisualBasic
                | C::ViewCode
                | C::ShowMacros
                | C::RecordMacro
                | C::StopRecording
                | C::UseRelativeReferences
                | C::MacroSecurity
                | C::EnableMacros
                | C::InsertSheet
                | C::DeleteSheet
                | C::RenameSheet
                | C::MoveOrCopySheet
                | C::HideSheet
                | C::UnhideSheet
                | C::SelectAllSheets
                | C::UngroupSheets
                | C::SelectNextSheet
                | C::SelectPreviousSheet
                | C::NextSheet
                | C::PreviousSheet
                | C::ProtectSheet
                | C::ProtectWorkbook
                | C::EncryptWithPassword
                | C::RefreshAll
                | C::CalculateNow
                | C::CalculateAll
                | C::CalculateAutomatically
                | C::CalculateManually
                | C::IterativeCalculation
                | C::WorkbookStatistics
                | C::NameManager
                | C::PageSetup
                | C::HeaderFooter
                | C::Portrait
                | C::Landscape
                | C::ShowFormulaBar
                | C::ZoomIn
                | C::ZoomOut
                | C::ZoomTo100
                | C::ZoomToSelection
                | C::EditDrawingText
                | C::FormatObject
                | C::ChangeChartType
                | C::SelectChartData
                | C::SwitchRowsAndColumns
                | C::ChartTitle
                | C::ChartLegend
                | C::ChartDataLabels
                | C::ChartGridlines
                | C::ChartAxisTitles
                | C::SetAsTotal
                | C::MoveChart
                | C::PivotFieldButtons
                | C::PivotFields
                | C::PivotOptions
                | C::PivotConnections
                | C::RefreshPivot
                | C::ChangePivotSource
                | C::ClearPivot
                | C::ClearPivotFilters
                | C::CalculatedField
        ) || is_for_text && self.has_drawing_text
    }

    /// Whether the command has something to do.
    pub fn is_enabled(&self, command: EditorCommand) -> bool {
        use EditorCommand as C;
        if (self.is_read_only && !Self::is_looking(command))
            || (self.mode.is_some() && !command.is_for_typing() && !Self::is_global(command))
        {
            return false;
        }
        if !self.is_worksheet && !self.is_for_chart_sheet(command) {
            return false;
        }
        if self.grouped > 1 && Self::is_for_one_sheet(command) {
            return false;
        }
        let is_protected = self.protection.is_enabled;
        if let Some(is_enabled) = self.is_enabled_for_pivot(command) {
            return is_enabled;
        }
        match command {
            C::Undo => self.undo.is_some() || self.mode.is_some(),
            C::Redo => self.redo.is_some() || self.mode.is_some(),
            C::PasteFormulas
            | C::PasteFormulasAndNumberFormats
            | C::PasteValuesAndNumberFormats
            | C::PasteValuesAndFormats
            | C::PasteFormats
            | C::PasteNoBorders
            | C::PasteColumnWidths
            | C::PasteTransposed
            | C::PasteLinks
            | C::InsertCopiedCells => self.has_copied,
            C::RemoveArrows | C::RemovePrecedentArrows | C::RemoveDependentArrows => self.has_traces,
            C::ClearValidationCircles => self.has_circles,
            C::VisualBasic | C::ViewCode => self.has_visual_basic,
            C::ShowMacros | C::MacroSecurity => self.has_macros,
            C::AssignMacro => self.has_macros && self.drawings.len() == 1 && self.slicer.is_none(),
            C::EnableMacros => self.has_blocked_macros,
            C::RecordMacro => self.has_macros && !self.is_recording,
            C::StopRecording => self.has_macros && self.is_recording,
            C::UseRelativeReferences => self.has_macros,
            C::SaveAsPicture => self.drawings.len() == 1,
            C::TracePrecedents | C::EvaluateFormula => self.has_formula,
            C::TraceError => self.has_error,
            C::SplitWindow => self.view.mode != ViewMode::PageLayout,
            C::UnmergeCells => self.is_merged,
            C::DeleteSheet | C::HideSheet => self.shown_sheets > self.grouped && !self.is_workbook_protected,
            C::UnhideSheet => self.hidden_sheets > 0 && !self.is_workbook_protected,
            C::InsertSheet | C::RenameSheet | C::MoveOrCopySheet => !self.is_workbook_protected,
            C::NextSheet | C::PreviousSheet | C::SelectNextSheet | C::SelectPreviousSheet => self.shown_sheets > 1,
            C::SelectAllSheets => self.shown_sheets > self.grouped,
            C::UngroupSheets | C::FillAcrossSheets => self.grouped > 1,
            C::ClearFilter => self.is_filtered,
            C::ReapplyFilter => self.has_filter,
            C::OpenLink | C::RemoveLink => self.has_link,
            C::DeleteComment | C::ShowComment => self.has_comment,
            C::PreviousComment | C::NextComment | C::ShowAllComments => self.comments > 0,
            C::RemoveSparklines => self.has_sparkline,
            C::ClearOutline | C::ShowDetail | C::HideDetail => self.has_outline && !is_protected,
            C::ClearPrintArea => self.has_print_area,
            C::TableHeaderRow
            | C::TableTotalRow
            | C::TableBandedRows
            | C::TableFirstColumn
            | C::TableLastColumn
            | C::TableBandedColumns
            | C::TableFilterButton
            | C::ResizeTable
            | C::RenameTable
            | C::ConvertToRange
            | C::InsertTableRowAbove
            | C::InsertTableColumnLeft
            | C::DeleteTableRows
            | C::DeleteTableColumns => self.table.is_some() && !is_protected,
            C::InsertSlicer => self.table.is_some(),
            C::SlicerSettings | C::SlicerMultiSelect => self.slicer.is_some(),
            C::SlicerConnections => self.slicer.as_ref().is_some_and(|slicer| slicer.is_of_pivot),
            C::ClearSlicer => self.slicer.as_ref().is_some_and(|slicer| slicer.is_filtered),
            C::PivotConnections => self.pivot.is_some(),
            C::RotateRight | C::RotateLeft | C::FlipHorizontal | C::FlipVertical | C::GroupDrawings
                if self.has_slicer || self.has_control =>
            {
                false
            }
            C::FormatControl => self.has_control,
            C::BringToFront
            | C::BringForward
            | C::SendToBack
            | C::SendBackward
            | C::RotateRight
            | C::RotateLeft
            | C::FlipHorizontal
            | C::FlipVertical
            | C::UngroupDrawings
            | C::DeleteDrawings
            | C::MoveAndSizeWithCells
            | C::MoveWithCells
            | C::KeepPlace => !self.drawings.is_empty(),
            C::EditDrawingText if self.has_chart => {
                matches!(self.chart_part, Some(Part::Title | Part::AxisTitle(_) | Part::AxisUnit(_)))
            }
            C::EditDrawingText if self.diagram.is_some() => true,
            C::EditDrawingText => self.has_drawing_text && self.drawings.len() == 1,
            C::AddNodeAfter | C::AddNodeBelow => self.diagram.is_some(),
            C::AddNodeBefore | C::AddNodeAbove | C::PromoteNode | C::DemoteNode | C::MoveNodeUp | C::MoveNodeDown => {
                self.diagram.is_some_and(|diagram| diagram.has_node)
            }
            C::AddAssistant => self.diagram.is_some_and(|diagram| diagram.has_node && diagram.is_organization_chart),
            C::ReverseDiagram => self.diagram.is_some_and(|diagram| diagram.can_be_reversed),
            C::ResetDiagram | C::DiagramToShapes => self.diagram.is_some(),
            C::DiagramTextPane => self.diagram.is_some() || self.shows_diagram_pane,
            C::DiagramPicture => self.diagram.is_some_and(|diagram| diagram.can_have_picture),
            C::FormatObject => !self.drawings.is_empty() || self.shows_format_pane,
            C::AlignDrawingsLeft
            | C::AlignDrawingsCenter
            | C::AlignDrawingsRight
            | C::AlignDrawingsTop
            | C::AlignDrawingsMiddle
            | C::AlignDrawingsBottom
            | C::GroupDrawings => self.drawings.len() > 1,
            C::DistributeHorizontally | C::DistributeVertically => self.drawings.len() > 2,
            C::SetAsTotal => self.chart_total.is_some(),
            // The pivot table says what the chart shows.
            C::SelectChartData => self.has_chart && self.chart_buttons.is_none(),
            C::ChangeChartType
            | C::MoveChart
            | C::SwitchRowsAndColumns
            | C::ChartTitle
            | C::ChartLegend
            | C::ChartDataLabels
            | C::ChartGridlines
            | C::ChartAxisTitles => self.has_chart,
            C::Subtotal | C::InsertTable => self.table.is_none() && !is_protected,
            _ => true,
        }
    }

    /// Whether a command for pivot tables has something to do; `None` for another command.
    fn is_enabled_for_pivot(&self, command: EditorCommand) -> Option<bool> {
        use EditorCommand as C;
        let is_allowed = !self.protection.is_enabled || self.protection.pivot_tables;
        let is_of_chart = self.pivot.as_ref().is_some_and(|pivot| pivot.is_of_chart);
        let (target, has_inner) = match &self.pivot {
            Some(pivot) => (pivot.target, pivot.has_inner_field()),
            None => (None, false),
        };
        Some(match command {
            C::InsertPivotTable | C::InsertPivotChart => self.is_worksheet && is_allowed,
            C::PivotFieldButtons => self.chart_buttons.is_some(),
            C::SwitchRowsAndColumns if is_of_chart => is_allowed,
            // They are for the cells of the table.
            C::SelectPivot | C::MovePivot | C::DeletePivot | C::PivotQueries | C::PivotButtons | C::PivotHeaders
                if is_of_chart =>
            {
                false
            }
            C::RefreshAll => self.has_pivots,
            C::ExpandItem | C::CollapseItem | C::ExpandField | C::CollapseField => has_inner && is_allowed,
            C::ShowDetail | C::HideDetail if self.pivot.is_some() => has_inner && is_allowed,
            C::PivotFieldSettings => target.is_some() && is_allowed,
            C::SortAscending | C::SortDescending | C::CustomSort if self.pivot.is_some() => target.is_some() && is_allowed,
            C::GroupCells | C::UngroupCells if self.pivot.is_some() => {
                matches!(target, Some(PivotTarget::Field { .. })) && is_allowed
            }
            C::PivotDetails => matches!(target, Some(PivotTarget::Value(_))) && !self.is_workbook_protected,
            C::ClearFilter | C::ClearPivotFilters if self.pivot.is_some() => {
                let table = self.pivot.as_ref().map(ActivePivot::table);
                table.is_some_and(PivotTable::is_filtered) && is_allowed
            }
            C::InsertTable if self.pivot.is_some() => false,
            C::InsertSlicer if self.pivot.is_some() => is_allowed,
            C::SelectPivot | C::PivotFields | C::PivotQueries => self.pivot.is_some(),
            C::PivotButtons
            | C::PivotHeaders
            | C::RefreshPivot
            | C::ChangePivotSource
            | C::ClearPivot
            | C::ClearPivotFilters
            | C::MovePivot
            | C::DeletePivot
            | C::CalculatedField
            | C::PivotOptions
            | C::NoSubtotals
            | C::SubtotalsAtBottom
            | C::SubtotalsAtTop
            | C::NoGrandTotals
            | C::GrandTotals
            | C::GrandTotalsOfRows
            | C::GrandTotalsOfColumns
            | C::CompactForm
            | C::OutlineForm
            | C::TabularForm
            | C::RepeatItemLabels
            | C::DoNotRepeatItemLabels
            | C::InsertBlankRows
            | C::RemoveBlankRows
            | C::PivotRowHeaders
            | C::PivotColumnHeaders
            | C::PivotBandedRows
            | C::PivotBandedColumns => self.pivot.is_some() && is_allowed,
            _ => return None,
        })
    }

    /// What is selected that has commands of its own.
    pub fn contexts(&self) -> Vec<EditorContext> {
        use EditorContext as X;
        let drawings = [
            (X::PivotChart, self.pivot.as_ref().is_some_and(|pivot| pivot.is_of_chart)),
            (X::Chart, self.has_chart),
            (X::Diagram, self.diagram.is_some()),
            (X::Shape, self.has_shape),
            (X::Picture, self.has_picture),
            (X::Slicer, self.has_slicer),
        ];
        // The cells behind a selected drawing are not what the next command is for.
        let has_cells = self.drawings.is_empty();
        let cells = [
            (X::Table, self.table.is_some() && has_cells),
            (X::PivotTable, self.pivot.is_some() && has_cells),
            (X::Sparkline, self.has_sparkline && has_cells),
        ];
        drawings.into_iter().chain(cells).filter(|(_, is_there)| *is_there).map(|(context, _)| context).collect()
    }

    /// Whether the flyout has something that can be used.
    pub fn is_flyout_enabled(&self, flyout: EditorFlyout) -> bool {
        use EditorFlyout as F;
        if self.is_read_only
            && !matches!(flyout, F::CopyOptions | F::FindAndSelect | F::FreezePanes | F::SwitchWindows | F::Macros)
        {
            return false;
        }
        let is_for_typing = matches!(
            flyout,
            F::FontColor
                | F::Underline
                | F::AutoSum
                | F::RecentFunctions
                | F::FinancialFunctions
                | F::LogicalFunctions
                | F::TextFunctions
                | F::DateFunctions
                | F::LookupFunctions
                | F::MathFunctions
                | F::MoreFunctions
                | F::UseInFormula
        );
        if self.mode.is_some() && !is_for_typing {
            return false;
        }
        let is_for_one_sheet = matches!(
            flyout,
            F::ConditionalFormats
                | F::HighlightRules
                | F::TopBottomRules
                | F::IconSets
                | F::TableStyles
                | F::SortAndFilter
                | F::Shapes
                | F::FormControls
                | F::Links
                | F::InsertChart
                | F::InsertColumnChart
                | F::InsertLineChart
                | F::InsertPieChart
                | F::InsertScatterChart
                | F::InsertHierarchyChart
                | F::InsertStatisticalChart
                | F::InsertOtherChart
                | F::InsertDiagram
                | F::DataValidation
                | F::WhatIf
                | F::SlicerStyles
        );
        if self.grouped > 1 && is_for_one_sheet {
            return false;
        }
        match flyout {
            F::FontColor | F::Underline if !self.is_worksheet => self.has_drawing_text,
            F::ChartKinds | F::ChartElements | F::ChartLayouts | F::ChartColors | F::ChartStyles | F::ChartParts => {
                self.has_chart
            }
            F::DiagramLayouts | F::DiagramStyles | F::DiagramColors | F::AddNode => self.diagram.is_some(),
            F::DiagramBranch => self.diagram.is_some_and(|diagram| diagram.has_node && diagram.is_organization_chart),
            F::ShapeStyles | F::ChangeShape => self.has_shape,
            F::ShapeFill => self.has_shape || self.has_chart || self.diagram.is_some(),
            F::ShapeOutline | F::ShapeEffects => self.has_shape || self.has_picture || self.has_chart || self.diagram.is_some(),
            F::PictureStyles | F::PictureCorrections | F::PictureColor | F::PictureTransparency => self.has_picture,
            F::BringForward | F::SendBackward | F::GroupDrawings | F::DrawingPlacement => {
                !self.drawings.is_empty() && self.is_worksheet
            }
            F::RotateDrawings => self.has_shape || self.has_picture,
            F::AlignDrawings => self.drawings.len() > 1,
            F::SlicerStyles => self.has_slicer,
            F::SparklineStyles | F::SparklineColor | F::SparklineMarkers | F::SparklineAxis => self.has_sparkline,
            F::PivotStyles | F::PivotSubtotals | F::PivotGrandTotals | F::PivotLayouts | F::PivotBlankRows => {
                self.pivot.is_some()
            }
            F::PivotSummaries | F::PivotShowAs => self.pivot.as_ref().is_some_and(|pivot| pivot.value().is_some()),
            F::Themes | F::ThemeColors | F::ThemeFonts | F::Margins | F::PageOrientation | F::PaperSize | F::SwitchWindows => {
                true
            }
            F::Macros => self.has_macros,
            F::CopyOptions => self.is_enabled(EditorCommand::Copy) || self.is_enabled(EditorCommand::CopyAsPicture),
            _ => self.is_worksheet,
        }
    }

    /// Whether the command ends typing first and is there for it.
    fn is_global(command: EditorCommand) -> bool {
        use EditorCommand as C;
        matches!(
            command,
            C::NewWorkbook | C::CloseWorkbook | C::Open | C::Save | C::SaveAs | C::Print | C::ExportPdf | C::InsertSheet
        )
    }
}

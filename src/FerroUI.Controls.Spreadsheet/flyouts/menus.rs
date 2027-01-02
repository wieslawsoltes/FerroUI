//! The menus of a ribbon: commands that belong together, and choices that are best read.

use super::{cells, drawings, formulas, page, EditorFlyout as F};
use crate::commands::EditorCommand as C;
use crate::editor::menus::{commands, Entry};
use crate::editor::SpreadsheetEditor;
use ferroui_spreadsheet_core::control::ControlKind;
use ferroui_spreadsheet_core::style::{Border, BorderStyle};

/// The styles of a line, as the list of Excel has them.
const LINES: [(&str, BorderStyle); 13] = [
    ("Hair", BorderStyle::Hair),
    ("Dotted", BorderStyle::Dotted),
    ("Dashed", BorderStyle::Dashed),
    ("Dash Dot", BorderStyle::DashDot),
    ("Dash Dot Dot", BorderStyle::DashDotDot),
    ("Thin", BorderStyle::Thin),
    ("Medium Dashed", BorderStyle::MediumDashed),
    ("Medium Dash Dot", BorderStyle::MediumDashDot),
    ("Medium Dash Dot Dot", BorderStyle::MediumDashDotDot),
    ("Slanted Dash Dot", BorderStyle::SlantDashDot),
    ("Medium", BorderStyle::Medium),
    ("Thick", BorderStyle::Thick),
    ("Double", BorderStyle::Double),
];

/// An entry that does something which is no command.
fn other<T>(name: &str, run: impl Fn(&SpreadsheetEditor) -> T + 'static) -> Entry {
    Entry::other(name.to_owned(), false, run)
}

/// Groups of commands with lines between them.
fn grouped(groups: &[&[C]]) -> Vec<Entry> {
    let mut entries = Vec::new();
    for group in groups {
        if !entries.is_empty() {
            entries.push(Entry::Line);
        }
        entries.extend(commands(group));
    }
    entries
}

fn format_cells(name: &str, page: usize) -> Entry {
    other(name, move |editor| editor.show_format_cells(page))
}

fn border_menu(editor: &SpreadsheetEditor) -> Vec<Entry> {
    let mut entries = grouped(&[
        &[C::BorderBottom, C::BorderTop, C::BorderLeft, C::BorderRight],
        &[C::BorderNone, C::BorderAll, C::BorderOutside, C::BorderThickBox],
        &[
            C::BorderBottomDouble,
            C::BorderBottomThick,
            C::BorderTopAndBottom,
            C::BorderTopAndThickBottom,
            C::BorderTopAndDoubleBottom,
        ],
    ]);
    let line = editor.border_line();
    let style = |(name, style): &(&str, BorderStyle)| {
        let new = Border { style: *style, ..line };
        Entry::other((*name).to_owned(), line.style == *style, move |editor| editor.set_border_line(new))
    };
    entries.push(Entry::Line);
    entries.push(other("Line Color…", |editor| editor.show_flyout(F::BorderColor)));
    entries.push(Entry::Menu("Line Style", LINES.iter().map(style).collect()));
    entries.extend([Entry::Line, format_cells("More Borders…", 3)]);
    entries
}

/// The open workbooks.
fn windows_menu(editor: &SpreadsheetEditor) -> Vec<Entry> {
    #[cfg(feature = "macros")]
    if let Some(macros) = editor.macros() {
        let entry = |(at, session): (usize, std::rc::Rc<crate::SpreadsheetSession>)| {
            let (is_shown, text) = (editor.shows(&session), format!("{} {}", at + 1, session.title()));
            Entry::other(text, is_shown, move |editor| editor.macros().inspect(|macros| macros.show(&session)))
        };
        return macros.open_sessions().into_iter().enumerate().map(entry).collect();
    }
    let title = editor.session().map(|session| session.title()).unwrap_or_default();
    vec![Entry::other(title, true, |_| ())]
}

fn paste_menu() -> Vec<Entry> {
    vec![
        C::Paste.into(),
        Entry::Line,
        C::PasteFormulas.into(),
        C::PasteFormulasAndNumberFormats.into(),
        C::PasteNoBorders.into(),
        C::PasteColumnWidths.into(),
        C::PasteTransposed.into(),
        Entry::Line,
        C::PasteValues.into(),
        C::PasteValuesAndNumberFormats.into(),
        C::PasteValuesAndFormats.into(),
        Entry::Line,
        C::PasteFormats.into(),
        C::PasteLinks.into(),
        Entry::Line,
        C::PasteSpecial.into(),
    ]
}

fn format_menu() -> Vec<Entry> {
    let mut entries = grouped(&[&[C::RowHeight, C::AutoFitRows], &[C::ColumnWidth, C::AutoFitColumns, C::DefaultWidth]]);
    entries.push(Entry::Line);
    let hide = [C::HideRows, C::HideColumns, C::HideSheet, C::UnhideRows, C::UnhideColumns, C::UnhideSheet];
    entries.push(Entry::Menu("Hide & Unhide", commands(&hide)));
    entries.push(Entry::Line);
    entries.extend(commands(&[C::RenameSheet, C::MoveOrCopySheet]));
    entries.push(other("Tab Color…", |editor| editor.show_flyout(F::TabColor)));
    entries.push(Entry::Line);
    entries.extend(commands(&[C::ProtectSheet, C::LockCells, C::FormatCells]));
    entries
}

fn find_menu() -> Vec<Entry> {
    grouped(&[
        &[C::Find, C::Replace, C::GoTo, C::GoToSpecial],
        &[C::SelectFormulas, C::SelectComments, C::SelectConditionalFormats, C::SelectConstants, C::SelectValidations],
        &[C::SelectCurrentRegion, C::SelectVisibleCells, C::SelectObjects],
    ])
}

fn orientation_menu() -> Vec<Entry> {
    let mut entries = commands(&[C::AngleUp, C::AngleDown, C::VerticalText, C::RotateTextUp, C::RotateTextDown]);
    entries.extend([Entry::Line, format_cells("Format Cell Alignment", 1)]);
    entries
}

fn align() -> Vec<Entry> {
    grouped(&[
        &[C::AlignDrawingsLeft, C::AlignDrawingsCenter, C::AlignDrawingsRight],
        &[C::AlignDrawingsTop, C::AlignDrawingsMiddle, C::AlignDrawingsBottom],
        &[C::DistributeHorizontally, C::DistributeVertically],
    ])
}

/// The entries of a menu whose content is the same for everything that is selected.
fn fixed(flyout: F) -> Option<Vec<Entry>> {
    Some(match flyout {
        F::PasteOptions => paste_menu(),
        F::CopyOptions => commands(&[C::Copy, C::CopyAsPicture]),
        F::Underline => commands(&[C::Underline, C::DoubleUnderline]),
        F::Orientation => orientation_menu(),
        F::MergeCells => commands(&[C::MergeAndCenter, C::MergeAcross, C::MergeCells, C::UnmergeCells]),
        F::AccountingFormats => cells::accounting_menu(),
        F::InsertCells => grouped(&[
            &[C::InsertCells, C::InsertRows, C::InsertColumns],
            &[C::InsertTableRowAbove, C::InsertTableColumnLeft],
            &[C::InsertSheet],
        ]),
        F::DeleteCells => grouped(&[
            &[C::DeleteCells, C::DeleteRows, C::DeleteColumns],
            &[C::DeleteTableRows, C::DeleteTableColumns],
            &[C::DeleteSheet],
        ]),
        F::FormatCells => format_menu(),
        F::AutoSum => {
            grouped(&[&[C::AutoSum, C::AutoAverage, C::AutoCount, C::AutoMaximum, C::AutoMinimum], &[C::InsertFunction]])
        }
        F::Fill => {
            grouped(&[&[C::FillDown, C::FillRight, C::FillUp, C::FillLeft], &[C::FillAcrossSheets, C::FillSeries, C::FlashFill]])
        }
        F::Clear => {
            grouped(&[&[C::ClearAll, C::ClearFormats, C::ClearContents, C::ClearComments], &[C::ClearLinks, C::RemoveLink]])
        }
        F::SortAndFilter => grouped(&[
            &[C::SortAscending, C::SortDescending, C::CustomSort],
            &[C::Filter, C::ClearFilter, C::ReapplyFilter, C::AdvancedFilter],
        ]),
        F::FindAndSelect => find_menu(),
        F::Links => grouped(&[&[C::InsertLink], &[C::OpenLink, C::RemoveLink]]),
        F::PageOrientation => page::orientation_menu(),
        F::PrintArea => commands(&[C::SetPrintArea, C::ClearPrintArea]),
        F::Breaks => grouped(&[&[C::InsertPageBreak, C::RemovePageBreak], &[C::ResetPageBreaks]]),
        F::BringForward => commands(&[C::BringForward, C::BringToFront]),
        F::SendBackward => commands(&[C::SendBackward, C::SendToBack]),
        F::AlignDrawings => align(),
        F::GroupDrawings => commands(&[C::GroupDrawings, C::UngroupDrawings]),
        F::RotateDrawings => commands(&[C::RotateRight, C::RotateLeft, C::FlipVertical, C::FlipHorizontal]),
        F::DrawingPlacement => commands(&[C::MoveAndSizeWithCells, C::MoveWithCells, C::KeepPlace]),
        F::CalculationOptions => grouped(&[&[C::CalculateAutomatically, C::CalculateManually], &[C::IterativeCalculation]]),
        F::DefineName => commands(&[C::DefineName, C::CreateNames, C::ApplyNames]),
        F::RemoveArrows => commands(&[C::RemoveArrows, C::RemovePrecedentArrows, C::RemoveDependentArrows]),
        F::ErrorChecking => commands(&[C::ErrorChecking, C::TraceError, C::ErrorCheckingOptions]),
        F::WhatIf => commands(&[C::ScenarioManager, C::GoalSeek, C::DataTable]),
        F::DataValidation => {
            commands(&[C::DataValidation, C::CircleInvalidData, C::ClearValidationCircles, C::SelectInvalidCells])
        }
        F::PivotSubtotals => commands(&[C::NoSubtotals, C::SubtotalsAtBottom, C::SubtotalsAtTop]),
        F::PivotGrandTotals => commands(&[C::NoGrandTotals, C::GrandTotals, C::GrandTotalsOfRows, C::GrandTotalsOfColumns]),
        F::PivotLayouts => {
            grouped(&[&[C::CompactForm, C::OutlineForm, C::TabularForm], &[C::RepeatItemLabels, C::DoNotRepeatItemLabels]])
        }
        F::PivotBlankRows => commands(&[C::InsertBlankRows, C::RemoveBlankRows]),
        F::FormControls => {
            let entry = |kind: ControlKind| other(kind.label(), move |editor| editor.draw_control(kind));
            ControlKind::ALL.into_iter().map(entry).collect()
        }
        F::GroupCells => commands(&[C::GroupCells, C::AutoOutline]),
        F::UngroupCells => commands(&[C::UngroupCells, C::ClearOutline]),
        F::Macros => grouped(&[&[C::ShowMacros, C::RecordMacro, C::StopRecording], &[C::UseRelativeReferences]]),
        F::FreezePanes => commands(&[C::FreezePanes, C::FreezeTopRow, C::FreezeFirstColumn]),
        F::HighlightRules => cells::quick_rules(&crate::editor::dialogs::quick_rules::QuickRule::HIGHLIGHT),
        F::TopBottomRules => cells::quick_rules(&crate::editor::dialogs::quick_rules::QuickRule::TOP_BOTTOM),
        _ => return None,
    })
}

impl SpreadsheetEditor {
    /// The entries of a flyout that is a menu; `None` for one with pictures.
    pub(super) fn flyout_menu(&self, flyout: F) -> Option<Vec<Entry>> {
        Some(match flyout {
            F::Borders => border_menu(self),
            F::SwitchWindows => windows_menu(self),
            F::PaperSize => page::paper_menu(self),
            F::FitWidth => page::fit_menu(self, true),
            F::FitHeight => page::fit_menu(self, false),
            F::PivotSummaries => self.summarize_menu(),
            F::PivotShowAs => self.show_as_menu(),
            F::UseInFormula => formulas::names(self),
            F::ChartElements => drawings::chart_element_menu(self),
            F::ChartParts => drawings::chart_part_menu(self),
            F::AddNode => super::diagrams::nodes(),
            F::DiagramBranch => super::diagrams::branches(self),
            F::SparklineMarkers => super::sparklines::marker_menu(self),
            F::SparklineAxis => super::sparklines::axis_menu(self),
            _ => return fixed(flyout).or_else(|| formulas::menu(self, flyout)),
        })
    }
}

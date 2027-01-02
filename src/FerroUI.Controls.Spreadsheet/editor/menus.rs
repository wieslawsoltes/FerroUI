//! The menus of the cells, the rows and columns, the drawings and the tabs.

use super::{EditorStatus, SpreadsheetEditor};
use crate::commands::EditorCommand;
use crate::grid::GridMenu;
use ferroui_base::media::FontWeight;
use ferroui_base::{AnyValue, IntoRef, Ref};
use ferroui_controls::primitives::FlyoutBase;
use ferroui_controls::{Control, Flyout, MenuFlyout, MenuItem, MenuItemToggleType, PlacementMode, Separator};
use ferroui_controls_office::{ColorPalette, OfficeIcon, PaletteColor};
use std::rc::Rc;

/// An item of a menu.
#[derive(Clone)]
pub(crate) enum Entry {
    Command(EditorCommand),
    Menu(&'static str, Vec<Entry>),
    /// What the menu is about; it does nothing.
    Heading(String),
    /// What a menu has beside the commands: a label, whether it is on, and what it does.
    Other(String, bool, Rc<dyn Fn(&SpreadsheetEditor)>),
    Line,
}

impl Entry {
    /// An entry that is no command.
    pub fn other<T>(name: String, is_on: bool, run: impl Fn(&SpreadsheetEditor) -> T + 'static) -> Self {
        let run = move |editor: &SpreadsheetEditor| {
            run(editor);
        };
        Self::Other(name, is_on, Rc::new(run))
    }
}

impl From<EditorCommand> for Entry {
    fn from(command: EditorCommand) -> Self {
        Entry::Command(command)
    }
}

pub(crate) fn commands(commands: &[EditorCommand]) -> Vec<Entry> {
    commands.iter().copied().map(Entry::from).collect()
}

impl SpreadsheetEditor {
    /// The items for some entries. A command that cannot be used now is grey.
    pub(crate) fn items(&self, entries: Vec<Entry>) -> Vec<Rc<dyn AnyValue>> {
        let Some(status) = self.status() else {
            return Vec::new();
        };
        let mut items: Vec<Rc<dyn AnyValue>> = Vec::new();
        for entry in entries {
            let item = MenuItem::new();
            match entry {
                Entry::Line => {
                    items.push(Rc::new(Separator::new()));
                    continue;
                }
                Entry::Command(command) => {
                    item.set_header(Some(Rc::new(command.label().to_owned())));
                    if let Some(icon) = command.icon().and_then(OfficeIcon::of) {
                        item.set_icon(Some(Rc::new(icon)));
                    }
                    item.set_is_enabled(status.is_enabled(command));
                    item.set_input_gesture(command.gestures().into_iter().next());
                    if EditorStatus::is_toggle(command) {
                        item.set_toggle_type(MenuItemToggleType::CheckBox);
                        item.set_is_checked(status.is_checked(command));
                    }
                    let weak = self.to_ref().downgrade();
                    item.click(move |_, _| {
                        if let Some(this) = weak.upgrade() {
                            this.execute(command);
                        }
                    });
                }
                Entry::Menu(name, entries) => {
                    item.set_header(Some(Rc::new(name.to_owned())));
                    for child in self.items(entries) {
                        item.items().add(Some(child));
                    }
                }
                Entry::Heading(name) => {
                    item.set_header(Some(Rc::new(name)));
                    item.set_font_weight(FontWeight::SemiBold);
                    item.set_is_enabled(false);
                }
                Entry::Other(name, is_on, run) => {
                    item.set_header(Some(Rc::new(name)));
                    if is_on {
                        item.set_toggle_type(MenuItemToggleType::CheckBox);
                        item.set_is_checked(true);
                    }
                    let weak = self.to_ref().downgrade();
                    item.click(move |_, _| {
                        if let Some(this) = weak.upgrade() {
                            run(&this);
                        }
                    });
                }
            }
            items.push(Rc::new(item));
        }
        items
    }

    /// Opens a menu at the pointer.
    pub(crate) fn show_menu(&self, entries: Vec<Entry>, target: &Ref<Control>) {
        let flyout = MenuFlyout::new();
        for item in self.items(entries) {
            flyout.items().add(Some(item));
        }
        flyout.show_at_with(target, true);
    }

    /// Opens the menu of the cells when no macro has something against it.
    pub(super) fn ask_for_menu(&self, menu: GridMenu) {
        #[cfg(feature = "macros")]
        if let Some(macros) = self.macros().filter(|_| menu == GridMenu::Cells) {
            return macros.ask_for_menu(menu);
        }
        self.show_grid_menu(menu);
    }

    pub(crate) fn show_grid_menu(&self, menu: GridMenu) {
        #[allow(unused_mut)]
        let mut entries = self.grid_menu(menu);
        #[cfg(feature = "macros")]
        entries.extend(self.entries_of_macros(super::macros::name_of_menu(menu)));
        self.show_menu(entries, &self.grid().clone().into_ref());
    }

    pub(super) fn grid_menu(&self, menu: GridMenu) -> Vec<Entry> {
        use EditorCommand as C;
        let Some(status) = self.status() else {
            return Vec::new();
        };
        let mut entries = commands(&[C::Cut, C::Copy]);
        let paste = commands(&[
            C::Paste,
            C::PasteFormulas,
            C::PasteValues,
            C::PasteFormats,
            C::PasteTransposed,
            C::PasteLinks,
            C::PasteColumnWidths,
            C::PasteNoBorders,
        ]);
        if menu == GridMenu::Drawings {
            entries.push(C::Paste.into());
            entries.push(Entry::Line);
            if status.has_chart {
                if status.chart_total.is_some() {
                    entries.extend(commands(&[C::SetAsTotal]));
                    entries.push(Entry::Line);
                }
                entries.extend(commands(&[
                    C::ChangeChartType,
                    C::SelectChartData,
                    C::SwitchRowsAndColumns,
                    C::ChartTitle,
                    C::ChartAxisTitles,
                    C::ChartLegend,
                    C::ChartDataLabels,
                    C::ChartGridlines,
                    C::MoveChart,
                ]));
            } else if let Some(diagram) = status.diagram {
                entries.push(Entry::Menu("Add Shape", crate::flyouts::diagrams::nodes()));
                entries.extend(commands(&[C::PromoteNode, C::DemoteNode, C::MoveNodeUp, C::MoveNodeDown]));
                if diagram.is_organization_chart && diagram.has_node {
                    entries.push(Entry::Menu("Layout", crate::flyouts::diagrams::branches(self)));
                }
                if diagram.can_have_picture {
                    entries.push(C::DiagramPicture.into());
                }
                entries.push(Entry::Line);
                entries.extend(commands(&[C::DiagramTextPane, C::ReverseDiagram, C::ResetDiagram, C::DiagramToShapes]));
            } else if let Some(slicer) = &status.slicer {
                entries.extend(commands(&[C::ClearSlicer, C::SlicerMultiSelect]));
                entries.push(Entry::Line);
                if slicer.is_of_pivot {
                    entries.push(C::SlicerConnections.into());
                }
                entries.push(C::SlicerSettings.into());
            } else if status.has_control {
                entries.push(C::FormatControl.into());
            } else {
                entries.extend(commands(&[C::EditDrawingText, C::GroupDrawings, C::UngroupDrawings]));
            }
            if status.chart_part.is_some() {
                entries.push(C::EditDrawingText.into());
            }
            entries.push(Entry::Line);
            entries.push(Entry::Menu("Bring to Front", commands(&[C::BringToFront, C::BringForward])));
            entries.push(Entry::Menu("Send to Back", commands(&[C::SendToBack, C::SendBackward])));
            entries.push(Entry::Menu("Properties", commands(&[C::MoveAndSizeWithCells, C::MoveWithCells, C::KeepPlace])));
            entries.push(Entry::Line);
            entries.push(C::DeleteDrawings.into());
            entries.push(Entry::Line);
            entries.push(C::SaveAsPicture.into());
            if status.has_macros {
                entries.push(C::AssignMacro.into());
            }
            entries.extend(commands(&[C::SelectionPane, C::FormatObject]));
            return entries;
        }
        if let Some(pivot) = status.pivot.as_ref().filter(|_| menu == GridMenu::Cells && !status.is_read_only) {
            return self.pivot_menu(pivot);
        }
        entries.push(Entry::Menu("Paste Options", paste));
        entries.push(C::PasteSpecial.into());
        entries.push(Entry::Line);
        if status.has_copied {
            entries.push(C::InsertCopiedCells.into());
        }
        match menu {
            GridMenu::Rows => {
                entries.extend(commands(&[C::InsertRows, C::DeleteRows, C::ClearContents]));
                entries.push(Entry::Line);
                entries.extend(commands(&[C::FormatCells, C::RowHeight, C::AutoFitRows, C::HideRows, C::UnhideRows]));
                entries.push(Entry::Line);
                entries.extend(commands(&[C::GroupCells, C::UngroupCells]));
                return entries;
            }
            GridMenu::Columns => {
                entries.extend(commands(&[C::InsertColumns, C::DeleteColumns, C::ClearContents]));
                entries.push(Entry::Line);
                entries.extend(commands(&[C::FormatCells, C::ColumnWidth, C::AutoFitColumns, C::HideColumns, C::UnhideColumns]));
                entries.push(Entry::Line);
                entries.extend(commands(&[C::GroupCells, C::UngroupCells]));
                return entries;
            }
            GridMenu::Cells | GridMenu::Drawings => {}
        }
        if status.table.is_some() {
            let rows = [C::InsertTableColumnLeft, C::InsertTableRowAbove];
            entries.push(Entry::Menu("Insert", commands(&rows)));
            entries.push(Entry::Menu("Delete", commands(&[C::DeleteTableColumns, C::DeleteTableRows])));
        } else {
            entries.extend(commands(&[C::InsertCells, C::DeleteCells]));
        }
        entries.push(C::ClearContents.into());
        entries.push(Entry::Line);
        if let Some((source, _)) = self.grid().last_fill() {
            use ferroui_spreadsheet_core::edit::FillMode as F;
            let modes: [(&str, F); 8] = [
                ("Copy Cells", F::Copy),
                ("Fill Series", F::Series),
                ("Fill Formatting Only", F::Formats),
                ("Fill Without Formatting", F::WithoutFormats),
                ("Fill Days", F::Days),
                ("Fill Weekdays", F::Weekdays),
                ("Fill Months", F::Months),
                ("Fill Years", F::Years),
            ];
            let is_date = self.is_date_at(source.start);
            let modes =
                modes.into_iter().filter(|(_, mode)| is_date || !matches!(mode, F::Days | F::Weekdays | F::Months | F::Years));
            let items = modes
                .map(|(name, mode)| Entry::Other(name.to_owned(), false, Rc::new(move |this: &Self| this.grid().refill(mode))));
            entries.push(Entry::Menu("Auto Fill Options", items.collect()));
        }
        entries.push(Entry::Menu("Filter", commands(&[C::ClearFilter, C::ReapplyFilter, C::Filter])));
        entries.push(Entry::Menu("Sort", commands(&[C::SortAscending, C::SortDescending, C::CustomSort])));
        if status.table.is_some() {
            entries.push(Entry::Menu("Table", commands(&[C::TableTotalRow, C::ResizeTable, C::RenameTable, C::ConvertToRange])));
        }
        entries.push(Entry::Line);
        entries.push(C::EditComment.into());
        if status.has_comment {
            entries.push(C::DeleteComment.into());
        }
        entries.push(Entry::Line);
        entries.extend(commands(&[C::FormatCells, C::DefineName]));
        entries.push(Entry::Other(
            "Pick From Drop-down List…".to_owned(),
            false,
            Rc::new(|this: &Self| {
                this.grid().open_list();
            }),
        ));
        entries.push(C::InsertLink.into());
        if status.has_link {
            entries.extend(commands(&[C::OpenLink, C::RemoveLink]));
        }
        entries
    }

    /// Whether the number of a cell is shown as a date.
    fn is_date_at(&self, cell: ferroui_spreadsheet_core::CellRef) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        session.read_sheet(|workbook, sheet| workbook.styles.number_format(sheet.style(cell)).is_date()).unwrap_or(false)
    }

    pub(super) fn show_tab_menu(&self) {
        use EditorCommand as C;
        let mut entries = commands(&[C::InsertSheet, C::DeleteSheet, C::RenameSheet, C::MoveOrCopySheet]);
        entries.push(Entry::Line);
        if self.status().is_some_and(|status| status.has_visual_basic) {
            entries.push(C::ViewCode.into());
        }
        entries.push(C::ProtectSheet.into());
        if !self.is_read_only() {
            entries.push(Entry::Other("Tab Color…".to_owned(), false, Rc::new(Self::show_tab_colors)));
        }
        entries.push(Entry::Line);
        entries.extend(commands(&[C::HideSheet, C::UnhideSheet]));
        entries.push(Entry::Line);
        entries.extend(commands(&[C::SelectAllSheets, C::UngroupSheets]));
        self.show_menu(entries, &self.sheet_tabs().clone().into_ref());
    }

    /// Opens the colors for the tab of the worksheet.
    fn show_tab_colors(&self) {
        let Some(session) = self.session() else {
            return;
        };
        let palette = ColorPalette::new();
        session.set_up_palette(&palette);
        palette.set_none(Some("No Color"));
        let flyout = Flyout::new();
        flyout.set_content(Some(Rc::new(palette.clone().into_ref() as Ref<Control>)));
        flyout.set_placement(PlacementMode::TopEdgeAlignedLeft);
        let (weak, closing) = (self.to_ref().downgrade(), flyout.downgrade());
        palette
            .picked(move |color: PaletteColor| {
                if let Some(this) = weak.upgrade() {
                    this.set_tab_color(crate::from_palette(color));
                }
                if let Some(flyout) = closing.upgrade() {
                    FlyoutBase::hide(&flyout);
                }
            })
            .detach();
        flyout.show_at(&self.sheet_tabs().clone().into_ref());
    }

    /// Gives the tab of the worksheet a color.
    pub fn set_tab_color(&self, color: Option<ferroui_spreadsheet_core::Color>) -> bool {
        !self.is_read_only()
            && self.edit_here("Tab Color", |workbook, _, _| {
                for id in workbook.grouped_sheets() {
                    let sheet = workbook.sheet_mut(id).ok_or(ferroui_spreadsheet_core::EditError::NoData)?;
                    sheet.tab_color = color;
                }
                Ok(())
            })
    }
}

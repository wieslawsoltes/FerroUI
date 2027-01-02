//! The workbook as a file of another kind.

use crate::host::Excel;
use ferroui_base::layout::Orientation;
use ferroui_base::Ref;
use ferroui_controls::{CheckBox, ComboBox, Control};
use ferroui_controls_spreadsheet::{EditorCommand, PrintedCells, SpreadsheetPrintOptions};
use std::rc::Rc;
use studio_support::backstage::{action, choice, heading, row, stack, Context, Page};

/// What a PDF document has in it, and the button that writes it.
pub struct ExportPage {
    cells: Ref<ComboBox>,
    whole: Ref<CheckBox>,
}

impl ExportPage {
    pub fn new(context: &Context<Excel>) -> (Rc<Self>, Ref<Control>) {
        let content = stack(Orientation::Vertical, 8.0);
        content.children().add(heading("PDF Document"));
        let whole = CheckBox::new();
        whole.set_content(Some(Rc::new("Ignore print area".to_owned())));
        let this = Rc::new(Self {
            cells: choice(&["Active Sheet", "Entire Workbook", "Selected Cells"]),
            whole,
        });
        content.children().add(row("Publish", this.cells.clone()));
        content.children().add(this.whole.clone());
        let (own, weak) = (context.clone(), Rc::downgrade(&this));
        let about = "Keeps the pages, the fonts and the text. Everybody can read it.";
        content.children().add(action(
            "Export",
            "Create a PDF Document",
            about,
            move || {
                let Some(this) = weak.upgrade() else { return };
                let options = this.options();
                own.leave(|excel| {
                    excel.editor().set_print_options(options);
                    excel.editor().execute(EditorCommand::ExportPdf);
                });
            },
        ));
        content.children().add(heading("Other Formats"));
        let own = context.clone();
        let about = "A template, or the cells of this worksheet as text with commas or tabs.";
        content
            .children()
            .add(action("SaveAs", "Change File Type", about, move || {
                own.run(EditorCommand::SaveAs)
            }));
        (this, content.upcast())
    }

    fn options(&self) -> SpreadsheetPrintOptions {
        SpreadsheetPrintOptions {
            cells: match self.cells.selected_index() {
                1 => PrintedCells::Workbook,
                2 => PrintedCells::Selection,
                _ => PrintedCells::ActiveSheet,
            },
            ignores_print_area: self.whole.is_checked() == Some(true),
            ..SpreadsheetPrintOptions::default()
        }
    }
}

impl Page for ExportPage {}

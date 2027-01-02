//! What the object model needs from the application that shows the workbooks.

use crate::printing::Printed;
use ferroui_drawingml::theme::Theme;
use ferroui_openxml_charts::{ChartDrawing, Part};
use ferroui_spreadsheet_core::edit::Clip;
use ferroui_spreadsheet_core::worksheet::PasswordHash;
use ferroui_spreadsheet_core::{CellRef, DigitWidth, Document, RangeRef, SheetId};
use ferroui_visualbasic_host::{Macros, PropertyStore};
use ferroui_visualbasic_runtime::Environment;
use std::rc::Rc;

/// An application with workbooks: an editor, or a program without a window.
pub trait Host {
    /// The open workbooks, in the order they were opened.
    fn books(&self) -> Vec<Rc<dyn Book>>;

    /// The workbook that the user works with.
    fn active_book(&self) -> Option<Rc<dyn Book>> {
        self.books().into_iter().next_back()
    }

    /// Shows another workbook.
    fn activate(&self, _book: &dyn Book) {}

    /// Makes a new workbook, which is the active one then.
    fn create_book(&self) -> Result<Rc<dyn Book>, String> {
        Err("A new workbook is not possible here.".into())
    }

    /// Opens a file, which is the active workbook then.
    fn open_book(&self, _request: &OpenRequest) -> Result<Rc<dyn Book>, String> {
        Err("Opening a workbook is not possible here.".into())
    }

    /// What macros can use of the world beside the workbooks.
    fn environment(&self) -> Rc<dyn Environment>;

    /// The application looks or works in another way than before.
    fn changed(&self, _what: &Appearance) {}

    /// The project of a workbook has another program, or may run now.
    fn macros_changed(&self, _book: u64) {}

    /// A macro copied cells, or let go of them.
    fn copied(&self, _clip: Option<&Rc<Clip>>) {}

    /// The name of the user.
    fn user_name(&self) -> String {
        "User".into()
    }

    /// What a file keeps of a password for the protection of a worksheet.
    fn password_hash(&self, _password: &str) -> Option<PasswordHash> {
        None
    }

    /// Whether a password is the one of a protection.
    fn is_password(&self, _known: &PasswordHash, _password: &str) -> bool {
        false
    }

    /// Whether a word is spelled correctly.
    fn is_spelled(&self, _word: &str) -> bool {
        true
    }

    /// Reads a text aloud.
    fn speak(&self, _text: &str) {}

    /// Closes the application, when the macro is over.
    fn quit(&self) {}
}

/// What auditing shows on a worksheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Mark {
    /// One more level of arrows from the cells that a formula reads, or one less.
    Precedents {
        cell: CellRef,
        is_removed: bool,
    },
    /// The same to the formulas that read a cell.
    Dependents {
        cell: CellRef,
        is_removed: bool,
    },
    /// Arrows from where the error of a cell comes from.
    Error(CellRef),
    NoArrows,
    InvalidCells,
    NoCircles,
}

/// How a macro wants the application to be.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Appearance {
    /// Whether what a macro changes is shown at once.
    pub screen_updating: bool,
    /// The text of the status bar, where it is not that of the application.
    pub status: Option<String>,
    /// The title of the window, where it is not that of the application.
    pub caption: Option<String>,
    /// A number of `XlMousePointer`.
    pub cursor: i32,
    pub is_visible: bool,
    pub shows_formula_bar: bool,
    pub shows_status_bar: bool,
    pub is_full_screen: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            screen_updating: true,
            status: None,
            caption: None,
            cursor: -4143,
            is_visible: true,
            shows_formula_bar: true,
            shows_status_bar: true,
            is_full_screen: false,
        }
    }
}

/// `Workbooks.Open`
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct OpenRequest {
    pub path: String,
    pub is_read_only: bool,
    pub password: Option<String>,
    /// How a text file separates its columns.
    pub delimiter: Option<char>,
    /// The workbook is a new one that begins as a copy of the file.
    pub is_template: bool,
}

/// `Workbook.Save`, `SaveAs` and `SaveCopyAs`
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct SaveRequest {
    /// Another file than the one the workbook has.
    pub path: Option<String>,
    /// A number of `XlFileFormat`.
    pub format: Option<i32>,
    pub password: Option<String>,
    /// The workbook keeps its own file.
    pub is_copy: bool,
}

/// An open workbook.
pub trait Book {
    /// A number that no other workbook has while the program runs.
    fn id(&self) -> u64;

    /// The name of its file, or one such as `Book1`.
    fn name(&self) -> String;

    /// The folder of its file; empty for one that has no file yet.
    fn folder(&self) -> String {
        String::new()
    }

    fn is_read_only(&self) -> bool {
        false
    }

    /// Gives the workbook to `work`. What is done with it is a change of the open step of the
    /// document.
    fn with(&self, work: &mut dyn FnMut(&mut Document));

    /// Ends the open step of the document, when a macro is over.
    fn end_step(&self) {
        self.with(&mut |document| {
            document.end_step();
        });
    }

    /// The macros of the workbook.
    fn macros(&self) -> Option<Rc<Macros>> {
        None
    }

    fn save(&self, _request: &SaveRequest) -> Result<(), String> {
        Err("Saving is not possible here.".into())
    }

    /// Closes the workbook without a question.
    fn close(&self) -> Result<(), String> {
        Err("Closing a workbook is not possible here.".into())
    }

    /// Makes rows or columns as large as their content needs.
    fn fit(&self, _sheet: SheetId, _range: RangeRef, _is_columns: bool) {}

    /// The width of a digit of the normal font, for the widths of columns in points.
    fn digit_width(&self) -> DigitWidth {
        DigitWidth::default()
    }

    /// The properties of the file, such as its title: the ones of Office, or the user's own.
    fn properties(&self, _is_custom: bool) -> Option<Rc<dyn PropertyStore>> {
        None
    }

    /// The theme with the colors and the fonts of the workbook; `None` for the usual one.
    fn theme(&self) -> Option<Rc<Theme>> {
        None
    }

    /// The drawings that are selected in the active worksheet.
    fn selected_drawings(&self) -> Vec<u32> {
        Vec::new()
    }

    /// Selects drawings of the active worksheet, or cells again with none.
    fn select_drawings(&self, _ids: &[u32]) {}

    /// The part that is selected in the selected chart; `None` where the chart is selected as a
    /// whole, as a shape.
    fn selected_part(&self) -> Option<Part> {
        None
    }

    /// Selects a part of the selected chart.
    fn select_part(&self, _part: Part) {}

    /// A chart as it is drawn, for the places of its parts.
    fn chart_drawing(&self, _sheet: SheetId, _drawing: u32) -> Option<Rc<ChartDrawing>> {
        None
    }

    /// Writes a chart as a picture.
    fn export_chart(&self, _path: &str, _sheet: SheetId, _drawing: u32) -> Result<(), String> {
        Err("Writing pictures is not possible here.".into())
    }

    /// Writes worksheets or cells as a PDF file.
    fn export(&self, _path: &str, _what: &Printed) -> Result<(), String> {
        Err("Writing PDF files is not possible here.".into())
    }

    /// The cells that are seen of the active worksheet, where there is a window.
    fn visible_cells(&self) -> Option<RangeRef> {
        None
    }

    /// Scrolls the active worksheet so that the cell is seen.
    fn reveal(&self, _cell: CellRef) {}

    /// The size of the window in points.
    fn window_size(&self) -> (f64, f64) {
        (960.0, 540.0)
    }

    /// Opens an address, such as that of a web page or of another file.
    fn follow(&self, _address: &str) -> Result<(), String> {
        Err("Opening an address is not possible here.".into())
    }

    /// The number of `XlFileFormat` of its file.
    fn file_format(&self) -> i32 {
        51
    }

    /// Prints worksheets or cells, or shows how they would be.
    fn print(&self, _what: &Printed, _is_preview: bool) -> Result<(), String> {
        Err("Printing is not possible here.".into())
    }

    /// Shows or hides arrows between formulas and cells, or circles around invalid values.
    fn mark(&self, _sheet: SheetId, _what: Mark) {}

    /// Puts a picture of cells on the clipboard.
    fn copy_picture(&self, _sheet: SheetId, _cells: RangeRef) -> Result<(), String> {
        Err("Copying a picture is not possible here.".into())
    }
}

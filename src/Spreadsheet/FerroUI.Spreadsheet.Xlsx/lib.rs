//! Excel workbooks as files: `.xlsx`, `.xlsm`, `.xltx`, `.xltm` and `.xlam` (SpreadsheetML,
//! ECMA-376 Part 1), and CSV.
//!
//! [`read`] gives the workbook and a [`Source`], which has everything of the file that the workbook
//! does not: [`write`] puts both together again. Nothing is lost by opening and saving a file,
//! whether this crate knows it or not. Worksheets that did not change are copied as they are.
//!
//! ```
//! use ferroui_spreadsheet_core::{CellRef, CellValue, Workbook};
//! use ferroui_spreadsheet_xlsx::{read, write, Source};
//!
//! # fn main() -> Result<(), ferroui_spreadsheet_xlsx::Error> {
//! let mut workbook = Workbook::default();
//! let sheet = workbook.active_sheet;
//! if let Some(sheet) = workbook.sheet_mut(sheet) {
//!     sheet.cells.set_value(CellRef::new(0, 0), &CellValue::text("Hello"));
//! }
//! let file = write(&workbook, &Source::default())?;
//! let (workbook, _source) = read(file)?;
//! assert_eq!(workbook.active().map(|sheet| sheet.cells.value(CellRef::new(0, 0))), Some(CellValue::text("Hello")));
//! # Ok(())
//! # }
//! ```

#![forbid(unsafe_code)]

mod cells;
mod comments;
mod conditional;
mod controls;
pub mod csv;
mod diagrams;
mod drawings;
mod embedded;
mod external;
mod filters;
mod names;
mod objects;
mod passwords;
mod pivots;
pub mod shapes;
mod sheet;
mod slicers;
mod sparklines;
mod strings;
mod styles;
mod tables;
#[cfg(test)]
mod tests;
mod text;
mod workbook;

pub use drawings::{DrawingObject, EmbeddedPart, PartContent, RelatedPart, RelatedTarget};
pub use embedded::EmbeddedObject;
pub use ferroui_openxml::Error;
pub use passwords::{is_password, password_hash};
pub use workbook::{theme_of, use_theme};

use comments::People;
use ferroui_drawingml::theme::Theme;
use ferroui_openxml::{ct, rel, Element, Package, Result};
use ferroui_spreadsheet_core::{SheetId, Workbook};
use pivots::CacheEntry;
use rustc_hash::FxHashMap;
use slicers::SlicerEntry;
use std::sync::Arc;
use strings::SharedStrings;
use styles::StyleSource;
use workbook::SheetEntry;

/// The kinds of workbook files, which differ in what programs do with them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FileFormat {
    /// `.xlsx`.
    #[default]
    Workbook,
    /// `.xlsm`: with macros.
    MacroWorkbook,
    /// `.xltx`: a new workbook begins as a copy of it.
    Template,
    /// `.xltm`.
    MacroTemplate,
    /// `.xlam`: functions and commands for other workbooks.
    AddIn,
}

impl FileFormat {
    const ALL: [(Self, &'static str, &'static str); 5] = [
        (Self::Workbook, ct::WORKBOOK, "xlsx"),
        (Self::MacroWorkbook, ct::WORKBOOK_MACRO, "xlsm"),
        (Self::Template, ct::WORKBOOK_TEMPLATE, "xltx"),
        (Self::MacroTemplate, ct::WORKBOOK_MACRO_TEMPLATE, "xltm"),
        (Self::AddIn, ct::WORKBOOK_ADD_IN, "xlam"),
    ];

    fn from_content_type(content_type: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, known, _)| *known == content_type).map(|(format, _, _)| *format)
    }

    fn content_type(self) -> &'static str {
        Self::ALL.iter().find(|(format, _, _)| *format == self).map_or(ct::WORKBOOK, |(_, content_type, _)| content_type)
    }

    /// The extension of the file name, without its dot.
    pub fn extension(self) -> &'static str {
        Self::ALL.iter().find(|(format, _, _)| *format == self).map_or("xlsx", |(_, _, extension)| extension)
    }

    /// The format for the extension of a file name.
    pub fn from_extension(extension: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, _, known)| known.eq_ignore_ascii_case(extension)).map(|(format, _, _)| *format)
    }

    pub const fn has_macros(self) -> bool {
        matches!(self, Self::MacroWorkbook | Self::MacroTemplate | Self::AddIn)
    }
}

/// What a file has beside the workbook: its package, and what the model does not know of its parts.
/// It stays as it is while the workbook is edited, and writes every later state of it.
///
/// The default is that of a new workbook.
#[derive(Clone, Debug, Default)]
pub struct Source {
    package: Package,
    format: FileFormat,
    /// The name of the workbook part; empty for a new workbook.
    uri: String,
    root: Element,
    theme: Arc<Theme>,
    /// The workbook as it was read.
    original: Option<Workbook>,
    styles: StyleSource,
    strings: SharedStrings,
    metadata: Option<Element>,
    dynamic: Vec<bool>,
    persons: Option<Element>,
    people: People,
    sheets: FxHashMap<SheetId, SheetEntry>,
    /// The records of pivot tables, in the order of the workbook.
    caches: Vec<CacheEntry>,
    slicers: Vec<SlicerEntry>,
    /// The project of the macros that the next file gets, where it is not the one of this file.
    macros: Option<Option<Arc<[u8]>>>,
}

impl Source {
    pub const fn format(&self) -> FileFormat {
        self.format
    }

    /// The package of the file: its properties, and the parts that nothing else gives access to.
    pub const fn package(&self) -> &Package {
        &self.package
    }

    pub const fn package_mut(&mut self) -> &mut Package {
        &mut self.package
    }

    /// The project with the macros of the file, as its part `vbaProject.bin` has it.
    pub fn macros(&self) -> Option<Arc<[u8]>> {
        if let Some(macros) = &self.macros {
            return macros.clone();
        }
        let uri = self.package.related(&self.uri, rel::VBA_PROJECT)?;
        self.package.part(&uri)?.data().ok()
    }

    /// Gives the next files that are written other macros, or none. Only the formats with macros
    /// have them.
    pub fn set_macros(&mut self, project: Option<Arc<[u8]>>) {
        self.macros = Some(project);
    }

    /// The theme of the file, for the drawings. [`theme_of`] gives it the colors and the fonts that
    /// an edited workbook has.
    pub const fn theme(&self) -> &Arc<Theme> {
        &self.theme
    }
}

/// Reads a workbook.
pub fn read(bytes: impl Into<Arc<[u8]>>) -> Result<(Workbook, Source)> {
    workbook::read_package(Package::open(bytes)?)
}

/// Writes a workbook in the format it was read in.
pub fn write(workbook: &Workbook, source: &Source) -> Result<Vec<u8>> {
    write_as(workbook, source, source.format)
}

/// Writes a workbook in another format. One without macros loses those it has.
pub fn write_as(workbook: &Workbook, source: &Source, format: FileFormat) -> Result<Vec<u8>> {
    workbook::write_package(workbook, source, format)?.save()
}

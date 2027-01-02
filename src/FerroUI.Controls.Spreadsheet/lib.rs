//! ferroui-controls-spreadsheet

// The markup of other crates and the compiled markup of this one name the types of this crate by
// the name of the crate.
extern crate self as ferroui_controls_spreadsheet;

// `compiled_xaml` (the compiled markup of the theme documents) and `compiled_markup` (the loader
// table of the crate and `register()`), which the build script generates. It clones literals that
// could be copied; the rest of the crate stays checked.
#[allow(clippy::clone_on_copy)]
mod generated {
    ferroui_markup_xaml::include_compiled_xaml!();
}
#[doc(hidden)]
pub use generated::*;

#[cfg(any(test, feature = "document-assets"))]
mod assets;
mod automation;
mod border_box;
mod chart_data;
mod charts;
mod colors;
mod commands;
mod editor;
mod flyouts;
mod forms;
mod grid;
#[cfg(feature = "macros")]
mod macros;
mod objects;
mod pictures;
mod print;
mod register_types;
mod rust_paths;
mod search;
mod session;
mod snapshots;
mod tabs;
#[cfg(test)]
mod tests;
mod themes;
mod util;

pub use border_box::BorderBox;
pub use chart_data::{ChartData, ChartDataOwner, ChartFiles};
pub use colors::from_palette;
pub use commands::EditorCommand;
pub use editor::{
    ActivePivot, DiagramStatus, EditorChrome, EditorContext, EditorNumber, EditorRequest, EditorStatus, PivotFieldList,
    SpreadsheetEditor,
};
#[cfg(feature = "macros")]
pub use ferroui_spreadsheet_automation::MacroDescription;
pub use flyouts::{workbook_tile, EditorFlyout, FlyoutChoices, FlyoutRow};
pub use grid::{
    CellEditMode, Extends, GridAnswer, GridMenu, GridOverlay, GridQuestion, GridRequest, SheetSurface, SpreadsheetGrid, MAX_ZOOM,
    MIN_ZOOM,
};
#[cfg(feature = "macros")]
pub use macros::{MacroOptions, SpreadsheetMacros};
pub use print::{PrintedCells, SpreadsheetPrintOptions};
pub use register_types::{register_classes, register_types, ASSEMBLY};
pub use search::SearchBar;
pub use session::{CopiedCells, CopiedFormat, SessionChange, SessionMessage, SpreadsheetSession, WorkbookFileError};
pub use tabs::SheetTabs;
pub use themes::{
    SpreadsheetFluentTheme, SpreadsheetMacOSTheme, SpreadsheetMaterialTheme, SpreadsheetSimpleTheme, SpreadsheetWinUITheme,
};

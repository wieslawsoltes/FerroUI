//! The options of the editor.

/// How the editor works and looks. The names of the first ones in Office are in the dialog.
#[derive(Clone, Debug, PartialEq)]
pub struct CodeOptions {
    /// A message tells about a mistake in a line that is left.
    pub checks_syntax: bool,
    /// New modules begin with `Option Explicit`.
    pub requires_declarations: bool,
    /// The names that can come are listed while the code is written.
    pub lists_members: bool,
    /// The parameters of a call are shown while it is written.
    pub shows_parameters: bool,
    /// What a name is, or its value, is shown when the pointer rests on it.
    pub shows_hints: bool,
    /// There is a line above each procedure.
    pub separates_procedures: bool,
    pub shows_line_numbers: bool,
    pub tab_width: usize,
    pub font: String,
    pub font_size: f64,
    /// The program stops at errors that it handles itself as well.
    pub breaks_on_all_errors: bool,
    /// The user is asked before the program loses its state.
    pub asks_before_reset: bool,
    /// Controls of forms stand on a grid of so many points.
    pub grid: f64,
    pub aligns_to_grid: bool,
}

impl Default for CodeOptions {
    fn default() -> Self {
        Self {
            checks_syntax: false,
            requires_declarations: true,
            lists_members: true,
            shows_parameters: true,
            shows_hints: true,
            separates_procedures: true,
            shows_line_numbers: false,
            tab_width: 4,
            font: "Cascadia Mono, Consolas, Menlo, DejaVu Sans Mono, monospace".to_owned(),
            font_size: 13.0,
            breaks_on_all_errors: false,
            asks_before_reset: true,
            grid: 6.0,
            aligns_to_grid: true,
        }
    }
}

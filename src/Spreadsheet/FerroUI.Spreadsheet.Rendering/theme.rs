//! The colors around the cells, which an application takes from its theme.

/// Colors as `0xAARRGGBB`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colors {
    /// The cells without a fill.
    pub paper: u32,
    /// Texts and lines with the automatic color.
    pub ink: u32,
    pub grid: u32,
    /// The area behind the last row and column.
    pub outside: u32,
    pub heading: u32,
    pub heading_ink: u32,
    pub heading_line: u32,
    /// The headings of rows and columns with selected cells.
    pub heading_active: u32,
    pub heading_active_ink: u32,
    /// The headings of rows and columns that are selected as a whole.
    pub heading_selected: u32,
    pub heading_selected_ink: u32,
    /// The frame of the selection.
    pub accent: u32,
    /// Lies over the selected cells.
    pub selection: u32,
    /// The line between what scrolls and what does not.
    pub freeze: u32,
    /// The corners of cells with a note and with a conversation.
    pub note: u32,
    pub thread: u32,
    /// The corners of cells with a doubtful content.
    pub warning: u32,
    /// The buttons in cells: filters and lists.
    pub button: u32,
    pub button_line: u32,
    pub button_ink: u32,
    /// The lines between pages, and the sides of what is printed.
    pub page_line: u32,
    /// Lies over the cells that are not printed.
    pub page_outside: u32,
    /// The numbers behind the cells of pages, and words in empty places of them.
    pub page_ink: u32,
}

impl Default for Colors {
    /// The light theme of Excel.
    fn default() -> Self {
        Self {
            paper: 0xFFFF_FFFF,
            ink: 0xFF00_0000,
            grid: 0xFFE1_E1E1,
            outside: 0xFFF0_F0F0,
            heading: 0xFFF5_F5F5,
            heading_ink: 0xFF44_4444,
            heading_line: 0xFFD0_D0D0,
            heading_active: 0xFFCA_EAD8,
            heading_active_ink: 0xFF0F_703B,
            heading_selected: 0xFF10_7C41,
            heading_selected_ink: 0xFFFF_FFFF,
            accent: 0xFF10_7C41,
            selection: 0x1A00_0000,
            freeze: 0xFF9B_9B9B,
            note: 0xFFFF_0000,
            thread: 0xFF7B_3FB5,
            warning: 0xFF10_7C41,
            button: 0xFFFD_FDFD,
            button_line: 0xFFB0_B0B0,
            button_ink: 0xFF44_4444,
            page_line: 0xFF1F_5FD6,
            page_outside: 0x4800_0000,
            page_ink: 0x5080_8080,
        }
    }
}

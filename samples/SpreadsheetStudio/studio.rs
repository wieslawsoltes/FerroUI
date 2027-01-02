//! The window of the application.

use crate::backstage;
use crate::host::Excel;
use crate::tabs::RIBBON;
use ferroui_base::Ref;
use ferroui_controls::Window;
use ferroui_controls_spreadsheet::EditorCommand as C;
use ferroui_controls_spreadsheet::{SpreadsheetEditor, SpreadsheetSession, MAX_ZOOM, MIN_ZOOM};
use std::rc::Rc;
use studio_support::ribbon::StudioRibbon;
use studio_support::{Shell, StatusBar, StatusText};

/// The window with a workbook. It lives until it is closed.
pub struct Studio(Rc<Shell<Excel>>);

impl Studio {
    /// Makes the window with an empty workbook.
    pub fn new() -> Self {
        let session = SpreadsheetSession::new();
        let excel = Excel::new(&session);
        let ribbon = StudioRibbon::new(&excel, &RIBBON);
        let texts = [
            StatusText {
                text: |excel: &Excel, _| excel.editor().mode_text(),
                command: None,
            },
            StatusText {
                text: |excel, _| excel.editor().summary(),
                command: None,
            },
        ];
        let commands = [
            (C::NormalView, false),
            (C::PageLayoutView, false),
            (C::PageBreakView, false),
            (C::ZoomToSelection, false),
        ];
        let zooms = (f64::from(MIN_ZOOM), f64::from(MAX_ZOOM));
        let status_bar = StatusBar::new(&excel, &texts, &commands, zooms);
        let window = Window::new();
        let backstage = backstage::build(&excel, &ribbon, &window);
        Self(Shell::new(
            &excel, "Table", window, ribbon, status_bar, backstage,
        ))
    }

    pub fn editor(&self) -> &Ref<SpreadsheetEditor> {
        self.0.host().editor()
    }

    pub fn session(&self) -> &Rc<SpreadsheetSession> {
        self.0.host().session()
    }

    /// The parts of the window.
    pub fn shell(&self) -> &Rc<Shell<Excel>> {
        &self.0
    }
}

impl Default for Studio {
    fn default() -> Self {
        Self::new()
    }
}

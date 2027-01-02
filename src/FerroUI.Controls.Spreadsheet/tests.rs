//! Tests of the controls with the pointer and the keys of a window that draws into memory.

use crate::{SpreadsheetFluentTheme, SpreadsheetSession};
use ferroui_base::input::{Key, MouseButton, PhysicalKey, RawInputModifiers};
use ferroui_base::threading::{CancellationToken, Dispatcher};
use ferroui_base::{IntoRef, Point, Ref};
use ferroui_controls::{AppBuilder, Application, Control, Window};
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessUnitTestSession, HeadlessWindowExtensions,
};
use ferroui_platform_integration::{HarfBuzzApplicationExtensions, VelloApplicationExtensions};
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::edit::Entry;
use ferroui_themes_fluent::FluentTheme;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

/// Runs a test in the one application of the tests, one after the other.
#[track_caller]
pub(crate) fn run(test: impl FnOnce() + Send + 'static) {
    static SESSION: OnceLock<Arc<HeadlessUnitTestSession>> = OnceLock::new();
    let session = SESSION.get_or_init(|| {
        HeadlessUnitTestSession::start_new(|| {
            AppBuilder::configure::<Application>()
                .use_vello()
                .use_harfbuzz()
                .use_headless(FerroHeadlessPlatformOptions { use_headless_drawing: false, ..Default::default() })
                .after_setup(|_| {
                    let application = Application::current().unwrap();
                    application.styles().add(FluentTheme::new().as_style());
                    application.styles().add(SpreadsheetFluentTheme::new().as_style());
                })
        })
    });
    session.dispatch(test, CancellationToken::none()).wait().expect("the test runs to its end");
}

pub(crate) const NONE: RawInputModifiers = RawInputModifiers::NONE;
pub(crate) const SHIFT: RawInputModifiers = RawInputModifiers::SHIFT;
pub(crate) const CONTROL: RawInputModifiers = RawInputModifiers::CONTROL;
pub(crate) const ALT: RawInputModifiers = RawInputModifiers::ALT;

pub(crate) fn settle() {
    Dispatcher::ui_thread().run_jobs(None);
}

/// A window with a control and the workbook that it edits.
pub(crate) struct Stage<T: ferroui_base::ObjectType> {
    pub window: Ref<Window>,
    pub control: Ref<T>,
    pub session: Rc<SpreadsheetSession>,
}

pub(crate) fn window_with(control: impl IntoRef<Control>, width: f64, height: f64) -> Ref<Window> {
    let window = Window::new();
    window.set_width(width);
    window.set_height(height);
    window.set_content(Some(Rc::new(control.into_ref())));
    window.show();
    settle();
    window
}

pub(crate) fn cell(text: &str) -> CellRef {
    text.parse().unwrap()
}

pub(crate) fn range(text: &str) -> RangeRef {
    text.parse().unwrap()
}

/// A workbook with what is given for each cell.
pub(crate) fn session_with(cells: &[(&str, &str)]) -> Rc<SpreadsheetSession> {
    let session = SpreadsheetSession::new();
    let sheet = session.active_sheet();
    session.edit("Test", None, |workbook| {
        for (at, text) in cells {
            let at = cell(at);
            workbook.enter(sheet, &[RangeRef::cell(at)], at, Entry { text, now: 45_000.0 })?;
        }
        Ok(())
    });
    session
}

impl<T: ferroui_base::ObjectType> Stage<T> {
    pub fn key(&self, key: Key, modifiers: RawInputModifiers) {
        self.window.key_press(key, modifiers, PhysicalKey::None, None);
        self.window.key_release(key, modifiers, PhysicalKey::None, None);
        settle();
    }

    pub fn keys(&self, keys: &[Key]) {
        for key in keys {
            self.key(*key, NONE);
        }
    }

    /// Types a text as a keyboard does.
    pub fn text(&self, text: &str) {
        for character in text.chars() {
            self.window.key_text_input(&character.to_string());
            settle();
        }
    }

    pub fn press(&self, at: Point, modifiers: RawInputModifiers) {
        self.window.mouse_move(at, modifiers);
        self.window.mouse_down(at, MouseButton::Left, modifiers);
        settle();
    }

    pub fn click_at(&self, at: Point, modifiers: RawInputModifiers) {
        self.press(at, modifiers);
        self.window.mouse_up(at, MouseButton::Left, modifiers);
        settle();
    }

    pub fn drag(&self, from: Point, to: Point, modifiers: RawInputModifiers) {
        self.press(from, modifiers);
        for step in 1..=4 {
            let part = f64::from(step) / 4.0;
            let at = Point::new(from.x + (to.x - from.x) * part, from.y + (to.y - from.y) * part);
            self.window.mouse_move(at, modifiers | RawInputModifiers::LEFT_MOUSE_BUTTON);
            settle();
        }
        self.window.mouse_up(to, MouseButton::Left, modifiers);
        settle();
    }

    /// What a cell shows.
    pub fn shown(&self, at: &str) -> String {
        self.session.read_workbook(|workbook| workbook.shown_text(self.session.active_sheet(), cell(at)))
    }

    /// What is typed in a cell.
    pub fn input(&self, at: &str) -> String {
        self.session.read_workbook(|workbook| workbook.input_text(self.session.active_sheet(), cell(at)))
    }

    /// The selection as it is written, such as `B2 in A1:B2`.
    pub fn selection(&self) -> String {
        let ranges: Vec<String> = self.session.selection().iter().map(RangeRef::to_string).collect();
        format!("{} in {}", self.session.active_cell(), ranges.join(","))
    }

    pub fn close(self) {
        self.window.set_content(None);
        self.window.close();
        settle();
    }
}

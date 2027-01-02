//! Tests of the whole application with the pointer and the keys of a window in memory.

use crate::templates::Template;
use crate::{theme, Studio};
use ferroribbon::controls::RibbonBackstageItem;
use ferroui_base::input::{Key, MouseButton, PhysicalKey, RawInputModifiers};
use ferroui_base::threading::{CancellationToken, Dispatcher};
use ferroui_base::{Point, Ref, Visual};
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::{AppBuilder, Application, ComboBox, Control, TextBox};
use ferroui_controls_office::TileGallery;
use ferroui_controls_spreadsheet::{EditorCommand as C, EditorFlyout as F, EditorNumber};
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessUnitTestSession,
    HeadlessWindowExtensions,
};
use ferroui_platform_integration::{HarfBuzzApplicationExtensions, VelloApplicationExtensions};
use ferroui_spreadsheet_core::page::PageSetup;
use ferroui_spreadsheet_core::{CellValue, RangeRef, Workbook};
use ferroui_spreadsheet_xlsx::{FileFormat, Source};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use studio_support::Host;

#[track_caller]
fn run(test: impl FnOnce() + Send + 'static) {
    static SESSION: OnceLock<Arc<HeadlessUnitTestSession>> = OnceLock::new();
    let session = SESSION.get_or_init(|| {
        HeadlessUnitTestSession::start_new(|| {
            AppBuilder::configure::<Application>()
                .with(Rc::new(theme::font_options()))
                .use_vello()
                .use_harfbuzz()
                .use_headless(FerroHeadlessPlatformOptions {
                    use_headless_drawing: false,
                    ..Default::default()
                })
                .after_setup(|_| theme::install(&Application::current().unwrap()))
        })
    });
    session
        .dispatch(test, CancellationToken::none())
        .wait()
        .expect("the test runs to its end");
}

fn settle() {
    Dispatcher::ui_thread().run_jobs(None);
}

const NONE: RawInputModifiers = RawInputModifiers::NONE;

struct Stage(Studio);

impl std::ops::Deref for Stage {
    type Target = Studio;

    fn deref(&self) -> &Studio {
        &self.0
    }
}

impl Stage {
    fn new() -> Self {
        let studio = Studio::new();
        studio.shell().window().show();
        settle();
        Self(studio)
    }

    /// With texts below each other from A1.
    fn with(texts: &[&str]) -> Self {
        let stage = Self::new();
        for (text, row) in texts.iter().zip(1..) {
            stage.select(&format!("A{row}"));
            stage.shell().window().key_text_input(text);
            stage.key(Key::Enter, NONE);
        }
        stage
    }

    fn of(template: &str) -> Self {
        let stage = Self::new();
        let mut templates = Template::all().iter();
        let template = templates.find(|known| known.name == template).unwrap();
        let workbook = template.workbook();
        stage.session().open(workbook, Source::default(), None);
        settle();
        stage
    }

    fn click(&self, control: &Control) {
        let bounds = control.bounds();
        let middle = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let window = self.shell().window();
        let at = control
            .translate_point(middle, window)
            .expect("the control is in the window");
        window.mouse_move(at, NONE);
        window.mouse_down(at, MouseButton::Left, NONE);
        window.mouse_up(at, MouseButton::Left, NONE);
        settle();
    }

    fn key(&self, key: Key, modifiers: RawInputModifiers) {
        let window = self.shell().window();
        window.key_press(key, modifiers, PhysicalKey::None, None);
        window.key_release(key, modifiers, PhysicalKey::None, None);
        settle();
    }

    fn select(&self, cells: &str) {
        let cells: RangeRef = cells.parse().unwrap();
        self.session().select(&[cells], cells.start);
        settle();
    }

    fn text(&self, cell: &str) -> String {
        let cell = cell.parse().unwrap();
        let text = self
            .session()
            .read_sheet(|_, sheet| sheet.cells.value(cell).to_string());
        text.unwrap()
    }

    fn has_tab(&self, tab: &str) -> bool {
        let tabs = self.shell().ribbon().ribbon().tabs();
        let mut tabs = tabs.iter().flatten();
        tabs.any(|known| known.id().as_deref() == Some(tab) && known.is_available())
    }

    fn open_file_page(&self, page: &str) {
        let shell = self.shell();
        shell.ribbon().ribbon().set_is_backstage_open(true);
        settle();
        shell.backstage().select(page);
        settle();
    }

    /// The visuals of a page of the File page, which is in a popup.
    fn content_of(&self, page: &str) -> Vec<Ref<Visual>> {
        let backstage = self.shell().ribbon().ribbon().backstage().unwrap();
        let mut items = backstage.items().iter().flatten().collect::<Vec<_>>();
        items.retain(|item: &Ref<RibbonBackstageItem>| item.id().as_deref() == Some(page));
        let content = items[0].content();
        let content = content.and_then(|content| Control::from_boxed(&content));
        let content = content.unwrap();
        std::iter::once(content.clone().upcast())
            .chain(content.get_visual_descendants())
            .collect()
    }

    /// Closes the window, whatever is not saved.
    fn close(self) {
        self.session()
            .open(Workbook::default(), Source::default(), None);
        self.shell().window().close();
        settle();
    }
}

#[test]
fn a_click_on_a_button_formats_the_cells() {
    run(|| {
        let stage = Stage::with(&["Some words"]);
        stage.select("A1");
        let ribbon = stage.shell().ribbon();
        let button = ribbon.control_of(C::Bold).unwrap();
        let toggle = button.cast::<ToggleButton>().unwrap();
        let is_bold = || toggle.is_checked() == Some(true);
        assert!(!is_bold());
        ribbon.ribbon().select_tab_id("home");
        settle();
        stage.click(&button);
        assert!(is_bold());
        stage.key(Key::Z, RawInputModifiers::CONTROL);
        assert!(
            !is_bold(),
            "the key for undo also works after a click on the ribbon"
        );
        stage.close();
    });
}

#[test]
fn what_is_selected_brings_its_tabs() {
    run(|| {
        let stage = Stage::of("Sales Report");
        let tabs = ["table", "chart-design", "shape", "picture", "sparkline"];
        let shown = || tabs.map(|tab| stage.has_tab(tab));
        stage.select("K40");
        assert_eq!(shown(), [false; 5]);
        stage.select("C5");
        assert_eq!(shown(), [true, false, false, false, false]);
        stage.select("I5");
        assert_eq!(shown(), [true, false, false, false, true]);
        let charts = stage
            .session()
            .read_sheet(|_, sheet| sheet.drawings.iter().map(|drawing| drawing.id).collect());
        let charts: Vec<_> = charts.unwrap();
        stage.editor().grid().select_drawings(&charts);
        settle();
        assert!(stage.has_tab("chart-design") && stage.has_tab("chart-format"));
        assert!(!stage.has_tab("shape"));
        stage.close();
    });
}

#[test]
fn every_command_of_the_editor_is_somewhere() {
    run(|| {
        let stage = Stage::new();
        let ribbon = stage.shell().ribbon();
        let on_ribbon: Vec<C> = ribbon.commands().collect();
        for command in [C::NewWorkbook, C::Open, C::SaveAs, C::Print, C::ExportPdf] {
            let is_there = on_ribbon.contains(&command);
            assert!(!is_there, "{command:?} is in the File page");
        }
        let flyouts: Vec<F> = ribbon.flyouts().collect();
        let mut missing = F::ALL.to_vec();
        missing.retain(|flyout| !flyouts.contains(flyout));
        assert_eq!(missing, INSIDE);
        // The menus have what is no button.
        let mut lost = C::ALL.to_vec();
        let in_menus: Vec<C> = F::ALL
            .iter()
            .flat_map(|flyout| stage.editor().flyout_commands(*flyout))
            .collect();
        lost.retain(|command| !on_ribbon.contains(command) && !in_menus.contains(command));
        assert_eq!(lost, ELSEWHERE);
        stage.close();
    });
}

/// These open from the menus of other flyouts.
const INSIDE: [F; 5] = [
    F::BorderColor,
    F::HighlightRules,
    F::TopBottomRules,
    F::IconSets,
    F::TabColor,
];

/// What is in the File page, in the menus of cells and worksheets, in a dialog or on the keys.
const ELSEWHERE: [C; 38] = [
    C::NewWorkbook,
    C::CloseWorkbook,
    C::Open,
    C::SaveAs,
    C::Print,
    C::ExportPdf,
    C::InsertCopiedCells,
    C::FormatPainterLocked,
    C::Superscript,
    C::Subscript,
    C::LeftToRightText,
    C::RightToLeftText,
    C::FormatGeneral,
    C::FormatNumber,
    C::FormatCurrency,
    C::FormatAccounting,
    C::FormatShortDate,
    C::FormatLongDate,
    C::FormatTime,
    C::FormatFraction,
    C::FormatScientific,
    C::FormatText,
    C::SelectAllSheets,
    C::UngroupSheets,
    C::SelectNextSheet,
    C::SelectPreviousSheet,
    C::NextSheet,
    C::PreviousSheet,
    C::FindNext,
    C::SelectPrecedents,
    C::SelectDependents,
    C::SelectAll,
    C::PageSetup,
    C::ExpandItem,
    C::CollapseItem,
    C::SaveAsPicture,
    C::DeleteDrawings,
    C::SetAsTotal,
];

#[test]
fn a_new_workbook_is_the_chosen_template() {
    run(|| {
        let stage = Stage::new();
        stage.open_file_page("New");
        let visuals = stage.content_of("New");
        let gallery = visuals
            .into_iter()
            .find_map(|visual| visual.cast::<TileGallery>())
            .expect("the templates are seen");
        assert_eq!(gallery.count(), Template::all().len());
        gallery.pick(2);
        settle();
        assert_eq!(stage.text("B1"), "INVOICE");
        let ribbon = stage.shell().ribbon().ribbon();
        assert!(!ribbon.is_backstage_open());
        assert!(!stage.session().read(|document| document.is_modified()));
        stage.close();
    });
}

#[test]
fn templates_can_be_saved_and_read() {
    run(|| {
        let stage = Stage::new();
        for template in Template::all() {
            let name = template.name;
            let workbook = template.build();
            let workbook = workbook.unwrap_or_else(|error| panic!("{name}: {error}"));
            let values = |workbook: &Workbook| {
                let mut values = Vec::new();
                for sheet in workbook.sheets() {
                    if let Some(range) = sheet.cells.used_range() {
                        sheet
                            .cells
                            .for_each(range, |cell, value| values.push((cell, value)));
                    }
                }
                values
            };
            let written = values(&workbook);
            let errors = written.iter();
            let mut errors = errors.filter(|(_, value)| matches!(value, CellValue::Error(_)));
            assert_eq!(errors.next(), None, "{name} has no errors");
            stage.session().open(workbook, Source::default(), None);
            let bytes = stage
                .session()
                .to_bytes(FileFormat::Workbook)
                .expect("the template is written");
            stage
                .session()
                .open_bytes(bytes, None)
                .expect("the template is read");
            let again = stage.session().read_workbook(values);
            assert_eq!(again.len(), written.len(), "{name}");
        }
        stage.close();
    });
}

#[test]
fn a_title_that_is_typed_is_one_step() {
    run(|| {
        let stage = Stage::new();
        stage.open_file_page("Info");
        let visuals = stage.content_of("Info");
        let title = visuals
            .into_iter()
            .find_map(|visual| visual.cast::<TextBox>())
            .unwrap();
        title.set_text(Some("A title"));
        stage.shell().ribbon().ribbon().set_is_backstage_open(false);
        settle();
        let known = || stage.session().properties().title;
        assert_eq!(known().as_deref(), Some("A title"));
        assert!(stage.session().read(|document| document.is_modified()));
        stage.close();
    });
}

#[test]
fn the_bar_sums_what_is_selected() {
    run(|| {
        let stage = Stage::with(&["3", "4", "5"]);
        let texts = || stage.shell().status_bar().texts();
        stage.select("A1");
        assert_eq!(texts()[0], "Ready");
        assert_eq!(texts()[1], "");
        stage.select("A1:A3");
        assert!(texts()[1].contains("Sum: 12"), "{}", texts()[1]);
        stage.close();
    });
}

#[test]
fn numbers_change_what_is_selected() {
    run(|| {
        let stage = Stage::of("Sales Report");
        let host = Rc::clone(stage.shell().host());
        let number = |number| host.number(&host.status().unwrap(), number);
        assert_eq!(number(EditorNumber::DrawingWidth), None);
        host.set_number(EditorNumber::PrintScale, 80.0);
        settle();
        assert_eq!(number(EditorNumber::PrintScale), Some(80.0));
        let charts = stage
            .session()
            .read_sheet(|_, sheet| sheet.drawings.iter().map(|drawing| drawing.id).collect());
        let charts: Vec<_> = charts.unwrap();
        stage.editor().grid().select_drawings(&charts);
        settle();
        host.set_number(EditorNumber::DrawingWidth, 4.0);
        settle();
        let width = number(EditorNumber::DrawingWidth).expect("a chart has a width");
        assert!((width - 4.0).abs() < 0.02, "{width}");
        stage.close();
    });
}

#[test]
fn the_print_page_sets_up_the_worksheet() {
    run(|| {
        let stage = Stage::of("Invoice");
        let page = || {
            let page = |_: &Workbook, sheet: &ferroui_spreadsheet_core::Worksheet| {
                PageSetup::clone(&sheet.page)
            };
            stage.session().read_sheet(page).unwrap()
        };
        assert_eq!((page().is_landscape, page().fit_to), (false, Some((1, 0))));
        stage.open_file_page("Print");
        let visuals = stage.content_of("Print");
        let lists: Vec<Ref<ComboBox>> = visuals
            .into_iter()
            .filter_map(|visual| visual.cast::<ComboBox>())
            .collect();
        // To look at the page changes nothing.
        assert!(!stage.session().read(|document| document.is_modified()));
        let find = |choice: &str| {
            let has = |list: &&Ref<ComboBox>| {
                let items = list.items();
                let mut items = items.iter().flatten();
                items.any(|item| {
                    item.downcast_ref::<String>()
                        .is_some_and(|text| text == choice)
                })
            };
            lists.iter().find(has).expect("a list with this choice")
        };
        find("Landscape").set_selected_index(1);
        settle();
        assert!(page().is_landscape);
        find("No Scaling").set_selected_index(0);
        settle();
        assert_eq!((page().scale, page().fit_to), (100, None));
        stage.close();
    });
}

#[test]
fn the_window_asks_before_it_closes() {
    run(|| {
        let stage = Stage::with(&["Not saved"]);
        stage.shell().window().close();
        settle();
        assert!(
            stage.shell().window().is_visible(),
            "the window is still open"
        );
        assert!(stage.editor().has_dialog(), "and there is a question");
        stage.close();
    });
}

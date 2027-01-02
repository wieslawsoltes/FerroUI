//! Draws what the flyouts of the editor have in them and saves what it looks like.
//!
//! `cargo run -p ferroui-controls-spreadsheet --example render_flyouts -- FOLDER PICTURE.png [NAME…]`

use ferroui_base::input::{Key, PhysicalKey, RawInputModifiers};
use ferroui_base::media::imaging::{BitmapEncoderOptions, PngBitmapEncoderOptions};
use ferroui_base::platform::{register_spell_checker, ISpellChecker, SpellCheckCompletion, SpellingError};
use ferroui_base::threading::{CancellationToken, Dispatcher};
use ferroui_base::{Ref, Thickness};
use ferroui_controls::{AppBuilder, Application, Border, SizeToContent, Window};
use ferroui_controls_spreadsheet::{EditorCommand, EditorFlyout, SpreadsheetEditor, SpreadsheetFluentTheme, SpreadsheetSession};
use ferroui_openxml_charts::ChartKind;
use ferroui_openxml_diagram::LayoutKind;
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessUnitTestSession, HeadlessWindowExtensions,
};
use ferroui_platform_integration::{HarfBuzzApplicationExtensions, VelloApplicationExtensions};
use ferroui_spreadsheet_core::drawing::SparklineGroup;
use ferroui_spreadsheet_core::edit::Entry;
use ferroui_spreadsheet_core::worksheet::Scenario;
use ferroui_spreadsheet_core::{CellRef, CellValue, RangeRef};
use ferroui_themes_fluent::FluentTheme;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

fn save(window: &Ref<Window>, path: &Path) {
    Dispatcher::ui_thread().run_jobs(None);
    let frame = window.capture_rendered_frame().expect("a frame");
    let mut file = std::fs::File::create(path).expect("the picture can be created");
    let options = BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default());
    frame.save(&mut file, &options).expect("the picture can be saved");
}

fn range(text: &str) -> RangeRef {
    text.parse().expect("a range")
}

/// What the flyouts are about.
struct Sample {
    shape: u32,
    picture: u32,
    chart: u32,
    diagram: u32,
}

fn fill(editor: &SpreadsheetEditor, session: &SpreadsheetSession, picture: &Arc<[u8]>) -> Sample {
    let sheet = session.active_sheet();
    session.edit("Sample", None, |workbook| {
        let cells = &mut workbook.sheet_mut(sheet).expect("the worksheet").cells;
        for (row, (name, numbers)) in
            (0..).zip([("Plums", [8.0, 4.0, 6.0]), ("Pears", [3.0, 5.0, 2.0]), ("Apples", [6.0, 1.0, 7.0])])
        {
            cells.set_value(CellRef::new(row + 1, 0), &CellValue::text(name));
            for (column, number) in (1..).zip(numbers) {
                cells.set_value(CellRef::new(row + 1, column), &CellValue::Number(number));
            }
        }
        for (column, name) in (1..).zip(["North", "South", "West"]) {
            cells.set_value(CellRef::new(0, column), &CellValue::text(name));
        }
        workbook.set_sparklines(sheet, range("F2:F4"), (sheet, range("B2:D4")), SparklineGroup::default())
    });
    let last = || session.read_sheet(|_, sheet| sheet.drawings.last().map(|drawing| drawing.id)).flatten().expect("a drawing");
    editor.insert_shape("roundRect");
    let shape = last();
    editor.grid().insert_picture(picture, "Picture", None);
    let picture = last();
    editor.grid().select_drawings(&[]);
    editor.insert_diagram(LayoutKind::OrganizationChart);
    let diagram = last();
    editor.grid().select_drawings(&[]);
    session.select(&[range("A1:D4")], CellRef::new(0, 0));
    editor.insert_chart(ChartKind::ALL[0]);
    Sample { shape, picture, chart: last(), diagram }
}

/// Another worksheet with formulas that have mistakes, arrows, and a formula that is evaluated.
fn audit(editor: &SpreadsheetEditor, session: &SpreadsheetSession, window: &Ref<Window>, folder: &Path) {
    use EditorCommand as C;
    let first = session.active_sheet();
    editor.execute(C::InsertSheet);
    let sheet = session.active_sheet();
    let cells = [
        ("B2", "North"),
        ("B3", "12"),
        ("B4", "0"),
        ("B5", "'15"),
        ("B6", "=SUM(B3:B4)"),
        ("D3", "=B3*2"),
        ("D4", "=B4*3"),
        ("D5", "=B5*2"),
        ("F3", "=Sheet1!B2/B4"),
        ("F6", "=F3+SUM(D3:D5)"),
        ("H8", "=IF(F6>10,F6,B6*2)"),
    ];
    for (at, text) in cells {
        let cell: CellRef = at.parse().expect("a cell");
        let entry = Entry { text, now: 46_000.0 };
        session.edit("Typing", None, |workbook| workbook.enter(sheet, &[RangeRef::cell(cell)], cell, entry));
    }
    let select = |at: &str| session.select(&[range(at)], range(at).start);
    select("B5");
    save(window, &folder.join("mistakes.png"));
    select("H8");
    for _ in 0..3 {
        editor.execute(C::TracePrecedents);
    }
    save(window, &folder.join("arrows.png"));
    editor.execute(C::EvaluateFormula);
    save(window, &folder.join("evaluate.png"));
    editor.execute(C::ErrorChecking);
    save(window, &folder.join("error-checking.png"));
    editor.execute(C::ErrorCheckingOptions);
    save(window, &folder.join("error-options.png"));
    for _ in 0..3 {
        window.key_press(Key::Escape, RawInputModifiers::NONE, PhysicalKey::None, None);
    }
    session.activate(first);
}

/// Finds one wrong word.
struct Checker;

impl ISpellChecker for Checker {
    fn check_spelling(&self, text: Rc<[u16]>, _: Option<&str>, completion: SpellCheckCompletion) {
        let at = String::from_utf16_lossy(&text).find("recieved");
        completion(at.map(|at| SpellingError::new(at, 8)).into_iter().collect());
    }

    fn suggestions(&self, _: &str, _: Option<&str>) -> Vec<String> {
        ["received", "relieved", "reprieved"].map(str::to_owned).into()
    }

    fn ignore_word(&self, _: &str) {}

    fn add_to_dictionary(&self, _: &str) {}
}

/// A text that is typed into a shape, and the dialogs about texts and values.
fn type_and_check(editor: &SpreadsheetEditor, session: &SpreadsheetSession, window: &Ref<Window>, folder: &Path) {
    use EditorCommand as C;
    let first = session.active_sheet();
    editor.execute(C::InsertSheet);
    register_spell_checker(Rc::new(Checker));
    editor.insert_shape("roundRect");
    for part in ["We have ", "recieved", " all of it"] {
        window.key_text_input(part);
        editor.execute(C::Bold);
    }
    for _ in 0..4 {
        window.key_press(Key::Left, RawInputModifiers::CONTROL | RawInputModifiers::SHIFT, PhysicalKey::None, None);
    }
    save(window, &folder.join("typing.png"));
    editor.grid().select_drawings(&[]);
    editor.execute(C::Spelling);
    save(window, &folder.join("spelling.png"));
    editor.execute(C::WorkbookStatistics);
    save(window, &folder.join("statistics.png"));
    let sheet = session.active_sheet();
    for (name, price) in [("Best", "12"), ("Worst", "7")] {
        let cells = vec![(CellRef::new(1, 1), price.into()), (CellRef::new(2, 1), "40".into())];
        let (name, comment, user) = (name.into(), "Made by hand".into(), "Ann".into());
        let scenario = Scenario { name, comment, user, cells, is_locked: true, is_hidden: false };
        session.edit("Scenario", None, |workbook| workbook.set_scenario(sheet, None, scenario));
    }
    editor.execute(C::ScenarioManager);
    save(window, &folder.join("scenarios.png"));
    session.activate(first);
}

fn select_for(editor: &SpreadsheetEditor, session: &SpreadsheetSession, sample: &Sample, flyout: EditorFlyout) {
    use EditorFlyout as F;
    let drawing = match flyout {
        F::ChartKinds | F::ChartElements | F::ChartLayouts | F::ChartColors | F::ChartStyles | F::ChartParts => {
            Some(sample.chart)
        }
        F::PictureStyles | F::PictureCorrections | F::PictureColor | F::PictureTransparency => Some(sample.picture),
        F::DiagramLayouts | F::DiagramStyles | F::DiagramColors => Some(sample.diagram),
        F::ShapeStyles | F::ShapeFill | F::ShapeOutline | F::ShapeEffects | F::ChangeShape => Some(sample.shape),
        _ => None,
    };
    let cells = if matches!(flyout, F::SparklineStyles | F::SparklineColor) { range("F2") } else { range("B2:D4") };
    session.select(&[cells], cells.start);
    editor.grid().select_drawings(drawing.as_slice());
}

fn main() {
    let mut arguments = std::env::args_os().skip(1);
    let folder = PathBuf::from(arguments.next().expect("a folder for the pictures"));
    std::fs::create_dir_all(&folder).expect("the folder can be created");
    let picture = std::fs::read(arguments.next().expect("a picture")).expect("the picture can be read");
    let only: Vec<_> = arguments.filter_map(|name| EditorFlyout::from_name(name.to_str()?)).collect();
    let application = HeadlessUnitTestSession::start_new(|| {
        AppBuilder::configure::<Application>()
            .use_vello()
            .use_harfbuzz()
            .use_headless(FerroHeadlessPlatformOptions { use_headless_drawing: false, ..Default::default() })
            .after_setup(|_| {
                let application = Application::current().expect("an application");
                application.styles().add(FluentTheme::new().as_style());
                application.styles().add(SpreadsheetFluentTheme::new().as_style());
            })
    });
    let done = application.dispatch(
        move || {
            let (session, editor) = (SpreadsheetSession::new(), SpreadsheetEditor::new());
            editor.set_session(Some(&session));
            let window = Window::new();
            window.set_width(1200.0);
            window.set_height(800.0);
            window.set_content(Some(Rc::new(editor.clone())));
            window.show();
            Dispatcher::ui_thread().run_jobs(None);
            let sample = fill(&editor, &session, &picture.into());
            save(&window, &folder.join("editor.png"));
            if only.is_empty() || only.contains(&EditorFlyout::ErrorChecking) {
                audit(&editor, &session, &window, &folder);
                type_and_check(&editor, &session, &window, &folder);
            }
            for flyout in EditorFlyout::ALL.iter().copied().filter(|flyout| only.is_empty() || only.contains(flyout)) {
                select_for(&editor, &session, &sample, flyout);
                let begun = std::time::Instant::now();
                let Some(content) = editor.flyout_content(flyout, Rc::new(|| {})) else { continue };
                let made = begun.elapsed();
                let border = Border::new();
                border.set_padding(Thickness::uniform(8.0));
                border.set_child(Some(content));
                let shown = Window::new();
                shown.set_size_to_content(SizeToContent::WIDTH_AND_HEIGHT);
                shown.set_content(Some(Rc::new(border)));
                shown.show();
                save(&shown, &folder.join(format!("{}.png", flyout.name())));
                println!("{}: made in {made:?}, shown after {:?}", flyout.name(), begun.elapsed());
                shown.close();
            }
            editor.set_session(None);
            window.close();
        },
        CancellationToken::none(),
    );
    done.wait().expect("the pictures are drawn");
}

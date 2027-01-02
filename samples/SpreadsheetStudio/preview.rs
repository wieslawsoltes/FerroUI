//! Saves pictures of the window without a screen.
//!
//! `cargo run -p spreadsheet-studio --no-default-features --features preview --bin spreadsheet-studio-preview -- FOLDER [WORKBOOK]`

use ferroui_base::media::imaging::{BitmapEncoderOptions, PngBitmapEncoderOptions};
use ferroui_base::styling::ThemeVariant;
use ferroui_base::threading::{
    CancellationToken, Dispatcher, DispatcherFrame, DispatcherPriority, DispatcherTimer,
};
use ferroui_controls::{AppBuilder, Application, Window};
use ferroui_controls_spreadsheet::EditorCommand;
use ferroui_openxml_charts::Part;
use ferroui_openxml_diagram::LayoutKind;
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatform, FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions,
    HeadlessUnitTestSession, HeadlessWindowExtensions,
};
use ferroui_platform_integration::{HarfBuzzApplicationExtensions, VelloApplicationExtensions};
use ferroui_spreadsheet_core::control::{ControlInput, ControlKind, FormControl};
use ferroui_spreadsheet_core::drawing::{Anchor, Marker};
use ferroui_spreadsheet_core::edit::{Entry, SlicerTarget};
use ferroui_spreadsheet_core::formula::parse_formula;
use ferroui_spreadsheet_core::pivot::AxisField;
use ferroui_spreadsheet_core::{CellRef, RangeRef};
use ferroui_spreadsheet_xlsx::Source;
use spreadsheet_studio::templates::Template;
use spreadsheet_studio::{theme, Studio};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

/// Lets the application run for a while.
fn run(milliseconds: u64) {
    FerroHeadlessPlatform::force_render_timer_tick(1);
    let frame = DispatcherFrame::new();
    let end = frame.clone();
    let _timer = DispatcherTimer::run_once(
        move || end.set_continue(false),
        Duration::from_millis(milliseconds),
        DispatcherPriority::NORMAL,
    );
    Dispatcher::ui_thread().push_frame(&frame);
}

fn save(window: &Window, path: &Path) {
    run(150);
    let picture = window
        .capture_rendered_frame()
        .expect("a picture of the window");
    let mut file = std::fs::File::create(path).expect("the picture can be created");
    let options = BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default());
    picture
        .save(&mut file, &options)
        .expect("the picture can be written");
}

/// Puts fields into the pivot table of the worksheet.
fn fill_pivot(studio: &Studio) {
    let (session, environment) = (studio.session(), studio.session().environment());
    session.edit("Fields", None, |workbook| {
        let sheet = workbook.active_sheet;
        let Some(table) = workbook.sheet(sheet).and_then(|sheet| sheet.pivots.first()) else {
            return Ok(());
        };
        let name = table.name.clone();
        workbook.change_pivot(sheet, &name, true, &environment, |table, cache| {
            for (field, is_rows) in [(1, true), (0, true)] {
                table.add_to_axis(cache, AxisField::Field(field), is_rows, usize::MAX);
            }
            (2..cache.fields.len().min(5) as u32)
                .for_each(|field| table.add_value(cache, field, usize::MAX));
            Ok(())
        })
    });
}

/// Slicers for two columns of the table, with two items chosen.
fn slice_table(studio: &Studio) {
    let Some((sheet, table)) = studio.session().read_sheet(|_, sheet| {
        let table = sheet.tables.first().expect("the template has a table");
        (sheet.id, table.id)
    }) else {
        return;
    };
    let target = |column: u32| SlicerTarget::Table {
        sheet,
        table,
        column,
    };
    studio.editor().insert_slicers(&[target(0), target(1)]);
    let environment = studio.session().environment();
    studio.session().edit("Slicer", None, |workbook| {
        let name = workbook.slicer_caches[0].name.clone();
        workbook.slice(&name, &[0, 2], false, &environment)
    });
}

/// One form control of each kind, linked with cells beside them.
fn show_controls(studio: &Studio) {
    let sheet = studio.session().active_sheet();
    let formula = |text: &str| parse_formula(text).ok().map(Arc::new);
    studio.session().edit("Controls", None, |workbook| {
        let items = ["Apples", "Cherries", "Pears", "Plums", "Quinces", "Walnuts"];
        for (row, item) in (1..).zip(items) {
            let cell = CellRef::new(row, 9);
            let entry = Entry {
                text: item,
                now: 0.0,
            };
            workbook.enter(sheet, &[RangeRef::cell(cell)], cell, entry)?;
        }
        let places = [
            (112, 24),
            (160, 22),
            (112, 22),
            (22, 44),
            (140, 84),
            (112, 22),
            (200, 96),
            (112, 20),
            (200, 17),
        ];
        for (kind, (row, (width, height))) in ControlKind::ALL
            .into_iter()
            .zip((1..).step_by(5).zip(places))
        {
            let (row, column) = (1 + (row - 1) % 15, 1 + (row - 1) / 15 * 3);
            let mut control = FormControl::new(kind);
            if kind.has_link() {
                control.link = formula(&RangeRef::cell(CellRef::new(row, column + 2)).to_string());
            }
            if kind.has_items() {
                control.source = formula("J2:J7");
            }
            control.is_horizontal = kind == ControlKind::ScrollBar;
            let from = Marker {
                cell: CellRef::new(row, column),
                column_offset: 0,
                row_offset: 0,
            };
            let anchor = Anchor::OneCell {
                from,
                width: width * 9525,
                height: height * 9525,
            };
            let id = workbook.insert_control(sheet, control, anchor)?;
            let input = match kind {
                ControlKind::CheckBox | ControlKind::OptionButton => ControlInput::Press,
                ControlKind::DropDown | ControlKind::ListBox => ControlInput::Items(vec![2]),
                _ => ControlInput::Value(35),
            };
            if kind.has_link() {
                workbook.use_control(sheet, id, &input, &Default::default())?;
            }
        }
        Ok(())
    });
}

fn pictures(folder: &Path, path: Option<&Path>) {
    let studio = Studio::new();
    let shell = studio.shell();
    let open = |name: &str| {
        let mut templates = Template::all().iter();
        let template = templates.find(|template| template.name == name);
        let workbook = template.expect("a template with this name").workbook();
        studio.session().open(workbook, Source::default(), None);
    };
    match path {
        Some(path) => {
            studio.editor().open_path(path);
        }
        None => open("Sales Report"),
    }
    let window = shell.window().clone();
    window.show();
    run(500);
    let ribbon = shell.ribbon().ribbon().clone();
    let tabs = [
        "home",
        "insert",
        "page",
        "formulas",
        "data",
        "review",
        "view",
        "developer",
    ];
    for tab in tabs {
        ribbon.select_tab_id(tab);
        save(&window, &folder.join(format!("{tab}.png")));
    }
    if path.is_none() {
        for template in Template::all() {
            open(template.name);
            let name = template.name.to_lowercase().replace(' ', "-");
            save(&window, &folder.join(format!("template-{name}.png")));
        }
        open("Sales Report");
    }
    let save_tab = |tab: &str| {
        run(60);
        ribbon.select_tab_id(tab);
        save(&window, &folder.join(format!("{tab}.png")));
    };
    let editor = studio.editor();
    // The other views of a worksheet.
    for (command, name) in [
        (EditorCommand::PageBreakView, "view-breaks"),
        (EditorCommand::PageLayoutView, "view-pages"),
    ] {
        editor.execute(command);
        save(&window, &folder.join(format!("{name}.png")));
    }
    editor.execute(EditorCommand::NormalView);
    let select = |cells: &str| {
        let range: RangeRef = cells.parse().expect("the name of a cell or a range");
        studio.session().select(&[range], range.start);
    };
    if path.is_none() {
        select("C5");
        save_tab("table");
        select("I5");
        save_tab("sparkline");
        let charts = studio.session().read_sheet(|_, sheet| {
            let ids = sheet.drawings.iter().map(|drawing| drawing.id);
            ids.collect::<Vec<_>>()
        });
        editor.grid().select_drawings(&charts.unwrap_or_default());
        save_tab("chart-design");
        // A series of the chart, with the pane that formats it.
        editor.grid().select_chart_part(Some(Part::Series {
            group: 0,
            series: 0,
        }));
        editor.execute(EditorCommand::FormatObject);
        save_tab("chart-format");
        editor.grid().select_drawings(&[]);
        editor.execute(EditorCommand::FormatObject);
        editor.insert_diagram(LayoutKind::BasicCycle);
        editor.grid().select_diagram_node(None);
        save_tab("diagram-design");
        editor.execute(EditorCommand::DiagramTextPane);
        editor.grid().select_drawings(&[]);
        editor.insert_shape("roundRect");
        save_tab("shape");
        editor.execute(EditorCommand::SelectionPane);
        save(&window, &folder.join("selection.png"));
        editor.execute(EditorCommand::SelectionPane);
        open("Sales Report");
        select("C5");
        editor.execute(EditorCommand::InsertPivotTable);
        save(&window, &folder.join("pivot-create.png"));
        editor.accept_dialog();
        fill_pivot(&studio);
        save_tab("pivot-analyze");
        save_tab("pivot-design");
        editor.execute(EditorCommand::InsertPivotChart);
        save_tab("pivot-chart");
        open("Sales Report");
        select("C5");
        editor.execute(EditorCommand::InsertSlicer);
        save(&window, &folder.join("slicer-insert.png"));
        editor.close_dialog();
        slice_table(&studio);
        save_tab("slicer");
        open("Blank Workbook");
        show_controls(&studio);
        save_tab("developer-controls");
        open("Sales Report");
        select("B3:F8");
        editor.execute(EditorCommand::InsertChartSheet);
        save_tab("chart-sheet");
        open("Sales Report");
        select("E12");
        editor.execute(EditorCommand::SplitWindow);
        save(&window, &folder.join("view-split.png"));
        editor.execute(EditorCommand::SplitWindow);
        editor.execute(EditorCommand::InsertSheet);
        editor.execute(EditorCommand::InsertSheet);
        editor.execute(EditorCommand::SelectPreviousSheet);
        save(&window, &folder.join("view-group.png"));
        open("Sales Report");
        select("C5");
        editor.execute(EditorCommand::AdvancedFilter);
        save(&window, &folder.join("filter-advanced.png"));
        editor.close_dialog();
        run(60);
    }
    ribbon.set_is_backstage_open(true);
    run(200);
    for page in shell.backstage().pages() {
        shell.backstage().select(&page);
        run(300);
        save(
            &window,
            &folder.join(format!("file-{}.png", page.to_lowercase())),
        );
    }
    ribbon.set_is_backstage_open(false);
    open("Blank Workbook");
    window.close();
}

fn main() {
    let mut arguments = std::env::args_os().skip(1);
    let folder = PathBuf::from(arguments.next().expect("a folder for the pictures"));
    std::fs::create_dir_all(&folder).expect("the folder can be created");
    let path = arguments.next().map(PathBuf::from);
    let session = HeadlessUnitTestSession::start_new(|| {
        AppBuilder::configure::<Application>()
            .with(Rc::new(theme::font_options()))
            .use_vello()
            .use_harfbuzz()
            .use_headless(FerroHeadlessPlatformOptions {
                use_headless_drawing: false,
                ..Default::default()
            })
            .after_setup(|_| {
                let application = Application::current().expect("an application");
                application.set_requested_theme_variant(Some(ThemeVariant::light()));
                theme::install(&application);
            })
    });
    let done = session.dispatch(
        move || pictures(&folder, path.as_deref()),
        CancellationToken::none(),
    );
    done.wait().expect("the pictures are made");
}

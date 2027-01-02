//! The scene after any history of edits and scrolls shows what a new one shows.

use crate::testing::memory::MemoryWindow;
use crate::{Cache, Colors, Overlay, SceneView, SheetScene};
use ferroui_compositor::{CompositionTarget, Compositor};
use ferroui_document_text::TextContext;
use ferroui_geometry::Size;
use ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_openxml::Ns;
use ferroui_openxml_charts::data::WorkbookData;
use ferroui_openxml_charts::edit::{create, series_of_table, SeriesIn};
use ferroui_openxml_charts::{ChartKind, Place};
use ferroui_platform_core::threading::Dispatcher;
use ferroui_platform_core::FerroLocator;
use ferroui_render::Renderer;
use ferroui_rendering_contracts::platform::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};
use ferroui_rendering_contracts::rendering::testing::ManualRenderLoop;
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::conditional::{ConditionKind, ConditionalFormat};
use ferroui_spreadsheet_core::control::{ControlInput, ControlKind, FormControl};
use ferroui_spreadsheet_core::drawing::{Anchor, AnchorBehavior, Drawing, DrawingContent, Marker};
use ferroui_spreadsheet_core::edit::{Arrange, Clear, Document, Entry, Merge, Shift, SlicerTarget};
use ferroui_spreadsheet_core::formula::parse_formula;
use ferroui_spreadsheet_core::problems::ProblemSet;
use ferroui_spreadsheet_core::style::{Border, BorderStyle, Color, Fill, HorizontalAlignment, StyleChange, VerticalAlignment};
use ferroui_spreadsheet_core::worksheet::{Comment, SheetView, ViewMode};
use ferroui_spreadsheet_core::{CalculationEnvironment, SheetId, Workbook};
use ferroui_spreadsheet_xlsx::DrawingObject;
use std::rc::Rc;
use std::sync::Arc;

/// A window with a scene in it.
struct Screen {
    window: Arc<MemoryWindow>,
    target: Rc<CompositionTarget>,
    scene: SheetScene,
}

impl Screen {
    fn close(self) {
        self.target.set_root(None);
        self.target.dispose();
    }
}

pub(crate) struct Host {
    compositor: Rc<Compositor>,
    render_loop: Arc<ManualRenderLoop>,
    pub(crate) renderer: Renderer,
    pub(crate) cache: Rc<Cache>,
}

impl Host {
    pub(crate) fn new() -> Self {
        let renderer = Renderer::new().expect("a renderer without a window");
        let locator = FerroLocator::current_mutable();
        locator.bind::<dyn IFontManagerImpl>().to_constant(renderer.font_manager().clone());
        locator.bind::<dyn ITextShaperImpl>().to_constant(renderer.text_shaper().expect("a shaper").clone());
        locator.bind::<dyn IPlatformRenderInterface>().to_constant(renderer.render_interface().clone());
        let render_loop = ManualRenderLoop::new();
        let compositor = Compositor::standalone(render_loop.clone(), None, None);
        let context = TextContext::new().into();
        let cache = Rc::new(Cache::new(renderer.render_interface().clone(), context, Colors::default()));
        Self { compositor, render_loop, renderer, cache }
    }

    pub(crate) fn cache(&self) -> &Cache {
        &self.cache
    }

    /// Makes the columns of a worksheet 64 pixels wide, as they are with Calibri. The fonts of the
    /// system decide how wide they are otherwise.
    pub(crate) fn even_columns(&self, workbook: &mut Workbook, sheet: SheetId) {
        let width = self.cache.scale(workbook, 1.0, 1.0).column_width(64.0);
        let columns = &mut workbook.sheet_mut(sheet).expect("a worksheet").columns;
        Arc::make_mut(columns).default_size = width;
    }

    fn screen(&self, view: SceneView) -> Screen {
        let window = Arc::new(MemoryWindow::default());
        window.watch(true);
        let surface: Arc<dyn IPlatformRenderSurface> = window.clone();
        let target = self.compositor.create_composition_target(Arc::new(move || vec![surface.clone()]));
        target.set_scaling(view.density);
        target.set_size(view.size);
        target.set_is_enabled(true);
        let mut scene = SheetScene::new(&self.compositor, self.cache.clone());
        target.set_root(Some(scene.root()));
        scene.set_problem_rules(ProblemSet::usual());
        scene.set_view(view);
        Screen { window, target, scene }
    }

    fn picture(&self, screen: &mut Screen) -> Vec<u8> {
        screen.scene.update();
        self.frame();
        screen.window.picture().1
    }

    fn frame(&self) {
        Dispatcher::ui_thread().run_jobs(None);
        self.compositor.commit();
        self.render_loop.tick();
        Dispatcher::ui_thread().run_jobs(None);
    }

    fn save(&self, screen: &Screen, name: &str) {
        let (size, pixels) = screen.window.picture();
        let (width, height) = (size.width as u32, size.height as u32);
        let Ok(bitmap) = self.renderer.create_bitmap_from_rgba(width, height, width as usize * 4, &pixels) else { return };
        let options = ferroui_graphics_contracts::platform::imaging::PngBitmapEncoderOptions::DEFAULT.into();
        if let Ok(mut file) = std::fs::File::create(std::env::temp_dir().join(name)) {
            let _ = bitmap.save(&mut file, &options);
        }
    }
}

/// Numbers that are the same in every run.
struct RandomNumbers(u64);

impl RandomNumbers {
    fn below(&mut self, end: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 24) % u64::from(end)) as u32
    }

    fn cell(&mut self) -> CellRef {
        CellRef::new(self.below(50), self.below(16))
    }

    fn range(&mut self) -> RangeRef {
        let start = self.cell();
        RangeRef::new(start, CellRef::new(start.row + self.below(5), start.column + self.below(3)))
    }
}

fn change(random: &mut RandomNumbers) -> StyleChange {
    let mut change = StyleChange::default();
    match random.below(8) {
        0 => change.bold = Some(true),
        1 => change.fill = Some(Fill::solid(Color::rgb(0xFF_E699))),
        2 => change.horizontal = Some(HorizontalAlignment::Right),
        3 => change.wrap = Some(true),
        4 => change.vertical = Some(VerticalAlignment::Center),
        5 => change.rotation = Some(45),
        6 => {
            let border = Border { style: BorderStyle::Medium, color: Color::rgb(0xC0_0000) };
            (change.left, change.right) = (Some(border), Some(border));
            (change.top, change.bottom) = (Some(border), Some(border));
        }
        _ => change.fill = Some(Fill::default()),
    }
    change
}

/// A drawing of one of the kinds, somewhere on the worksheet.
fn drawing(document: &Document, sheet: SheetId, random: &mut RandomNumbers) -> Drawing {
    let from = Marker { cell: random.cell(), column_offset: i64::from(random.below(9)) * 9525, row_offset: 0 };
    let object = match random.below(5) {
        0 => DrawingObject::of_shape("wedgeRectCallout", "A shape with a text"),
        1 => DrawingObject::connector("bentConnector3", (false, true)),
        2 => DrawingObject::of_shape("ellipse", "x").with_changes(|element| {
            // Its text is that of a cell.
            element.visit_mut(&mut |element| match &*element.local {
                "sp" => element.set_attr(Ns::NONE, "textlink", "A1"),
                "r" => {
                    element.local = "fld".into();
                    element.set_attr(Ns::NONE, "type", "TxLink");
                    element.set_attr(Ns::NONE, "id", "{00000000-0000-0000-0000-000000000000}");
                }
                _ => {}
            });
        }),
        _ => {
            let (workbook, environment) = (document.workbook(), &document.environment);
            let range = RangeRef::new(CellRef::new(0, 0), CellRef::new(8, 2));
            let kind = ChartKind::ALL[random.below(20) as usize];
            let series = series_of_table(WorkbookData { workbook, environment, sheet }, range, kind, SeriesIn::Columns);
            DrawingObject::of_chart(create(kind, &series, Place::Worksheet, workbook.dates))
        }
    };
    let anchor = match random.below(2) {
        0 => Anchor::OneCell { from, width: 2_400_000, height: 1_400_000 },
        _ => {
            let cell = CellRef::new(from.cell.row + 7, from.cell.column + 4);
            Anchor::TwoCells { from, to: Marker { cell, ..from }, behavior: AnchorBehavior::MoveAndSize }
        }
    };
    Drawing {
        id: 0,
        name: "Drawing".into(),
        description: "".into(),
        anchor,
        rotation: [0, 0, 1_800_000, 5_400_000][random.below(4) as usize],
        flip_horizontal: random.below(5) == 0,
        flip_vertical: false,
        is_hidden: false,
        is_locked: true,
        is_printed: true,
        content: DrawingContent::Other(Arc::new(object)),
    }
}

/// A change of the drawings of the worksheet.
fn change_drawings(document: &mut Document, sheet: SheetId, random: &mut RandomNumbers) -> String {
    let drawings = &document.workbook().sheet(sheet).expect("the worksheet is there").drawings;
    let one = (!drawings.is_empty()).then(|| drawings[random.below(drawings.len() as u32) as usize].clone());
    let other = drawing(document, sheet, random);
    let what = random.below(10);
    let places = [random.below(4) as usize, random.below(7) as usize];
    let result = match (what, one) {
        (5 | 6, _) => document.edit("slicer", |book| {
            let table = book.sheet(sheet).and_then(|sheet| sheet.tables.last()).map(|table| table.id).unwrap_or(0);
            let target = SlicerTarget::Table { sheet, table, column: places[0] as u32 };
            let id = book.insert_slicer(sheet, &target, other.anchor)?;
            book.change_drawings(sheet, &[id], |drawing| {
                if let DrawingContent::Slicer(slicer) = &mut drawing.content {
                    Arc::make_mut(slicer).columns = places[1] as u32 / 2;
                }
            })
        }),
        (7, _) => document.edit("slice", |book| {
            let cache = book.slicer_caches.last().map(|cache| cache.name.clone()).unwrap_or_else(|| "".into());
            book.slice(&cache, &places, false, &CalculationEnvironment::default())
        }),
        (1, Some(one)) => document.edit("move", |book| {
            book.change_drawings(sheet, &[one.id], |one| (one.anchor, one.rotation) = (other.anchor, other.rotation))
        }),
        (2, Some(one)) => {
            document.edit("change", |book| book.change_drawings(sheet, &[one.id], |one| one.content = other.content.clone()))
        }
        (3, Some(one)) => document.edit("delete", |book| book.remove_drawings(sheet, &[one.id])),
        (4, Some(one)) => document.edit("order", |book| book.arrange_drawings(sheet, &[one.id], Arrange::ToBack)),
        (8 | 9, _) => document.edit("control", |book| {
            let cell = |by: usize| RangeRef::cell(CellRef::new((places[0] + by) as u32, places[1] as u32));
            let mut control = FormControl::new(ControlKind::ALL[(places[0] + places[1]) % 9]);
            control.link = parse_formula(&cell(0).to_string()).ok().map(Arc::new);
            control.source = parse_formula(&cell(0).union(&cell(5)).to_string()).ok().map(Arc::new);
            let id = book.insert_control(sheet, control, other.anchor)?;
            let input = [ControlInput::Press, ControlInput::Value(7), ControlInput::Items(vec![1])][places[1] % 3].clone();
            book.use_control(sheet, id, &input, &CalculationEnvironment::default())
        }),
        _ => document.edit("insert", |book| book.add_drawing(sheet, other).map(|_| ())),
    };
    format!("drawing {what} {result:?}")
}

/// One step of the history, and what it was.
fn step(document: &mut Document, sheet: SheetId, random: &mut RandomNumbers, has_drawings: bool) -> String {
    if has_drawings && random.below(3) == 0 {
        return change_drawings(document, sheet, random);
    }
    let (range, cell) = (random.range(), random.cell());
    let what = random.below(18);
    let texts = ["7", "-1234.5", "a text that is longer than its cell", "=A1*2", "word", "=SUM(A1:C9)", "TRUE", "one\ntwo"];
    let text = texts[random.below(texts.len() as u32) as usize];
    let count = random.below(4);
    // Some numbers are texts, and some formulas are mistakes.
    let text = match (what, count) {
        (4, 3) => "'12",
        (3, 3) => "=A1*3",
        (2, 3) => "=A1/0",
        _ => text,
    };
    let style = change(random);
    let result = match what {
        0..=4 => document.edit("type", |book| book.enter(sheet, &[RangeRef::cell(cell)], cell, Entry { text, now: 45000.0 })),
        5 => document
            .edit("clear", |book| book.clear(sheet, &[range], Clear { contents: true, formats: count > 1, ..Clear::default() })),
        6..=8 => document.edit("format", |book| book.format(sheet, &[range], &style)),
        9 => document.edit("merge", |book| book.merge(sheet, range, if count == 0 { Merge::None } else { Merge::Center })),
        10 => document.edit("insert", |book| book.insert_cells(sheet, RangeRef::rows(cell.row, cell.row + count), Shift::Rows)),
        11 => {
            document.edit("delete", |book| book.delete_cells(sheet, RangeRef::columns(cell.column, cell.column), Shift::Columns))
        }
        12 => document.edit("height", |book| {
            book.change_rows(sheet, cell.row, cell.row + count, |row| {
                (row.size, row.is_custom_size) = (Some(10.0 + f64::from(count) * 13.0), true);
            })
        }),
        13 => document.edit("width", |book| {
            book.change_columns(sheet, cell.column, cell.column, |column| column.size = Some(3.0 + f64::from(count) * 5.0))
        }),
        14 => document
            .edit("hide", |book| book.change_rows(sheet, cell.row, cell.row + count, |row| row.is_hidden = !row.is_hidden)),
        15 => document.edit("table", |book| {
            let range = RangeRef::new(cell, CellRef::new(cell.row + 5, cell.column + 2));
            book.create_table(sheet, range, true, Some("TableStyleMedium2".into())).map(|_| ())
        }),
        16 => document.edit("rule", |book| {
            let sheet = book.sheet_mut(sheet).expect("the worksheet is there");
            let style = StyleChange { fill: Some(Fill::solid(Color::rgb(0xC6_EFCE))), ..StyleChange::default() };
            let kind = ConditionKind::Top { rank: 2, is_percent: false, is_bottom: false };
            let rule = ConditionalFormat { ranges: vec![range], kind, style, stop_if_true: false, is_pivot: false };
            Arc::make_mut(&mut sheet.conditional_formats).push(rule);
            Ok(())
        }),
        _ => document.edit("comment", |book| {
            let sheet = book.sheet_mut(sheet).expect("the worksheet is there");
            let comment = Comment {
                author: "a".into(),
                text: "b".into(),
                is_visible: count == 0,
                bounds: None,
                thread: Vec::new(),
                is_resolved: false,
            };
            Arc::make_mut(&mut sheet.comments).insert(cell, comment);
            Ok(())
        }),
    };
    if random.below(6) == 0 {
        document.undo();
        return format!("{what} at {cell:?} {range:?} {result:?} and undo");
    }
    format!("{what} at {cell:?} {range:?} {text:?} {count} {style:?} {result:?}")
}

fn check_history(seed: u64, view: impl Fn(&mut SheetView), zoom: f64, density: f64, has_drawings: bool) {
    let _dispatcher = Dispatcher::unit_test_scope();
    let host = Host::new();
    let mut random = RandomNumbers(seed);
    let mut workbook = Workbook::default();
    let sheet = workbook.active_sheet;
    view(&mut workbook.sheet_mut(sheet).expect("a new workbook has a worksheet").view);
    let environment = CalculationEnvironment::default();
    let mut document = Document::new(workbook, environment.clone());
    for _ in 0..40 {
        step(&mut document, sheet, &mut random, has_drawings);
    }
    let size = Size::new(900.0 / density, 600.0 / density);
    let mut settings = SceneView { size, density, zoom, scroll: (0, 0), second_scroll: (0, 0), in_first: (false, false) };
    let mut screen = host.screen(settings);
    screen.scene.set_workbook(document.workbook(), sheet, &environment);
    host.picture(&mut screen);
    for index in 0..60 {
        let what = if random.below(3) == 0 {
            settings.scroll = (i64::from(random.below(400)), i64::from(random.below(700)));
            screen.scene.set_view(settings);
            format!("scroll to {:?}", settings.scroll)
        } else {
            let what = step(&mut document, sheet, &mut random, has_drawings);
            screen.scene.set_workbook(document.workbook(), sheet, &environment);
            what
        };
        let overlay = Overlay { selection: vec![random.range()], active: None, has_fill_handle: true, frames: Vec::new() };
        screen.scene.set_overlay(overlay.clone());
        if random.below(4) == 0 {
            screen.scene.prefetch(3);
        }
        let mut fresh = host.screen(settings);
        fresh.scene.set_workbook(document.workbook(), sheet, &environment);
        fresh.scene.set_overlay(overlay);
        let picture = host.picture(&mut screen);
        if picture != host.picture(&mut fresh) {
            host.save(&screen, "history-is.png");
            host.save(&fresh, "history-should.png");
            panic!("the pictures differ after step {index}: {what}; see history-is.png and history-should.png");
        }
        fresh.close();
    }
    screen.close();
    host.frame();
}

/// The view for a seed, so that the seeds cover frozen panes, both directions and zoom.
fn check_seed(seed: u64, has_drawings: bool, mode: ViewMode) {
    let (zoom, density) = [(1.0, 1.0), (1.0, 1.0), (1.25, 1.0), (0.75, 2.0), (0.4, 1.0)][seed as usize % 5];
    let view = |view: &mut SheetView| {
        view.frozen = [(0, 0), (1, 1), (0, 0), (3, 0)][seed as usize % 4];
        view.right_to_left = seed.is_multiple_of(7);
        view.mode = mode;
    };
    check_history(seed, view, zoom, density, has_drawings);
}

#[test]
fn edits_and_scrolls_leave_the_picture_of_a_new_scene() {
    // Each of these found a mistake once.
    for seed in [106, 116, 192, 212, 542, 632] {
        check_seed(seed, false, ViewMode::Normal);
    }
    for seed in [1, 2, 7] {
        check_seed(seed, true, ViewMode::Normal);
    }
}

#[test]
fn edits_leave_the_pages_of_a_new_scene() {
    for seed in [1, 7] {
        check_seed(seed, true, ViewMode::PageBreakPreview);
        check_seed(seed, true, ViewMode::PageLayout);
    }
}

/// `SEED=1000 cargo test --release -p ferroui-spreadsheet-rendering many -- --ignored`
#[test]
#[ignore = "takes a minute; for changes of the painter or of what an edit draws again"]
fn many_histories() {
    let first = std::env::var("SEED").ok().and_then(|text| text.parse().ok()).unwrap_or(1000);
    (first..first + 50).for_each(|seed| check_seed(seed, false, ViewMode::Normal));
    (first..first + 50).for_each(|seed| check_seed(seed, true, ViewMode::Normal));
    (first..first + 25).for_each(|seed| check_seed(seed, true, ViewMode::PageBreakPreview));
    (first..first + 25).for_each(|seed| check_seed(seed, true, ViewMode::PageLayout));
}

#[test]
fn an_edit_draws_little_again() {
    let _dispatcher = Dispatcher::unit_test_scope();
    let host = Host::new();
    let environment = CalculationEnvironment::default();
    let mut workbook = Workbook::default();
    let sheet = workbook.active_sheet;
    host.even_columns(&mut workbook, sheet);
    let mut document = Document::new(workbook, environment.clone());
    let size = Size::new(1600.0, 1200.0);
    let settings = SceneView { size, density: 1.0, zoom: 1.0, scroll: (0, 0), second_scroll: (0, 0), in_first: (false, false) };
    let mut screen = host.screen(settings);
    screen.scene.set_workbook(document.workbook(), sheet, &environment);
    let all = screen.scene.update().tiles;
    assert!(all >= 6, "{all} tiles");
    let mut enter = |cell: &str, text: &str| {
        let cell: CellRef = cell.parse().expect("an address");
        let entry = Entry { text, now: 45000.0 };
        document.edit("type", |book| book.enter(sheet, &[RangeRef::cell(cell)], cell, entry)).expect("an edit");
        screen.scene.set_workbook(document.workbook(), sheet, &environment);
        screen.scene.update().tiles
    };
    assert_eq!(enter("B3", "1"), 1);
    // A text can flow into the tile beside it.
    assert_eq!(enter("D3", "word"), 1);
    assert_eq!(enter("G3", "reaches the next tile"), 2);
    // A number there stops it, and a formula changes with what it refers to.
    assert_eq!(enter("J3", "5"), 1);
    assert_eq!(enter("B40", "=B3+1"), 1);
    assert_eq!(enter("B3", "2"), 2);
    // The worksheet is the same.
    screen.scene.set_workbook(document.workbook(), sheet, &environment);
    assert_eq!(screen.scene.update(), crate::Work::default());
    screen.close();
}

#[test]
fn a_chart_sheet_shows_its_chart() {
    let _dispatcher = Dispatcher::unit_test_scope();
    let host = Host::new();
    let environment = CalculationEnvironment::default();
    let mut document = Document::new(Workbook::default(), environment.clone());
    let sheet = document.workbook().active_sheet;
    for (row, text) in ["3", "5", "4"].into_iter().enumerate() {
        let cell = CellRef::new(row as u32, 0);
        let done = document.edit("type", |book| book.enter(sheet, &[RangeRef::cell(cell)], cell, Entry { text, now: 0.0 }));
        done.expect("the cell is free");
    }
    let range = RangeRef::new(CellRef::new(0, 0), CellRef::new(2, 0));
    let data = WorkbookData { workbook: document.workbook(), environment: &environment, sheet };
    let series = series_of_table(data, range, ChartKind::ALL[0], SeriesIn::Columns);
    let chart = create(ChartKind::ALL[0], &series, Place::Worksheet, document.workbook().dates);
    let anchor = Anchor::Absolute { x: 0, y: 0, width: 9525, height: 9525 };
    let content = DrawingContent::Other(Arc::new(DrawingObject::of_chart(chart)));
    let moved = document.edit("chart sheet", |book| {
        let id = book.add_drawing(sheet, Drawing::new("Chart", anchor, content))?;
        book.move_to_chart_sheet(sheet, id, "Chart1").map(|_| ())
    });
    moved.expect("the chart moves");
    let chart = document.workbook().active_sheet;
    let size = Size::new(600.0, 400.0);
    let settings = SceneView { size, density: 1.0, zoom: 1.0, scroll: (0, 0), second_scroll: (0, 0), in_first: (false, false) };
    let mut screen = host.screen(settings);
    screen.scene.set_workbook(document.workbook(), chart, &environment);
    let picture = host.picture(&mut screen);
    host.save(&screen, "chart-sheet.png");
    // The chart is as large as the window, and its texts are smaller than on a page of Letter.
    let place = &screen.scene.drawing_places()[0];
    assert_eq!((place.bounds.width, place.bounds.height), (600.0, 400.0));
    assert!((place.size.height - 672.0).abs() < 1.0 && place.size.width > 1000.0);
    assert!(screen.scene.is_chart() && screen.scene.view().is_some_and(|view| view.headings == (0, 0)));
    // As large as its page it is in the middle.
    document.change_view(chart, |view| view.fits_window = false);
    screen.scene.set_workbook(document.workbook(), chart, &environment);
    screen.scene.set_view(SceneView { zoom: 0.5, ..settings });
    assert!(picture != host.picture(&mut screen));
    let bounds = screen.scene.drawing_places()[0].bounds;
    assert_eq!((bounds.x, bounds.y, bounds.width, bounds.height), (69.0, 32.0, 461.0, 336.0));
    host.save(&screen, "chart-sheet-page.png");
    // Another window moves it.
    screen.scene.set_view(SceneView { zoom: 0.5, size: Size::new(700.0, 400.0), ..settings });
    assert_eq!(screen.scene.drawing_places()[0].bounds.x, 119.0);
    screen.close();
    host.frame();
}

//! Workbooks that are embedded in a slide.

use super::{ObjectEditor, ObjectFile, ObjectHost, ObjectPicture};
use crate::commands::EditorCommand;
use crate::export::png_of;
use crate::panes::form::button;
use ferroui_base::media::Color;
use ferroui_base::reactive::Subscription;
use ferroui_base::{Matrix, Rect, Ref, Size};
use ferroui_controls::{Control, ToolTip};
use ferroui_controls_spreadsheet::{
    EditorChrome, EditorCommand as SheetCommand, SessionChange, SpreadsheetEditor, SpreadsheetSession,
};
use ferroui_drawingml::xml::set_child;
use ferroui_openxml::units::pixels_to_emu;
use ferroui_openxml::{Element, Ns, Package};
use ferroui_spreadsheet_core::page::PageSetup;
use ferroui_spreadsheet_core::style::Color as SheetColor;
use ferroui_spreadsheet_core::workbook::PRINT_TITLES;
use ferroui_spreadsheet_core::{CellRef, RangeRef, SheetKind};
use ferroui_spreadsheet_rendering::{
    Cache, Canvas, Colors, DrawingLayer, PageContent, PageOptions, Pages, PrintedSheet, SceneCanvas, SheetLayout,
};
use ferroui_spreadsheet_xlsx::FileFormat;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;

/// What is seen of a worksheet without anything on it: some rows and columns.
const EMPTY: RangeRef = RangeRef { start: CellRef { row: 0, column: 0 }, end: CellRef { row: 7, column: 4 } };
/// The paper that the cells are drawn on, by the number that printers know it by: A3, which is also
/// the most that is seen of a worksheet without a choice.
const PAPER: u32 = 8;
/// The pixels of the picture for each unit, and the most that it has in one direction.
const SCALE: f64 = 3.0;
const MOST_PIXELS: f64 = 4_096.0;
/// How exact the places of cells are on a page, in parts of a pixel.
const DENSITY: f64 = 4.0;

/// The color of the lines between cells.
const GRID: u32 = 0xFFD4_D4D4;

/// What can follow the cells that are shown in the markup of a workbook.
const AFTER_SHOWN: [&str; 8] = [
    "oleSize",
    "customWorkbookViews",
    "pivotCaches",
    "smartTagPr",
    "webPublishing",
    "fileRecoveryPr",
    "webPublishObjects",
    "extLst",
];

pub(super) fn empty_workbook() -> Option<ObjectFile> {
    let data = SpreadsheetSession::new().to_bytes(FileFormat::Workbook).ok()?;
    Some(ObjectFile::new("Worksheet.xlsx", data))
}

/// The cells that programs show of the workbook when it is in another file.
fn shown_in(package: &Package) -> Option<RangeRef> {
    let root = package.part(&package.main_document()?)?.element().ok()?;
    root.child_local("oleSize")?.attr("ref")?.parse().ok()
}

/// The file of a workbook that says which cells are shown of it.
fn with_shown(data: Vec<u8>, shown: RangeRef) -> Option<Vec<u8>> {
    let mut package = Package::open(data).ok()?;
    let uri = package.main_document()?;
    let part = package.part(&uri)?;
    let (content_type, mut root) = (part.content_type().to_owned(), part.element().ok()?);
    let element = Element::new(Ns::X, "oleSize").with_attr("ref", shown.to_string());
    // What is not in the list is before it, where new elements go to the end of those.
    let last = root.elements().position(|child| AFTER_SHOWN[1..].contains(&child.local.as_str()));
    let order: Vec<String> =
        root.elements().take(last.unwrap_or(usize::MAX)).map(|own| own.local.to_string()).collect();
    let order: Vec<&str> =
        order.iter().map(String::as_str).filter(|own| *own != "oleSize").chain(AFTER_SHOWN).collect();
    set_child(&mut root, &order, &["oleSize"], Some(element));
    package.add_part(&uri, &content_type, root.to_part());
    package.save().ok()
}

/// The cells of an embedded workbook.
pub(super) struct Cells {
    session: Rc<SpreadsheetSession>,
    editor: Ref<SpreadsheetEditor>,
    name: RefCell<String>,
    /// The cells that the slide shows, where the file or the user says it.
    shown: Cell<Option<RangeRef>>,
    host: ObjectHost,
    /// Whether what changes comes from opening a file.
    is_opening: Cell<bool>,
    changes: RefCell<Vec<Subscription>>,
    weak: Weak<Self>,
}

impl Cells {
    pub fn open_file(host: &ObjectHost, file: &ObjectFile) -> Option<Rc<Self>> {
        let (session, editor) = (SpreadsheetSession::new(), SpreadsheetEditor::new());
        let this = Rc::new_cyclic(|weak| Self {
            session: Rc::clone(&session),
            editor: editor.clone(),
            name: RefCell::default(),
            shown: Cell::new(None),
            host: host.clone(),
            is_opening: Cell::new(false),
            changes: RefCell::default(),
            weak: Weak::clone(weak),
        });
        if !this.open(file) {
            return None;
        }
        editor.set_chrome(EditorChrome { formula_bar: true, sheet_tabs: true, status_bar: false });
        editor.set_session(Some(&session));
        let weak = Rc::downgrade(&this);
        let grid_lines = Cell::new(this.has_grid_lines());
        let change = session.changed(move |change: SessionChange| {
            let Some(this) = weak.upgrade() else { return };
            // Of the view only the lines between the cells are seen in the slide.
            let has_grid_lines = this.has_grid_lines();
            let is_seen = grid_lines.replace(has_grid_lines) != has_grid_lines;
            if (change.workbook || change.sheet || is_seen) && !this.is_opening.get() {
                this.host.changed();
            }
        });
        let host = host.clone();
        let request = editor.command_requested(move |request| {
            // The workbook has no file of its own.
            let command = match request.command {
                SheetCommand::Save => EditorCommand::Save,
                SheetCommand::SaveAs => EditorCommand::SaveAs,
                SheetCommand::Open => EditorCommand::Open,
                SheetCommand::NewWorkbook => EditorCommand::NewPresentation,
                _ => return,
            };
            request.handle();
            host.execute(command);
        });
        this.changes.borrow_mut().extend([change, request]);
        Some(this)
    }

    fn has_grid_lines(&self) -> bool {
        self.session.read_sheet(|_, sheet| sheet.view.show_grid_lines).unwrap_or_default()
    }

    /// Shows the selected cells in the slide, and nothing else of the worksheet.
    fn show_selected(&self) {
        if !self.editor.grid().finish_edit() {
            return;
        }
        let range = self.session.selection()[0];
        // Of whole rows and columns only what has something is shown.
        let used = self.session.read_sheet(|_, sheet| sheet.cells.used_range_in(range)).flatten();
        let end = used.map_or(range.start, |used| used.end);
        let end = CellRef::new(
            if range.is_whole_columns() { end.row } else { range.end.row },
            if range.is_whole_rows() { end.column } else { range.end.column },
        );
        self.shown.set(Some(RangeRef::new(range.start, end)));
        self.host.changed();
        self.editor.focus_cells();
    }

    /// Draws the cells that the slide shows. Returns their size in pixels at 100 %, and a PNG file.
    fn draw(&self) -> Option<(Size, Vec<u8>)> {
        let (mut workbook, id) = (self.session.workbook(), self.session.active_sheet());
        // The cells are drawn as on a page that is as large as they are.
        workbook.remove_name(PRINT_TITLES, Some(id));
        let sheet = workbook.sheet_mut(id)?;
        let is_empty = sheet.cells.used_range().is_none() && sheet.drawings.is_empty() && sheet.tables.is_empty();
        let shown = self.shown.get().or(is_empty.then_some(EMPTY));
        // The lines are as on the screen, and not as dark as on paper.
        sheet.view.grid_color.get_or_insert(SheetColor::Argb(GRID));
        sheet.page = Arc::new(PageSetup {
            paper_size: if sheet.kind == SheetKind::Chart { PageSetup::default().paper_size } else { PAPER },
            is_landscape: true,
            fit_to: shown.map(|_| (1, 1)),
            margins: [0.0; 6],
            print_grid_lines: sheet.view.show_grid_lines,
            ..PageSetup::default()
        });
        let render = ferroui_base::platform::render_interface();
        let context = self.session.text_context();
        let printed = PrintedSheet { sheet: id, ranges: shown.into_iter().collect() };
        let pages = Pages::new(
            Rc::clone(&render),
            Rc::clone(context),
            DrawingLayer::new(&self.session.source()),
            workbook.clone(),
            self.session.environment(),
            &[printed],
            PageOptions { ignores_print_area: true, ..PageOptions::default() },
        );
        let (page, part) = (pages.page(0)?, pages.scale_of(0)?);
        // The lines at the left and above belong to the cells before.
        let mut area = Rect::from_size(page.size);
        if let PageContent::Cells(range) = &page.content {
            let scale = Cache::new(Rc::clone(&render), Rc::clone(context), Colors::default());
            let layout = SheetLayout::new(workbook.sheet(id)?, scale.scale(&workbook, 1.0, DENSITY));
            let [left, top, right, bottom] = layout.pixels(*range).map(|place| place as f64 / DENSITY);
            let size = Size::new((right - left).max(1.0), (bottom - top).max(1.0));
            let line = 1.0;
            area = Rect::new(-line, -line, size.width + line, size.height + line);
            if layout.is_mirrored {
                area = Rect::new(page.size.width / part - size.width, -line, area.width, area.height);
            }
        }
        let mut canvas = SceneCanvas::new(&*render);
        canvas.push_transform(Matrix::create_scale(1.0 / part, 1.0 / part));
        pages.draw(0, &mut canvas);
        canvas.pop();
        let scene = canvas.finish();
        let scale = SCALE.min(MOST_PIXELS / area.width.max(area.height));
        let data = png_of(area, scale, Color::from_argb(0, 255, 255, 255), |target| scene.draw(target)).ok()?;
        Some((area.size(), data))
    }
}

impl ObjectEditor for Cells {
    fn control(&self) -> Ref<Control> {
        self.editor.clone().upcast()
    }

    fn actions(&self) -> Vec<Ref<Control>> {
        let weak = self.weak.clone();
        let show = button("Show Selected Cells", move || {
            if let Some(this) = weak.upgrade() {
                this.show_selected();
            }
        });
        ToolTip::set_tip(&show, Some(Rc::new("Shows the selected cells in the slide, and no others".to_owned())));
        vec![show.upcast()]
    }

    fn open(&self, file: &ObjectFile) -> bool {
        self.is_opening.set(true);
        let is_open = self.session.open_bytes(file.data.to_vec(), None).is_ok();
        self.is_opening.set(false);
        if is_open {
            self.shown.set(shown_in(self.session.source().package()));
            self.name.borrow_mut().clone_from(&file.name);
        }
        is_open
    }

    fn finish(&self) -> bool {
        self.editor.grid().finish_edit()
    }

    fn file(&self) -> Option<ObjectFile> {
        let source = self.session.source();
        let mut data = self.session.to_bytes(source.format()).ok()?;
        if let Some(shown) = self.shown.get().filter(|shown| shown_in(source.package()) != Some(*shown)) {
            data = with_shown(data, shown)?;
        }
        Some(ObjectFile::new(&self.name.borrow(), data))
    }

    fn picture(&self) -> Option<ObjectPicture> {
        let (size, data) = self.draw()?;
        let size = (pixels_to_emu(size.width), pixels_to_emu(size.height));
        Some(ObjectPicture { data: data.into(), size, is_icon: false })
    }

    fn focus(&self) {
        self.editor.focus_cells();
    }
}

//! The windows of workbooks: what the active worksheet shows.

use crate::excel::failed;
use crate::range::{selection_of, Range};
use crate::sheets::{SheetPlace, Sheets, SheetsKind};
use crate::{application, format, listed, place_of, Book, Excel};
use ferroui_spreadsheet_core::worksheet::{SheetView, Split, ViewMode};
use ferroui_spreadsheet_core::{CellRef, RangeRef, SheetId, SheetKind, Worksheet, MAX_COLUMNS, MAX_ROWS};
use ferroui_visualbasic_runtime::{Call, CallKind, ClassBuilder, Fault, HostObject, Library, Object, Outcome, Value};
use std::any::Any;
use std::rc::Rc;

/// `Windows`: all of them, or that of one workbook. A workbook has one window here.
pub(crate) struct Windows {
    pub excel: Excel,
    pub book: Option<Rc<dyn Book>>,
}

impl HostObject for Windows {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Windows")
    }
}

/// `Window`
pub(crate) struct Window {
    excel: Excel,
    book: Rc<dyn Book>,
}

impl HostObject for Window {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Window")
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        (other as &dyn Any).downcast_ref::<Self>().is_some_and(|other| other.book.id() == self.book.id())
    }
}

/// `Pane`: a part of a window. Here the one that scrolls.
struct Pane(Rc<Window>);

impl HostObject for Pane {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Pane")
    }
}

struct Panes(Rc<Window>);

impl HostObject for Panes {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Panes")
    }
}

pub(crate) fn window_object(excel: &Excel, book: &Rc<dyn Book>) -> Object {
    Object::new(Window { excel: excel.clone(), book: book.clone() })
}

/// What is selected: cells, or drawings.
pub(crate) fn selection(excel: &Excel, book: &Rc<dyn Book>) -> Outcome<Object> {
    let sheet = excel.read(book, |workbook| workbook.active_sheet)?;
    let drawings = book.selected_drawings();
    if !drawings.is_empty() {
        return Ok(crate::shapes::selected(excel, book, sheet, &drawings));
    }
    let place = SheetPlace { excel: excel.clone(), book: book.clone(), id: sheet };
    if place.read(|_, sheet| sheet.kind == SheetKind::Chart)? {
        return Ok(crate::charts::sheet_selection(&place));
    }
    Ok(Object::new(selection_of(excel, book, sheet)?))
}

impl Windows {
    fn books(&self) -> Vec<Rc<dyn Book>> {
        match &self.book {
            Some(book) => vec![book.clone()],
            // The active one is the first.
            None => {
                let (mut books, active) = (self.excel.0.host.books(), self.excel.0.host.active_book());
                if let Some(at) = active.and_then(|active| books.iter().position(|book| book.id() == active.id())) {
                    books[..=at].rotate_right(1);
                }
                books
            }
        }
    }
}

impl Window {
    fn sheet(&self) -> Outcome<SheetId> {
        self.excel.read(&self.book, |workbook| workbook.active_sheet)
    }

    fn read<T>(&self, read: impl FnOnce(&Worksheet) -> T) -> Outcome<T> {
        let found = self.excel.read(&self.book, |workbook| workbook.sheet(workbook.active_sheet).map(read))?;
        found.ok_or_else(|| Fault::error(91))
    }

    fn change(&self, change: impl FnOnce(&mut SheetView)) -> Outcome<()> {
        let sheet = self.sheet()?;
        self.excel.with(&self.book, |document| document.change_view(sheet, change))
    }

    fn clone(&self) -> Rc<Self> {
        Rc::new(Self { excel: self.excel.clone(), book: self.book.clone() })
    }

    /// Scrolls so many rows and columns on.
    fn scroll(&self, rows: i64, columns: i64) -> Outcome<()> {
        self.change(|view| {
            let at = |place: u32, by: i64, first: u32, last: u32| {
                (i64::from(place) + by).clamp(i64::from(first), i64::from(last - 1)) as u32
            };
            let row = at(view.top_left.row, rows, view.frozen.0, MAX_ROWS);
            view.top_left = CellRef::new(row, at(view.top_left.column, columns, view.frozen.1, MAX_COLUMNS));
        })
    }

    /// `SmallScroll([Down], [Up], [ToRight], [ToLeft])` in lines, and `LargeScroll` in windows.
    fn scroll_by(&self, call: &mut Call<'_>, is_large: bool) -> Outcome {
        let mut by = [0i64; 4];
        for (at, by) in by.iter_mut().enumerate() {
            *by = i64::from(call.long_or(at, 0)?);
        }
        let (rows, columns) = if is_large { self.lines()? } else { (1, 1) };
        self.scroll((by[0] - by[1]) * rows, (by[2] - by[3]) * columns)?;
        Ok(Value::TRUE)
    }

    /// The cells that are seen.
    fn visible(&self) -> Outcome<RangeRef> {
        if let Some(range) = self.book.visible_cells() {
            return Ok(range);
        }
        let (width, height) = self.book.window_size();
        let digit = self.book.digit_width();
        self.read(|sheet| {
            let start = sheet.view.top_left;
            let end_of = |first: u32, most: u32, room: f64, size: &dyn Fn(u32) -> f64| {
                let (mut at, mut left) = (first, room * 100.0 / f64::from(sheet.view.zoom.max(10)));
                while at + 1 < most && left > size(at) {
                    left -= size(at);
                    at += 1;
                }
                at
            };
            let row = end_of(start.row, MAX_ROWS, height, &|row| crate::range::row_points(sheet, row, row + 1));
            let column =
                end_of(start.column, MAX_COLUMNS, width, &|column| crate::range::column_points(sheet, digit, column, column + 1));
            RangeRef { start, end: CellRef::new(row, column) }
        })
    }

    fn lines(&self) -> Outcome<(i64, i64)> {
        let seen = self.visible()?;
        Ok((i64::from(seen.end.row - seen.start.row).max(1), i64::from(seen.end.column - seen.start.column).max(1)))
    }

    /// Keeps the rows above and the columns in front of a cell in their place.
    fn freeze(&self, is_frozen: bool) -> Outcome<()> {
        self.change(|view| {
            if !is_frozen {
                view.frozen = (0, 0);
                return;
            }
            let first = view.top_left;
            // A split counts, and otherwise the active cell.
            let cell = match view.split {
                Some(split) => {
                    let (rows, columns) = split_of(view);
                    let behind = |first: u32, count: u32| if count > 0 { first + count } else { 0 };
                    CellRef::new(behind(split.top_left.row, rows), behind(split.top_left.column, columns))
                }
                None => view.active_cell,
            };
            view.split = None;
            view.frozen = (cell.row, cell.column);
            view.top_left = CellRef::new(first.row.max(cell.row), first.column.max(cell.column));
        })
    }

    fn activate_beside(&self, call: &mut Call<'_>, step: isize) -> Outcome {
        let books = self.excel.0.host.books();
        if let Some(at) = books.iter().position(|book| book.id() == self.book.id()) {
            let next = (at as isize + step).rem_euclid(books.len() as isize) as usize;
            crate::workbook::activate(call.machine, &self.excel, &books[next]);
        }
        Ok(Value::TRUE)
    }

    /// Where the window is split, in points from its left and its top.
    fn split_points(&self) -> Outcome<(f64, f64)> {
        let digit = self.book.digit_width();
        self.read(|sheet| {
            let (rows, columns) = sheet.view.frozen;
            if (rows, columns) == (0, 0) {
                return sheet.view.split.map_or((0.0, 0.0), |split| split.at);
            }
            (crate::range::column_points(sheet, digit, 0, columns), crate::range::row_points(sheet, 0, rows))
        })
    }

    fn set_split_points(&self, left: Option<f64>, top: Option<f64>) -> Outcome<()> {
        let known = self.split_points()?;
        let at = (left.unwrap_or(known.0).max(0.0), top.unwrap_or(known.1).max(0.0));
        self.change(|view| {
            view.frozen = (0, 0);
            view.split = (at != (0.0, 0.0)).then_some(Split { at, top_left: view.top_left });
        })
    }

    fn set_split(&self, rows: Option<u32>, columns: Option<u32>) -> Outcome<()> {
        let digit = self.book.digit_width();
        let sizes = self.read(|sheet| {
            let first = sheet.view.top_left;
            let (own_rows, own_columns) = split_of(&sheet.view);
            let (rows, columns) = (rows.unwrap_or(own_rows), columns.unwrap_or(own_columns));
            let height = crate::range::row_points(sheet, first.row, first.row + rows);
            (rows, columns, height, crate::range::column_points(sheet, digit, first.column, first.column + columns))
        })?;
        let (rows, columns, height, width) = sizes;
        self.change(|view| {
            if view.frozen != (0, 0) {
                // The lines of a split move those that are frozen.
                view.frozen = (rows, columns);
                view.top_left = CellRef::new(view.top_left.row.max(rows), view.top_left.column.max(columns));
                return;
            }
            let first = view.top_left;
            let at = (if columns > 0 { width } else { 0.0 }, if rows > 0 { height } else { 0.0 });
            view.split = (rows > 0 || columns > 0).then_some(Split { at, top_left: first });
        })
    }
}

/// The rows and columns in front of the lines that split a window.
pub(crate) fn split_of(view: &SheetView) -> (u32, u32) {
    if view.frozen != (0, 0) {
        return view.frozen;
    }
    let Some(split) = view.split else { return (0, 0) };
    let lines = |size: f64, usual: f64| (size / usual).round() as u32;
    (lines(split.at.1, 15.0), lines(split.at.0, 48.0))
}

/// A flag of the view of the active worksheet.
pub(crate) type Flag = (&'static str, fn(&mut SheetView) -> &mut bool);

pub(crate) const FLAGS: [Flag; 6] = [
    ("DisplayGridlines", |view| &mut view.show_grid_lines),
    ("DisplayHeadings", |view| &mut view.show_headings),
    ("DisplayZeros", |view| &mut view.show_zeros),
    ("DisplayFormulas", |view| &mut view.show_formulas),
    ("DisplayOutline", |view| &mut view.show_outline),
    ("DisplayRightToLeft", |view| &mut view.right_to_left),
];

fn this_of(call: &Call<'_>) -> Outcome<Rc<Window>> {
    let object = call.this.clone().ok_or_else(|| Fault::error(91))?;
    Ok(object.downcast::<Window>().ok_or_else(|| Fault::error(438))?.clone())
}

fn add_view(class: &mut ClassBuilder<'_, Window>) {
    crate::printing::add_to(class, |this| Ok((this.excel.clone(), this.book.clone(), vec![this.sheet()?], Vec::new())));
    for (name, flag) in FLAGS {
        class.member(CallKind::Get, format!("{name} As Boolean"), move |call| {
            Ok(Value::Boolean(this_of(call)?.read(|sheet| *flag(&mut sheet.view.clone()))?))
        });
        class.member(CallKind::Let, format!("{name}(Value As Boolean)"), move |call| {
            let is_set = call.flag(0)?;
            this_of(call)?.change(|view| *flag(view) = is_set)?;
            Ok(Value::Empty)
        });
    }
    class
        .get("Zoom As Variant", |_, this| Ok(Value::Double(f64::from(this.read(|sheet| sheet.view.zoom)?))))
        .set("Zoom(Value)", |call, this| {
            if let Value::Boolean(true) = call.argument(0) {
                // The selection fills the window.
                let (width, height) = this.book.window_size();
                let sheet = this.sheet()?;
                let areas = selection_of(&this.excel, &this.book, sheet)?.areas()?;
                let digit = this.book.digit_width();
                let (wide, high) = this.read(|sheet| {
                    let area = areas[0];
                    let wide = crate::range::column_points(sheet, digit, area.start.column, area.end.column + 1);
                    (wide, crate::range::row_points(sheet, area.start.row, area.end.row + 1))
                })?;
                let zoom = (width / wide.max(1.0)).min(height / high.max(1.0)) * 100.0;
                return this.change(|view| view.zoom = (zoom as u32).clamp(10, 400));
            }
            let zoom = call.number(0)?;
            if !(10.0..=400.0).contains(&zoom) {
                return Err(failed("Unable to set the Zoom property of the Window class"));
            }
            this.change(|view| view.zoom = zoom.round() as u32)
        })
        .get("View As XlWindowView", |_, this| {
            Ok(Value::Long(match this.read(|sheet| sheet.view.mode)? {
                ViewMode::Normal => 1,
                ViewMode::PageBreakPreview => 2,
                ViewMode::PageLayout => 3,
            }))
        })
        .set("View(Value As XlWindowView)", |call, this| {
            let mode = match call.long(0)? {
                1 => ViewMode::Normal,
                2 => ViewMode::PageBreakPreview,
                3 => ViewMode::PageLayout,
                _ => return Err(Fault::argument()),
            };
            this.change(|view| view.set_mode(mode))
        })
        .get("GridlineColor As Long", |_, this| {
            let color = this.excel.read(&this.book, |workbook| {
                let sheet = workbook.sheet(workbook.active_sheet)?;
                workbook.palette.resolve(sheet.view.grid_color?)
            })?;
            Ok(Value::Long(color.map_or(0, format::color_number)))
        })
        .set("GridlineColor(Value As Long)", |call, this| {
            let color = format::color_argument(call, 0)?;
            this.change(|view| view.grid_color = Some(color))
        })
        .set("GridlineColorIndex(Value As XlColorIndex)", |call, this| {
            let color = format::color_of_index(call.long(0)?)?;
            this.change(|view| view.grid_color = color)
        })
        .get("FreezePanes As Boolean", |_, this| Ok(Value::Boolean(this.read(|sheet| sheet.view.frozen != (0, 0))?)))
        .set("FreezePanes(Value As Boolean)", |call, this| this.freeze(call.flag(0)?))
        .get("Split As Boolean", |_, this| {
            Ok(Value::Boolean(this.read(|sheet| sheet.view.frozen != (0, 0) || sheet.view.split.is_some())?))
        })
        .set("Split(Value As Boolean)", |call, this| {
            if !call.flag(0)? {
                return this.change(|view| {
                    view.frozen = (0, 0);
                    view.split = None;
                });
            }
            let (active, first) = this.read(|sheet| (sheet.view.active_cell, sheet.view.top_left))?;
            this.set_split(Some(active.row.saturating_sub(first.row)), Some(active.column.saturating_sub(first.column)))
        })
        .get("SplitRow As Long", |_, this| Ok(Value::Long(this.read(|sheet| split_of(&sheet.view).0)? as i32)))
        .set("SplitRow(Value As Long)", |call, this| this.set_split(Some(call.long(0)?.max(0) as u32), None))
        .get("SplitColumn As Long", |_, this| Ok(Value::Long(this.read(|sheet| split_of(&sheet.view).1)? as i32)))
        .set("SplitColumn(Value As Long)", |call, this| this.set_split(None, Some(call.long(0)?.max(0) as u32)))
        .get("SplitHorizontal As Double", |_, this| Ok(Value::Double(this.split_points()?.0)))
        .set("SplitHorizontal(Value As Double)", |call, this| this.set_split_points(Some(call.number(0)?), None))
        .get("SplitVertical As Double", |_, this| Ok(Value::Double(this.split_points()?.1)))
        .set("SplitVertical(Value As Double)", |call, this| this.set_split_points(None, Some(call.number(0)?)));
}

fn add_places(class: &mut ClassBuilder<'_, Window>) {
    class
        .get("ScrollRow As Long", |_, this| Ok(Value::Long(this.read(|sheet| sheet.view.top_left.row)? as i32 + 1)))
        .set("ScrollRow(Value As Long)", |call, this| {
            let row = call.long(0)? - 1;
            this.scroll(i64::from(row) - i64::from(this.read(|sheet| sheet.view.top_left.row)?), 0)
        })
        .get("ScrollColumn As Long", |_, this| Ok(Value::Long(this.read(|sheet| sheet.view.top_left.column)? as i32 + 1)))
        .set("ScrollColumn(Value As Long)", |call, this| {
            let column = call.long(0)? - 1;
            this.scroll(0, i64::from(column) - i64::from(this.read(|sheet| sheet.view.top_left.column)?))
        })
        .function("SmallScroll([Down], [Up], [ToRight], [ToLeft]) As Variant", |call, this| this.scroll_by(call, false))
        .function("LargeScroll([Down], [Up], [ToRight], [ToLeft]) As Variant", |call, this| this.scroll_by(call, true))
        .get("VisibleRange As Range", |_, this| {
            Ok(this.excel.range_object(&this.book, this.sheet()?, vec![this.visible()?]).into())
        })
        .get("ActiveCell As Range", |_, this| {
            let (sheet, cell) = (this.sheet()?, this.read(|sheet| sheet.view.active_cell)?);
            Ok(this.excel.range_object(&this.book, sheet, vec![RangeRef::cell(cell)]).into())
        })
        .get("RangeSelection As Range", |_, this| Ok(Object::new(selection_of(&this.excel, &this.book, this.sheet()?)?).into()))
        .get("Selection As Object", |_, this| Ok(selection(&this.excel, &this.book)?.into()))
        .get("ActiveSheet As Object", |_, this| Ok(this.excel.sheet_object(&this.book, this.sheet()?).into()))
        .get("ActiveChart As Chart", |_, this| crate::charts::active_chart(&this.excel, &this.book))
        .get("SelectedSheets As Sheets", |_, this| {
            let chosen = this.excel.read(&this.book, |workbook| match workbook.grouped_sheets() {
                group if group.is_empty() => vec![workbook.active_sheet],
                group => group,
            })?;
            let (excel, book) = (this.excel.clone(), this.book.clone());
            Ok(Object::new(Sheets { excel, book, kind: SheetsKind::All, chosen: Some(chosen) }).into())
        })
        .method("ScrollIntoView(Left As Long, Top As Long, Width As Long, Height As Long, [Start])", |_, _| Ok(()))
        .get("Panes As Panes", |_, this| Ok(Object::new(Panes(this.clone())).into()))
        .get("ActivePane As Pane", |_, this| Ok(Object::new(Pane(this.clone())).into()));
}

/// What windows have that is the same for all here: what is read, and what can be written without
/// an effect.
const KEPT: [(&str, &str, i32); 13] = [
    ("WindowState", "XlWindowState", -4137),
    ("DisplayHorizontalScrollBar", "Boolean", 1),
    ("DisplayVerticalScrollBar", "Boolean", 1),
    ("DisplayWorkbookTabs", "Boolean", 1),
    ("DisplayRuler", "Boolean", 1),
    ("DisplayWhitespace", "Boolean", 1),
    ("TabRatio", "Double", 0),
    ("Visible", "Boolean", 1),
    ("EnableResize", "Boolean", 1),
    ("Left", "Double", 0),
    ("Top", "Double", 0),
    ("AutoFilterDateGrouping", "Boolean", 1),
    ("WindowNumber", "Long", 1),
];

pub(crate) fn add(library: &mut Library) {
    library.class::<Windows>("Windows", |class| {
        crate::common(class, |this| &this.excel, |this| application::object(&this.excel));
        class
            .get("Count As Long", |_, this| Ok(Value::Long(this.books().len() as i32)))
            .get("Item(Index) As Window", |call, this| {
                let books = this.books();
                let at = place_of(call, 0, books.len(), |at| books[at].name())?;
                Ok(window_object(&this.excel, &books[at]).into())
            })
            .is_default()
            .function("Arrange([ArrangeStyle As XlArrangeStyle], [ActiveWorkbook], [SyncHorizontal], [SyncVertical])", |_, _| {
                Ok(Value::TRUE)
            })
            .items(|_, this| Ok(listed(this.books().iter().map(|book| window_object(&this.excel, book).into()).collect())));
    });
    library.class::<Window>("Window", |class| {
        crate::common(class, |this| &this.excel, |this| this.excel.book_object(&this.book));
        add_view(class);
        add_places(class);
        crate::keep(class, &KEPT, |call| Ok(this_of(call)?.excel.clone()));
        class
            .get("Caption As Variant", |_, this| {
                let caption = this.excel.0.appearance.borrow().caption.clone();
                Ok(Value::text(caption.unwrap_or_else(|| this.book.name())))
            })
            .set("Caption(Value)", |_, _| Ok(()))
            .get("Index As Long", |_, this| {
                let windows = Windows { excel: this.excel.clone(), book: None }.books();
                let at = windows.iter().position(|book| book.id() == this.book.id());
                Ok(Value::Long(at.map_or(1, |at| at as i32 + 1)))
            })
            .get("Width As Double", |_, this| Ok(Value::Double(this.book.window_size().0)))
            .set("Width(Value As Double)", |_, _| Ok(()))
            .get("Height As Double", |_, this| Ok(Value::Double(this.book.window_size().1)))
            .set("Height(Value As Double)", |_, _| Ok(()))
            .get("UsableWidth As Double", |_, this| Ok(Value::Double(this.book.window_size().0)))
            .get("UsableHeight As Double", |_, this| Ok(Value::Double(this.book.window_size().1)))
            .get("Type As XlWindowType", |_, _| Ok(Value::Long(1)))
            .get("Hwnd As Long", |_, _| Ok(Value::Long(0)))
            .function("ActivateNext As Variant", |call, this| this.activate_beside(call, 1))
            .function("ActivatePrevious As Variant", |call, this| this.activate_beside(call, -1))
            .function("ScrollWorkbookTabs([Sheets], [Position]) As Variant", |_, _| Ok(Value::TRUE))
            .function("Activate As Variant", |call, this| {
                crate::workbook::activate(call.machine, &this.excel, &this.book);
                Ok(Value::TRUE)
            })
            .function("Close([SaveChanges], [FileName], [RouteWorkbook]) As Boolean", |call, this| {
                crate::workbook::close(call, &this.excel, &this.book)
            });
    });
    library.class::<Panes>("Panes", |class| {
        crate::common(class, |this| &this.0.excel, |this| window_object(&this.0.excel, &this.0.book));
        class
            .get("Count As Long", |_, this| {
                let (rows, columns) = this.0.read(|sheet| split_of(&sheet.view))?;
                Ok(Value::Long(i32::from(rows > 0) + i32::from(columns > 0) * (1 + i32::from(rows > 0)) + 1))
            })
            .get("Item(Index As Long) As Pane", |_, this| Ok(Object::new(Pane(this.0.clone())).into()))
            .is_default();
    });
    library.class::<Pane>("Pane", |class| {
        crate::common(class, |this| &this.0.excel, |this| window_object(&this.0.excel, &this.0.book));
        class
            .get("Index As Long", |_, _| Ok(Value::Long(1)))
            .function("Activate As Boolean", |_, _| Ok(Value::TRUE))
            .get("ScrollRow As Long", |_, this| Ok(Value::Long(this.0.read(|sheet| sheet.view.top_left.row)? as i32 + 1)))
            .set("ScrollRow(Value As Long)", |call, this| {
                let row = i64::from(call.long(0)? - 1);
                this.0.scroll(row - i64::from(this.0.read(|sheet| sheet.view.top_left.row)?), 0)
            })
            .get("ScrollColumn As Long", |_, this| Ok(Value::Long(this.0.read(|sheet| sheet.view.top_left.column)? as i32 + 1)))
            .set("ScrollColumn(Value As Long)", |call, this| {
                let column = i64::from(call.long(0)? - 1);
                this.0.scroll(0, column - i64::from(this.0.read(|sheet| sheet.view.top_left.column)?))
            })
            .function("SmallScroll([Down], [Up], [ToRight], [ToLeft]) As Variant", |call, this| this.0.scroll_by(call, false))
            .function("LargeScroll([Down], [Up], [ToRight], [ToLeft]) As Variant", |call, this| this.0.scroll_by(call, true))
            .get("VisibleRange As Range", |_, this| {
                let window = &this.0;
                Ok(Object::new(Range::new(&window.excel, &window.book, window.sheet()?, vec![window.visible()?])).into())
            });
    });
}

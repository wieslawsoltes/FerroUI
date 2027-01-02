//! `Table` with its rows, columns, cells and borders

use crate::place::SheetPlace;
use crate::powerpoint::{failed, only_for, out_of_range};
use crate::shapes::{Area, Shape, ShapeOf};
use crate::{application, common, count, emu, host_object, listed, this, Member, PowerPoint, LIBRARY};
use ferroui_drawingml::color::{ColorBase, ColorMap, DrawingColor, SchemeColor};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::properties::{ShapeProperties, ShapeStyle, Styled, ThemeContext};
use ferroui_drawingml::table::{
    BuiltInStyle, CellRange, PartBorders, Table, TableCell, TablePart, TableProperties, TableStyle, Themed,
};
use ferroui_drawingml::theme::Theme;
use ferroui_drawingml::transform::Transform2D;
use ferroui_openxml::units::pixels_to_emu;
use ferroui_presentation::edit::{Editor, Selection};
use ferroui_presentation::model::{ShapeContent, SheetContext};
use ferroui_visualbasic_host::drawing::{DrawnObject, LineFormat};
use ferroui_visualbasic_runtime::{CallKind, ClassBuilder, Fault, Library, Object, Outcome, Value};
use std::rc::Rc;
use std::sync::Arc;

/// Medium Style 2 - Accent 1, which a new table has.
pub(crate) const USUAL_STYLE: &str = "{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}";

/// `Table`
#[derive(Clone)]
struct TableObject(Shape);
host_object!(TableObject, "Table", |this, other| this.0.of == other.0.of && this.0.place.is(&other.0.place));

/// Which of the lists of a table, or which member of them.
macro_rules! of_table {
    ($($(#[$meta:meta])* $type:ident { $($field:ident: $of:ty),* } $name:literal;)*) => {
        $(
            $(#[$meta])*
            #[derive(Clone)]
            struct $type {
                table: TableObject,
                $($field: $of,)*
            }
            host_object!($type, $name);

            impl Member for $type {
                fn app(&self) -> &PowerPoint {
                    self.table.app()
                }

                fn parent(&self) -> Object {
                    Object::new(self.table.clone())
                }
            }
        )*
    };
}
of_table! {
    /// `Rows` or `Columns`
    Rows {} "Rows";
    Columns {} "Columns";
    Row { at: usize } "Row";
    Column { at: usize } "Column";
    /// `CellRange`: the cells of a row or of a column.
    Cells { range: CellRange } "CellRange";
    Cell { row: usize, column: usize } "Cell";
    Borders { range: CellRange } "Borders";
    TableStyleObject {} "TableStyle";
    TableBackground {} "TableBackground";
}

impl Member for TableObject {
    fn app(&self) -> &PowerPoint {
        self.0.app()
    }

    fn parent(&self) -> Object {
        Object::new(self.0.clone())
    }
}

pub(crate) fn object(shape: &Shape) -> Outcome<Object> {
    let object = TableObject(shape.clone());
    object.get()?;
    Ok(Object::new(object))
}

impl TableObject {
    fn get(&self) -> Outcome<Arc<Table>> {
        match &self.0.get()?.content {
            ShapeContent::Table(table) => Ok(Arc::clone(table)),
            _ => Err(only_for("a table")),
        }
    }

    /// Runs commands of the editor with cells selected.
    fn edit<T>(&self, range: CellRange, work: impl FnOnce(&mut Editor) -> T) -> Outcome<T> {
        self.0.place.with_selection(Selection::cells(self.0.id()?, range), work)
    }

    fn change_properties(&self, change: impl FnOnce(&mut TableProperties)) -> Outcome<()> {
        self.edit(CellRange::cell(0, 0), |editor| editor.change_table_properties(change)).map(drop)
    }

    fn size(&self) -> Outcome<(usize, usize)> {
        let table = self.get()?;
        Ok((table.rows.len(), table.columns.len()))
    }

    fn cell(&self, row: i32, column: i32) -> Outcome<Cell> {
        let (rows, columns) = self.size()?;
        let at = |index: i32, count: usize| usize::try_from(index - 1).ok().filter(|at| *at < count);
        let found = at(row, rows).zip(at(column, columns));
        let (row, column) = found.ok_or_else(|| failed("Table.Cell : Invalid request.  The cell does not exist."))?;
        Ok(Cell { table: self.clone(), row, column })
    }

    /// The height of a row as it is seen, in EMU.
    fn row_height(&self, row: usize) -> Outcome<i64> {
        let range = CellRange { row, column: 0, rows: 1, columns: 1 };
        let height = self.0.laid(|laid| laid.table.as_ref().map(|table| table.range_bounds(range).height))?;
        height.map(pixels_to_emu).ok_or_else(|| only_for("a table"))
    }

    fn set_row_height(&self, row: usize, height: i64) -> Outcome<()> {
        self.edit(CellRange::cell(row, 0), |editor| editor.set_row_height(row, height)).map(drop)
    }

    fn set_column_width(&self, column: usize, width: i64) -> Outcome<()> {
        self.edit(CellRange::cell(0, column), |editor| editor.move_column_line(column, width, false)).map(drop)
    }
}

/// Where a cell is on the sheet. One that others are merged with has the room of all of them.
pub(crate) fn cell_frame(shape: &Shape, row: usize, column: usize) -> Outcome<Transform2D> {
    let whole = Shape { of: ShapeOf::Shape(shape.id()?), ..shape.clone() };
    let bounds = whole.laid(|laid| laid.table.as_ref().and_then(|table| Some(table.cell(row, column)?.bounds)))?;
    let bounds = bounds.ok_or_else(|| failed("The cell does not exist."))?;
    let mut frame = whole.frame()?;
    frame.bounds.x += pixels_to_emu(bounds.x);
    frame.bounds.y += pixels_to_emu(bounds.y);
    (frame.bounds.width, frame.bounds.height) = (pixels_to_emu(bounds.width), pixels_to_emu(bounds.height));
    Ok(frame)
}

/// Another size of a cell, which its row and its column take.
pub(crate) fn set_area(shape: &Shape, area: Area) -> Outcome<()> {
    let ShapeOf::Cell(id, row, column) = shape.of else { return Err(only_for("a cell")) };
    let (old, table) = (shape.area()?, TableObject(Shape::new(&shape.place, id)));
    if area.height != old.height {
        table.set_row_height(row, emu(area.height))?;
    }
    if area.width != old.width {
        table.set_column_width(column, emu(area.width))?;
    }
    Ok(())
}

/// What a style of tables says of a cell, from the part that counts most.
fn of_style<T>(
    style: &TableStyle,
    table: &Table,
    cell: (usize, usize),
    read: impl Fn(&ferroui_drawingml::table::PartStyle, [(usize, usize); 2]) -> Option<T>,
) -> Option<T> {
    let size = (table.rows.len(), table.columns.len());
    TablePart::ORDER.iter().rev().find_map(|part| {
        let region = part.region(&table.properties, size, cell)?;
        read(style.part(*part)?, region)
    })
}

/// The fill that the style of its table gives a cell.
pub(crate) fn fill_of_style(
    style: &TableStyle,
    table: &Table,
    cell: (usize, usize),
    context: &SheetContext,
) -> Option<Fill> {
    let theme = ThemeContext { theme: &context.theme, map: &context.colors };
    let fill = of_style(style, table, cell, |part, _| part.fill.as_ref().and_then(|fill| fill.resolve(theme)))?;
    let Styled { mut value, placeholder } = fill;
    if let Fill::Solid(color) = &mut value {
        own_color(color, placeholder);
    }
    Some(value)
}

/// A style gives the color of its reference another name, which means nothing without the style.
fn own_color(color: &mut DrawingColor, placeholder: Option<ferroui_drawingml::color::Rgba>) {
    if let (ColorBase::Scheme(SchemeColor::Placeholder), Some(known)) = (&color.base, placeholder) {
        color.base = ColorBase::Rgb(known.to_color().to_uint32() & 0xFF_FFFF);
    }
}

/// A side of a cell, as a number of `PpBorderType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Top,
    Left,
    Bottom,
    Right,
    Falling,
    Rising,
}

impl Side {
    const ALL: [Self; 6] = [Self::Top, Self::Left, Self::Bottom, Self::Right, Self::Falling, Self::Rising];

    /// The line that the cell itself gives.
    fn own(self, cell: &TableCell) -> Option<Line> {
        let borders = &cell.properties.as_ref()?.borders;
        match self {
            Self::Top => borders.top.clone(),
            Self::Left => borders.left.clone(),
            Self::Bottom => borders.bottom.clone(),
            Self::Right => borders.right.clone(),
            Self::Falling => borders.falling.clone(),
            Self::Rising => borders.rising.clone(),
        }
    }

    /// The line that a part of a style gives a cell: one around the part, or one between its cells.
    fn of_part(
        self,
        borders: &PartBorders,
        [rows, columns]: [(usize, usize); 2],
        cell: (usize, usize),
    ) -> Option<&Themed<Line>> {
        let pick = |is_edge, edge, inside| if is_edge { edge } else { inside };
        let (row, column) = cell;
        let line: &Option<Themed<Line>> = match self {
            Self::Top => pick(row == rows.0, &borders.top, &borders.inside_horizontal),
            Self::Bottom => pick(row + 1 == rows.1, &borders.bottom, &borders.inside_horizontal),
            Self::Left => pick(column == columns.0, &borders.left, &borders.inside_vertical),
            Self::Right => pick(column + 1 == columns.1, &borders.right, &borders.inside_vertical),
            Self::Falling => &borders.falling,
            Self::Rising => &borders.rising,
        };
        line.as_ref()
    }

    /// The cell on the other side with the same line.
    fn neighbor(self, (row, column): (usize, usize)) -> Option<(Self, (usize, usize))> {
        Some(match self {
            Self::Top => (Self::Bottom, (row.checked_sub(1)?, column)),
            Self::Left => (Self::Right, (row, column.checked_sub(1)?)),
            Self::Bottom => (Self::Top, (row + 1, column)),
            Self::Right => (Self::Left, (row, column + 1)),
            Self::Falling | Self::Rising => return None,
        })
    }
}

/// One side of some cells, for the object that all lines have.
struct Border {
    table: TableObject,
    range: CellRange,
    side: Side,
}

impl Border {
    /// The first cell that has the line.
    fn cells(&self) -> Vec<(usize, usize)> {
        let (rows, columns) = (self.range.row_range(), self.range.column_range());
        let (rows, columns) = match self.side {
            Side::Top => (rows.start..rows.start + 1, columns),
            Side::Bottom => (rows.end - 1..rows.end, columns),
            Side::Left => (rows, columns.start..columns.start + 1),
            Side::Right => (rows, columns.end - 1..columns.end),
            Side::Falling | Side::Rising => (rows, columns),
        };
        rows.flat_map(|row| columns.clone().map(move |column| (row, column))).collect()
    }

    fn line(&self) -> Outcome<Option<Line>> {
        let (table, context) = (self.table.get()?, self.table.0.place.context()?);
        let cell = self.cells()[0];
        let own = |side: Side, (row, column): (usize, usize)| side.own(table.cell(row, column)?);
        let line = own(self.side, cell).or_else(|| {
            let (side, other) = self.side.neighbor(cell)?;
            own(side, other)
        });
        let of_table = || {
            let style = context.table_styles.of(&table.properties)?;
            let theme = ThemeContext { theme: &context.theme, map: &context.colors };
            let found = of_style(&style, &table, cell, |part, region| {
                self.side.of_part(part.borders.as_ref()?, region, cell)?.resolve(theme)
            })?;
            let Styled { mut value, placeholder } = found;
            if let Some(Fill::Solid(color)) = &mut value.fill {
                own_color(color, placeholder);
            }
            Some(value)
        };
        Ok(line.or_else(of_table))
    }
}

impl DrawnObject for Border {
    fn library(&self) -> &'static str {
        LIBRARY
    }

    fn application(&self) -> Object {
        application::object(self.table.app())
    }

    fn parent(&self) -> Object {
        Object::new(Borders { table: self.table.clone(), range: self.range })
    }

    fn theme(&self) -> Outcome<(Rc<Theme>, ColorMap)> {
        self.table.0.theme()
    }

    fn properties(&self) -> Outcome<(ShapeProperties, Option<ShapeStyle>)> {
        Ok((ShapeProperties { line: self.line()?.map(Arc::new), ..ShapeProperties::default() }, None))
    }

    fn change(&self, change: &mut dyn FnMut(&mut ShapeProperties)) -> Outcome<()> {
        let (mut own, _) = self.properties()?;
        change(&mut own);
        let Some(line) = own.line else { return Ok(()) };
        let mut line = Line::clone(&line);
        // A line that gets a width or a color is there then.
        line.width = line.width.or(Some(12_700));
        line.fill = line.fill.take().or(Some(Fill::Solid(DrawingColor::rgb(0))));
        let (cells, side) = (self.cells(), self.side);
        self.table.0.change_shape(|shape| {
            let ShapeContent::Table(table) = &mut shape.content else { return };
            let table = Arc::make_mut(table);
            let mut set = |side: Side, (row, column): (usize, usize)| {
                let Some(cell) = table.cell_mut(row, column) else { return };
                let borders = &mut cell.properties_mut().borders;
                let slot = match side {
                    Side::Top => &mut borders.top,
                    Side::Left => &mut borders.left,
                    Side::Bottom => &mut borders.bottom,
                    Side::Right => &mut borders.right,
                    Side::Falling => &mut borders.falling,
                    Side::Rising => &mut borders.rising,
                };
                *slot = Some(line.clone());
            };
            for cell in cells {
                set(side, cell);
                // Both cells at a line say the same of it.
                if let Some((side, other)) = side.neighbor(cell) {
                    set(side, other);
                }
            }
        })
    }
}

fn add_flags(class: &mut ClassBuilder<'_, TableObject>) {
    type Flag = fn(&mut TableProperties) -> &mut bool;
    let flags: [(&str, Flag); 6] = [
        ("FirstRow", |own| &mut own.first_row),
        ("FirstCol", |own| &mut own.first_column),
        ("LastRow", |own| &mut own.last_row),
        ("LastCol", |own| &mut own.last_column),
        ("HorizBanding", |own| &mut own.banded_rows),
        ("VertBanding", |own| &mut own.banded_columns),
    ];
    for (name, flag) in flags {
        class.member(CallKind::Get, format!("{name} As Boolean"), move |call| {
            let mut own = this::<TableObject>(call)?.get()?.properties.clone();
            Ok(Value::Boolean(*flag(&mut own)))
        });
        class.member(CallKind::Let, format!("{name}(Value As Boolean)"), move |call| {
            let is_on = call.flag(0)?;
            this::<TableObject>(call)?.change_properties(|own| *flag(own) = is_on).map(|()| Value::Empty)
        });
    }
}

fn add_table(library: &mut Library) {
    library.class::<TableObject>("Table", |class| {
        common(class);
        add_flags(class);
        class
            .function("Cell(Row As Long, Column As Long) As Cell", |call, this| {
                Ok(Object::new(this.cell(call.long(0)?, call.long(1)?)?).into())
            })
            .get("Rows As Rows", |_, this| Ok(Object::new(Rows { table: this.clone() }).into()))
            .get("Columns As Columns", |_, this| Ok(Object::new(Columns { table: this.clone() }).into()))
            .get("Style As TableStyle", |_, this| Ok(Object::new(TableStyleObject { table: this.clone() }).into()))
            .get("Background As TableBackground", |_, this| {
                Ok(Object::new(TableBackground { table: this.clone() }).into())
            })
            .method("ApplyStyle([StyleID As String], [SaveFormatting As Boolean = False])", |call, this| {
                let style = call.optional_text(0)?.unwrap_or_else(|| USUAL_STYLE.into());
                let (rows, columns) = this.size()?;
                let (all, keeps) = (CellRange { row: 0, column: 0, rows, columns }, call.flag_or(1, false)?);
                this.edit(all, |editor| editor.set_table_style(&style.to_str(), !keeps)).map(drop)
            })
            .method("ScaleProportionally(scale As Single)", |call, this| {
                let scale = call.number(0)?;
                if scale <= 0.0 {
                    return Err(Fault::argument());
                }
                let mut area = this.0.area()?;
                (area.width, area.height) = (area.width * scale, area.height * scale);
                this.0.set_area(area)
            })
            .get("TableDirection As PpDirection", |_, this| {
                Ok(Value::Long(if this.get()?.properties.right_to_left { 2 } else { 1 }))
            })
            .set("TableDirection(Value As PpDirection)", |call, this| {
                let is_right_to_left = call.long(0)? == 2;
                this.change_properties(|own| own.right_to_left = is_right_to_left)
            })
            .get("AlternativeText As String", |_, this| {
                Ok(Value::text(this.0.get()?.description.as_deref().unwrap_or_default()))
            })
            .set("AlternativeText(Value As String)", |call, this| {
                let text = call.string(0)?;
                this.0.change_shape(|shape| shape.description = Some(text.as_str().into()))
            })
            .get("Title As String", |_, this| Ok(Value::text(this.0.get()?.title.as_deref().unwrap_or_default())))
            .set("Title(Value As String)", |call, this| {
                let text = call.string(0)?;
                this.0.change_shape(|shape| shape.title = Some(text.as_str().into()))
            });
    });
    library.class::<TableStyleObject>("TableStyle", |class| {
        fn id(this: &TableStyleObject) -> Outcome<String> {
            Ok(this.table.get()?.properties.style.as_ref().map(ToString::to_string).unwrap_or_default())
        }
        common(class);
        class.get("Id As String", |_, this| Ok(Value::text(id(this)?))).get("Name As String", |_, this| {
            let id = id(this)?;
            let own = this.table.0.place.context()?.table_styles.find(&id).map(|style| style.name.to_string());
            Ok(Value::text(own.or_else(|| BuiltInStyle::find(&id).map(BuiltInStyle::name)).unwrap_or_default()))
        });
    });
    library.class::<TableBackground>("TableBackground", |class| {
        common(class);
    });
}

/// `Item`, `Count` and `For Each` of a list.
fn add_list<T: Member>(
    class: &mut ClassBuilder<'_, T>,
    collection: &'static str,
    member: &'static str,
    size: fn(&T) -> Outcome<usize>,
    item: fn(&T, usize) -> Object,
) {
    common(class);
    class.member(CallKind::Method, format!("Item(Index As Long) As {member}"), move |call| {
        let (index, this) = (call.long(0)?, this::<T>(call)?);
        let all = size(this)?;
        let at = usize::try_from(index - 1).ok().filter(|at| *at < all);
        Ok(item(this, at.ok_or_else(|| out_of_range(collection, index, all))?).into())
    });
    class.is_default();
    class.member(CallKind::Get, "Count As Long", move |call| Ok(count(size(this::<T>(call)?)?)));
}

fn add_rows(library: &mut Library) {
    library.class::<Rows>("Rows", |class| {
        add_list(
            class,
            "Rows",
            "Row",
            |this| Ok(this.table.size()?.0),
            |this, at| Object::new(Row { table: this.table.clone(), at }),
        );
        class
            .items(|_, this| {
                let all = 0..this.table.size()?.0;
                Ok(listed(all.map(|at| Object::new(Row { table: this.table.clone(), at }).into()).collect()))
            })
            .function("Add([BeforeRow As Long = -1]) As Row", |call, this| {
                let (before, count) = (call.long_or(0, -1)?, this.table.size()?.0);
                let at = usize::try_from(before - 1).ok().filter(|at| *at < count);
                if before != -1 && at.is_none() {
                    return Err(out_of_range("Rows", before, count));
                }
                let like = CellRange::cell(at.unwrap_or(count - 1), 0);
                this.table.edit(like, |editor| editor.insert_rows(at.is_none()))?;
                Ok(Object::new(Row { table: this.table.clone(), at: at.unwrap_or(count) }).into())
            });
    });
    library.class::<Row>("Row", |class| {
        fn range(this: &Row) -> Outcome<CellRange> {
            Ok(CellRange { row: this.at, column: 0, rows: 1, columns: this.table.size()?.1 })
        }
        common(class);
        class
            .get("Cells As CellRange", |_, this| {
                Ok(Object::new(Cells { table: this.table.clone(), range: range(this)? }).into())
            })
            .get("Height As Single", |_, this| Ok(crate::points(this.table.row_height(this.at)?)))
            .set("Height(Value As Single)", |call, this| {
                let height = emu(call.number(0)?);
                this.table.set_row_height(this.at, height)
            })
            .method("Delete", |_, this| delete(&this.table, range(this)?, Editor::delete_rows, |size| size.0))
            .method("Select", |_, this| select(&this.table, range(this)?));
    });
}

/// Deletes rows or columns. With the last ones the table goes.
fn delete(
    table: &TableObject,
    range: CellRange,
    work: fn(&mut Editor) -> bool,
    count: fn((usize, usize)) -> usize,
) -> Outcome<()> {
    if count(table.size()?) == 1 {
        return table.0.edit(Editor::delete_shapes).map(drop);
    }
    table.edit(range, work).map(drop)
}

/// Selects cells for the user.
fn select(table: &TableObject, range: CellRange) -> Outcome<()> {
    let (place, id) = (&table.0.place, table.0.id()?);
    place.deck.editor(|editor| {
        let view = place.find(editor.document())?;
        editor.set_view(view);
        editor.select_cells(id, range);
        Ok(())
    })?
}

fn add_columns(library: &mut Library) {
    library.class::<Columns>("Columns", |class| {
        add_list(
            class,
            "Columns",
            "Column",
            |this| Ok(this.table.size()?.1),
            |this, at| Object::new(Column { table: this.table.clone(), at }),
        );
        class
            .items(|_, this| {
                let all = 0..this.table.size()?.1;
                Ok(listed(all.map(|at| Object::new(Column { table: this.table.clone(), at }).into()).collect()))
            })
            .function("Add([BeforeColumn As Long = -1]) As Column", |call, this| {
                let (before, count) = (call.long_or(0, -1)?, this.table.size()?.1);
                let at = usize::try_from(before - 1).ok().filter(|at| *at < count);
                if before != -1 && at.is_none() {
                    return Err(out_of_range("Columns", before, count));
                }
                let like = CellRange::cell(0, at.unwrap_or(count - 1));
                this.table.edit(like, |editor| editor.insert_columns(at.is_none()))?;
                Ok(Object::new(Column { table: this.table.clone(), at: at.unwrap_or(count) }).into())
            });
    });
    library.class::<Column>("Column", |class| {
        fn range(this: &Column) -> Outcome<CellRange> {
            Ok(CellRange { row: 0, column: this.at, rows: this.table.size()?.0, columns: 1 })
        }
        common(class);
        class
            .get("Cells As CellRange", |_, this| {
                Ok(Object::new(Cells { table: this.table.clone(), range: range(this)? }).into())
            })
            .get("Width As Single", |_, this| {
                let column = this.table.get()?.columns.get(this.at).map(|column| column.width);
                Ok(crate::points(column.ok_or_else(|| failed("Column : Object does not exist."))?))
            })
            .set("Width(Value As Single)", |call, this| {
                let width = emu(call.number(0)?);
                this.table.set_column_width(this.at, width)
            })
            .method("Delete", |_, this| delete(&this.table, range(this)?, Editor::delete_columns, |size| size.1))
            .method("Select", |_, this| select(&this.table, range(this)?));
    });
}

fn add_cells(library: &mut Library) {
    fn cell(this: &Cells, at: usize) -> Object {
        let (row, column) = (this.range.row + at / this.range.columns, this.range.column + at % this.range.columns);
        Object::new(Cell { table: this.table.clone(), row, column })
    }
    library.class::<Cells>("CellRange", |class| {
        add_list(class, "CellRange", "Cell", |this| Ok(this.range.rows * this.range.columns), cell);
        class
            .items(|_, this| {
                let all = 0..this.range.rows * this.range.columns;
                Ok(listed(all.map(|at| cell(this, at).into()).collect()))
            })
            .get("Borders As Borders", |_, this| {
                Ok(Object::new(Borders { table: this.table.clone(), range: this.range }).into())
            });
    });
    library.class::<Cell>("Cell", |class| {
        common(class);
        class
            .get("Shape As Shape", |_, this| {
                let of = ShapeOf::Cell(this.table.0.id()?, this.row, this.column);
                Ok(Object::new(Shape { place: SheetPlace::clone(&this.table.0.place), of }).into())
            })
            .get("Borders As Borders", |_, this| {
                let range = CellRange::cell(this.row, this.column);
                Ok(Object::new(Borders { table: this.table.clone(), range }).into())
            })
            .get("Merged As Boolean", |_, this| {
                let table = this.table.get()?;
                Ok(Value::Boolean(!table.region(this.row, this.column).is_single()))
            })
            .get("Selected As Boolean", |_, this| {
                let (place, id) = (&this.table.0.place, this.table.0.id()?);
                place.deck.editor(|editor| {
                    let is_here = place.find(editor.document())? == editor.view();
                    let cells = editor.selected_table().filter(|(table, ..)| *table == id).and_then(|found| found.2);
                    Ok(Value::Boolean(is_here && cells.is_some_and(|cells| cells.contains(this.row, this.column))))
                })?
            })
            .method("Select", |_, this| select(&this.table, CellRange::cell(this.row, this.column)))
            .method("Merge(MergeTo As Cell)", |call, this| {
                let other = call.object(0)?;
                let other = other.downcast::<Cell>().ok_or_else(Fault::mismatch)?;
                let range = CellRange::between((this.row, this.column), (other.row, other.column));
                this.table.edit(range, Editor::merge_cells).map(drop)
            })
            .method("Split(NumRows As Long, NumColumns As Long)", |call, this| {
                let count = |value: i32| usize::try_from(value).ok().filter(|count| (1..=75).contains(count));
                let (rows, columns) = (count(call.long(0)?), count(call.long(1)?));
                let (rows, columns) = rows.zip(columns).ok_or_else(Fault::argument)?;
                let range = CellRange::cell(this.row, this.column);
                this.table.edit(range, |editor| editor.split_cells(rows, columns)).map(drop)
            });
    });
    library.class::<Borders>("Borders", |class| {
        fn line(this: &Borders, at: usize) -> Object {
            let border = Border { table: this.table.clone(), range: this.range, side: Side::ALL[at] };
            Object::new(LineFormat(Rc::new(border)))
        }
        common(class);
        class
            .function("Item(BorderType As PpBorderType) As LineFormat", |call, this| {
                let index = call.long(0)?;
                let at = usize::try_from(index - 1).ok().filter(|at| *at < Side::ALL.len());
                Ok(line(this, at.ok_or_else(|| out_of_range("Borders", index, Side::ALL.len()))?).into())
            })
            .is_default()
            .get("Count As Long", |_, _| Ok(count(Side::ALL.len())))
            .items(|_, this| Ok(listed((0..Side::ALL.len()).map(|at| line(this, at).into()).collect())));
    });
}

pub(crate) fn add(library: &mut Library) {
    add_table(library);
    add_rows(library);
    add_columns(library);
    add_cells(library);
}

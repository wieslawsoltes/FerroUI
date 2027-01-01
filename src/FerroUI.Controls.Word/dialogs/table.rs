//! Tables: new ones, their sizes and places, cells, sorting and converting.

use super::form::{above, column, grid, heading, nothing, row, tabs, Form, View};
use super::measure::Unit;
use super::DialogButtons;
use crate::commands::WordCommand;
use ferroui_word_model::edit::{Separator, Shift, SortKey, SortKind};
use ferroui_word_model::*;
use std::rc::Rc;
use std::sync::Arc;

pub(super) fn open_insert(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let columns = form.number(Unit::count(1, 63), Some(5.0), None);
    let rows = form.number(Unit::count(1, 32_767), Some(2.0), None);
    let fit = form.radio(
        &[
            (0, "Fixed column width"),
            (1, "AutoFit to contents"),
            (2, "AutoFit to window"),
        ],
        Some(&0),
    );
    let width = form.number(form.twips(0.1, 22.0), None, Some("Auto"));
    let width = width.with_word();
    let view = column([
        heading("Table size"),
        grid(
            "*,*",
            [
                above("Number of columns", columns.view()),
                above("Number of rows", rows.view()),
            ],
        ),
        heading("AutoFit behavior"),
        row([fit.view(0), width.view()]),
        fit.view(1),
        fit.view(2),
    ]);
    let (own, number) = (fit.clone(), width.clone());
    form.on_change(move || number.enable(own.is(&0)));
    form.show("Insert Table", view, DialogButtons::default(), move || {
        let (rows, columns) = (rows.whole().unwrap_or(1), columns.whole().unwrap_or(1));
        let (fit, width) = (fit.get(), width.whole());
        session.edit(|editor| {
            editor.change(ferroui_word_model::edit::Action::InsertTable, |editor| {
                if !editor.insert_table(rows as usize, columns as usize) {
                    return;
                }
                match (fit, width) {
                    (Some(0), Some(width)) => {
                        let all = editor.selected_cells().and_then(|cells| {
                            ferroui_word_model::edit::Selection::of_table(
                                editor.document(),
                                cells.story,
                                &cells.table,
                            )
                        });
                        let old = editor.selection().clone();
                        if let Some(all) = all {
                            editor.select(all);
                            editor.set_column_width(width);
                            editor.select(old);
                        }
                    }
                    (Some(1), _) => {
                        editor.change_table(|table| {
                            table.layout = None;
                            table.width = Some(Measure::Auto);
                        });
                    }
                    (Some(2), _) => {
                        editor.change_table(|table| {
                            table.layout = None;
                            table.width = Some(Measure::Percent(5000));
                        });
                    }
                    _ => {}
                }
            });
        });
        true
    })
}

pub(super) fn open_split(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let several = session.read(|editor| {
        editor
            .selection()
            .cell_range(editor.document())
            .map(|cells| cells.columns.1 - cells.columns.0)
    });
    let count = several.unwrap_or(1);
    let columns = form.number(Unit::count(1, 63), Some((count.max(1) * 2) as f64), None);
    let rows = form.number(Unit::count(1, 100), Some(1.0), None);
    let merge = form.check("Merge cells before split", Some(several.is_some()));
    merge.enable(several.is_some());
    let view = column([
        above("Number of columns", columns.view()),
        above("Number of rows", rows.view()),
        merge.view(),
    ]);
    form.show("Split Cells", view, DialogButtons::default(), move || {
        let (rows, columns) = (rows.whole().unwrap_or(1), columns.whole().unwrap_or(1));
        let merges = merge.is_on();
        session.edit(|editor| editor.split_cells(columns as usize, rows as usize, merges));
        true
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Cells {
    Right,
    Down,
    Row,
    Column,
}

/// Asks how the cells beside new or deleted ones move.
pub(super) fn open_cells(form: &Rc<Form>, deletes: bool) -> bool {
    let session = form.session.clone();
    let options = if deletes {
        [
            (Cells::Right, "Shift cells left"),
            (Cells::Down, "Shift cells up"),
            (Cells::Row, "Delete entire row"),
            (Cells::Column, "Delete entire column"),
        ]
    } else {
        [
            (Cells::Right, "Shift cells right"),
            (Cells::Down, "Shift cells down"),
            (Cells::Row, "Insert entire row"),
            (Cells::Column, "Insert entire column"),
        ]
    };
    let how = form.radio(&options, Some(&Cells::Right));
    let view = column(how.views());
    let title = if deletes {
        "Delete Cells"
    } else {
        "Insert Cells"
    };
    form.show(title, view, DialogButtons::default(), move || {
        let how = how.get().unwrap_or(Cells::Right);
        session.edit(|editor| match (how, deletes) {
            (Cells::Right, true) => editor.delete_cells(Shift::Horizontal),
            (Cells::Down, true) => editor.delete_cells(Shift::Vertical),
            (Cells::Row, true) => editor.delete_rows(),
            (Cells::Column, true) => editor.delete_columns(),
            (Cells::Right, false) => editor.insert_cells(Shift::Horizontal),
            (Cells::Down, false) => editor.insert_cells(Shift::Vertical),
            (Cells::Row, false) => editor.insert_rows(false),
            (Cells::Column, false) => editor.insert_columns(false),
        });
        true
    })
}

/// A preferred width: whether there is one, in what, and how much.
#[derive(Clone)]
struct Width {
    on: super::form::Check,
    unit: super::form::Choice<bool>,
    length: super::form::Number,
    percent: super::form::Number,
}

impl Width {
    fn new(form: &Rc<Form>, now: Option<Measure>, usual: i32) -> Self {
        let on = matches!(now, Some(Measure::Twips(_) | Measure::Percent(_)));
        let in_percent = matches!(now, Some(Measure::Percent(_)));
        let length = match now {
            Some(Measure::Twips(width)) => width,
            _ => usual,
        };
        let percent = match now {
            Some(Measure::Percent(width)) => width,
            _ => 5000,
        };
        let percents = Unit {
            per: 50.0,
            most: 600.0 * 50.0,
            ..Unit::percent(0, 600)
        };
        Self {
            on: form.check("Preferred width", Some(on)),
            unit: form.choice(
                &[
                    (false, if form.metric { "Centimeters" } else { "Inches" }),
                    (true, "Percent"),
                ],
                Some(&in_percent),
            ),
            length: form.number(form.twips(0.0, 22.0), Some(f64::from(length)), None),
            percent: form.number(percents, Some(f64::from(percent)), None),
        }
    }

    fn view(&self) -> View {
        grid(
            "*,*,*",
            [
                self.on.view(),
                grid("*", [self.length.view(), self.percent.view()]),
                self.unit.view(),
            ],
        )
    }

    fn settle(&self) {
        if self.length.is_changed() || self.percent.is_changed() {
            // Writing a width turns it on.
            if self.on.changed().is_none() && !self.on.is_on() {
                self.on.set(true);
            }
        }
        let in_percent = self.unit.get() == Some(true);
        self.length.view().set_is_visible(!in_percent);
        self.percent.view().set_is_visible(in_percent);
        self.unit.enable(self.on.is_on());
    }

    fn changed(&self) -> Option<Measure> {
        let is_changed = self.on.changed().is_some()
            || (self.on.is_on()
                && (self.unit.changed().is_some()
                    || self.length.is_changed()
                    || self.percent.is_changed()));
        is_changed.then(|| match (self.on.is_on(), self.unit.get()) {
            (false, _) => Measure::Auto,
            (_, Some(true)) => Measure::Percent(self.percent.whole().unwrap_or(5000)),
            _ => Measure::Twips(self.length.whole().unwrap_or(1440)),
        })
    }
}

pub(super) fn open_properties(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let found = session.read(|editor| {
        let cells = editor.selected_cells()?;
        let story = editor.document().story(cells.story)?;
        let table = story.table(&cells.table)?.clone();
        Some((cells, table))
    });
    let Some((cells, table)) = found else {
        return false;
    };
    let props = table.props.clone();
    let row_index = cells.rows.0.min(table.rows.len() - 1);
    let row_props = table.rows[row_index].props.clone();
    let first = cells.cells(&table).first().copied().unwrap_or((0, 0));
    let cell_props = table.rows[first.0].cells[first.1].props.clone();
    let edges = table.grid_edges();
    let whole = edges.last().copied().unwrap_or(0) - edges[0];

    // ----- The table -----
    let width = Width::new(form, props.width, whole);
    let align = form.radio(
        &[
            (Justification::Start, "Left"),
            (Justification::Center, "Center"),
            (Justification::End, "Right"),
        ],
        Some(&props.justification.unwrap_or(Justification::Start)),
    );
    let indent = match props.indent {
        Some(Measure::Twips(indent)) => indent,
        _ => 0,
    };
    let indent = form.number(form.twips(-15.0, 15.0), Some(f64::from(indent)), None);
    let around = form.radio(
        &[(false, "None"), (true, "Around")],
        Some(&props.position.is_some()),
    );
    let place = props.position.as_deref().copied();
    let was_around = place.is_some();
    let place = place.unwrap_or(TablePosition {
        left_space: 180,
        right_space: 180,
        vertical_anchor: Some(VerticalAnchor::Text),
        horizontal_anchor: Some(HorizontalAnchor::Margin),
        y: Some(1),
        ..TablePosition::default()
    });
    let direction = form.radio(
        &[(false, "Left-to-right"), (true, "Right-to-left")],
        Some(&props.right_to_left.unwrap_or(false)),
    );
    let table_page = column([
        heading("Size"),
        width.view(),
        heading("Alignment"),
        row(align.views()),
        grid("*,*", [above("Indent from left", indent.view()), nothing()]),
        heading("Text wrapping"),
        row(around.views()),
        heading("Table direction"),
        row(direction.views()),
    ]);

    // ----- Its place on the page -----
    let signed = form.twips(-22.0, 22.0);
    let across = form.choice(
        &[
            (None, "Position"),
            (Some(AnchorAlign::Left), "Left"),
            (Some(AnchorAlign::Center), "Center"),
            (Some(AnchorAlign::Right), "Right"),
            (Some(AnchorAlign::Inside), "Inside"),
            (Some(AnchorAlign::Outside), "Outside"),
        ],
        Some(&place.x_align),
    );
    let x = form.number(signed, Some(f64::from(place.x.unwrap_or(0))), None);
    let across_from = form.choice(
        &[
            (HorizontalAnchor::Text, "Column"),
            (HorizontalAnchor::Margin, "Margin"),
            (HorizontalAnchor::Page, "Page"),
        ],
        Some(&place.horizontal_anchor.unwrap_or(HorizontalAnchor::Text)),
    );
    let down = form.choice(
        &[
            (None, "Position"),
            (Some(AnchorAlign::Top), "Top"),
            (Some(AnchorAlign::Center), "Center"),
            (Some(AnchorAlign::Bottom), "Bottom"),
            (Some(AnchorAlign::Inside), "Inside"),
            (Some(AnchorAlign::Outside), "Outside"),
        ],
        Some(&place.y_align),
    );
    let y = form.number(signed, Some(f64::from(place.y.unwrap_or(0))), None);
    let down_from = form.choice(
        &[
            (VerticalAnchor::Text, "Paragraph"),
            (VerticalAnchor::Margin, "Margin"),
            (VerticalAnchor::Page, "Page"),
        ],
        Some(&place.vertical_anchor.unwrap_or(VerticalAnchor::Margin)),
    );
    let gap = form.twips(0.0, 22.0);
    let space = |value: i32| form.number(gap, Some(f64::from(value)), None);
    let (top, bottom) = (space(place.top_space), space(place.bottom_space));
    let (left, right) = (space(place.left_space), space(place.right_space));
    let overlap = form.check("Allow overlap", Some(props.overlap.unwrap_or(true)));
    let place_page = column([
        heading("Horizontal"),
        grid(
            "*,*,*",
            [
                above("Alignment", across.view()),
                above("Position", x.view()),
                above("Relative to", across_from.view()),
            ],
        ),
        heading("Vertical"),
        grid(
            "*,*,*",
            [
                above("Alignment", down.view()),
                above("Position", y.view()),
                above("Relative to", down_from.view()),
            ],
        ),
        heading("Distance from surrounding text"),
        grid(
            "*,*,*,*",
            [
                above("Top", top.view()),
                above("Bottom", bottom.view()),
                above("Left", left.view()),
                above("Right", right.view()),
            ],
        ),
        overlap.view(),
    ]);

    // ----- Rows -----
    let has_height = form.check("Specify height", Some(row_props.height.is_some()));
    let height = form.number(
        form.twips(0.0, 22.0),
        Some(f64::from(row_props.height.unwrap_or(0))),
        None,
    );
    let rule = form.choice(
        &[
            (LineRule::AtLeast, "At least"),
            (LineRule::Exact, "Exactly"),
        ],
        Some(&match row_props.height_rule {
            Some(LineRule::Exact) => LineRule::Exact,
            _ => LineRule::AtLeast,
        }),
    );
    let breaks = form.check(
        "Allow row to break across pages",
        Some(!row_props.cant_split.unwrap_or(false)),
    );
    let header = form.check(
        "Repeat as header row at the top of each page",
        Some(row_props.header.unwrap_or(false)),
    );
    let rows_name = if cells.rows.0 == cells.rows.1 {
        format!("Row {}", cells.rows.0 + 1)
    } else {
        format!("Rows {}\u{2013}{}", cells.rows.0 + 1, cells.rows.1 + 1)
    };
    let row_page = column([
        heading(&rows_name),
        grid("*,*,*", [has_height.view(), height.view(), rule.view()]),
        heading("Options"),
        breaks.view(),
        header.view(),
    ]);

    // ----- Columns and cells -----
    let column_width = edges[cells.columns.0 + 1] - edges[cells.columns.0];
    let wide = form.number(form.twips(0.1, 22.0), Some(f64::from(column_width)), None);
    let column_page = column([
        heading(&format!("Column {}", cells.columns.0 + 1)),
        grid("*,*", [above("Width", wide.view()), nothing()]),
    ]);
    let cell_width = Width::new(form, cell_props.width, column_width);
    let vertical = form.radio(
        &[
            (VerticalAlign::Top, "Top"),
            (VerticalAlign::Center, "Center"),
            (VerticalAlign::Bottom, "Bottom"),
        ],
        Some(&cell_props.vertical_align.unwrap_or(VerticalAlign::Top)),
    );
    let usual = props.cell_margins.unwrap_or_default();
    let own = cell_props.margins;
    let same = form.check("Same as the whole table", Some(own.is_none()));
    let shown = own.unwrap_or_default();
    let inner =
        |own: Option<i32>, table: Option<i32>, usual: i32| space(own.or(table).unwrap_or(usual));
    let own_sides = [
        inner(shown.top, usual.top, 0),
        inner(shown.bottom, usual.bottom, 0),
        inner(shown.left, usual.left, 108),
        inner(shown.right, usual.right, 108),
    ];
    let wraps = form.check("Wrap text", Some(!cell_props.no_wrap.unwrap_or(false)));
    let fits = form.check("Fit text", Some(cell_props.fit_text.unwrap_or(false)));
    let text_direction = form.choice(
        &[
            (TextDirection::LrTb, "Horizontal"),
            (TextDirection::TbRlV, "From top to bottom"),
            (TextDirection::TbRl, "Turned right"),
            (TextDirection::BtLr, "Turned left"),
        ],
        Some(&cell_props.text_direction.unwrap_or(TextDirection::LrTb)),
    );
    let four = |sides: &[super::form::Number; 4]| {
        grid(
            "*,*,*,*",
            [
                above("Top", sides[0].view()),
                above("Bottom", sides[1].view()),
                above("Left", sides[2].view()),
                above("Right", sides[3].view()),
            ],
        )
    };
    let cell_page = column([
        heading("Size"),
        cell_width.view(),
        heading("Vertical alignment"),
        row(vertical.views()),
        grid(
            "*,*",
            [above("Text direction", text_direction.view()), nothing()],
        ),
        heading("Cell margins"),
        same.view(),
        four(&own_sides),
        row([wraps.view(), fits.view()]),
    ]);

    // ----- What goes for all cells -----
    let all_sides = [
        inner(usual.top, None, 0),
        inner(usual.bottom, None, 0),
        inner(usual.left, None, 108),
        inner(usual.right, None, 108),
    ];
    let spacing = match props.cell_spacing {
        Some(Measure::Twips(spacing)) => spacing,
        _ => 0,
    };
    let apart = form.check("Allow spacing between cells", Some(spacing > 0));
    let gaps = form.number(form.twips(0.0, 2.0), Some(f64::from(spacing * 2)), None);
    let resizes = form.check(
        "Automatically resize to fit contents",
        Some(props.layout != Some(TableLayout::Fixed)),
    );
    let options_page = column([
        heading("Default cell margins"),
        four(&all_sides),
        heading("Default cell spacing"),
        grid("2*,*", [apart.view(), gaps.view()]),
        heading("Options"),
        resizes.view(),
    ]);
    let title = form.line(props.caption.as_deref());
    let description = form.line(props.description.as_deref()).tall(110.0);
    let text_page = column([
        above("Title", title.view()),
        above("Description", description.view()),
    ]);
    let fields = tabs(vec![
        ("Table", table_page),
        ("Position", place_page),
        ("Row", row_page),
        ("Column", column_page),
        ("Cell", cell_page),
        ("Options", options_page),
        ("Alt Text", text_page),
    ]);
    let weak = Rc::downgrade(form);
    let borders = form.button("Borders and Shading\u{2026}", move || {
        if let Some(form) = weak.upgrade() {
            form.go_on_with(WordCommand::BordersDialog);
        }
    });
    let view = super::form::wide(column([fields.upcast(), row([borders.upcast()])]), 480.0);

    {
        let (width, cell_width) = (width.clone(), cell_width.clone());
        let (around, indent, align) = (around.clone(), indent.clone(), align.clone());
        let (has_height, height, rule) = (has_height.clone(), height.clone(), rule.clone());
        let (same, own_sides) = (same.clone(), own_sides.clone());
        let (apart, gaps) = (apart.clone(), gaps.clone());
        let places = [
            x.clone(),
            y.clone(),
            top.clone(),
            bottom.clone(),
            left.clone(),
            right.clone(),
        ];
        let (across, down) = (across.clone(), down.clone());
        let (across_from, down_from) = (across_from.clone(), down_from.clone());
        let overlap = overlap.clone();
        form.on_change(move || {
            width.settle();
            cell_width.settle();
            let is_around = around.is(&true);
            indent.enable(!is_around && align.is(&Justification::Start));
            if height.is_changed() && has_height.changed().is_none() && !has_height.is_on() {
                has_height.set(true);
            }
            rule.enable(has_height.is_on());
            for side in &own_sides {
                side.enable(!same.is_on());
            }
            gaps.enable(apart.is_on());
            for place in &places {
                place.enable(is_around);
            }
            places[0].enable(is_around && across.get() == Some(None));
            places[1].enable(is_around && down.get() == Some(None));
            across.enable(is_around);
            down.enable(is_around);
            across_from.enable(is_around);
            down_from.enable(is_around);
            overlap.enable(is_around);
        });
    }

    form.show(
        "Table Properties",
        view,
        DialogButtons::default(),
        move || {
            let margins = |sides: &[super::form::Number; 4]| CellMargins {
                top: sides[0].whole(),
                bottom: sides[1].whole(),
                left: sides[2].whole(),
                right: sides[3].whole(),
            };
            let change_table = |table: &mut TableProps| {
                if let Some(width) = width.changed() {
                    table.width = Some(width);
                }
                if let Some(align) = align.changed() {
                    table.justification = Some(align);
                }
                if let Some(indent) = indent.changed() {
                    table.indent = Some(Measure::Twips(indent));
                }
                if let Some(turned) = direction.changed() {
                    table.right_to_left = turned.then_some(true);
                }
                if !around.is(&true) {
                    table.position = None;
                } else {
                    let fields = [&x, &y, &top, &bottom, &left, &right];
                    let is_moved = fields.iter().any(|number| number.is_changed())
                        || across.changed().is_some()
                        || down.changed().is_some()
                        || across_from.changed().is_some()
                        || down_from.changed().is_some();
                    if is_moved || !was_around {
                        let (x_align, y_align) = (across.get().flatten(), down.get().flatten());
                        table.position = Some(Arc::new(TablePosition {
                            left_space: left.whole().unwrap_or(0),
                            right_space: right.whole().unwrap_or(0),
                            top_space: top.whole().unwrap_or(0),
                            bottom_space: bottom.whole().unwrap_or(0),
                            horizontal_anchor: across_from.get(),
                            vertical_anchor: down_from.get(),
                            x: x_align.is_none().then(|| x.whole()).flatten(),
                            x_align,
                            y: y_align.is_none().then(|| y.whole()).flatten(),
                            y_align,
                        }));
                    }
                }
                if let Some(on) = overlap.changed() {
                    table.overlap = Some(on);
                }
                if all_sides.iter().any(super::form::Number::is_changed) {
                    table.cell_margins = Some(margins(&all_sides));
                }
                if apart.changed().is_some() || (apart.is_on() && gaps.is_changed()) {
                    // Each of two cells beside each other has half of the space.
                    let half = gaps.whole().unwrap_or(0) / 2;
                    table.cell_spacing =
                        (apart.is_on() && half > 0).then_some(Measure::Twips(half));
                }
                if let Some(on) = resizes.changed() {
                    table.layout = (!on).then_some(TableLayout::Fixed);
                }
                if let Some(text) = title.changed() {
                    table.caption = (!text.is_empty()).then(|| text.into());
                }
                if let Some(text) = description.changed() {
                    table.description = (!text.is_empty()).then(|| text.into());
                }
            };
            let change_row = |row: &mut RowProps| {
                if has_height.changed().is_some()
                    || (has_height.is_on() && (height.is_changed() || rule.changed().is_some()))
                {
                    row.height = has_height.is_on().then(|| height.whole()).flatten();
                    row.height_rule = row.height.and_then(|_| rule.get());
                }
                if let Some(on) = breaks.changed() {
                    row.cant_split = (!on).then_some(true);
                }
                if let Some(on) = header.changed() {
                    row.header = on.then_some(true);
                }
            };
            let change_cell = |cell: &mut CellProps| {
                if let Some(width) = cell_width.changed() {
                    cell.width = Some(width);
                }
                if let Some(align) = vertical.changed() {
                    cell.vertical_align = Some(align);
                }
                if let Some(direction) = text_direction.changed() {
                    cell.text_direction = Some(direction);
                }
                if same.changed() == Some(true) {
                    cell.margins = None;
                } else if !same.is_on()
                    && (same.changed().is_some()
                        || own_sides.iter().any(super::form::Number::is_changed))
                {
                    cell.margins = Some(margins(&own_sides));
                }
                if let Some(on) = wraps.changed() {
                    cell.no_wrap = (!on).then_some(true);
                }
                if let Some(on) = fits.changed() {
                    cell.fit_text = on.then_some(true);
                }
            };
            session.edit(|editor| {
                editor.change(ferroui_word_model::edit::Action::Table, |editor| {
                    if let Some(width) = wide.changed() {
                        editor.set_column_width(width);
                    }
                    editor.change_table(change_table);
                    editor.change_rows(change_row);
                    editor.change_cells(change_cell);
                });
            });
            true
        },
    )
}

pub(super) fn open_sort(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    // The names of the columns, when they have some.
    let heads = session.read(|editor| {
        let cells = editor.selected_cells()?;
        let story = editor.document().story(cells.story)?;
        let table = story.table(&cells.table)?;
        let first = table.rows.first()?;
        let text = |cell: &Arc<Cell>| {
            cell.blocks
                .iter()
                .filter_map(|block| block.paragraph())
                .map(|paragraph| String::from_utf16_lossy(&paragraph.text))
                .collect::<Vec<_>>()
                .join(" ")
        };
        Some(first.cells.iter().map(text).collect::<Vec<_>>())
    });
    let in_table = heads.is_some();
    let fields = heads.unwrap_or_else(|| {
        let first = session.read(|editor| {
            let range = editor.selection().range();
            editor
                .document()
                .paragraph(&range.start)
                .map(|paragraph| String::from_utf16_lossy(&paragraph.text))
        });
        let count = first.map_or(1, |text| text.split('\t').count());
        vec![String::new(); count]
    });
    let mut columns: Vec<(Option<Option<usize>>, String)> = Vec::new();
    if !in_table {
        columns.push((Some(None), "Paragraphs".into()));
    }
    for (index, name) in fields.iter().enumerate() {
        let kind = if in_table { "Column" } else { "Field" };
        let name = name.trim();
        columns.push((
            Some(Some(index)),
            if name.is_empty() || name.chars().count() > 30 {
                format!("{kind} {}", index + 1)
            } else {
                format!("{kind} {}: {name}", index + 1)
            },
        ));
    }
    let named: Vec<(Option<Option<usize>>, &str)> = columns
        .iter()
        .map(|(column, name)| (*column, name.as_str()))
        .collect();
    let with_none: Vec<_> = [(None, "(none)")]
        .into_iter()
        .chain(named.clone())
        .collect();
    let line = |index: usize| {
        let by = if index == 0 {
            form.choice(&named, Some(&named[0].0))
        } else {
            form.choice(&with_none, Some(&None))
        };
        let kind = form.choice(
            &[
                (SortKind::Text, "Text"),
                (SortKind::Number, "Number"),
                (SortKind::Date, "Date"),
            ],
            Some(&SortKind::Text),
        );
        let order = form.choice(&[(false, "Ascending"), (true, "Descending")], Some(&false));
        (by, kind, order)
    };
    let lines = [line(0), line(1), line(2)];
    let names = ["Sort by", "Then by", "Then by"];
    let rows = lines
        .iter()
        .zip(names)
        .flat_map(|((by, kind, order), name)| {
            [
                above(name, by.view()),
                above("Type", kind.view()),
                above("Order", order.view()),
            ]
        });
    let heading_row = form.check("My list has a header row", Some(in_table));
    let case = form.check("Case sensitive", Some(false));
    let separator = form.choice(
        &[
            (Separator::Tab, "Tabs"),
            (Separator::Char(','), "Commas"),
            (Separator::Char(';'), "Semicolons"),
        ],
        Some(&Separator::Tab),
    );
    separator.enable(!in_table);
    let view = column([
        grid("2*,*,*", rows),
        heading("Options"),
        row([heading_row.view(), case.view()]),
        grid(
            "*,*",
            [above("Separate fields at", separator.view()), nothing()],
        ),
    ]);
    let own = lines.clone();
    form.on_change(move || {
        let has_second = own[1].0.get().flatten().is_some();
        own[1].1.enable(has_second);
        own[1].2.enable(has_second);
        own[2].0.enable(has_second);
        let has_third = has_second && own[2].0.get().flatten().is_some();
        own[2].1.enable(has_third);
        own[2].2.enable(has_third);
    });
    form.show("Sort", view, DialogButtons::default(), move || {
        let keys: Vec<SortKey> = lines
            .iter()
            .map_while(|(by, kind, order)| {
                Some(SortKey {
                    column: by.get().flatten()?,
                    kind: kind.get().unwrap_or_default(),
                    descending: order.get().unwrap_or(false),
                })
            })
            .collect();
        let separator = separator.get().unwrap_or(Separator::Tab);
        session
            .edit(|editor| editor.sort_with(&keys, heading_row.is_on(), separator, case.is_on()));
        true
    })
}

/// Text that becomes a table, or a table that becomes text.
pub(super) fn open_convert(form: &Rc<Form>, to_text: bool) -> bool {
    let session = form.session.clone();
    let text = session.read(|editor| {
        let range = editor.selection().range();
        editor.document().text_of(&range)
    });
    let guess = if to_text || text.contains('\t') {
        Separator::Tab
    } else if text.contains(';') {
        Separator::Char(';')
    } else if text.lines().all(|line| line.contains(',')) && !text.is_empty() {
        Separator::Char(',')
    } else {
        Separator::Paragraph
    };
    let separator = form.radio(
        &[
            (Separator::Paragraph, "Paragraph marks"),
            (Separator::Tab, "Tabs"),
            (Separator::Char(','), "Commas"),
            (Separator::Char(';'), "Semicolons"),
            (Separator::Char('\0'), "Other"),
        ],
        Some(&guess),
    );
    let other = form.line(Some("-"));
    let most = move |separator: Separator| {
        text.lines()
            .map(|line| match separator {
                Separator::Paragraph => 1,
                Separator::Tab => line.split('\t').count(),
                Separator::Char(char) => line.split(char).count(),
            })
            .max()
            .unwrap_or(1)
            .clamp(1, 63)
    };
    let columns = form.number(Unit::count(1, 63), Some(most(guess) as f64), None);
    let mut parts = Vec::new();
    if !to_text {
        parts.push(grid(
            "*,*",
            [above("Number of columns", columns.view()), nothing()],
        ));
    }
    parts.extend([
        heading(if to_text {
            "Separate text with"
        } else {
            "Separate text at"
        }),
        grid("*,*", separator.views().into_iter().chain([other.view()])),
    ]);
    let chosen = {
        let (separator, other) = (separator.clone(), other.clone());
        move || match separator.get() {
            Some(Separator::Char('\0')) => {
                Separator::Char(other.get().chars().next().unwrap_or('-'))
            }
            separator => separator.unwrap_or(Separator::Tab),
        }
    };
    let (own, number, field) = (chosen.clone(), columns.clone(), other.clone());
    let kinds = separator.clone();
    let last = std::cell::Cell::new(guess);
    form.on_change(move || {
        field.enable(kinds.is(&Separator::Char('\0')));
        let now = own();
        if last.replace(now) != now {
            number.set(Some(most(now) as f64));
        }
    });
    let title = if to_text {
        "Convert Table to Text"
    } else {
        "Convert Text to Table"
    };
    form.show(title, column(parts), DialogButtons::default(), move || {
        let separator = chosen();
        session.edit(|editor| {
            if to_text {
                editor.table_to_text(separator)
            } else {
                let columns = columns.whole().map(|columns| columns as usize);
                editor.text_to_table(separator, columns)
            }
        });
        true
    })
}

//! Styles for tables: what the whole table and each of its parts look like.

use super::borders::{Lines, Preset};
use super::form::{above, column, grid, heading, nothing, row, Check, Choice, Font, FontSize};
use super::form::{Form, Number, Picked, Swatch, View};
use super::measure::Unit;
use super::preview::Preview;
use super::DialogButtons;
use ferroui_controls::Panel;
use ferroui_word_model::edit::{Action, Editor, Format, Side};
use ferroui_word_model::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

const PARTS: [(TablePart, &str); 13] = [
    (TablePart::WholeTable, "Whole table"),
    (TablePart::FirstRow, "Header row"),
    (TablePart::LastRow, "Total row"),
    (TablePart::FirstColumn, "First column"),
    (TablePart::LastColumn, "Last column"),
    (TablePart::Band1Horizontal, "Odd banded rows"),
    (TablePart::Band2Horizontal, "Even banded rows"),
    (TablePart::Band1Vertical, "Odd banded columns"),
    (TablePart::Band2Vertical, "Even banded columns"),
    (TablePart::NorthWestCell, "Top left cell"),
    (TablePart::NorthEastCell, "Top right cell"),
    (TablePart::SouthWestCell, "Bottom left cell"),
    (TablePart::SouthEastCell, "Bottom right cell"),
];

const LINES: [Side; 6] = [
    Side::Top,
    Side::Bottom,
    Side::Left,
    Side::Right,
    Side::InsideHorizontal,
    Side::InsideVertical,
];

fn side(borders: &mut TableBorders, side: Side) -> &mut Option<Border> {
    match side {
        Side::Top => &mut borders.top,
        Side::Bottom => &mut borders.bottom,
        Side::Left => &mut borders.left,
        Side::Right => &mut borders.right,
        Side::InsideHorizontal => &mut borders.inside_h,
        Side::InsideVertical => &mut borders.inside_v,
        Side::Down => &mut borders.down,
        Side::Up => &mut borders.up,
    }
}

/// The fields for one part of a table. Only what was changed in them goes into the style.
struct Fields {
    font: Font,
    size: FontSize,
    bold: Check,
    italic: Check,
    underline: Check,
    color: Swatch,
    fill: Swatch,
    across: Choice<Justification>,
    down: Choice<VerticalAlign>,
    before: Number,
    after: Number,
    lines: Lines,
}

impl Fields {
    fn new(form: &Rc<Form>, now: &StylePart) -> Self {
        let run = &now.run;
        let format = |editor: &mut Editor| Format::of(editor.resolver(), &now.paragraph, run).font;
        let font = run
            .font_ascii
            .as_ref()
            .and_then(|_| form.session.ask(format));
        let line = run.underline.map(|line| line.kind);
        let is_underlined = line.is_some_and(|kind| kind != UnderlineKind::None);
        let shading = now.cell.shading.or(now.table.shading);
        let own = [&now.cell.borders, &now.table.borders];
        let mut borders = own.into_iter().flatten().next().map(|it| (**it).clone());
        let borders = borders.get_or_insert_default();
        let known = [&LINES[..], &[Side::Down, Side::Up]]
            .concat()
            .iter()
            .map(|one| side(borders, *one).clone())
            .collect::<Vec<_>>();
        let known: [Option<Border>; 8] = known.try_into().unwrap_or_default();
        let presets: &[(Preset, &str)] = &[
            (Preset::None, "None"),
            (Preset::Box, "Box"),
            (Preset::All, "All"),
            (Preset::Grid, "Grid"),
            (Preset::Custom, "Custom"),
        ];
        let space = Unit::points(20.0, 6.0, 0.0, 1584.0);
        let spaces = [now.paragraph.before, now.paragraph.after];
        let [before, after] = spaces.map(|value| form.number(space, value.map(f64::from), None));
        Self {
            font: form.font(font.as_deref()),
            size: form.font_size(run.size),
            bold: form.check("Bold", Some(run.bold == Some(true))),
            italic: form.check("Italic", Some(run.italic == Some(true))),
            underline: form.check("Underline", Some(is_underlined)),
            color: form.color(run.color, Some([0; 3]), None),
            fill: form.color(shading.map(|shading| shading.fill), None, Some("No Color")),
            across: form.choice(
                &[
                    (Justification::Start, "Left"),
                    (Justification::Center, "Centered"),
                    (Justification::End, "Right"),
                    (Justification::Both, "Justified"),
                ],
                now.paragraph.justification.as_ref(),
            ),
            down: form.choice(
                &[
                    (VerticalAlign::Top, "Top"),
                    (VerticalAlign::Center, "Center"),
                    (VerticalAlign::Bottom, "Bottom"),
                ],
                now.cell.vertical_align.as_ref(),
            ),
            before,
            after,
            lines: Lines::new(form, &LINES, presets, known, false),
        }
    }

    fn view(&self) -> View {
        column([
            grid(
                "*,90",
                [
                    above("Font", self.font.view()),
                    above("Size", self.size.view()),
                ],
            ),
            row([self.bold.view(), self.italic.view(), self.underline.view()]),
            grid(
                "*,*",
                [
                    above("Text color", self.color.view()),
                    above("Shading", self.fill.view()),
                    above("Alignment", self.across.view()),
                    above("In the cell", self.down.view()),
                    above("Space before", self.before.view()),
                    above("Space after", self.after.view()),
                ],
            ),
            heading("Borders"),
            self.lines.view(),
        ])
    }

    /// Puts what was changed into the style.
    fn apply(&self, form: &Form, style: &mut Style, part: TablePart) {
        let has_lines = self.lines.changed();
        let is_whole = part == TablePart::WholeTable;
        let mut run = RunProps::default();
        if let Some(name) = self.font.changed() {
            let [ascii, high, east, complex] = form.colors.font(&name);
            (run.font_ascii, run.font_high_ansi) = (Some(ascii), Some(high));
            run.font_complex = Some(complex);
            if matches!(east, FontRef::Theme(_)) {
                run.font_east_asia = Some(east);
            }
        }
        if let Some(size) = self.size.changed() {
            run.set_size(size);
        }
        if let Some(on) = self.bold.changed() {
            (run.bold, run.bold_complex) = (Some(on), Some(on));
        }
        if let Some(on) = self.italic.changed() {
            (run.italic, run.italic_complex) = (Some(on), Some(on));
        }
        if let Some(on) = self.underline.changed() {
            let kind = if on {
                UnderlineKind::Single
            } else {
                UnderlineKind::None
            };
            run.underline = Some(Underline { kind, color: None });
        }
        if let Some(Picked::Color(color)) = self.color.changed() {
            run.color = Some(color);
        }
        let paragraph = ParagraphProps {
            justification: self.across.changed(),
            before: self.before.changed(),
            after: self.after.changed(),
            ..ParagraphProps::default()
        };
        let cell = CellProps {
            vertical_align: self.down.changed(),
            shading: self.fill.changed().map(|fill| match fill {
                Picked::Color(color) => Shading::fill(color),
                Picked::None => Shading::fill(Color::Auto),
            }),
            ..CellProps::default()
        };
        let is_plain = run == RunProps::default()
            && paragraph == ParagraphProps::default()
            && cell == CellProps::default();
        if is_plain && has_lines.is_empty() {
            return;
        }
        let own = style.part_mut(part);
        Arc::make_mut(&mut own.run).apply(&run);
        Arc::make_mut(&mut own.paragraph).apply_over(&paragraph);
        Arc::make_mut(&mut own.cell).apply_over(&cell);
        if has_lines.is_empty() {
            return;
        }
        let borders = if is_whole {
            &mut Arc::make_mut(&mut own.table).borders
        } else {
            &mut Arc::make_mut(&mut own.cell).borders
        };
        let borders = Arc::make_mut(borders.get_or_insert_default());
        for (one, border) in has_lines {
            *side(borders, one) = Some(border.unwrap_or(Border::NONE));
        }
    }
}

/// A table with names and sums for the preview.
fn sample(preview: &Preview, form: &Form) -> Document {
    let mut editor = preview.editor(&form.session, &[("", false)]);
    let rows = [
        ["", "Jan", "Feb", "Mar", "Total"],
        ["East", "7", "7", "5", "19"],
        ["West", "6", "4", "7", "17"],
        ["South", "8", "7", "9", "24"],
        ["Total", "21", "18", "21", "60"],
    ];
    editor.insert_table(rows.len(), rows[0].len());
    let words: Vec<&str> = rows.iter().flatten().copied().collect();
    for (index, word) in words.iter().enumerate() {
        if index > 0 {
            editor.next_cell(true);
        }
        if !word.is_empty() {
            editor.insert_text(word);
        }
    }
    editor.change_table(|table| {
        table.look = Some(TableLook {
            first_row: true,
            last_row: true,
            first_column: true,
            last_column: true,
            no_row_bands: false,
            no_column_bands: false,
        });
    });
    editor.document().clone()
}

/// A new table style that is based on the one of the table at the caret.
fn draft(editor: &Editor) -> Style {
    let styles = &editor.document().styles;
    let name = (1..)
        .map(|number| format!("Table Style {number}"))
        .find(|name| styles.by_name(name).is_none())
        .unwrap_or_default();
    let mut style = Style::new(StyleKind::Table, styles.free_id(&name), name);
    style.custom = true;
    let usual = styles.default_style(StyleKind::Table);
    style.based_on = usual.map(|usual| usual.id.clone());
    // Lines and little space are what a new table starts with.
    let single = Border::single(4, Color::Auto);
    let table = TableProps {
        row_band_size: Some(1),
        column_band_size: Some(1),
        borders: Some(Arc::new(TableBorders::all(single))),
        ..TableProps::default()
    };
    style.props.table = Arc::new(table);
    style.props.paragraph = Arc::new(ParagraphProps {
        before: Some(0),
        after: Some(0),
        line: Some(240),
        line_rule: Some(LineRule::Auto),
        ..ParagraphProps::default()
    });
    style
}

/// Opens the dialog for the style of the table at the caret.
pub(super) fn open_current(form: &Rc<Form>) -> bool {
    let style = form.session.read(|editor| {
        let styles = &editor.document().styles;
        let id = editor.table_props()?.style.clone();
        let own = id.and_then(|id| styles.get(&id));
        let usual = || styles.default_style(StyleKind::Table);
        Some(own.or_else(usual)?.id.clone())
    });
    style.is_some_and(|id| open(form, Some(&id)))
}

/// Opens the dialog for a style, or for a new one.
pub(super) fn open(form: &Rc<Form>, id: Option<&str>) -> bool {
    let (session, is_new) = (form.session.clone(), id.is_none());
    let style = session.read(|editor| match id {
        Some(id) => Some((**editor.document().styles.get(id)?).clone()),
        None => Some(draft(editor)),
    });
    let Some(style) = style else {
        return false;
    };
    let (bases, in_table) = session.read(|editor| {
        let styles = editor.document().styles.iter();
        let others = styles.filter(|other| {
            other.kind == StyleKind::Table && !other.hidden && other.id != style.id
        });
        let mut all: Vec<(Option<Str>, String)> = others
            .map(|other| {
                (
                    Some(other.id.clone()),
                    crate::panes::shown_name(&other.name),
                )
            })
            .collect();
        all.sort_by_key(|(_, name)| name.to_lowercase());
        all.insert(0, (None, "(no style)".to_owned()));
        (all, editor.table_props().is_some())
    });
    let bases: Vec<(Option<Str>, &str)> = bases
        .iter()
        .map(|(id, name)| (id.clone(), name.as_str()))
        .collect();
    let name = form.line(Some(&style.name));
    name.enable(is_new || style.custom);
    let based = form.choice(&bases, Some(&style.based_on));
    based.enable(!style.default);
    let part = form.choice(&PARTS, Some(&TablePart::WholeTable));
    let bands = Unit::count(1, 9);
    let count = |size: Option<u16>| Some(f64::from(size.unwrap_or(1).max(1)));
    let rows = form.number(bands, count(style.props.table.row_band_size), None);
    let columns = form.number(bands, count(style.props.table.column_band_size), None);
    let preview = Preview::sized(&session, 300.0, 150.0);

    // The fields of a part are made when it is chosen.
    let place = Panel::new();
    let fields: Rc<RefCell<Vec<(TablePart, View, Fields)>>> = Rc::default();
    let whole_style = style.clone();
    let (own, holder, weak) = (Rc::clone(&fields), place.clone(), Rc::downgrade(form));
    let choose = move |part: TablePart| {
        let Some(form) = weak.upgrade() else { return };
        if !own.borrow().iter().any(|(known, ..)| *known == part) {
            let now = form.session.read(|editor| {
                let mut styles = (*editor.document().styles).clone();
                styles.set(whole_style.clone());
                styles.table_part(&whole_style.id, part)
            });
            let made = Fields::new(&form, &now);
            let view = made.view();
            holder.children().add(view.clone());
            own.borrow_mut().push((part, view, made));
        }
        for (known, view, _) in &*own.borrow() {
            view.set_is_visible(*known == part);
        }
    };
    choose(TablePart::WholeTable);

    let left = column([
        above("Name", name.view()),
        above("Style based on", based.view()),
        above("Apply formatting to", part.view()),
        grid(
            "*,*",
            [
                above("Rows in a band", rows.view()),
                above("Columns in a band", columns.view()),
            ],
        ),
        heading("Preview"),
        preview.clone().upcast(),
    ]);
    let view = grid("300,20,320", [left, nothing(), place.upcast()]);

    let changed = {
        let (name, based, fields) = (name.clone(), based.clone(), Rc::clone(&fields));
        let weak = Rc::downgrade(form);
        move || {
            let mut style = style.clone();
            let text = name.get();
            if !text.trim().is_empty() {
                style.name = text.trim().into();
            }
            if let Some(based) = based.changed() {
                style.based_on = based;
            }
            for (field, size) in [(&rows, 0), (&columns, 1)] {
                if let Some(count) = field.changed() {
                    let table = Arc::make_mut(&mut style.props.table);
                    let count = Some(count.clamp(1, 99) as u16);
                    if size == 0 {
                        table.row_band_size = count;
                    } else {
                        table.column_band_size = count;
                    }
                }
            }
            for (part, _, fields) in &*fields.borrow() {
                if let Some(form) = weak.upgrade() {
                    fields.apply(&form, &mut style, *part);
                }
            }
            style
        }
    };
    let changed = Rc::new(changed);
    let base = sample(&preview, form);
    let (own, all, weak) = (Rc::clone(&changed), Rc::clone(&fields), Rc::downgrade(form));
    form.on_change(move || {
        let Some(form) = weak.upgrade() else { return };
        if let Some(part) = part.get() {
            choose(part);
        }
        for (_, _, fields) in &*all.borrow() {
            fields.lines.settle();
        }
        let style = own();
        let is_taken = form.session.read(|editor| {
            let other = editor.document().styles.by_name(&style.name);
            other.is_some_and(|other| other.id != style.id)
        });
        form.allow(!is_taken);
        let mut editor = Editor::new(base.clone());
        let id = style.id.clone();
        editor.put_style(style);
        editor.set_table_style(&id);
        preview.show(editor.document());
    });
    let title = if is_new {
        "Create New Table Style"
    } else {
        "Modify Table Style"
    };
    form.show(title, view, DialogButtons::default(), move || {
        let style = changed();
        session.edit(|editor| {
            editor.change(Action::Style, |editor| {
                let id = style.id.clone();
                editor.put_style(style);
                if is_new && in_table {
                    editor.set_table_style(&id);
                }
            });
        });
        true
    })
}

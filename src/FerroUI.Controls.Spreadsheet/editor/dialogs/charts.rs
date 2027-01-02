//! Questions about charts.

use super::super::pivots::CANNOT_SHOW;
use super::super::SpreadsheetEditor;
use super::Question;
use crate::charts::{chart_of, kind_of};
use crate::forms::{chosen, index_of, set_items, text_of, Form};
use ferroui_base::IntoRef;
use ferroui_openxml_charts::data::WorkbookData;
use ferroui_openxml_charts::edit::{DataReference, SeriesData, SeriesIn};
use ferroui_openxml_charts::model::{AxisKind, AxisPosition, ChartText, Title};
use ferroui_openxml_charts::pivot::can_show_table;
use ferroui_openxml_charts::{ChartFamily, ChartKind, ChartSpace, Part};
use ferroui_spreadsheet_core::{CellRef, RangeRef, SheetId, SheetKind, Visibility, Worksheet};
use std::cell::RefCell;
use std::rc::Rc;

const FAMILIES: [(&str, ChartFamily); 13] = [
    ("Column", ChartFamily::Column),
    ("Line", ChartFamily::Line),
    ("Pie", ChartFamily::Pie),
    ("Bar", ChartFamily::Bar),
    ("Area", ChartFamily::Area),
    ("X Y (Scatter)", ChartFamily::Scatter),
    ("Stock", ChartFamily::Stock),
    ("Surface", ChartFamily::Surface),
    ("Radar", ChartFamily::Radar),
    ("Hierarchy", ChartFamily::Hierarchy),
    ("Statistical", ChartFamily::Statistical),
    ("Waterfall", ChartFamily::Waterfall),
    ("Funnel", ChartFamily::Funnel),
];

fn kinds_of(family: usize) -> Vec<ChartKind> {
    let family = FAMILIES.get(family).map_or(ChartFamily::Column, |(_, family)| *family);
    ChartKind::ALL.iter().chain(ChartKind::EXTENDED).copied().filter(|kind| kind.family() == family).collect()
}

/// Two lists beside each other: the families of charts, and the kinds of the chosen one.
fn kind_lists(form: &Form, now: ChartKind) -> Rc<dyn Fn() -> Option<ChartKind>> {
    let (left, right) = (form.part(), form.part());
    let family = FAMILIES.iter().position(|(_, family)| *family == now.family()).unwrap_or(0);
    let families = left.list(&FAMILIES.map(|(name, _)| name), Some(family), 280.0);
    families.set_width(130.0);
    let kinds = kinds_of(family);
    let names: Vec<&str> = kinds.iter().map(|kind| kind.name()).collect();
    let list = right.list(&names, kinds.iter().position(|kind| *kind == now), 280.0);
    list.set_width(270.0);
    form.beside(&[&left, &right]);
    let shown = Rc::new(RefCell::new(kinds));
    let (weak, target, filled) = (families.downgrade(), list.clone(), Rc::clone(&shown));
    families.selection_changed(move |_, _| {
        let Some(family) = weak.upgrade().and_then(|list| chosen(&list)) else {
            return;
        };
        let kinds = kinds_of(family);
        let names: Vec<&str> = kinds.iter().map(|kind| kind.name()).collect();
        *filled.borrow_mut() = kinds;
        set_items(&target, &names, Some(0));
    });
    Rc::new(move || chosen(&list).and_then(|index| shown.borrow().get(index).copied()))
}

/// Changes the series of the dialog at one of them, and says which one is shown then.
type ChangeSources = Rc<dyn Fn(&mut Vec<Source>, usize) -> usize>;

/// The formulas of a series as the dialog for the data shows them.
#[derive(Clone, Debug, Default, PartialEq)]
struct Source {
    name: String,
    categories: String,
    values: String,
    sizes: String,
}

impl Source {
    fn read(chart: &ChartSpace) -> Vec<Self> {
        let of = |formula: Option<&std::sync::Arc<str>>| formula.map(|formula| formula.to_string()).unwrap_or_default();
        let series = chart.series().map(|(_, series)| Self {
            name: match &series.name {
                Some(ChartText::Cell { formula, .. }) => formula.to_string(),
                Some(text @ ChartText::Rich(_)) => text_of_title(text),
                None => String::new(),
            },
            categories: series.categories.as_ref().map(|categories| of(categories.formula())).unwrap_or_default(),
            values: of(series.values.formula.as_ref()),
            sizes: of(series.sizes.as_ref().and_then(|sizes| sizes.formula.as_ref())),
        });
        series.collect()
    }

    fn label(&self, index: usize) -> String {
        if self.name.is_empty() {
            format!("Series{}   {}", index + 1, self.values)
        } else {
            format!("{}   {}", self.name, self.values)
        }
    }
}

fn text_of_title(text: &ChartText) -> String {
    match text {
        ChartText::Rich(body) => body.text(),
        ChartText::Cell { text, .. } => text.to_string(),
    }
}

fn title_text(title: Option<&Title>) -> String {
    title.and_then(|title| title.text.as_ref()).map(text_of_title).unwrap_or_default()
}

impl SpreadsheetEditor {
    /// The chart that is selected.
    pub(in crate::editor) fn selected_chart(&self) -> Option<ChartSpace> {
        let session = self.session()?;
        let [id] = self.grid().selected_drawings()[..] else {
            return None;
        };
        session.read_sheet(|_, sheet| sheet.drawings.iter().find(|drawing| drawing.id == id).and_then(chart_of)).flatten()
    }

    /// The kind of the selected chart; columns for one that mixes kinds.
    fn chart_kind(&self) -> ChartKind {
        let known = self.session().and_then(|session| {
            let [id] = self.grid().selected_drawings()[..] else {
                return None;
            };
            session.read_sheet(|_, sheet| sheet.drawings.iter().find(|drawing| drawing.id == id).and_then(kind_of)).flatten()
        });
        known.unwrap_or(ChartKind::ALL[0])
    }

    /// Asks for the data and the kind of a new chart.
    pub fn show_insert_chart(&self) -> bool {
        let (Some(session), Some(range)) = (self.session(), self.list_range()) else {
            return false;
        };
        let sheet = session.active_sheet();
        let form = self.picking_form();
        let data = form.range("Chart data range", &format!("={}", session.reference_text(Some(sheet), range)));
        let way = form.choice("Series in", &["Automatic", "Columns", "Rows"], 0);
        let kind = kind_lists(&form, ChartKind::ALL[0]);
        self.ask(Question::new("Insert Chart", form).answer("OK", move |this| {
            let Some(session) = this.session() else { return true };
            let Some((_, range)) = session.range_named(&text_of(&data)).filter(|(place, _)| *place == sheet) else {
                this.tell("Insert Chart", "The data range reference is not valid. It has to be one range of this sheet.");
                return false;
            };
            let Some(kind) = kind() else { return false };
            if this.active_pivot().is_some_and(|pivot| !pivot.is_of_chart && pivot.table().range.intersects(&range)) {
                this.close_dialog();
                return this.insert_pivot_chart(kind);
            }
            let series_in = [SeriesIn::of_range(range), SeriesIn::Columns, SeriesIn::Rows][index_of(&way).min(2)];
            this.close_dialog();
            this.insert_chart_of(kind, range, series_in)
        }))
    }

    /// Asks for another kind of the selected chart.
    pub fn show_chart_type(&self) -> bool {
        let Some(chart) = self.selected_chart() else {
            return false;
        };
        let (count, is_of_pivot) = (chart.series().count(), chart.pivot_source.is_some());
        let now = self.chart_kind();
        let form = Form::new();
        let kind = kind_lists(&form, now);
        self.ask(Question::new("Change Chart Type", form).answer("OK", move |this| {
            let Some(kind) = kind() else { return false };
            if is_of_pivot && !can_show_table(kind) {
                this.tell("Change Chart Type", CANNOT_SHOW);
                return false;
            }
            if kind.series_count().is_some_and(|needed| needed != count) {
                let needed = kind.series_count().unwrap_or(0);
                this.tell("Change Chart Type", &format!("To create this chart, arrange the data in {needed} series."));
                return false;
            }
            this.change_chart("Change Chart Type", |editor| {
                editor.set_kind(kind);
            })
        }))
    }

    /// Asks for the sheet that the selected chart goes to.
    pub fn show_move_chart(&self) -> bool {
        let Some(session) = self.session().filter(|_| self.selected_chart().is_some()) else {
            return false;
        };
        let now = session.active_sheet();
        let (is_sheet, free, sheets) = session.read_workbook(|workbook| {
            let is_sheet = workbook.sheet(now).is_some_and(|sheet| sheet.kind == SheetKind::Chart);
            let shown = |sheet: &&Worksheet| sheet.kind == SheetKind::Worksheet && sheet.visibility == Visibility::Visible;
            let sheets: Vec<(SheetId, String)> =
                workbook.sheets().filter(shown).map(|sheet| (sheet.id, sheet.name.to_string())).collect();
            (is_sheet, workbook.free_sheet_name("Chart"), sheets)
        });
        let form = Form::new();
        form.note("Choose where you want the chart to be placed:");
        let way = form.radio(&["New sheet", "Object in a worksheet"], usize::from(!is_sheet));
        let name = form.text("Name of the new sheet", &free);
        let names: Vec<&str> = sheets.iter().map(|(_, name)| &**name).collect();
        let place = sheets.iter().position(|(id, _)| *id == now).unwrap_or(0);
        let target = form.choice("Worksheet", &names, place);
        let show = {
            let (name, target) = (name.clone(), target.clone());
            move |way: usize| {
                name.set_is_enabled(way == 0);
                target.set_is_enabled(way == 1);
            }
        };
        show(way.index());
        way.changed(show);
        self.ask(Question::new("Move Chart", form).answer("OK", move |this| {
            if way.index() == 1 {
                let Some((target, _)) = sheets.get(index_of(&target)) else { return false };
                return *target == now || this.move_chart_to(*target);
            }
            if is_sheet {
                // It has a sheet already, which can get another name.
                let name = text_of(&name);
                return this.session().is_some_and(|session| {
                    session.edit("Rename Sheet", None, |book| Ok(book.rename_sheet(now, name)?)).is_some()
                });
            }
            this.move_chart_to_new_sheet(&text_of(&name))
        }))
    }

    /// Lists the series of the selected chart with their cells.
    pub fn show_chart_data(&self) -> bool {
        let Some(chart) = self.selected_chart() else {
            return false;
        };
        self.show_series_of(Source::read(&chart), 0)
    }

    fn show_series_of(&self, sources: Vec<Source>, now: usize) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let home = session.active_sheet();
        let form = self.picking_form();
        let all = form.range("Chart data range", "");
        let way = form.choice("Series in", &["Automatic", "Columns", "Rows"], 0);
        form.note("A new range replaces all series. Leave it empty to change single ones:");
        let names: Vec<String> = sources.iter().enumerate().map(|(index, source)| source.label(index)).collect();
        let list = form.list(&names, (now < names.len()).then_some(now), 110.0);
        let inputs = [
            form.range("Series name", ""),
            form.range("Series values", ""),
            form.range("Category labels", ""),
            form.range("Bubble sizes", ""),
        ];
        let has_sizes = sources.iter().any(|source| !source.sizes.is_empty());
        super::parent_row(&inputs[3]).set_is_visible(has_sizes);
        let sources = Rc::new(RefCell::new(sources));
        let current = Rc::new(std::cell::Cell::new(now));
        // What is typed belongs to the series that is shown.
        let keep = {
            let (sources, current, inputs) = (Rc::clone(&sources), Rc::clone(&current), inputs.clone());
            move || {
                if let Some(source) = sources.borrow_mut().get_mut(current.get()) {
                    let [name, values, categories, sizes] =
                        inputs.each_ref().map(|input| text_of(input).trim().trim_start_matches('=').to_owned());
                    *source = Source { name, categories, values, sizes };
                }
            }
        };
        let show = {
            let (sources, current, inputs) = (Rc::clone(&sources), Rc::clone(&current), inputs.clone());
            move |index: usize| {
                current.set(index);
                let source = sources.borrow().get(index).cloned().unwrap_or_default();
                for (input, text) in inputs.iter().zip([&source.name, &source.values, &source.categories, &source.sizes]) {
                    let text = if text.contains('!') { format!("={text}") } else { text.clone() };
                    input.set_text(Some(&text));
                    input.set_is_enabled(index < sources.borrow().len());
                }
            }
        };
        show(now);
        let (keep, show) = (Rc::new(keep), Rc::new(show));
        let (weak, keeping) = (list.downgrade(), Rc::clone(&keep));
        list.selection_changed(move |_, _| {
            if let Some(index) = weak.upgrade().and_then(|list| chosen(&list)) {
                keeping();
                show(index);
            }
        });
        let with = |run: ChangeSources| {
            let (weak, sources, current, keep) =
                (self.to_ref().downgrade(), Rc::clone(&sources), Rc::clone(&current), Rc::clone(&keep));
            move || {
                let Some(this) = weak.upgrade() else { return };
                keep();
                let mut new = sources.borrow().clone();
                let now = run(&mut new, current.get());
                this.show_series_of(new, now);
            }
        };
        let add = crate::forms::button(
            "Add",
            with(Rc::new(|sources, _| {
                let categories = sources.first().map(|source| source.categories.clone()).unwrap_or_default();
                sources.push(Source { categories, ..Source::default() });
                sources.len() - 1
            })),
        );
        let remove = crate::forms::button(
            "Remove",
            with(Rc::new(|sources, now| {
                if now < sources.len() {
                    sources.remove(now);
                }
                now.min(sources.len().saturating_sub(1))
            })),
        );
        let move_by = |name: &str, down: bool| {
            crate::forms::button(
                name,
                with(Rc::new(move |sources, now| {
                    let other = if down { now + 1 } else { now.wrapping_sub(1) };
                    if now < sources.len() && other < sources.len() {
                        sources.swap(now, other);
                        return other;
                    }
                    now
                })),
            )
        };
        form.line(vec![add.into_ref(), remove.into_ref(), move_by("▲", false).into_ref(), move_by("▼", true).into_ref()]);
        self.ask(Question::new("Select Data Source", form).answer("OK", move |this| {
            let Some(session) = this.session() else { return true };
            keep();
            let text = text_of(&all);
            if !text.trim().is_empty() {
                let Some((_, range)) = session.range_named(&text).filter(|(place, _)| *place == home) else {
                    this.tell(
                        "Select Data Source",
                        "The data range reference is not valid. It has to be one range of this sheet.",
                    );
                    return false;
                };
                let series_in = [SeriesIn::of_range(range), SeriesIn::Columns, SeriesIn::Rows][index_of(&way).min(2)];
                return this.set_chart_data(range, series_in);
            }
            let environment = session.environment();
            let data = session.read_workbook(|workbook| {
                let source = WorkbookData { workbook, environment: &environment, sheet: home };
                // The name of the worksheet belongs to the formulas of a chart.
                let full = |text: &str| match workbook.place_named(&environment, text) {
                    Some((sheet, range)) if !text.contains(['!', ',']) => workbook
                        .absolute_reference(sheet, range)
                        .map_or_else(|| text.to_owned(), |reference| reference.to_string()),
                    _ => text.to_owned(),
                };
                let reference = |text: &str| (!text.is_empty()).then(|| DataReference::new(full(text), &source));
                let name = |text: &str| {
                    let is_place = workbook.place_named(&environment, text).is_some();
                    if is_place || text.is_empty() {
                        reference(text)
                    } else {
                        Some(DataReference::of_text(text))
                    }
                };
                let sources = sources.borrow();
                let all = sources.iter().filter(|series| !series.values.is_empty());
                all.map(|series| SeriesData {
                    name: name(&series.name),
                    categories: reference(&series.categories),
                    values: reference(&series.values).unwrap_or_default(),
                    sizes: reference(&series.sizes),
                })
                .collect::<Vec<_>>()
            });
            if data.iter().any(|series| series.values.cells.cells.is_empty()) {
                this.tell("Select Data Source", "The values of a series are not a valid reference.");
                return false;
            }
            this.change_chart("Select Data", |editor| editor.set_data(&data))
        }))
    }

    fn set_chart_data(&self, range: RangeRef, series_in: SeriesIn) -> bool {
        let kind = self.chart_kind();
        let data = self.chart_series(kind, range, series_in);
        self.change_chart("Select Data", |editor| editor.set_data(&data))
    }

    /// Makes the rows of the data series where its columns were, and the other way around.
    pub fn switch_chart_data(&self) -> bool {
        let (Some(session), Some(chart)) = (self.session(), self.selected_chart()) else {
            return false;
        };
        let sources = Source::read(&chart);
        let sheet = session.active_sheet();
        let places = |text: &str| session.range_named(text).filter(|(place, _)| *place == sheet).map(|(_, range)| range);
        // The data is the range around the cells of all series.
        let texts = sources.iter().flat_map(|source| [&source.name, &source.categories, &source.values]);
        let used: Vec<RangeRef> = texts.filter(|text| !text.is_empty()).filter_map(|text| places(text)).collect();
        let around = used.iter().copied().reduce(|one, other| {
            let (start, end) = (one.start, one.end);
            RangeRef::new(
                CellRef::new(start.row.min(other.start.row), start.column.min(other.start.column)),
                CellRef::new(end.row.max(other.end.row), end.column.max(other.end.column)),
            )
        });
        let Some(first) = sources.first().and_then(|source| places(&source.values)) else {
            session.tell("The data range is too complex to be switched.");
            return false;
        };
        let Some(range) = around else { return false };
        let is_in_columns = first.row_count() > 1 || (first.is_single_cell() && sources.len() > 1);
        self.set_chart_data(range, if is_in_columns { SeriesIn::Rows } else { SeriesIn::Columns })
    }

    pub fn show_chart_title(&self) -> bool {
        let Some(chart) = self.selected_chart() else {
            return false;
        };
        let form = Form::new();
        let has_title = form.check("Show the title", chart.chart.title.is_some());
        let input = form.lines("Title", &title_text(chart.chart.title.as_ref()), 60.0);
        let first = input.clone();
        self.ask(Question::new("Chart Title", form).first(&first).answer("OK", move |this| {
            let text = text_of(&input);
            let text = if text.trim().is_empty() { "Chart Title".to_owned() } else { text };
            let is_shown = crate::forms::is_on(&has_title) || !text_of(&input).trim().is_empty();
            this.change_chart("Chart Title", |editor| {
                editor.set_title(Part::Title, is_shown.then_some(text.as_str()));
            })
        }))
    }

    pub fn show_axis_titles(&self) -> bool {
        let Some(chart) = self.selected_chart() else {
            return false;
        };
        let form = Form::new();
        let axes = chart.chart.plot.axes.iter().filter(|axis| !axis.is_deleted);
        let inputs: Vec<_> = axes
            .map(|axis| {
                let side = match axis.position {
                    AxisPosition::Left | AxisPosition::Right => "vertical",
                    _ => "horizontal",
                };
                let kind = match axis.kind {
                    AxisKind::Value => "Values",
                    AxisKind::Series => "Series",
                    AxisKind::Category | AxisKind::Date => "Categories",
                };
                (axis.id, form.text(&format!("{kind} ({side})"), &title_text(axis.title.as_ref())))
            })
            .collect();
        if inputs.is_empty() {
            self.tell("Axis Titles", "This chart has no axes.");
            return false;
        }
        form.note("An axis with an empty text has no title.");
        let first = inputs[0].1.clone();
        self.ask(Question::new("Axis Titles", form).first(&first).answer("OK", move |this| {
            let texts: Vec<(u32, String)> = inputs.iter().map(|(id, input)| (*id, text_of(input))).collect();
            this.change_chart("Axis Titles", |editor| {
                for (id, text) in &texts {
                    editor.set_title(Part::AxisTitle(*id), (!text.trim().is_empty()).then_some(text.as_str()));
                }
            })
        }))
    }
}

//! The chart that is selected: how it was drawn, which part of it is meant, and its changes.

use crate::session::WordSession;
use ferroui_base::Size;
use ferroui_openxml::units::emu_to_pixels;
use ferroui_openxml_charts::data::WorkbookData;
use ferroui_openxml_charts::edit::{create, series_of_table, ChartEditor, SeriesIn};
use ferroui_openxml_charts::{
    sample_workbook, ChartDrawing, ChartKind, ChartSpace, Defaults, Part, Place, Region,
};
use ferroui_spreadsheet_core::calc::Environment;
use ferroui_spreadsheet_xlsx::Source;
use ferroui_word_layout::DocumentChart;
use ferroui_word_model::edit::Editor;
use ferroui_word_model::{Document, Drawing, Object, Position};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// What is known of the selected chart.
#[derive(Default)]
pub(crate) struct ChartState {
    /// The selected part, and the chart it belongs to.
    part: RefCell<Option<(Position, Part)>>,
    /// The chart that was drawn to look into it while its page is not shown.
    drawn: RefCell<Option<(Arc<Object>, Rc<DocumentChart>)>>,
}

fn object(editor: &Editor) -> Option<(Position, Arc<Object>)> {
    let at = editor.selected_object()?;
    let paragraph = editor.document().paragraph(&at)?;
    let object = paragraph.object_at(at.offset as usize)?.clone();
    drawing(&object)?.chart_resource()?;
    Some((at, object))
}

fn drawing(object: &Object) -> Option<&Drawing> {
    match object {
        Object::Drawing(drawing) => Some(drawing),
        _ => None,
    }
}

/// What the program that wrote the document took for values that are not in a chart.
fn defaults(document: &Document) -> Defaults {
    Defaults::of_version(document.extended.get("AppVersion").as_deref())
}

/// Changes the selected chart. `false` where nothing was changed.
pub(crate) fn change_chart(
    editor: &mut Editor,
    change: impl FnOnce(&ChartSpace, &mut ChartEditor<'_>) -> bool,
) -> bool {
    let Some(at) = editor.selected_object() else {
        return false;
    };
    let Some(mut markup) = editor.document().chart_at(&at) else {
        return false;
    };
    let Ok(space) = ChartSpace::read(&markup, defaults(editor.document())) else {
        return false;
    };
    let is_changed = ChartEditor::new(&mut markup, Place::Document)
        .is_ok_and(|mut chart| change(&space, &mut chart));
    is_changed && editor.set_chart(&at, &markup, None)
}

/// Puts a chart at the caret, with data that suits its kind to begin with.
pub(crate) fn insert_chart(editor: &mut Editor, kind: ChartKind) -> bool {
    let (workbook, range) = sample_workbook(kind);
    let Some(sheet) = workbook.sheet_at(0) else {
        return false;
    };
    let data = WorkbookData {
        workbook: &workbook,
        environment: &Environment::default(),
        sheet: sheet.id,
    };
    let series = series_of_table(data, range, kind, SeriesIn::Columns);
    let markup = create(kind, &series, Place::Document, workbook.dates);
    let Ok(file) = ferroui_spreadsheet_xlsx::write(&workbook, &Source::default()) else {
        return false;
    };
    editor.insert_chart(&markup, &file, "Chart")
}

impl WordSession {
    /// The selected chart as it was drawn, or as it would be.
    pub fn selected_chart(&self) -> Option<Rc<DocumentChart>> {
        let (at, object) = self.read(object)?;
        if let Some(chart) = self.painter().chart(&object) {
            return Some(chart);
        }
        let known = self.charts().drawn.borrow();
        if let Some((_, chart)) = known.as_ref().filter(|(of, _)| Arc::ptr_eq(of, &object)) {
            return Some(chart.clone());
        }
        drop(known);
        let space = self.read(|editor| {
            let markup = editor.document().chart_at(&at)?;
            ChartSpace::read(&markup, defaults(editor.document())).ok()
        })?;
        let drawing = drawing(&object)?;
        let size = Size::new(emu_to_pixels(drawing.width), emu_to_pixels(drawing.height));
        let drawing = self.layout(|layout, painter| painter.draw_chart(layout, &space, size));
        let chart = Rc::new(DocumentChart { space, drawing });
        *self.charts().drawn.borrow_mut() = Some((object, chart.clone()));
        Some(chart)
    }

    /// The selected part of the selected chart; `None` while it is selected as a whole.
    pub fn chart_part(&self) -> Option<Part> {
        let known = self.charts().part.borrow();
        let (at, part) = known.as_ref()?;
        let is_there = self.read(|editor| editor.selected_object().as_ref() == Some(at));
        is_there.then_some(*part)
    }

    /// Selects a part of the selected chart, or the chart as a whole.
    pub fn select_chart_part(&self, part: Option<Part>) {
        let at = self.read(object).map(|(at, _)| at);
        let part = at.zip(part.filter(|part| *part != Part::ChartArea));
        if *self.charts().part.borrow() == part {
            return;
        }
        *self.charts().part.borrow_mut() = part;
        self.raise(crate::SessionChange {
            selection: true,
            ..crate::SessionChange::default()
        });
    }

    /// Changes the selected chart as one step that can be undone.
    pub fn change_chart(
        &self,
        change: impl FnOnce(&ChartSpace, &mut ChartEditor<'_>) -> bool,
    ) -> bool {
        self.edit(|editor| change_chart(editor, change))
    }

    /// The kind of the selected chart; `None` for one that has several.
    pub fn chart_kind(&self) -> Option<ChartKind> {
        let mut markup = self.read(|editor| {
            let at = editor.selected_object()?;
            editor.document().chart_at(&at)
        })?;
        ChartEditor::new(&mut markup, Place::Document).ok()?.kind()
    }

    /// Whether a chart is selected.
    pub fn has_chart(&self) -> bool {
        self.read(object).is_some()
    }

    /// The parts of the selected chart from the back to the front, each once. The points of a
    /// series, its labels and the entries of the legend are in theirs.
    pub fn chart_parts(&self) -> Vec<Part> {
        let chart = self.selected_chart();
        chart.map_or_else(Vec::new, |chart| parts_of(&chart.drawing))
    }

    /// Selects the next part of the chart or the one before it; with `in_series`, the next point
    /// of the series that is selected.
    pub fn step_chart_part(&self, is_back: bool, in_series: bool) -> bool {
        let (Some(now), Some(chart)) = (self.chart_part(), self.selected_chart()) else {
            return false;
        };
        let parts = match series_of(now).filter(|_| in_series) {
            Some(of) => {
                let all = chart.drawing.parts.iter().map(|drawn| drawn.part);
                let points = all.filter(|part| is_point_of(*part, of));
                std::iter::once(whole(now)).chain(points).collect()
            }
            None => parts_of(&chart.drawing),
        };
        let now = if in_series { now } else { whole(now) };
        let Some(at) = parts.iter().position(|part| *part == now) else {
            return false;
        };
        let next = (at + if is_back { parts.len() - 1 } else { 1 }) % parts.len();
        self.select_chart_part(Some(parts[next]));
        true
    }

    /// What a click on a part of the selected chart selects: a series as a whole before one of
    /// its points, and the legend before one of its entries.
    pub(crate) fn chart_part_for_click(&self, hit: Part) -> Part {
        let now = self.chart_part();
        let is_in = now.is_some_and(|now| whole(now) == whole(hit));
        if is_in {
            hit
        } else {
            whole(hit)
        }
    }

    /// Where the selected part is in its chart.
    pub(crate) fn chart_regions(&self) -> Option<(Part, Vec<Region>)> {
        let (part, chart) = (self.chart_part()?, self.selected_chart()?);
        let mut regions: Vec<Region> = chart.drawing.regions(part).cloned().collect();
        if let (true, Some(of)) = (regions.is_empty(), series_of(part)) {
            let points = chart.drawing.parts.iter();
            let points = points.filter(|drawn| is_point_of(drawn.part, of));
            regions = points.map(|drawn| drawn.region.clone()).collect();
        }
        (!regions.is_empty()).then_some((part, regions))
    }

    /// Takes the selected part out of the chart. `false` when none is selected.
    pub fn delete_chart_part(&self) -> bool {
        let Some(part) = self.chart_part() else {
            return false;
        };
        if self.change_chart(|_, chart| chart.delete(part)) {
            self.select_chart_part(None);
        }
        true
    }

    /// The number of the series that is selected in a chart, or that the selected part belongs
    /// to, what kind it has, and whether it is on the second axes.
    pub fn chart_series_kind(&self) -> Option<(usize, ChartKind, bool)> {
        let (group, series) = series_of(self.chart_part()?)?;
        let chart = self.selected_chart()?;
        let mut markup = self.read(|editor| {
            let at = editor.selected_object()?;
            editor.document().chart_at(&at)
        })?;
        let editor = ChartEditor::new(&mut markup, Place::Document).ok()?;
        let kind = editor.group_kinds().get(group).copied().flatten()?;
        let groups = &chart.space.chart.plot.groups;
        let is_secondary = groups.first()?.axes != groups.get(group)?.axes;
        Some((editor.series_number(group, series), kind, is_secondary))
    }

    /// Shows one series of the selected chart as another kind, or on the other axes. It stays
    /// selected.
    pub fn set_chart_series_kind(&self, index: usize, kind: ChartKind, is_secondary: bool) -> bool {
        let chart = self.selected_chart();
        let order = chart.and_then(|chart| Some(chart.space.series().nth(index)?.1.order));
        let Some(wanted) = order else { return false };
        let is_changed = self.change_chart(|_, chart| {
            chart.set_series_kind(index, kind, is_secondary);
            true
        });
        // The series can be in another group now.
        let part = self.selected_chart().and_then(|chart| {
            let groups = chart.space.chart.plot.groups.iter().enumerate();
            let mut all = groups.flat_map(|(group, content)| {
                let series = content.series.iter().enumerate();
                series.map(move |(series, content)| (content.order, group, series))
            });
            let (_, group, series) = all.find(|(order, ..)| *order == wanted)?;
            Some(Part::Series { group, series })
        });
        self.select_chart_part(part);
        is_changed
    }
}

/// The series that a part belongs to.
const fn series_of(part: Part) -> Option<(usize, usize)> {
    match part {
        Part::Series { group, series }
        | Part::Point { group, series, .. }
        | Part::Label { group, series, .. } => Some((group, series)),
        _ => None,
    }
}

/// The part that a click selects first.
fn whole(part: Part) -> Part {
    match part {
        Part::LegendEntry(_) => Part::Legend,
        part => series_of(part).map_or(part, |(group, series)| Part::Series { group, series }),
    }
}

/// Whether a part is in another one.
pub(crate) fn is_part_of(part: Part, of: Part) -> bool {
    part != of && whole(part) == of
}

fn is_point_of(part: Part, of: (usize, usize)) -> bool {
    matches!(part, Part::Point { group, series, .. } if (group, series) == of)
}

fn parts_of(drawing: &ChartDrawing) -> Vec<Part> {
    let mut parts = vec![Part::ChartArea];
    for drawn in &drawing.parts {
        let part = whole(drawn.part);
        if drawn.region != Region::None && !parts.contains(&part) {
            parts.push(part);
        }
    }
    parts
}

/// Whether the user can move a part of a chart, and whether it can be given a size.
pub(crate) const fn can_move(part: Part) -> (bool, bool) {
    match part {
        Part::PlotArea | Part::Legend => (true, true),
        Part::Title | Part::AxisTitle(_) | Part::AxisUnit(_) => (true, false),
        _ => (false, false),
    }
}

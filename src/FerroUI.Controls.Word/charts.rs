//! The chart that is selected: how it was drawn, which part of it is meant, and its changes.

use crate::look::{drawing, object, Kept};
use crate::session::WordSession;
use ferroui_base::{Rect, Size};
use ferroui_controls_spreadsheet::ChartFiles;
use ferroui_openxml::units::emu_to_pixels;
use ferroui_openxml_charts::edit::ChartEditor;
use ferroui_openxml_charts::{ChartKind, ChartSpace, ChartWorkbook, Defaults, Part, Place, Region};
use ferroui_word_layout::DocumentChart;
use ferroui_word_model::edit::{Action, Editor};
use ferroui_word_model::{Document, Object, Position};
use std::rc::Rc;
use std::sync::Arc;

/// The selected chart.
fn selected_chart(editor: &Editor) -> Option<(Position, Arc<Object>)> {
    object(editor).filter(|(_, object)| {
        drawing(object).is_some_and(|drawing| drawing.chart_resource().is_some())
    })
}

/// What the program that wrote the document took for values that are not in a chart.
fn defaults(document: &Document) -> Defaults {
    Defaults::of_version(document.extended.get("AppVersion").as_deref())
}

/// What is in the selected chart.
pub(crate) fn chart_space(editor: &Editor) -> Option<Rc<ChartSpace>> {
    let (at, object) = selected_chart(editor)?;
    let kept = Kept::of(editor).map(|kept| &kept.chart);
    if let Some((of, space)) = kept
        .map(|kept| kept.borrow())
        .as_deref()
        .and_then(Option::as_ref)
    {
        if Arc::ptr_eq(of, &object) {
            return Some(Rc::clone(space));
        }
    }
    let document = editor.document();
    let style = document.chart_style(drawing(&object)?.chart_resource()?);
    let markup = document.chart_at(&at)?;
    let space = ChartSpace::read_styled(&markup, style.as_ref(), defaults(document)).ok()?;
    let space = Rc::new(space);
    if let Some(kept) = kept {
        *kept.borrow_mut() = Some((object, Rc::clone(&space)));
    }
    Some(space)
}

/// The selected part of the selected chart; `None` while it is selected as a whole.
pub(crate) fn chart_part(editor: &Editor) -> Option<Part> {
    let known = Kept::of(editor)?.part.borrow();
    let (at, part) = known.as_ref()?;
    (editor.selected_object().as_ref() == Some(at)).then_some(*part)
}

/// Selects a part of the selected chart, or the chart as a whole. Returns whether another one was
/// selected.
fn set_chart_part(editor: &Editor, part: Option<Part>) -> bool {
    let Some(kept) = Kept::of(editor) else {
        return false;
    };
    let at = selected_chart(editor).map(|(at, _)| at);
    let part = at.zip(part.filter(|part| *part != Part::ChartArea));
    kept.part.replace(part.clone()) != part
}

/// What is formatted in a selected chart: the selected part, or the ground of the chart.
pub(crate) fn formatted_part(editor: &Editor) -> Option<(Rc<ChartSpace>, Part)> {
    let space = chart_space(editor)?;
    Some((space, chart_part(editor).unwrap_or(Part::ChartArea)))
}

/// Changes the selected chart. `false` where nothing was changed.
pub(crate) fn change_chart(
    editor: &mut Editor,
    change: impl FnOnce(&ChartSpace, &mut ChartEditor<'_>) -> bool,
) -> bool {
    let (Some((at, _)), Some(space)) = (selected_chart(editor), chart_space(editor)) else {
        return false;
    };
    let Some(mut markup) = editor.document().chart_at(&at) else {
        return false;
    };
    let is_changed = ChartEditor::new(&mut markup, Place::Document)
        .is_ok_and(|mut chart| change(&space, &mut chart));
    is_changed && editor.set_chart(&at, &markup, None)
}

/// Changes the selected part of a chart, or the ground of it; `None` when no chart is selected.
pub(crate) fn change_part(
    editor: &mut Editor,
    change: impl FnOnce(&mut ChartEditor<'_>, &ChartSpace, Part) -> bool,
) -> Option<bool> {
    let (_, part) = formatted_part(editor)?;
    Some(change_chart(editor, |space, chart| {
        change(chart, space, part)
    }))
}

/// Puts a chart at the caret, with data that suits its kind to begin with.
pub(crate) fn insert_chart(editor: &mut Editor, kind: ChartKind) -> bool {
    let data = ChartWorkbook::sample(kind);
    let Some((markup, file)) = data.chart(kind, Place::Document).zip(data.to_file()) else {
        return false;
    };
    editor.insert_chart(&markup, &file, "Chart")
}

/// The workbook with the data of the selected chart.
pub(crate) fn chart_workbook(editor: &Editor) -> Option<ChartWorkbook> {
    let (at, _) = selected_chart(editor)?;
    let document = editor.document();
    let (markup, file) = (document.chart_at(&at)?, document.chart_workbook(&at));
    ChartWorkbook::read(&markup, defaults(document), file)
}

/// The selected chart and its workbook as they are in the file, to see whether they are others.
pub(crate) fn chart_files(editor: &Editor) -> Option<ChartFiles> {
    let (at, object) = selected_chart(editor)?;
    let document = editor.document();
    let (chart, _) = document.resource_data(drawing(&object)?.chart_resource()?)?;
    Some((chart, document.chart_workbook(&at)))
}

/// Gives other data to the selected chart.
pub(crate) fn set_chart_data(editor: &mut Editor, data: &ChartWorkbook) -> bool {
    let Some((at, _)) = selected_chart(editor) else {
        return false;
    };
    let markup = editor.document().chart_at(&at);
    let Some((mut markup, file)) = markup.zip(data.to_file()) else {
        return false;
    };
    data.write_to(&mut markup, Place::Document) && editor.set_chart(&at, &markup, Some(&file))
}

/// Puts the rows of the data of the selected chart in the place of its columns.
pub(crate) fn switch_chart_rows(editor: &mut Editor) -> bool {
    let data = chart_workbook(editor);
    let is_done = data.is_some_and(|mut data| data.switch_rows() && set_chart_data(editor, &data));
    if is_done {
        set_chart_part(editor, None);
    }
    is_done
}

/// The number of the series that is selected in a chart, or that the selected part belongs to, what
/// kind it has, and whether it is on the second axes.
pub(crate) fn series_kind(editor: &Editor) -> Option<(usize, ChartKind, bool)> {
    let ((at, _), part) = (selected_chart(editor)?, chart_part(editor)?);
    part.series()?;
    let mut markup = editor.document().chart_at(&at)?;
    let chart = ChartEditor::new(&mut markup, Place::Document).ok()?;
    chart.series_kind(&*chart_space(editor)?, part)
}

/// Shows one series of the selected chart as another kind, or on the other axes. It stays selected.
pub(crate) fn set_series_kind(
    editor: &mut Editor,
    index: usize,
    kind: ChartKind,
    is_secondary: bool,
) -> bool {
    let order = chart_space(editor).and_then(|space| Some(space.series().nth(index)?.1.order));
    let Some(wanted) = order else { return false };
    let is_done = change_chart(editor, |_, chart| {
        chart.set_series_kind(index, kind, is_secondary);
        true
    });
    // The series can be in another group now.
    let part = chart_space(editor).and_then(|space| space.part_of_order(wanted));
    set_chart_part(editor, part);
    is_done
}

impl WordSession {
    /// The selected chart as it was drawn, or as it would be.
    pub fn selected_chart(&self) -> Option<Rc<DocumentChart>> {
        let (_, object) = self.read(selected_chart)?;
        if let Some(chart) = self.painter().chart(&object) {
            return Some(chart);
        }
        let known = self.drawn_chart().borrow();
        if let Some((_, chart)) = known.as_ref().filter(|(of, _)| Arc::ptr_eq(of, &object)) {
            return Some(chart.clone());
        }
        drop(known);
        // Its page is not shown.
        let space = self.read(chart_space)?;
        let drawing = drawing(&object)?;
        let size = Size::new(emu_to_pixels(drawing.width), emu_to_pixels(drawing.height));
        let drawing = self.layout(|layout, painter| painter.draw_chart(layout, &space, size));
        let chart = Rc::new(DocumentChart { space, drawing });
        *self.drawn_chart().borrow_mut() = Some((object, chart.clone()));
        Some(chart)
    }

    /// The selected part of the selected chart; `None` while it is selected as a whole.
    pub fn chart_part(&self) -> Option<Part> {
        self.read(chart_part)
    }

    /// Selects a part of the selected chart, or the chart as a whole.
    pub fn select_chart_part(&self, part: Option<Part>) {
        if self.read(|editor| set_chart_part(editor, part)) {
            self.raise(crate::SessionChange {
                selection: true,
                ..crate::SessionChange::default()
            });
        }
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
        self.read(selected_chart).is_some()
    }

    /// The workbook with the data of the selected chart. Where a chart has none, or a link to one
    /// somewhere else, the values that are kept in the chart are in a new one.
    pub fn chart_workbook(&self) -> Option<ChartWorkbook> {
        self.read(chart_workbook)
    }

    /// Gives other data to the selected chart.
    pub fn set_chart_data(&self, data: &ChartWorkbook) -> bool {
        self.edit(|editor| set_chart_data(editor, data))
    }

    /// The parts of the selected chart from the back to the front, each once. The points of a
    /// series, its labels and the entries of the legend are in theirs.
    pub fn chart_parts(&self) -> Vec<Part> {
        let chart = self.selected_chart();
        chart.map_or_else(Vec::new, |chart| chart.drawing.whole_parts())
    }

    /// Selects the next part of the chart or the one before it; with `in_series`, the next point
    /// of the series that is selected.
    pub fn step_chart_part(&self, is_back: bool, in_series: bool) -> bool {
        let (Some(now), Some(chart)) = (self.chart_part(), self.selected_chart()) else {
            return false;
        };
        let next = chart.drawing.next_part(now, is_back, in_series);
        if next.is_some() {
            self.select_chart_part(next);
        }
        next.is_some()
    }

    /// Where the selected part is in its chart.
    pub(crate) fn chart_regions(&self) -> Option<(Part, Vec<Region>)> {
        let (part, chart) = (self.chart_part()?, self.selected_chart()?);
        let regions = chart.drawing.places(part);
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

    /// The text of the selected title of a chart or an axis.
    pub fn chart_title(&self) -> Option<String> {
        self.read(|editor| chart_space(editor)?.title_text(chart_part(editor)?))
    }

    /// Writes the text of the selected title; an empty one takes the title away.
    pub fn set_chart_title(&self, text: &str) -> bool {
        let Some(part) = self.chart_part() else {
            return false;
        };
        self.change_chart(|_, chart| chart.set_title_text(part, text))
    }

    /// The number of the series that is selected in a chart, or that the selected part belongs
    /// to, what kind it has, and whether it is on the second axes.
    pub fn chart_series_kind(&self) -> Option<(usize, ChartKind, bool)> {
        self.read(series_kind)
    }

    /// Shows one series of the selected chart as another kind, or on the other axes. It stays
    /// selected.
    pub fn set_chart_series_kind(&self, index: usize, kind: ChartKind, is_secondary: bool) -> bool {
        self.edit(|editor| set_series_kind(editor, index, kind, is_secondary))
    }
}

/// Puts a part of the selected chart somewhere else, while it is dragged.
pub(crate) fn place_part(editor: &mut Editor, part: Part, fractions: Rect) {
    editor.update_gesture(Action::Object, |editor| {
        change_chart(editor, |_, chart| chart.set_layout(part, Some(fractions)));
    });
}

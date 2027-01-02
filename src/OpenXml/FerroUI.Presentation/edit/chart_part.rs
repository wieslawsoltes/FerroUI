//! The parts of a selected chart: which one is selected, and the format of each.

use super::{Editor, Selection};
use crate::render::SlideChart;
use ferroui_drawingml::effect::Effects;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::properties::edit::{set_fill, set_line};
use ferroui_drawingml::properties::{Appearance, ShapeProperties, Styled};
use ferroui_drawingml::text::CharacterProperties;
use ferroui_geometry::{Matrix, Point, Rect};
use ferroui_openxml::Ns;
use ferroui_openxml_charts::edit::ChartEditor;
use ferroui_openxml_charts::{ChartKind, ChartSpace, Part, Place, Region};
use std::rc::Rc;

impl Selection {
    /// The selected part of the selected chart.
    pub fn chart_part(&self) -> Option<Part> {
        self.chart.filter(|_| self.shapes.len() == 1 && self.text.is_none() && self.cells.is_none())
    }
}

impl Editor {
    /// The selected chart as it is drawn.
    pub fn laid_chart(&self) -> Option<Rc<SlideChart>> {
        let id = self.selected_chart()?;
        self.renderer().chart(self.laid().shape(id)?)
    }

    /// The selected part of the selected chart, when it is there.
    pub fn chart_part(&self) -> Option<Part> {
        let part = self.selection().chart_part()?;
        self.laid_chart()?.drawing.has_part(part).then_some(part)
    }

    /// Selects a part of the selected chart, or the chart as a whole.
    pub fn select_chart_part(&mut self, part: Option<Part>) {
        if self.selected_chart().is_some() {
            let selection = self.selection().clone();
            self.select(Selection { chart: part, ..selection });
        }
    }

    /// The parts of the selected chart from the back to the front, each once. The points of a
    /// series, its labels and the entries of the legend are in theirs.
    pub fn chart_parts(&self) -> Vec<Part> {
        self.laid_chart().map_or_else(Vec::new, |chart| chart.drawing.whole_parts())
    }

    /// Selects the next part of the chart or the one before it; with `in_series`, the next point of
    /// the series that is selected.
    pub fn step_chart_part(&mut self, is_back: bool, in_series: bool) -> bool {
        let (Some(now), Some(chart)) = (self.chart_part(), self.laid_chart()) else { return false };
        let next = chart.drawing.next_part(now, is_back, in_series);
        self.select_chart_part(next);
        next.is_some()
    }

    /// What a click on a part of the selected chart selects: a series as a whole before one of its
    /// points, and the legend before one of its entries.
    pub fn chart_part_for_click(&self, hit: Part) -> Part {
        hit.for_click(self.selection().chart_part())
    }

    /// The part of the selected chart at a point of the sheet.
    pub fn chart_hit(&self, point: Point) -> Option<Part> {
        let laid = self.laid();
        let own = point * laid.shape(self.selected_chart()?)?.to_sheet().try_invert()?;
        self.laid_chart()?.drawing.hit(own)
    }

    /// Where the selected part is, and the way from there to the sheet.
    pub fn chart_regions(&self) -> Option<(Vec<Region>, Matrix)> {
        let regions = self.laid_chart()?.drawing.places(self.chart_part()?);
        let laid = self.laid();
        Some((regions, laid.shape(self.selected_chart()?)?.to_sheet()))
    }

    /// What is formatted in a selected chart: the selected part, or the ground of the chart.
    fn formatted_part(&self) -> Option<(u32, Part)> {
        let id = self.selected_chart()?;
        Some((id, self.chart_part().unwrap_or(Part::ChartArea)))
    }

    /// What the selected part of a chart says itself of its look.
    pub fn chart_part_properties(&self) -> Option<ShapeProperties> {
        let (_, part) = self.formatted_part()?;
        self.laid_chart()?.space.properties_of(part)
    }

    /// What the first selected shape looks like, or the selected part of a chart.
    pub fn look(&self) -> Option<Rc<Appearance>> {
        let Some(part) = self.chart_part_properties() else {
            let laid = self.laid();
            return Some(Rc::clone(&laid.shape(*self.selection().shapes.first()?)?.appearance));
        };
        fn own<T>(value: T) -> Option<Styled<T>> {
            Some(Styled { value, placeholder: None })
        }
        Some(Rc::new(Appearance {
            fill: part.fill.and_then(own),
            line: part.line.and_then(|line| own(Line::clone(&line))),
            effects: part.effects.and_then(own),
            scene: part.scene,
            shape: part.shape,
        }))
    }

    /// Whether the selected part of a chart is only a line.
    pub fn is_chart_line(&self) -> bool {
        self.chart_part().is_some_and(Part::is_line)
    }

    /// Changes the selected chart.
    pub fn change_selected_chart(
        &mut self,
        name: &'static str,
        change: impl FnOnce(&mut ChartEditor<'_>) -> bool,
    ) -> bool {
        self.selected_chart().is_some_and(|id| self.change_chart(id, name, change))
    }

    /// Changes the selected part of a chart, or the ground of the chart, from what it was.
    fn change_formatted(
        &mut self,
        name: &'static str,
        change: impl FnOnce(&mut ChartEditor<'_>, &ChartSpace, Part) -> bool,
    ) -> Option<bool> {
        let (id, part) = self.formatted_part()?;
        let chart = self.laid_chart()?;
        Some(self.change_chart(id, name, |editor| change(editor, &chart.space, part)))
    }

    /// The number of the series that is selected in a chart, or that the selected part belongs to,
    /// what kind it has, and whether it is on the second axes.
    pub fn chart_series_kind(&self) -> Option<(usize, ChartKind, bool)> {
        let part = self.chart_part()?;
        let mut markup = self.chart_markup(self.selected_chart()?)?;
        ChartEditor::new(&mut markup, Place::Slide).ok()?.series_kind(&self.laid_chart()?.space, part)
    }

    /// Shows one series of the selected chart as another kind, or on the other axes. It stays
    /// selected.
    pub fn set_chart_series_kind(&mut self, index: usize, kind: ChartKind, is_secondary: bool) -> bool {
        let order = |chart: &SlideChart, index: usize| chart.space.series().nth(index).map(|(_, series)| series.order);
        let Some(wanted) = self.laid_chart().and_then(|chart| order(&chart, index)) else { return false };
        self.run("Series Chart Type", None, |editor| {
            let is_done = editor.change_selected_chart("Series Chart Type", |chart| {
                chart.set_series_kind(index, kind, is_secondary);
                true
            });
            // The series can be in another group now.
            let part = editor.laid_chart().and_then(|chart| chart.space.part_of_order(wanted));
            editor.select_chart_part(part);
            is_done
        })
    }

    /// Puts the rows of the data of the selected chart in the place of its columns.
    pub fn switch_chart_rows(&mut self) -> bool {
        let Some(id) = self.selected_chart() else { return false };
        let Some(mut data) = self.chart_workbook(id) else { return false };
        if !data.switch_rows() {
            return false;
        }
        self.select_chart_part(None);
        self.set_chart_data(id, &data)
    }

    /// Fills the selected part of a chart; `None` when none is selected.
    pub(super) fn fill_chart(&mut self, fill: &Fill) -> Option<bool> {
        self.change_formatted("Shape Fill", |chart, space, part| chart.set_fill(space, part, fill))
    }

    /// Gives the selected part of a chart its automatic fill again.
    pub fn clear_chart_fill(&mut self) -> bool {
        let change = |chart: &mut ChartEditor<'_>, space: &ChartSpace, part| match space.fills_marks(part) {
            true => chart.format_marker(part, |marker| {
                if let Some(properties) = marker.child_mut(Ns::C, "spPr") {
                    set_fill(properties, None);
                }
            }),
            false => chart.format(part, |properties| set_fill(properties, None)),
        };
        self.change_formatted("Shape Fill", change).unwrap_or(false)
    }

    /// Gives the selected part of a chart its automatic line again.
    pub fn clear_chart_line(&mut self) -> bool {
        let change = |chart: &mut ChartEditor<'_>, _: &ChartSpace, part| {
            chart.format(part, |properties| set_line(properties, None))
        };
        self.change_formatted("Shape Outline", change).unwrap_or(false)
    }

    pub(super) fn change_chart_line(&mut self, change: &dyn Fn(&mut Line)) -> Option<bool> {
        self.change_formatted("Shape Outline", |chart, space, part| chart.change_line(space, part, change))
    }

    pub(super) fn change_chart_effects(&mut self, change: &dyn Fn(&mut Effects)) -> Option<bool> {
        self.change_formatted("Shape Effects", |chart, space, part| chart.change_effects(space, part, change))
    }

    /// The selected part of a chart when it has text. All labels of a series are its text.
    fn part_with_text(&self) -> Option<Part> {
        let (_, part) = self.formatted_part()?;
        let Part::Series { group, series } = part else { return Some(part).filter(|part| part.has_text()) };
        let chart = self.laid_chart()?;
        let series = chart.space.chart.plot.groups.get(group)?.series.get(series)?;
        series.labels.is_some().then_some(part)
    }

    /// The look of the text of the selected part of a chart.
    pub(super) fn chart_characters(&self) -> Option<CharacterProperties> {
        let part = labels_of(self.part_with_text()?);
        Some(self.laid_chart()?.space.characters_of(part))
    }

    /// Changes the look of the text of the selected part, or of all texts of the chart.
    pub(super) fn change_chart_characters(
        &mut self,
        name: &'static str,
        change: &dyn Fn(&mut CharacterProperties, &CharacterProperties),
    ) -> Option<bool> {
        self.part_with_text()?;
        self.change_formatted(name, |chart, space, part| {
            let Part::Series { group, series } = part else { return chart.change_characters(space, part, change) };
            let base = space.characters_of(labels_of(part));
            let number = chart.series_number(group, series);
            chart.format_labels(number, |element| {
                let mut own = CharacterProperties::read(element);
                let mut resolved = own.clone();
                resolved.inherit(&base);
                change(&mut own, &resolved);
                *element = own.write(&element.local);
            })
        })
    }

    /// Deletes the selected part of a chart; `None` when none is selected.
    pub(super) fn delete_chart_part(&mut self) -> Option<bool> {
        let part = self.chart_part()?;
        if part == Part::ChartArea {
            return None;
        }
        Some(self.run("Delete", None, |editor| {
            let is_done = editor.change_selected_chart("Delete", |chart| chart.delete(part));
            if is_done {
                editor.select_chart_part(None);
            }
            is_done
        }))
    }

    /// Whether the user can move a part of a chart, and whether it can be given a size.
    pub fn can_move_chart_part(part: Part) -> (bool, bool) {
        part.can_move()
    }

    /// Puts the selected part where the user has moved it, in device-independent pixels from the
    /// corner of the chart.
    pub fn place_chart_part(&mut self, area: Rect) -> bool {
        let (Some(part), Some(chart)) = (self.chart_part(), self.laid_chart()) else { return false };
        let area = chart.drawing.fractions(area);
        self.change_selected_chart("Move Chart Element", |chart| chart.set_layout(part, Some(area)))
    }

    /// The text of the selected title.
    pub fn chart_title_text(&self) -> Option<String> {
        self.laid_chart()?.space.title_text(self.chart_part()?)
    }

    pub fn set_chart_title_text(&mut self, text: &str) -> bool {
        let Some(part) = self.chart_part() else { return false };
        self.change_selected_chart("Typing", |chart| chart.set_title_text(part, text))
    }
}

/// What stands for all labels of a series: a label that no point has.
fn labels_of(part: Part) -> Part {
    match part {
        Part::Series { group, series } => Part::Label { group, series, point: usize::MAX },
        part => part,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::tests::{check, editor};
    use ferroui_drawingml::color::DrawingColor;
    use ferroui_openxml_charts::edit::LabelContent;
    use ferroui_openxml_charts::model::LegendPosition;
    use ferroui_openxml_charts::Stacking;

    const COLUMNS: ChartKind = ChartKind::Column(Stacking::None);
    const SERIES: Part = Part::Series { group: 0, series: 1 };

    fn red() -> Fill {
        Fill::Solid(DrawingColor::rgb(0xff0000))
    }

    #[test]
    fn parts_are_hit_selected_and_deleted() {
        let mut editor = editor();
        editor.insert_chart(COLUMNS).unwrap();
        assert_eq!(editor.chart_part(), None);
        assert!(editor.change_selected_chart("Title", |chart| chart.set_title(Part::Title, Some("Sales"))));
        editor.select_chart_part(Some(Part::Title));
        let (regions, to_sheet) = editor.chart_regions().unwrap();
        let middle = regions[0].bounds().unwrap().center() * to_sheet;
        assert_eq!(editor.chart_hit(middle), Some(Part::Title));
        assert_eq!(editor.chart_title_text().as_deref(), Some("Sales"));
        assert!(editor.set_chart_title_text("More sales"));
        assert_eq!(editor.chart_title_text().as_deref(), Some("More sales"));
        assert!(editor.delete());
        assert_eq!((editor.chart_part(), editor.selected_chart().is_some()), (None, true), "only the title is gone");
        assert!(editor.undo());
        assert_eq!(editor.chart_part(), Some(Part::Title));
        editor.select_chart_part(Some(SERIES));
        assert_eq!(editor.chart_regions().unwrap().0.len(), 4, "a column for each category");
        assert!(editor.delete());
        assert_eq!(editor.laid_chart().unwrap().counts().0, 2);
        assert!(editor.delete(), "then the chart itself");
        assert!(editor.selection().is_empty());
        check(&editor);
    }

    #[test]
    fn the_format_goes_to_the_selected_part() {
        let mut editor = editor();
        editor.insert_chart(COLUMNS).unwrap();
        for part in [None, Some(Part::PlotArea), Some(SERIES), Some(Part::Point { group: 0, series: 0, point: 2 })] {
            editor.select_chart_part(part);
            assert!(editor.set_fill(&red()), "{part:?}");
            assert!(editor.change_line(|line| line.width = Some(38_100)), "{part:?}");
            let own = editor.chart_part_properties().unwrap();
            assert_eq!((own.fill, own.line.unwrap().width), (Some(red()), Some(38_100)), "{part:?}");
        }
        let chart = editor.laid_chart().unwrap();
        let series = &chart.space.chart.plot.groups[0].series;
        assert_ne!(series[0].properties.fill, Some(red()), "only one of its points has it");
        assert_ne!(series[2].properties.fill, Some(red()));
        check(&editor);
    }

    #[test]
    fn the_fill_of_a_line_is_that_of_its_markers() {
        let mut editor = editor();
        editor.insert_chart(ChartKind::Line { stacking: Stacking::None, has_markers: true }).unwrap();
        editor.select_chart_part(Some(SERIES));
        assert!(editor.set_fill(&red()));
        let chart = editor.laid_chart().unwrap();
        let series = &chart.space.chart.plot.groups[0].series[1];
        assert_eq!(series.properties.fill, None);
        assert_eq!(series.marker.as_ref().unwrap().properties.fill, Some(red()));
        check(&editor);
        // Without a look of their own, the marks and the line have the automatic one.
        assert!(editor.clear_chart_fill() && editor.clear_chart_line());
        let chart = editor.laid_chart().unwrap();
        let series = &chart.space.chart.plot.groups[0].series[1];
        assert_eq!((&series.properties.fill, &series.properties.line), (&None, &None));
        assert_eq!(series.marker.as_ref().unwrap().properties.fill, None);
        check(&editor);
    }

    #[test]
    fn the_look_of_texts_is_that_of_a_part_or_of_all() {
        let mut editor = editor();
        editor.insert_chart(COLUMNS).unwrap();
        editor.change_selected_chart("Chart", |chart| {
            chart.set_title(Part::Title, Some("Sales"));
            chart.set_legend(Some(LegendPosition::Right));
            chart.set_labels(None, Some(LabelContent { value: true, ..LabelContent::default() }), None);
            true
        });
        editor.select_chart_part(Some(Part::Title));
        assert!(editor.toggle_bold());
        assert_eq!(editor.text_format().characters.bold, Some(true));
        editor.select_chart_part(Some(Part::Legend));
        assert_ne!(editor.text_format().characters.bold, Some(true));
        assert!(editor.set_font_size(20.0));
        assert_eq!(editor.text_format().characters.size, Some(2_000));
        editor.select_chart_part(None);
        assert!(editor.set_font_size(9.0));
        for part in [None, Some(Part::Title), Some(Part::Legend), Some(Part::Label { group: 0, series: 0, point: 0 })] {
            editor.select_chart_part(part);
            assert_eq!(editor.text_format().characters.size, Some(900), "{part:?}");
        }
        check(&editor);
    }

    #[test]
    fn all_labels_of_a_series_have_its_text() {
        let mut editor = editor();
        editor.insert_chart(COLUMNS).unwrap();
        let series = Some(Part::Series { group: 0, series: 1 });
        editor.select_chart_part(series);
        assert!(!editor.text_format().has_text, "without labels there is no text");
        editor.change_selected_chart("Labels", |chart| {
            chart.set_labels(None, Some(LabelContent { value: true, ..Default::default() }), None);
            true
        });
        editor.select_chart_part(Some(Part::Label { group: 0, series: 1, point: 2 }));
        assert!(editor.set_font_size(8.0));
        editor.select_chart_part(series);
        assert!(editor.set_font_size(20.0) && editor.toggle_bold());
        for (series, has_size) in [(0, false), (1, true)] {
            for point in 0..3 {
                editor.select_chart_part(Some(Part::Label { group: 0, series, point }));
                assert_eq!(editor.text_format().characters.size == Some(2_000), has_size, "{series} {point}");
            }
        }
        check(&editor);
    }

    #[test]
    fn a_legend_is_put_where_it_is_moved() {
        let mut editor = editor();
        editor.insert_chart(COLUMNS).unwrap();
        editor.change_selected_chart("Legend", |chart| {
            chart.set_legend(Some(LegendPosition::Right));
            true
        });
        editor.select_chart_part(Some(Part::Legend));
        assert!(editor.place_chart_part(Rect::new(40.0, 30.0, 120.0, 90.0)));
        let area = editor.chart_regions().unwrap().0[0].bounds().unwrap();
        assert!((area.x - 40.0).abs() < 1.0 && (area.y - 30.0).abs() < 1.0, "{area:?}");
        check(&editor);
    }
}

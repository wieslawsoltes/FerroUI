//! The parts of a selected chart: which one is selected, and the format of each.

use super::{Editor, Selection};
use crate::render::SlideChart;
use ferroui_drawingml::effect::Effects;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::properties::{edit as set, Appearance, ShapeProperties, Styled};
use ferroui_drawingml::text::{CharacterProperties, TextBody};
use ferroui_geometry::{Matrix, Point, Rect};
use ferroui_openxml::{Element, Ns};
use ferroui_openxml_charts::edit::{ChartEditor, SeriesIn};
use ferroui_openxml_charts::model::{Axis, Chart, ChartText, Group, GroupKind, Series, Title};
use ferroui_openxml_charts::{ChartKind, ChartSpace, Part, Place, Region};
use std::rc::Rc;

impl Selection {
    /// The selected part of the selected chart.
    pub fn chart_part(&self) -> Option<Part> {
        self.chart.filter(|_| self.shapes.len() == 1 && self.text.is_none() && self.cells.is_none())
    }
}

/// What a part of a chart belongs to in the model of the chart.
struct Found<'a> {
    space: &'a ChartSpace,
    chart: &'a Chart,
}

impl<'a> Found<'a> {
    fn new(space: &'a ChartSpace) -> Self {
        Self { space, chart: &space.chart }
    }

    fn group(&self, group: usize) -> Option<&'a Group> {
        self.chart.plot.groups.get(group)
    }

    fn series(&self, group: usize, series: usize) -> Option<&'a Series> {
        self.group(group)?.series.get(series)
    }

    fn axis(&self, id: u32) -> Option<&'a Axis> {
        self.chart.plot.axes.iter().find(|axis| axis.id == id)
    }

    fn title(&self, part: Part) -> Option<&'a Title> {
        match part {
            Part::Title => self.chart.title.as_ref(),
            Part::AxisTitle(id) => self.axis(id)?.title.as_ref(),
            Part::AxisUnit(id) => self.axis(id)?.display_unit.as_ref()?.label.as_ref(),
            Part::TrendlineLabel { group, series, index } => {
                self.series(group, series)?.trendlines.get(index)?.label.as_ref()
            }
            _ => None,
        }
    }

    /// What a part says itself of its look.
    fn properties(&self, part: Part) -> Option<ShapeProperties> {
        let plot = &self.chart.plot;
        let wall = |wall: &'a Option<ferroui_openxml_charts::model::Wall>| wall.as_ref().map(|wall| &wall.properties);
        let own = match part {
            Part::ChartArea => Some(&self.space.properties),
            Part::PlotArea => Some(&plot.properties),
            Part::Title | Part::AxisTitle(_) | Part::AxisUnit(_) | Part::TrendlineLabel { .. } => {
                self.title(part).map(|title| &title.properties)
            }
            Part::Legend | Part::LegendEntry(_) => self.chart.legend.as_ref().map(|legend| &legend.properties),
            Part::Axis(id) => self.axis(id).map(|axis| &axis.properties),
            Part::MajorGrid(id) => self.axis(id)?.major_grid.as_ref(),
            Part::MinorGrid(id) => self.axis(id)?.minor_grid.as_ref(),
            Part::Series { group, series } => self.series(group, series).map(|series| &series.properties),
            Part::Point { group, series, point } => {
                let series = self.series(group, series)?;
                series.point(point).map(|point| &point.properties).or(Some(&series.properties))
            }
            Part::Label { group, series, point } => {
                let labels = self.series(group, series)?.labels.as_ref()?;
                let own = labels.points.iter().find(|label| label.index as usize == point);
                let own = own.and_then(|label| label.format.properties.as_ref());
                own.or(labels.format.properties.as_ref()).map(|properties| &**properties)
            }
            Part::Trendline { group, series, index } => {
                self.series(group, series)?.trendlines.get(index).map(|line| &line.properties)
            }
            Part::ErrorBars { group, series, index } => {
                self.series(group, series)?.error_bars.get(index).map(|bars| &bars.properties)
            }
            Part::SeriesLines(group) => self.group(group)?.series_lines.as_ref(),
            Part::DropLines(group) => self.group(group)?.drop_lines.as_ref(),
            Part::HighLowLines(group) => self.group(group)?.high_low_lines.as_ref(),
            Part::UpBars(group) => self.group(group)?.up_down_bars.as_ref()?.up.as_ref(),
            Part::DownBars(group) => self.group(group)?.up_down_bars.as_ref()?.down.as_ref(),
            Part::DataTable => plot.table.as_ref().map(|table| &table.properties),
            Part::Floor => wall(&self.chart.floor),
            Part::SideWall => wall(&self.chart.side_wall),
            Part::BackWall => wall(&self.chart.back_wall),
        };
        own.cloned()
    }

    /// The text of a part, for the look that it says itself.
    fn text(&self, part: Part) -> Option<&'a TextBody> {
        if let Some(title) = self.title(part) {
            return match &title.text {
                Some(ChartText::Rich(body)) => Some(body),
                _ => title.text_properties.as_deref(),
            };
        }
        match part {
            Part::Legend => self.chart.legend.as_ref()?.text.as_deref(),
            Part::LegendEntry(index) => {
                let legend = self.chart.legend.as_ref()?;
                let own = legend.entries.iter().find(|entry| entry.index == index);
                own.and_then(|entry| entry.text.as_deref()).or(legend.text.as_deref())
            }
            Part::Axis(id) => self.axis(id)?.text.as_deref(),
            Part::DataTable => self.chart.plot.table.as_ref()?.text.as_deref(),
            Part::Label { group, series, point } => {
                let labels = self.series(group, series)?.labels.as_ref()?;
                let own = labels.points.iter().find(|label| label.index as usize == point);
                let own = own.and_then(|label| label.text.as_deref().or(label.format.text.as_deref()));
                own.or(labels.format.text.as_deref())
            }
            _ => None,
        }
    }

    /// The characters of a part, with what the whole chart says over what Office takes without.
    fn characters(&self, part: Part) -> CharacterProperties {
        let size = if part == Part::Title { 1_800 } else { 1_000 };
        let mut characters = CharacterProperties { size: Some(size), ..CharacterProperties::default() };
        for body in [self.space.text.as_deref(), self.text(part)].into_iter().flatten() {
            let Some(paragraph) = body.paragraphs.first() else { continue };
            if let Some(own) = &paragraph.properties.characters {
                characters.apply(own);
            }
            if let Some(run) = paragraph.runs.first() {
                characters.apply(&run.properties);
            }
        }
        characters
    }
}

/// Whether a part has a text whose look can be changed.
fn has_text(part: Part) -> bool {
    use Part as P;
    matches!(part, P::Title | P::AxisTitle(_) | P::AxisUnit(_) | P::Legend | P::LegendEntry(_) | P::Axis(_))
        || matches!(part, P::Label { .. } | P::TrendlineLabel { .. } | P::DataTable | P::ChartArea)
}

fn is_text_properties(element: &Element) -> bool {
    element.ns == Ns::A && matches!(&*element.local, "defRPr" | "rPr" | "endParaRPr")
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
        let chart = self.laid_chart()?;
        let is_there = chart.drawing.parts.iter().any(|drawn| match (part, drawn.part) {
            (Part::Series { group, series }, Part::Point { group: own, series: of, .. }) => {
                (group, series) == (own, of)
            }
            (part, drawn) => part == drawn,
        });
        is_there.then_some(part)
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
        let Some(chart) = self.laid_chart() else { return Vec::new() };
        let mut parts = vec![Part::ChartArea];
        for drawn in &chart.drawing.parts {
            let part = match drawn.part {
                Part::Point { group, series, .. } | Part::Label { group, series, .. } => Part::Series { group, series },
                Part::LegendEntry(_) => Part::Legend,
                part => part,
            };
            if drawn.region != Region::None && !parts.contains(&part) {
                parts.push(part);
            }
        }
        parts
    }

    /// Selects the next part of the chart or the one before it; with `in_series`, the next point of
    /// the series that is selected.
    pub fn step_chart_part(&mut self, is_back: bool, in_series: bool) -> bool {
        let Some(now) = self.chart_part() else { return false };
        let parts = match now {
            Part::Series { group, series } | Part::Point { group, series, .. } if in_series => {
                let Some(chart) = self.laid_chart() else { return false };
                let is_own = |part: &Part| matches!(*part, Part::Point { group: own, series: of, .. } if (own, of) == (group, series));
                let points = chart.drawing.parts.iter().map(|drawn| drawn.part).filter(is_own);
                std::iter::once(Part::Series { group, series }).chain(points).collect()
            }
            _ => self.chart_parts(),
        };
        let now = match now {
            Part::Point { group, series, .. } | Part::Label { group, series, .. } if !in_series => {
                Part::Series { group, series }
            }
            Part::LegendEntry(_) => Part::Legend,
            now => now,
        };
        let Some(at) = parts.iter().position(|part| *part == now) else { return false };
        let next = (at + if is_back { parts.len() - 1 } else { 1 }) % parts.len();
        self.select_chart_part(Some(parts[next]));
        true
    }

    /// What a click on a part of the selected chart selects: a series as a whole before one of its
    /// points, and the legend before one of its entries.
    pub fn chart_part_for_click(&self, hit: Part) -> Part {
        let now = self.selection().chart_part();
        match hit {
            Part::Point { group, series, .. } => {
                let is_in = matches!(now, Some(Part::Series { group: own, series: of } | Part::Point { group: own, series: of, .. })
                    if (own, of) == (group, series));
                if is_in {
                    hit
                } else {
                    Part::Series { group, series }
                }
            }
            Part::LegendEntry(_) if !matches!(now, Some(Part::Legend | Part::LegendEntry(_))) => Part::Legend,
            hit => hit,
        }
    }

    /// The part of the selected chart at a point of the sheet.
    pub fn chart_hit(&self, point: Point) -> Option<Part> {
        let laid = self.laid();
        let own = point * laid.shape(self.selected_chart()?)?.to_sheet().try_invert()?;
        self.laid_chart()?.drawing.hit(own)
    }

    /// Where the selected part is, and the way from there to the sheet.
    pub fn chart_regions(&self) -> Option<(Vec<Region>, Matrix)> {
        let part = self.chart_part()?;
        let chart = self.laid_chart()?;
        let mut regions: Vec<Region> = chart.drawing.regions(part).cloned().collect();
        if let (true, Part::Series { group, series }) = (regions.is_empty(), part) {
            let is_own =
                |part: Part| matches!(part, Part::Point { group: own, series: of, .. } if (own, of) == (group, series));
            regions =
                chart.drawing.parts.iter().filter(|drawn| is_own(drawn.part)).map(|it| it.region.clone()).collect();
        }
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
        Found::new(&self.laid_chart()?.space).properties(part)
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
        use Part as P;
        let part = self.chart_part();
        part.is_some_and(|part| {
            matches!(part, P::MajorGrid(_) | P::MinorGrid(_) | P::Trendline { .. } | P::ErrorBars { .. })
                || matches!(part, P::SeriesLines(_) | P::DropLines(_) | P::HighLowLines(_))
        })
    }

    /// Changes the selected chart.
    pub fn change_selected_chart(
        &mut self,
        name: &'static str,
        change: impl FnOnce(&mut ChartEditor<'_>) -> bool,
    ) -> bool {
        self.selected_chart().is_some_and(|id| self.change_chart(id, name, change))
    }

    /// Whether the fill of a part is that of the marks at its points.
    fn fills_marks(&self, part: Part) -> bool {
        let (Part::Series { group, .. } | Part::Point { group, .. }) = part else { return false };
        let chart = self.laid_chart();
        let group = chart.as_ref().and_then(|chart| chart.space.chart.plot.groups.get(group));
        group.is_some_and(|group| {
            matches!(
                group.kind,
                GroupKind::Line { .. } | GroupKind::Scatter | GroupKind::Radar { .. } | GroupKind::Stock
            )
        })
    }

    /// The number of the series that is selected in a chart, or that the selected part belongs to,
    /// what kind it has, and whether it is on the second axes.
    pub fn chart_series_kind(&self) -> Option<(usize, ChartKind, bool)> {
        let (group, series) = match self.chart_part()? {
            Part::Series { group, series } | Part::Point { group, series, .. } | Part::Label { group, series, .. } => {
                (group, series)
            }
            _ => return None,
        };
        let chart = self.laid_chart()?;
        let plot = &chart.space.chart.plot;
        let kinds = ChartEditor::new(&mut self.chart_markup(self.selected_chart()?)?, Place::Slide).ok()?.group_kinds();
        let kind = kinds.get(group).copied().flatten()?;
        let before: usize = plot.groups.iter().take(group).map(|group| group.series.len()).sum();
        let is_secondary = plot.groups.first()?.axes != plot.groups.get(group)?.axes;
        Some((before + series, kind, is_secondary))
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
            let part = editor.laid_chart().and_then(|chart| {
                let groups = chart.space.chart.plot.groups.iter().enumerate();
                let mut all = groups.flat_map(|(group, content)| {
                    content.series.iter().enumerate().map(move |(series, content)| (content.order, group, series))
                });
                let (_, group, series) = all.find(|(order, ..)| *order == wanted)?;
                Some(Part::Series { group, series })
            });
            editor.select_chart_part(part);
            is_done
        })
    }

    /// Puts the rows of the data of the selected chart in the place of its columns.
    pub fn switch_chart_rows(&mut self) -> bool {
        let Some(id) = self.selected_chart() else { return false };
        let Some(mut data) = self.chart_workbook(id) else { return false };
        let Some(table) = &mut data.table else { return false };
        table.series_in = match table.series_in {
            SeriesIn::Columns => SeriesIn::Rows,
            SeriesIn::Rows => SeriesIn::Columns,
        };
        self.select_chart_part(None);
        self.set_chart_data(id, &data)
    }

    /// Fills the selected part of a chart; `None` when none is selected.
    pub(super) fn fill_chart(&mut self, fill: &Fill) -> Option<bool> {
        let (id, part) = self.formatted_part()?;
        let marks = self.fills_marks(part);
        Some(self.change_chart(id, "Shape Fill", |chart| {
            if !marks {
                return chart.format(part, |properties| set::set_fill(properties, Some(fill)));
            }
            chart.format_marker(part, |marker| {
                let mut properties =
                    marker.child(Ns::C, "spPr").cloned().unwrap_or_else(|| Element::new(Ns::C, "spPr"));
                set::set_fill(&mut properties, Some(fill));
                marker.children.retain(
                    |node| !matches!(node, ferroui_openxml::xml::Node::Element(child) if child.is(Ns::C, "spPr")),
                );
                marker.push(properties);
            })
        }))
    }

    pub(super) fn change_chart_line(&mut self, change: &dyn Fn(&mut Line)) -> Option<bool> {
        let (id, part) = self.formatted_part()?;
        let mut line =
            self.chart_part_properties().and_then(|known| known.line.as_deref().cloned()).unwrap_or_default();
        change(&mut line);
        Some(self.change_chart(id, "Shape Outline", |chart| {
            chart.format(part, |properties| set::set_line(properties, Some(&line)))
        }))
    }

    pub(super) fn change_chart_effects(&mut self, change: &dyn Fn(&mut Effects)) -> Option<bool> {
        let (id, part) = self.formatted_part()?;
        let known = self.chart_part_properties().and_then(|known| known.effects.as_deref().cloned());
        let mut effects = known.unwrap_or_default();
        change(&mut effects);
        Some(self.change_chart(id, "Shape Effects", |chart| {
            chart.format(part, |properties| set::set_effects(properties, Some(&effects)))
        }))
    }

    /// The look of the text of the selected part of a chart.
    pub(super) fn chart_characters(&self) -> Option<CharacterProperties> {
        let (_, part) = self.formatted_part().filter(|(_, part)| has_text(*part))?;
        Some(Found::new(&self.laid_chart()?.space).characters(part))
    }

    /// Changes the look of the text of the selected part, or of all texts of the chart.
    pub(super) fn change_chart_characters(
        &mut self,
        name: &'static str,
        change: &dyn Fn(&mut CharacterProperties, &CharacterProperties),
    ) -> Option<bool> {
        let (id, part) = self.formatted_part()?;
        let base = self.chart_characters()?;
        let edit = |element: &mut Element| {
            let mut own = CharacterProperties::read(element);
            let mut resolved = own.clone();
            resolved.inherit(&base);
            change(&mut own, &resolved);
            *element = own.write(&element.local);
        };
        if part != Part::ChartArea {
            return Some(self.change_chart(id, name, |chart| chart.format_text(part, edit)));
        }
        let mut markup = self.chart_markup(id)?;
        // The texts without a look of their own have that of the chart.
        let is_made =
            ChartEditor::new(&mut markup, Place::Slide).is_ok_and(|mut chart| chart.format_text(part, |_| {}));
        markup.visit_mut(&mut |element| {
            if is_text_properties(element) {
                edit(element);
            }
        });
        Some(is_made && self.run(name, None, |editor| editor.put_chart(id, markup, None)))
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
        let has_size = matches!(part, Part::PlotArea | Part::Legend);
        (has_size || matches!(part, Part::Title | Part::AxisTitle(_) | Part::AxisUnit(_)), has_size)
    }

    /// Puts the selected part where the user has moved it, in device-independent pixels from the
    /// corner of the chart.
    pub fn place_chart_part(&mut self, area: Rect) -> bool {
        let (Some(part), Some(chart)) = (self.chart_part(), self.laid_chart()) else { return false };
        let size = chart.drawing.size;
        let area =
            Rect::new(area.x / size.width, area.y / size.height, area.width / size.width, area.height / size.height);
        self.change_selected_chart("Move Chart Element", |chart| chart.set_layout(part, Some(area)))
    }

    /// The text of the selected title.
    pub fn chart_title_text(&self) -> Option<String> {
        let part = self.chart_part()?;
        let chart = self.laid_chart()?;
        let found = Found::new(&chart.space);
        let title = found.title(part).filter(|_| !matches!(part, Part::TrendlineLabel { .. }))?;
        Some(match &title.text {
            Some(ChartText::Rich(body)) => body.text(),
            _ => match chart.space.series().next() {
                // The automatic text of the only series.
                Some((_, series)) if part == Part::Title && chart.counts().0 == 1 => series.name(),
                _ => None,
            }
            .unwrap_or_else(|| if part == Part::Title { "Chart Title" } else { "Axis Title" }.to_owned()),
        })
    }

    pub fn set_chart_title_text(&mut self, text: &str) -> bool {
        let Some(part) = self.chart_part() else { return false };
        self.change_selected_chart("Typing", |chart| match text.trim() {
            "" => chart.delete(part),
            _ => chart.set_title(part, Some(text)),
        })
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

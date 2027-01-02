//! The parts of a chart for a program in which they are selected and formatted: which there are,
//! which one is next, where each is, and what it says of its look.

use crate::draw::{ChartDrawing, Part, Region};
use crate::model::{ChartSpace, ChartText, Group, GroupKind, Series, Title, Wall};
use ferroui_drawingml::properties::ShapeProperties;
use ferroui_drawingml::text::{CharacterProperties, TextBody};
use ferroui_geometry::Rect;

impl Part {
    /// The group and the series that a series, one of its points or one of its labels belongs to.
    pub const fn series(self) -> Option<(usize, usize)> {
        match self {
            Self::Series { group, series } | Self::Point { group, series, .. } | Self::Label { group, series, .. } => {
                Some((group, series))
            }
            _ => None,
        }
    }

    /// The part that has this one in it: the series of a point or a label, and the legend of an entry.
    pub fn whole(self) -> Self {
        match self {
            Self::LegendEntry(_) => Self::Legend,
            part => part.series().map_or(part, |(group, series)| Self::Series { group, series }),
        }
    }

    /// What a click on this part selects, when `now` is selected: a series as a whole before one of
    /// its points, and the legend before one of its entries.
    pub fn for_click(self, now: Option<Self>) -> Self {
        let is_in = now.is_some_and(|now| now.whole() == self.whole());
        match self {
            Self::Point { .. } | Self::LegendEntry(_) if !is_in => self.whole(),
            part => part,
        }
    }

    /// Whether the part has a text whose look can be changed.
    pub const fn has_text(self) -> bool {
        matches!(
            self,
            Self::ChartArea
                | Self::Title
                | Self::AxisTitle(_)
                | Self::AxisUnit(_)
                | Self::Legend
                | Self::LegendEntry(_)
                | Self::Axis(_)
                | Self::Label { .. }
                | Self::TrendlineLabel { .. }
                | Self::DataTable
        )
    }

    /// Whether the part is only a line, which has nothing to fill.
    pub const fn is_line(self) -> bool {
        matches!(
            self,
            Self::MajorGrid(_)
                | Self::MinorGrid(_)
                | Self::Trendline { .. }
                | Self::ErrorBars { .. }
                | Self::SeriesLines(_)
                | Self::DropLines(_)
                | Self::HighLowLines(_)
        )
    }

    /// Whether the user can move the part, and whether it can be given a size.
    pub const fn can_move(self) -> (bool, bool) {
        match self {
            Self::PlotArea | Self::Legend => (true, true),
            Self::Title | Self::AxisTitle(_) | Self::AxisUnit(_) => (true, false),
            _ => (false, false),
        }
    }
}

impl ChartDrawing {
    fn points_of(&self, of: (usize, usize)) -> impl Iterator<Item = &crate::DrawnPart> {
        self.parts.iter().filter(move |drawn| matches!(drawn.part, Part::Point { .. }) && drawn.part.series() == Some(of))
    }

    /// Whether a part was drawn. A series is there with its points.
    pub fn has_part(&self, part: Part) -> bool {
        match part {
            Part::Series { group, series } => {
                self.regions(part).next().is_some() || self.points_of((group, series)).next().is_some()
            }
            part => self.regions(part).next().is_some(),
        }
    }

    /// The parts from the back to the front, each once. The points of a series, its labels and the
    /// entries of the legend are in theirs.
    pub fn whole_parts(&self) -> Vec<Part> {
        let mut parts = vec![Part::ChartArea];
        for drawn in &self.parts {
            let part = drawn.part.whole();
            if drawn.region != Region::None && !parts.contains(&part) {
                parts.push(part);
            }
        }
        parts
    }

    /// The part after another one or before it; with `in_series`, the next point of the series.
    pub fn next_part(&self, now: Part, is_back: bool, in_series: bool) -> Option<Part> {
        let (parts, now) = match now.series().filter(|_| in_series) {
            Some(of) => (std::iter::once(now.whole()).chain(self.points_of(of).map(|drawn| drawn.part)).collect(), now),
            None => (self.whole_parts(), now.whole()),
        };
        let at = parts.iter().position(|part| *part == now)?;
        parts.get((at + if is_back { parts.len() - 1 } else { 1 }) % parts.len()).copied()
    }

    /// Where a part is. A series without a place of its own is where its points are.
    pub fn places(&self, part: Part) -> Vec<Region> {
        let regions: Vec<Region> = self.regions(part).cloned().collect();
        match part {
            Part::Series { group, series } if regions.is_empty() => {
                self.points_of((group, series)).map(|drawn| drawn.region.clone()).collect()
            }
            _ => regions,
        }
    }

    /// A rectangle in the chart as fractions of its size, for [`ChartEditor::set_layout`].
    ///
    /// [`ChartEditor::set_layout`]: crate::edit::ChartEditor::set_layout
    pub fn fractions(&self, area: Rect) -> Rect {
        let (width, height) = (self.size.width.max(1.0), self.size.height.max(1.0));
        Rect::new(area.x / width, area.y / height, area.width / width, area.height / height)
    }
}

impl ChartSpace {
    fn group(&self, group: usize) -> Option<&Group> {
        self.chart.plot.groups.get(group)
    }

    /// A series by the places that a [`Part`] has of it.
    pub fn series_at(&self, group: usize, series: usize) -> Option<&Series> {
        self.group(group)?.series.get(series)
    }

    /// The number of a series among those of all groups.
    pub fn series_number(&self, group: usize, series: usize) -> usize {
        self.chart.plot.groups.iter().take(group).map(|group| group.series.len()).sum::<usize>() + series
    }

    /// The part for the series that was made as a certain one, in whatever group it is now.
    pub fn part_of_order(&self, order: u32) -> Option<Part> {
        let groups = self.chart.plot.groups.iter().enumerate();
        groups.into_iter().find_map(|(group, content)| {
            let series = content.series.iter().position(|series| series.order == order)?;
            Some(Part::Series { group, series })
        })
    }

    /// Whether a group is on the second axes.
    pub fn is_secondary(&self, group: usize) -> bool {
        let groups = &self.chart.plot.groups;
        groups.first().zip(groups.get(group)).is_some_and(|(first, group)| first.axes != group.axes)
    }

    /// Whether the fill of a part is that of the marks at its points.
    pub fn fills_marks(&self, part: Part) -> bool {
        let (Part::Series { group, .. } | Part::Point { group, .. }) = part else { return false };
        self.group(group).is_some_and(|group| {
            matches!(group.kind, GroupKind::Line { .. } | GroupKind::Scatter | GroupKind::Radar { .. } | GroupKind::Stock)
        })
    }

    fn title_of(&self, part: Part) -> Option<&Title> {
        match part {
            Part::Title => self.chart.title.as_ref(),
            Part::AxisTitle(id) => self.axis(id)?.title.as_ref(),
            Part::AxisUnit(id) => self.axis(id)?.display_unit.as_ref()?.label.as_ref(),
            Part::TrendlineLabel { group, series, index } => self.series_at(group, series)?.trendlines.get(index)?.label.as_ref(),
            _ => None,
        }
    }

    /// The text of a title: of the chart or of an axis.
    pub fn title_text(&self, part: Part) -> Option<String> {
        let title = self.title_of(part).filter(|_| !matches!(part, Part::TrendlineLabel { .. }))?;
        if let Some(ChartText::Rich(body)) = &title.text {
            return Some(body.text());
        }
        // The automatic text of the only series.
        let mut series = self.series();
        let only = series.next().filter(|_| part == Part::Title && series.next().is_none());
        let usual = if part == Part::Title { "Chart Title" } else { "Axis Title" };
        Some(only.and_then(|(_, series)| series.name()).unwrap_or_else(|| usual.to_owned()))
    }

    /// Whether the chart shows a title, also the automatic one: the name of its only series.
    pub fn has_title(&self) -> bool {
        let mut series = self.series();
        let has_name = series.next().is_some_and(|(_, series)| series.name().is_some()) && series.next().is_none();
        self.chart.title.is_some() || (has_name && !self.chart.has_no_automatic_title)
    }

    /// What a part says itself of its look.
    pub fn properties_of(&self, part: Part) -> Option<ShapeProperties> {
        let plot = &self.chart.plot;
        let wall = |wall: &'_ Option<Wall>| wall.as_ref().map(|wall| wall.properties.clone());
        let own = match part {
            Part::ChartArea => Some(&self.properties),
            Part::PlotArea => Some(&plot.properties),
            Part::Title | Part::AxisTitle(_) | Part::AxisUnit(_) | Part::TrendlineLabel { .. } => {
                self.title_of(part).map(|title| &title.properties)
            }
            Part::Legend | Part::LegendEntry(_) => self.chart.legend.as_ref().map(|legend| &legend.properties),
            Part::Axis(id) => self.axis(id).map(|axis| &axis.properties),
            Part::MajorGrid(id) => self.axis(id)?.major_grid.as_ref(),
            Part::MinorGrid(id) => self.axis(id)?.minor_grid.as_ref(),
            Part::Series { group, series } => self.series_at(group, series).map(|series| &series.properties),
            Part::Point { group, series, point } => {
                let series = self.series_at(group, series)?;
                series.point(point).map(|point| &point.properties).or(Some(&series.properties))
            }
            Part::Label { group, series, point } => {
                let labels = self.series_at(group, series)?.labels.as_ref()?;
                let own = labels.points.iter().find(|label| label.index as usize == point);
                let own = own.and_then(|label| label.format.properties.as_ref());
                own.or(labels.format.properties.as_ref()).map(|properties| &**properties)
            }
            Part::Trendline { group, series, index } => {
                self.series_at(group, series)?.trendlines.get(index).map(|line| &line.properties)
            }
            Part::ErrorBars { group, series, index } => {
                self.series_at(group, series)?.error_bars.get(index).map(|bars| &bars.properties)
            }
            Part::SeriesLines(group) => self.group(group)?.series_lines.as_ref(),
            Part::DropLines(group) => self.group(group)?.drop_lines.as_ref(),
            Part::HighLowLines(group) => self.group(group)?.high_low_lines.as_ref(),
            Part::UpBars(group) => self.group(group)?.up_down_bars.as_ref()?.up.as_ref(),
            Part::DownBars(group) => self.group(group)?.up_down_bars.as_ref()?.down.as_ref(),
            Part::DataTable => plot.table.as_ref().map(|table| &table.properties),
            Part::Floor => return wall(&self.chart.floor),
            Part::SideWall => return wall(&self.chart.side_wall),
            Part::BackWall => return wall(&self.chart.back_wall),
        };
        own.cloned()
    }

    /// The text of a part, for the look that it says itself.
    fn text_of(&self, part: Part) -> Option<&TextBody> {
        if let Some(title) = self.title_of(part) {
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
                let labels = self.series_at(group, series)?.labels.as_ref()?;
                let own = labels.points.iter().find(|label| label.index as usize == point);
                let own = own.and_then(|label| label.text.as_deref().or(label.format.text.as_deref()));
                own.or(labels.format.text.as_deref())
            }
            _ => None,
        }
    }

    /// The characters of a part, with what the whole chart says over what Office takes without.
    pub fn characters_of(&self, part: Part) -> CharacterProperties {
        let size = if part == Part::Title { 1_800 } else { 1_000 };
        let mut characters = CharacterProperties { size: Some(size), ..CharacterProperties::default() };
        for body in [self.text.as_deref(), self.text_of(part)].into_iter().flatten() {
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

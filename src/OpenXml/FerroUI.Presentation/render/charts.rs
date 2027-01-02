//! Charts in slides, and their parts in animations.

use super::lay_out::LaidShape;
use super::SlideRenderer;
use crate::timing::ChartStep;
use ferroui_drawingml::drawing::{Group, Scene};
use ferroui_drawingml::geometry::build_geometry;
use ferroui_geometry::{Rect, Size};
use ferroui_openxml::properties::ExtendedProperties;
use ferroui_openxml_charts::model::ChartSpace;
use ferroui_openxml_charts::{ChartDrawing, Defaults, Part, Region};
use std::rc::Rc;

use super::animated::outline;
use crate::model::{ShapeContent, SheetContext};

/// A chart of a slide with what it looks like.
pub struct SlideChart {
    /// The part with the chart.
    pub uri: String,
    pub space: ChartSpace,
    pub drawing: ChartDrawing,
}

impl SlideChart {
    /// The number of a series in all of the chart, whose groups have numbers of their own.
    fn series_number(&self, group: usize, series: usize) -> u32 {
        let before = self.space.chart.plot.groups.iter().take(group).map(|group| group.series.len()).sum::<usize>();
        (before + series) as u32
    }

    /// The number of series and the one of categories, for animations part by part.
    pub fn counts(&self) -> (u32, u32) {
        let series = self.space.chart.plot.groups.iter().flat_map(|group| &group.series);
        let (mut count, mut categories) = (0, 0);
        for series in series {
            count += 1;
            categories = categories.max(series.values.values.len() as u32);
        }
        (count, categories)
    }

    /// The series, and the point in it, that a part is for.
    fn place(&self, part: Part) -> Option<(u32, Option<u32>)> {
        match part {
            Part::Series { group, series }
            | Part::Trendline { group, series, .. }
            | Part::TrendlineLabel { group, series, .. }
            | Part::ErrorBars { group, series, .. } => Some((self.series_number(group, series), None)),
            Part::Point { group, series, point } | Part::Label { group, series, point } => {
                Some((self.series_number(group, series), Some(point as u32)))
            }
            _ => None,
        }
    }

    /// Whether a part is in a step, and when it is a line or an area in only some of its width, where.
    fn is_in(&self, step: ChartStep, part: Part, region: &Region) -> Option<Option<Rect>> {
        let place = self.place(part);
        let (series, category) = match step {
            ChartStep::Background => return place.is_none().then_some(None),
            ChartStep::Points => return place.is_some().then_some(None),
            ChartStep::Series(series) => (Some(series), None),
            ChartStep::Category(category) => (None, Some(category)),
            ChartStep::Point { series, category, .. } => (Some(series), Some(category)),
        };
        let (own_series, own_point) = place?;
        if series.is_some_and(|series| series != own_series) {
            return None;
        }
        match (category, own_point) {
            (None, _) => Some(None),
            (Some(category), Some(point)) => (category == point).then_some(None),
            (Some(category), None) => self.band(category, region).map(Some),
        }
    }

    /// Where everything is that comes with a step.
    pub fn area_of(&self, step: ChartStep) -> Rect {
        let areas = self.drawing.parts.iter().filter_map(|drawn| {
            let clip = self.is_in(step, drawn.part, &drawn.region)?;
            let own = drawn.scene.bounds();
            Some(clip.map_or(own, |clip| own.intersect(clip))).filter(|area| area.width > 0.0 || area.height > 0.0)
        });
        areas.reduce(|one, two| one.union(two)).unwrap_or_default()
    }

    /// The part of the width of a line or an area that comes with a category: the one from the
    /// category before it.
    fn band(&self, category: u32, region: &Region) -> Option<Rect> {
        let plot = self.drawing.plot.inflate(8.0);
        let index = category as usize;
        let (left, right) = match region {
            Region::Line(points) if points.len() > 1 => {
                let place = |index: usize| points.get(index).map(|point| point.x);
                let right = place(index)?;
                (if index == 0 { right } else { place(index - 1)? }, right)
            }
            _ => {
                let count = f64::from(self.counts().1.max(1));
                let at = |index: f64| self.drawing.plot.x + self.drawing.plot.width * index / count;
                (at(f64::from(category)), at(f64::from(category) + 1.0))
            }
        };
        let (left, right) = (left.min(right), left.max(right));
        (right > left).then(|| Rect::new(left, plot.y, right - left, plot.height))
    }
}

impl SlideRenderer {
    /// The chart of a shape; `None` for other shapes, and for a chart that cannot be read.
    pub fn chart(&self, laid: &LaidShape) -> Option<Rc<SlideChart>> {
        laid.chart.get_or_init(|| self.draw_chart(laid).map(Rc::new)).clone()
    }

    /// Draws a chart that is not in a shape as the sheets with a context would show it.
    pub fn draw_chart_sample(&self, context: &SheetContext, space: &ChartSpace, size: Size) -> ChartDrawing {
        let images = super::lay_out::PartImages::of_sheet(&context.package, &context.sheet);
        ferroui_openxml_charts::draw(space, size, &self.painter(context, &images), &self.text)
    }

    fn draw_chart(&self, laid: &LaidShape) -> Option<SlideChart> {
        let ShapeContent::Chart { relationship, .. } = &laid.shape.content else { return None };
        let context = &laid.context;
        let uri = context.sheet.resolve(relationship)?;
        let part = context.package.part(&uri)?;
        let version = ExtendedProperties::read(&context.package).ok().and_then(|known| known.get("AppVersion"));
        let defaults = Defaults::of_version(version.as_deref());
        let space = ChartSpace::parse(&part.data().ok()?, defaults).ok()?;
        // The pictures in a chart are those of its own part.
        let images = super::lay_out::PartImages::of_part(&context.package, &uri);
        let drawing = ferroui_openxml_charts::draw(&space, laid.size(), &self.painter(context, &images), &self.text);
        Some(SlideChart { uri, space, drawing })
    }

    /// What comes with each of the steps of an animation, and what comes with none of them.
    pub(super) fn chart_steps(&self, chart: &SlideChart, steps: &[ChartStep]) -> Vec<(Option<usize>, Scene, Rect)> {
        let mut scenes: Vec<(Option<usize>, Scene)> = Vec::new();
        let mut add = |step: Option<usize>, scene: &Scene, area: Option<Rect>| {
            let index = scenes.iter().position(|(known, _)| *known == step).unwrap_or_else(|| {
                scenes.push((step, Scene::new()));
                scenes.len() - 1
            });
            match area {
                None => scenes[index].1.append(scene),
                Some(area) => scenes[index].1.group(Group {
                    clip: Some(build_geometry(&*self.render, [&outline([area])], true)),
                    content: Rc::new(scene.clone()),
                    ..Group::default()
                }),
            }
        };
        for drawn in &chart.drawing.parts {
            let mut is_found = false;
            for (index, step) in steps.iter().enumerate() {
                if let Some(area) = chart.is_in(*step, drawn.part, &drawn.region) {
                    add(Some(index), &drawn.scene, area);
                    is_found = true;
                }
            }
            if !is_found {
                add(None, &drawn.scene, None);
            }
        }
        scenes
            .into_iter()
            .map(|(step, scene)| (step, scene.bounds(), scene))
            .map(|(step, area, scene)| (step, scene, area))
            .collect()
    }
}

//! Charts in slides, and their parts in animations.

use super::lay_out::{LaidShape, PartImages};
use super::SlideRenderer;
use crate::timing::ChartStep;
use ferroui_drawingml::drawing::{Group, Painter, Scene};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::geometry::build_geometry;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::properties::{ShapeProperties, ThemeContext};
use ferroui_geometry::{Rect, Size};
use ferroui_openxml::properties::ExtendedProperties;
use ferroui_openxml::{rel, Element};
use ferroui_openxml_charts::figure::{plain_styles, FigurePainter};
use ferroui_openxml_charts::model::ChartSpace;
use ferroui_openxml_charts::{ChartDrawing, Defaults, DrawnPart, Part, Region};
use std::rc::Rc;
use std::sync::Arc;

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

/// A chart in a slide has no ground and no frame where it does not say what they look like, unlike one
/// on a worksheet.
fn without_ground(space: &mut ChartSpace) {
    let clear = |properties: &mut ShapeProperties| {
        properties.fill.get_or_insert(Fill::None);
        if properties.line.as_ref().is_none_or(|line| line.fill.is_none()) {
            properties.line = Some(Arc::new(Line::none()));
        }
    };
    clear(&mut space.properties);
    clear(&mut space.chart.plot.properties);
}

impl SlideRenderer {
    /// The chart of a shape; `None` for other shapes, and for a chart that cannot be read.
    pub fn chart(&self, laid: &LaidShape) -> Option<Rc<SlideChart>> {
        laid.chart.get_or_init(|| self.draw_chart(laid).map(Rc::new)).clone()
    }

    /// Draws a chart that is not in a shape as the sheets with a context would show it.
    pub fn draw_chart_sample(&self, context: &SheetContext, space: &ChartSpace, size: Size) -> ChartDrawing {
        let images = PartImages::of_sheet(&context.package, &context.sheet);
        let mut space = space.clone();
        without_ground(&mut space);
        ferroui_openxml_charts::draw(&space, size, &self.painter(context, &images), &self.text)
    }

    fn draw_chart(&self, laid: &LaidShape) -> Option<SlideChart> {
        let ShapeContent::Chart { relationship, .. } = &laid.shape.content else { return None };
        let context = &laid.context;
        let uri = context.sheet.resolve(relationship)?;
        let part = context.package.part(&uri)?;
        let version = ExtendedProperties::read(&context.package).ok().and_then(|known| known.get("AppVersion"));
        let defaults = Defaults::of_version(version.as_deref());
        let mut space = ChartSpace::parse(&part.data().ok()?, defaults).ok()?;
        without_ground(&mut space);
        let related = |rel_type: &str| {
            let uri = context.package.related(&uri, rel_type)?;
            let element = context.package.part(&uri)?.element().ok()?;
            Some((uri, element))
        };
        // The pictures in a chart are those of its own part.
        let images = PartImages::of_part(&context.package, &uri);
        let painter = self.painter(context, &images);
        // A chart from another document keeps the colors and the fonts it had there.
        let theme = related(rel::THEME_OVERRIDE).map(|(_, own)| painter.context.theme.with_override(&own));
        let theme = theme.as_ref().unwrap_or(painter.context.theme);
        let painter = Painter { context: ThemeContext { theme, ..painter.context }, ..painter };
        let mut drawing = ferroui_openxml_charts::draw(&space, laid.size(), &painter, &self.text);
        if let Some((uri, shapes)) = related(rel::CHART_DRAWING) {
            let images = PartImages::of_part(&context.package, &uri);
            let scene = self.shapes_in_chart(Painter { source: &images, ..painter }, &shapes, laid.size());
            drawing.parts.push(DrawnPart { part: Part::ChartArea, scene, region: Region::None });
        }
        Some(SlideChart { uri, space, drawing })
    }

    /// The shapes that were drawn into a chart.
    fn shapes_in_chart(&self, painter: Painter<'_>, shapes: &Element, size: Size) -> Scene {
        let painter = FigurePainter {
            painter,
            text: &self.text,
            styles: &plain_styles(18.0),
            field: &|_, _| None,
            graphic: &|_, _| None,
        };
        painter.user_shapes(shapes, size)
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

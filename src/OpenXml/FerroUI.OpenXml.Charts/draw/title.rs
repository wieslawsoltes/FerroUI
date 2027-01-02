//! The title of the chart.

use super::format::Object;
use super::text::{Block, TextLook};
use super::{paths, Canvas, Part, Region};
use crate::model::{ChartText, Title};
use ferroui_drawingml::drawing::Scene;
use ferroui_geometry::{Point, Rect};

impl Canvas<'_> {
    /// The text of the title, when the chart shows one.
    pub fn title_text(&self) -> Option<ChartText> {
        let chart = &self.space.chart;
        let mut all = self.space.series().map(|(_, series)| series);
        // The newer charts do not take the name of their series.
        let only = all.next().filter(|_| all.next().is_none() && !self.is_extended);
        let name = || {
            let text = only?.name()?;
            Some(ChartText::Cell { formula: "".into(), text: text.into() })
        };
        match &chart.title {
            Some(title) => Some(
                title
                    .text
                    .clone()
                    .or_else(name)
                    .unwrap_or_else(|| ChartText::Cell { formula: "".into(), text: "Chart Title".into() }),
            ),
            None if !chart.has_no_automatic_title => name(),
            None => None,
        }
    }

    /// Draws the title at the top of the room, and gives what is left.
    pub fn title(&mut self, room: Rect) -> Rect {
        let Some(text) = self.title_text() else { return room };
        let default = Title::default();
        let title = self.space.chart.title.as_ref().unwrap_or(&default);
        // The title is larger than the other texts, whose size counts when the chart says one.
        let mut look = self.base.clone().with_bold();
        let has_size = self.space.text.as_ref().is_some_and(|text| {
            let first = text.paragraphs.first().and_then(|paragraph| paragraph.properties.characters.as_ref());
            first.is_some_and(|characters| characters.size.is_some())
        });
        look.characters.size = Some(if has_size { look.characters.size.unwrap_or(1000) * 6 / 5 } else { 1800 });
        let look = look.with(title.text_properties.as_deref());
        let block = self.chart_text(&text, &look, Some(room.width * 0.8), &|_| None);
        let insets = Self::text_insets();
        let turn = self.turn_of(&text, &look);
        let size = block.turned(turn);
        let (width, height) = (size.width + 2.0 * insets.width, size.height + 2.0 * insets.height);
        let automatic = Rect::new(room.center().x - width / 2.0, room.y, width, height);
        let area = title.layout.map_or(automatic, |layout| layout.apply(automatic, self.size));
        self.draw_title(Part::Title, title, &block, turn, area);
        if title.is_overlay {
            return room;
        }
        below(room, automatic)
    }

    pub fn turn_of(&self, text: &ChartText, look: &TextLook) -> f64 {
        let own = match text {
            ChartText::Rich(body) => look.with(Some(body)).turn,
            ChartText::Cell { .. } => look.turn,
        };
        own.unwrap_or(0.0)
    }

    /// Draws a title with the box around it.
    pub fn draw_title(&mut self, part: Part, title: &Title, block: &Block, turn: f64, area: Rect) {
        let look = self.formats.object(&title.properties, Object::Text);
        let mut scene = Scene::new();
        self.paint(&mut scene, &paths::rectangle(area), area, &look);
        block.draw(&mut scene, Point::new(area.center().x, area.center().y), turn);
        self.add(part, scene, Region::Rectangle(area));
    }
}

fn below(room: Rect, title: Rect) -> Rect {
    let top = (title.bottom() + 2.0).min(room.bottom());
    Rect::new(room.x, top, room.width, room.bottom() - top)
}

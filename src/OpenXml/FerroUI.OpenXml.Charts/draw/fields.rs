//! The buttons of the fields on the chart of a pivot table.

use super::text::{base_look, Block};
use super::{paths, Canvas};
use crate::model::{ButtonPlace, FieldButton, LegendPosition};
use ferroui_drawingml::color::{DrawingColor, Rgba};
use ferroui_drawingml::drawing::{solid_brush, Scene};
use ferroui_geometry::{Point, Rect, Size};
use ferroui_rendering_contracts::media::IBrush;
use std::rc::Rc;

/// The height of a button, and the distance between two of them.
const HEIGHT: f64 = 20.0;
const GAP: f64 = 3.0;

/// The room for the arrow or the funnel at the end of a button.
const ARROW: f64 = 16.0;
const INSET: f64 = 6.0;

const GROUND: u32 = 0xF2F2F2;
const EDGE: u32 = 0xBFBFBF;
const TEXT: u32 = 0x404040;

/// Buttons beside each other.
pub(crate) struct Row {
    buttons: Vec<(usize, Block, f64)>,
    size: Size,
}

impl Canvas<'_> {
    fn field_buttons(&self, places: &[ButtonPlace], most: f64) -> Option<Row> {
        let mut look = base_look(DrawingColor::rgb(TEXT));
        look.characters.size = Some(900);
        let wanted = |button: &&FieldButton| places.contains(&button.place);
        let mut room = most;
        let mut buttons = Vec::new();
        for button in self.space.field_buttons.iter().filter(wanted) {
            let arrow = if button.field.is_some() { ARROW } else { 0.0 };
            let block = self.plain_block(&button.text, &look, None);
            let width = (block.size.width + 2.0 * INSET + arrow).ceil();
            // Those without room are left out, but never all of them.
            if width > room && !buttons.is_empty() {
                break;
            }
            room -= width + GAP;
            let index = self.space.field_buttons.iter().position(|known| std::ptr::eq(known, button)).unwrap_or(0);
            buttons.push((index, block, width.min(most.max(HEIGHT))));
        }
        let width = buttons.iter().map(|(.., width)| width + GAP).sum::<f64>() - GAP;
        (!buttons.is_empty()).then_some(Row { buttons, size: Size::new(width, HEIGHT) })
    }

    fn draw_buttons(&mut self, row: &Row, corner: Point) {
        let mut x = corner.x.round();
        for (index, block, width) in &row.buttons {
            let area = Rect::new(x, corner.y.round(), *width, HEIGHT);
            x += width + GAP;
            let render = self.painter.render;
            let mut scene = Scene::new();
            let brush = |color: u32| -> Option<Rc<dyn IBrush>> { Some(solid_brush(Rgba::from_rgb(color))) };
            scene.geometry(&paths::rounded(area, 2.0).to_geometry(render), brush(EDGE), None);
            scene.geometry(&paths::rounded(area.deflate(1.0), 1.5).to_geometry(render), brush(GROUND), None);
            let button = &self.space.field_buttons[*index];
            let arrow = if button.field.is_some() { ARROW } else { 0.0 };
            let center = Point::new(area.x + (width - arrow) / 2.0, area.center().y);
            block.draw(&mut scene, center, 0.0);
            if button.field.is_some() {
                let (x, y) = (area.right() - ARROW / 2.0 - 1.0, area.center().y);
                let at = |across: f64, down: f64| Point::new(x + across, y + down);
                let form = if button.is_filtered {
                    vec![at(-4.5, -4.0), at(4.5, -4.0), at(1.0, 0.0), at(1.0, 4.0), at(-1.0, 3.0), at(-1.0, 0.0)]
                } else {
                    vec![at(-3.5, -1.5), at(3.5, -1.5), at(0.0, 2.5)]
                };
                scene.geometry(&paths::polyline(&form, true).to_geometry(render), brush(TEXT), None);
            }
            self.drawing.field_buttons.push((*index, area));
            self.drawing.overlay.append(&scene);
        }
    }

    /// The buttons above the plot: the filters of the whole table, and the values beside the title.
    /// The fields of the series are there when the legend is not at the right. `title` is where the
    /// title is.
    pub fn buttons_above(&mut self, room: Rect, title: Option<Rect>, top: f64) -> Rect {
        let mut places = vec![ButtonPlace::Value];
        if !self.has_legend_buttons() {
            places.push(ButtonPlace::Series);
        }
        let Some(row) = self.field_buttons(&places, room.width) else { return room };
        let fits = title.is_none_or(|title| room.x + row.size.width + GAP < title.x);
        let y = if fits { top } else { room.y };
        self.draw_buttons(&row, Point::new(room.x, y));
        below(room, y + row.size.height)
    }

    pub fn filter_buttons(&mut self, room: Rect) -> Rect {
        let Some(row) = self.field_buttons(&[ButtonPlace::Filter], room.width) else { return room };
        self.draw_buttons(&row, room.top_left());
        below(room, room.y + row.size.height)
    }

    /// The fields of the categories are in the corner below the axis.
    pub fn buttons_under(&mut self, room: Rect) -> Rect {
        let Some(row) = self.field_buttons(&[ButtonPlace::Category], room.width) else { return room };
        self.draw_buttons(&row, Point::new(room.x, room.bottom() - row.size.height));
        Rect::new(room.x, room.y, room.width, (room.height - row.size.height - GAP).max(1.0))
    }

    /// Whether the fields of the series are above the legend.
    fn has_legend_buttons(&self) -> bool {
        let legend = self.space.chart.legend.as_ref();
        legend.is_some_and(|legend| {
            matches!(legend.position, LegendPosition::Right | LegendPosition::TopRight) && legend.layout.is_none()
        })
    }

    /// The width that the buttons of the series need beside the plot.
    pub fn legend_buttons_width(&self) -> f64 {
        if !self.has_legend_buttons() {
            return 0.0;
        }
        self.field_buttons(&[ButtonPlace::Series], self.size.width * 0.5).map_or(0.0, |row| row.size.width)
    }

    pub fn buttons_over_legend(&mut self, legend: Option<Rect>, room: Rect) {
        if !self.has_legend_buttons() {
            return;
        }
        let Some(row) = self.field_buttons(&[ButtonPlace::Series], self.size.width * 0.5) else { return };
        let right = Rect::from_size(self.size).right() - self.margin() - row.size.width;
        let (x, y) = legend.map_or((right, room.y), |legend| (legend.x, legend.y - row.size.height - GAP));
        self.draw_buttons(&row, Point::new(x.min(right).max(0.0), y.max(room.y)));
    }
}

fn below(room: Rect, bottom: f64) -> Rect {
    let top = (bottom + GAP).clamp(room.y, room.bottom() - 1.0);
    Rect::new(room.x, top, room.width, room.bottom() - top)
}

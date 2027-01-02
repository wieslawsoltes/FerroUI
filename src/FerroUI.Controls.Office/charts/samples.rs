//! Pictures of charts for galleries.

use crate::tiles::solid;
use crate::{SceneTarget, Tile};
use ferroui_base::media::{Color, DrawingContext, IBrush};
use ferroui_base::{Matrix, Rect, Size};
use ferroui_drawingml::color::{DrawingColor, Rgba};
use ferroui_openxml_charts::data::WorkbookData;
use ferroui_openxml_charts::edit::{create, series_of_table, ChartEditor, SeriesIn};
use ferroui_openxml_charts::{
    sample_workbook, ChartColors, ChartDrawing, ChartFamily, ChartKind, ChartSpace, Defaults, Part, Place,
};
use ferroui_spreadsheet_core::CalculationEnvironment;
use std::cell::OnceCell;
use std::rc::Rc;

/// The kinds of charts of a family.
#[derive(Clone, Debug)]
pub struct ChartFamilyKinds {
    pub family: ChartFamily,
    pub name: &'static str,
    /// The name of the icon of the family.
    pub icon: &'static str,
    pub kinds: Vec<ChartKind>,
}

/// Every kind of chart by its family, in the order of a list of charts. Those that came with Office
/// 2016, which a file has another part for, are in [`extended_chart_families`].
pub fn chart_families() -> Vec<ChartFamilyKinds> {
    families_of(ChartKind::ALL)
}

/// The kinds of charts that came with Office 2016, by their family.
pub fn extended_chart_families() -> Vec<ChartFamilyKinds> {
    families_of(ChartKind::EXTENDED)
}

fn families_of(kinds: &[ChartKind]) -> Vec<ChartFamilyKinds> {
    let mut families: Vec<ChartFamilyKinds> = Vec::new();
    for kind in kinds.iter().copied() {
        let family = kind.family();
        if families.last().is_none_or(|last| last.family != family) {
            let (name, icon) = match family {
                ChartFamily::Column => ("Column", "ChartColumn"),
                ChartFamily::Line => ("Line", "ChartLine"),
                ChartFamily::Pie => ("Pie", "ChartPie"),
                ChartFamily::Bar => ("Bar", "ChartBar"),
                ChartFamily::Area => ("Area", "ChartArea"),
                ChartFamily::Scatter => ("X Y (Scatter)", "ChartScatter"),
                ChartFamily::Stock => ("Stock", "ChartStock"),
                ChartFamily::Surface => ("Surface", "ChartSurface"),
                ChartFamily::Radar => ("Radar", "ChartRadar"),
                ChartFamily::Hierarchy => ("Hierarchy", "ChartTreemap"),
                ChartFamily::Statistical => ("Statistical", "ChartHistogram"),
                ChartFamily::Waterfall => ("Waterfall", "ChartWaterfall"),
                ChartFamily::Funnel => ("Funnel", "ChartFunnel"),
            };
            families.push(ChartFamilyKinds { family, name, icon, kinds: Vec::new() });
        }
        if let Some(last) = families.last_mut() {
            last.kinds.push(kind);
        }
    }
    families
}

/// A chart with the sample data of its kind. Without its texts it is a picture of the kind, which is
/// still clear when it is small.
pub fn sample_chart(kind: ChartKind, has_texts: bool) -> Option<ChartSpace> {
    let (workbook, range) = sample_workbook(kind);
    let sheet = workbook.sheet_at(0)?.id;
    let environment = CalculationEnvironment::default();
    let data = WorkbookData { workbook: &workbook, environment: &environment, sheet };
    let series = series_of_table(data, range, kind, SeriesIn::Columns);
    let mut markup = create(kind, &series, Place::Slide, workbook.dates);
    if !has_texts {
        let axes: Vec<u32> =
            ChartSpace::read(&markup, Defaults::Later).ok()?.chart.plot.axes.iter().map(|axis| axis.id).collect();
        let mut chart = ChartEditor::new(&mut markup, Place::Slide).ok()?;
        chart.delete(Part::Title);
        chart.set_legend(None);
        chart.set_labels(None, None, None);
        for axis in axes {
            chart.set_axis_shown(axis, false);
            chart.set_grid(axis, true, false);
        }
    }
    ChartSpace::read(&markup, Defaults::Later).ok()
}

/// A tile with a chart. `lay_out` draws the chart when it is first seen: with the colors and the
/// fonts of a document, on an area that is `scale` times as large as the tile.
pub fn chart_tile(
    name: impl Into<String>,
    scale: f64,
    lay_out: impl Fn(Size) -> Option<ChartDrawing> + 'static,
) -> Tile {
    let known: OnceCell<Option<ChartDrawing>> = OnceCell::new();
    Tile::new(name, move |context, area| {
        let area = area.inflate(-3.0);
        if area.width <= 0.0 || area.height <= 0.0 {
            return;
        }
        let drawing = known.get_or_init(|| lay_out(Size::new(area.width * scale, area.height * scale)));
        let Some(drawing) = drawing.as_ref().filter(|drawing| drawing.size.width > 0.0) else { return };
        let scale = (area.width / drawing.size.width).min(area.height / drawing.size.height);
        let state =
            context.push_transform(Matrix::create_scale(scale, scale) * Matrix::create_translation(area.x, area.y));
        drawing.scene().draw(&mut SceneTarget::new(context));
        context.pop(state);
    })
}

/// A tile with the colors of a palette. `resolve` finds a color in the theme of a document.
pub fn colors_tile(name: impl Into<String>, colors: ChartColors, resolve: &dyn Fn(&DrawingColor) -> Rgba) -> Tile {
    const COUNT: usize = 6;
    let brushes: Vec<Rc<dyn IBrush>> = (0..COUNT)
        .map(|index| {
            let color = resolve(&colors.color(index, COUNT));
            let part = |part: f64| (part.clamp(0.0, 1.0) * 255.0).round() as u8;
            solid(Color::from_rgb(part(color.red), part(color.green), part(color.blue)))
        })
        .collect();
    Tile::new(name, move |context: &mut DrawingContext, area: Rect| {
        let area = area.inflate(-4.0);
        let width = area.width / COUNT as f64;
        for (index, brush) in brushes.iter().enumerate() {
            let part = Rect::new(area.x + width * index as f64, area.y, width, area.height);
            context.draw_rectangle(Some(brush), None, part, 0.0, 0.0, &Default::default());
        }
    })
}

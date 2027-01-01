//! Draws a table in every built-in style into one image, to look at after a change:
//!
//! ```sh
//! cargo run -p ferroui-drawingml --example table_sheet -- target/tables.png
//! ```

use ferroui_document_text::TextContext;
use ferroui_drawingml::color::ColorMap;
use ferroui_drawingml::drawing::{ImageCache, NoImages, Painter, Scene};
use ferroui_drawingml::properties::ThemeContext;
use ferroui_drawingml::table::{BuiltInStyle, CellRange, Table, TableCell, TableInput, TableLayout};
use ferroui_drawingml::text::{CharacterProperties, ListStyle, ParagraphProperties};
use ferroui_drawingml::theme::Theme;
use ferroui_platform_core::FerroLocator;
use ferroui_render::{Color, Matrix, Point, Renderer, TextStyle};
use ferroui_rendering_contracts::platform::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};
use std::rc::Rc;
use std::sync::Arc;

const COLUMNS: usize = 7;
const CELL: (f64, f64) = (210.0, 150.0);

fn table(style: &BuiltInStyle) -> Table {
    let mut table = Table::new(5, 4, 1_800_000, style.id);
    let properties = &mut table.properties;
    (properties.last_row, properties.first_column) = (true, true);
    for row in 0..5 {
        table.set_row_height(row, 230_000);
        for column in 0..4 {
            let text = if row == 0 { ["Name", "One", "Two", "Three"][column].into() } else { format!("{row}{column}") };
            let Some(cell) = table.cell_mut(row, column) else { continue };
            *cell = TableCell::new(&text);
            let properties = cell.properties_mut();
            (properties.top, properties.bottom, properties.left) = (Some(20_000), Some(20_000), Some(40_000));
        }
    }
    table.merge(CellRange::between((2, 2), (3, 3)));
    table
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let output = std::env::args().nth(1).unwrap_or_else(|| "target/tables.png".into());
    let renderer = Renderer::new()?;
    let locator = FerroLocator::current_mutable();
    locator.bind::<dyn IFontManagerImpl>().to_constant(renderer.font_manager().clone());
    locator.bind::<dyn ITextShaperImpl>().to_constant(renderer.text_shaper().ok_or("no shaper")?.clone());
    locator.bind::<dyn IPlatformRenderInterface>().to_constant(renderer.render_interface().clone());
    let context = TextContext::new();
    let (theme, map, images) = (Theme::office(), ColorMap::default(), ImageCache::default());
    let colors = ThemeContext { theme: &theme, map: &map };
    let painter =
        Painter { render: &**renderer.render_interface(), images: &images, source: &NoImages, context: colors };
    let characters = CharacterProperties { size: Some(900), ..CharacterProperties::default() };
    let styles = ListStyle::uniform(ParagraphProperties {
        characters: Some(Arc::new(characters)),
        ..ParagraphProperties::default()
    });
    // Every family has a row: the one without an accent first.
    let mut places = Vec::new();
    let mut rows = Vec::new();
    for style in BuiltInStyle::all() {
        let family = format!("{:?}", style.family);
        let row = rows.iter().position(|known| *known == family).unwrap_or_else(|| {
            rows.push(family);
            rows.len() - 1
        });
        places.push((style, row, usize::from(style.accent)));
    }
    let mut sheet = Scene::new();
    for (style, row, column) in &places {
        let definition = style.build();
        let table = table(style);
        let input = TableInput {
            table: &table,
            style: Some(&definition),
            styles: &styles,
            context: colors,
            field: &|_| None,
            objects: None,
            previous: None,
        };
        let layout = TableLayout::new(&context, input);
        let at = Matrix::create_translation(*column as f64 * CELL.0 + 10.0, *row as f64 * CELL.1 + 20.0);
        sheet.transformed(&Rc::new(painter.table(&layout, 0.0)), at);
    }
    let target = renderer.create_offscreen((COLUMNS as f64 * CELL.0) as u32, (rows.len() as f64 * CELL.1) as u32);
    target.draw(|canvas| {
        canvas.clear(Color::from_rgb(0xFF, 0xFF, 0xFF));
        for (style, row, column) in &places {
            let at = Point::new(*column as f64 * CELL.0 + 10.0, *row as f64 * CELL.1 + 12.0);
            let _ = canvas.draw_text(&style.name(), at, &TextStyle::new(9.0, Color::from_rgb(0x80, 0x80, 0x80)));
        }
        sheet.draw_to(canvas.raw_context());
    });
    target.save_png(&output)?;
    println!("{} styles, {} commands in {output}", places.len(), sheet.count());
    Ok(())
}

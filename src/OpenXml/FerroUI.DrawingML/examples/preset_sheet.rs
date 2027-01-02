//! Draws every preset shape and text warp into one image, to look at after a change of the
//! definitions or of the evaluator:
//!
//! ```sh
//! cargo run -p ferroui-drawingml --example preset_sheet -- target/preset-shapes.png
//! ```

use ferroui_drawingml::geometry::{PathCommand, PathFill, PresetShape, ShapeGeometry, TextWarp};
use ferroui_render::{Color, Matrix, Paint, Point, Renderer, TextStyle};

const COLUMNS: usize = 15;
const CELL: (f64, f64) = (120.0, 110.0);
const SHAPE: (f64, f64) = (84.0, 64.0);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let output = std::env::args().nth(1).unwrap_or_else(|| "target/preset-shapes.png".into());
    let presets: Vec<(&str, ShapeGeometry)> = PresetShape::all()
        .map(|shape| (shape.name(), shape.definition().evaluate(SHAPE.0, SHAPE.1, &[])))
        .chain(TextWarp::all().map(|warp| (warp.name(), warp.definition().evaluate(SHAPE.0, SHAPE.1, &[]))))
        .collect();
    let rows = presets.len().div_ceil(COLUMNS);
    let renderer = Renderer::new()?;
    let target = renderer.create_offscreen((COLUMNS as f64 * CELL.0) as u32, (rows as f64 * CELL.1) as u32);
    target.draw(|canvas| {
        canvas.clear(Color::from_rgb(0xFF, 0xFF, 0xFF));
        for (index, (name, geometry)) in presets.iter().enumerate() {
            let left = (index % COLUMNS) as f64 * CELL.0 + (CELL.0 - SHAPE.0) / 2.0;
            let top = (index / COLUMNS) as f64 * CELL.1 + 16.0;
            for path in &geometry.paths {
                let path = path.transformed(Matrix::create_translation(left, top));
                let fill = match path.fill {
                    PathFill::None => Color::from_argb(0, 0, 0, 0),
                    PathFill::Normal => Color::from_rgb(0x8E, 0xAA, 0xDB),
                    PathFill::Lighten => Color::from_rgb(0xD9, 0xE2, 0xF3),
                    PathFill::LightenLess => Color::from_rgb(0xB4, 0xC6, 0xE7),
                    PathFill::Darken => Color::from_rgb(0x2F, 0x54, 0x96),
                    PathFill::DarkenLess => Color::from_rgb(0x44, 0x72, 0xC4),
                };
                let mut paint = Paint::fill(fill);
                if path.is_stroked {
                    paint = paint.with_stroke(Color::from_rgb(0x1F, 0x37, 0x63), 1.0);
                }
                canvas.draw_path(
                    |builder| {
                        for command in &path.commands {
                            match *command {
                                PathCommand::MoveTo(to) => builder.move_to(to),
                                PathCommand::LineTo(to) => builder.line_to(to),
                                PathCommand::CubicTo(a, b, c) => builder.cubic_to(a, b, c),
                                PathCommand::Close => builder.close(),
                            };
                        }
                    },
                    &paint,
                );
            }
            let style = TextStyle::new(8.5, Color::from_rgb(0x40, 0x40, 0x40));
            let _ = canvas.draw_text(name, Point::new(left - 14.0, top + SHAPE.1 + 20.0), &style);
        }
    });
    target.save_png(&output)?;
    println!("{} presets in {output}", presets.len());
    Ok(())
}

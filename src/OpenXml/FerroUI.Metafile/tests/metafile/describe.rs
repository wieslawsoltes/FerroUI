//! What a picture draws, in short lines that tests compare with.

use ferroui_geometry::{Matrix, Point, Rect};
use ferroui_graphics_contracts::Color;
use ferroui_metafile::{
    Combine, Drawing, Image, Mix, Operation, Paint, Picture, Pixel, Region, RoughFonts,
};

/// Reads a file with fonts whose characters are all half as wide as the font is high.
pub fn parse(data: &[u8]) -> Picture {
    Picture::parse(data, &RoughFonts).expect("a metafile")
}

pub fn describe(data: &[u8]) -> Vec<String> {
    parse(data).operations.iter().map(operation).collect()
}

/// The number of a coordinate without the noise of its computation.
fn number(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    format!("{}", if rounded == 0.0 { 0.0 } else { rounded })
}

fn rect(rect: Rect) -> String {
    format!(
        "{},{} {}x{}",
        number(rect.x),
        number(rect.y),
        number(rect.width),
        number(rect.height)
    )
}

fn point(point: Point) -> String {
    format!("{},{}", number(point.x), number(point.y))
}

fn color(Color { a, r, g, b }: Color) -> String {
    let alpha = if a == 255 {
        String::new()
    } else {
        format!("/{a:02x}")
    };
    format!("{r:02x}{g:02x}{b:02x}{alpha}")
}

fn paint(paint: &Paint) -> String {
    match paint {
        Paint::Solid(solid) => color(*solid),
        Paint::Gradient(gradient) => {
            let stops: Vec<_> = gradient
                .stops
                .iter()
                .map(|(at, stop)| format!("{}:{}", number(*at), color(*stop)))
                .collect();
            let (from, to) = (
                gradient.from.transform(gradient.matrix),
                gradient.to.transform(gradient.matrix),
            );
            format!(
                "[{} from {} to {}]",
                stops.join(" "),
                point(from),
                point(to)
            )
        }
        Paint::Tiles(tiles) => format!("tiles of {}x{}", tiles.image.width(), tiles.image.height()),
    }
}

/// The unit square through a matrix.
fn target(matrix: Matrix) -> Rect {
    Rect::new(0.0, 0.0, 1.0, 1.0).transform_to_aabb(matrix)
}

pub fn region(region: &Region) -> String {
    match region {
        Region::All => "all".into(),
        Region::Rects(rects) if rects.is_empty() => "nothing".into(),
        Region::Rects(rects) => rects
            .iter()
            .map(|part| rect(*part))
            .collect::<Vec<_>>()
            .join(" + "),
        Region::Outline(outline) => {
            format!("outline {}", rect(outline.bounds().unwrap_or_default()))
        }
        Region::Stroke(outline, stroke) => {
            format!(
                "line {} {}",
                number(stroke.width),
                rect(outline.bounds().unwrap_or_default())
            )
        }
        Region::Texts(texts) => format!("{} texts", texts.len()),
        Region::Combined {
            how, first, second, ..
        } => {
            let how = match how {
                Combine::Intersect => "and",
                Combine::Union => "or",
                Combine::Xor => "xor",
                Combine::Exclude => "without",
            };
            format!("({} {how} {})", self::region(first), self::region(second))
        }
    }
}

fn operation(operation: &Operation) -> String {
    let mut line = match &operation.drawing {
        Drawing::Fill {
            outline,
            paint: fill,
        } => {
            format!(
                "fill {} {}",
                paint(fill),
                rect(outline.bounds().unwrap_or_default())
            )
        }
        Drawing::Stroke { outline, stroke } => {
            let dashes = if stroke.dashes.is_empty() {
                ""
            } else {
                " dashed"
            };
            let bounds = rect(outline.bounds().unwrap_or_default());
            format!(
                "line{dashes} {} {} {bounds}",
                paint(&stroke.paint),
                number(stroke.width)
            )
        }
        Drawing::Image {
            source,
            target: to,
            opacity,
            ..
        } => {
            let opacity = if *opacity == 1.0 {
                String::new()
            } else {
                format!(" at {}", number(*opacity))
            };
            format!("image {} to {}{opacity}", rect(*source), rect(target(*to)))
        }
        Drawing::Text { text, paint: fill } => {
            let units = if text.is_glyphs {
                format!("{:?}", text.units)
            } else {
                String::from_utf16_lossy(&text.units)
            };
            let origin = Point::new(text.matrix.m31, text.matrix.m32);
            format!(
                "text {units} {} at {} size {}",
                paint(fill),
                point(origin),
                number(text.size)
            )
        }
        Drawing::Picture { picture, matrix } => {
            let size = Matrix::create_scale(picture.size.width, picture.size.height);
            format!(
                "picture of {} to {}",
                picture.operations.len(),
                rect(target(size * *matrix))
            )
        }
    };
    match operation.mix {
        Mix::Cover => {}
        Mix::Multiply => line += " multiplied",
        Mix::Screen => line += " screened",
        Mix::Difference => line += " inverted",
    }
    if !operation.clip.is_all() {
        line += &format!(" in {}", region(&operation.clip));
    }
    line
}

/// The pixels of the only image of a picture, row by row.
pub fn pixels(data: &[u8]) -> Vec<Vec<Pixel>> {
    let picture = parse(data);
    let images = picture
        .operations
        .iter()
        .filter_map(|operation| match &operation.drawing {
            Drawing::Image { image, .. } => Some(&**image),
            _ => None,
        });
    let [Image::Pixels(pixels)] = images.collect::<Vec<_>>()[..] else {
        panic!("no image of pixels, or several")
    };
    pixels
        .data
        .chunks(pixels.width as usize)
        .map(<[Pixel]>::to_vec)
        .collect()
}

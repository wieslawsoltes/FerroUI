//! Lays out the diagrams of Office files and draws them into images, to look at them after a change:
//!
//! ```sh
//! cargo run -p ferroui-openxml-diagram --example render -- target/diagrams document.docx deck.pptx
//! ```
//!
//! Next to each diagram the shapes that the file was saved with are drawn, when there are some, and
//! how far the places are from each other is printed.
//!
//! Instead of a file, `gallery` draws an example of each layout for new diagrams, `reversed` a
//! longer one from right to left, `styles` one of each style and `colors` one of each set of colors.

use ferroui_document_text::TextContext;
use ferroui_drawingml::color::ColorMap;
use ferroui_drawingml::diagram::{drawing_part, DiagramShape};
use ferroui_drawingml::drawing::{ImageCache, NoImages, Painter, Scene, ShapeInput};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::properties::{Appearance, Geometry, ThemeContext};
use ferroui_drawingml::text::{
    CharacterProperties, ListStyle, ParagraphProperties, TextFont, TextInput, TextLayout,
};
use ferroui_drawingml::theme::Theme;
use ferroui_geometry::{Rect, Size};
use ferroui_openxml::{Element, Ns, Package};
use ferroui_openxml_diagram::{
    drawing, ColorsKind, Diagram, DiagramLayout, LayoutCategory, LayoutKind, StyleKind,
};
use ferroui_platform_core::FerroLocator;
use ferroui_render::{Color, Matrix, Renderer};
use ferroui_rendering_contracts::platform::{
    IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl,
};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

/// The shapes of a diagram, each with its text at its place.
fn scene(shapes: &[DiagramShape], painter: &Painter<'_>, context: &TextContext) -> Scene {
    let mut scene = Scene::new();
    for shape in shapes {
        let transform = shape.properties.transform.unwrap_or_default();
        let size = transform.size();
        let geometry = shape
            .properties
            .geometry
            .clone()
            .unwrap_or_else(Geometry::rectangle);
        let geometry = geometry.evaluate(size);
        let appearance = Appearance::resolve(
            &[&shape.properties],
            shape.style.as_ref(),
            None,
            painter.context,
        );
        let matrix = transform.matrix();
        let input = ShapeInput {
            size,
            geometry: &geometry,
            appearance: &appearance,
            content: None,
            transform: matrix,
        };
        scene.transformed(&Rc::new(painter.shape(&input)), matrix);
        let Some(text) = shape.text.as_ref().filter(|text| !text.is_empty()) else {
            continue;
        };
        let place = shape.text_transform.unwrap_or(transform);
        let color = shape
            .style
            .as_ref()
            .and_then(|style| style.font_color.clone());
        let styles = ListStyle::uniform(ParagraphProperties {
            characters: Some(Arc::new(CharacterProperties {
                fill: color.map(Fill::Solid),
                latin: Some(TextFont::new("+mn-lt")),
                ..CharacterProperties::default()
            })),
            ..ParagraphProperties::default()
        });
        let layout = TextLayout::new(
            context,
            TextInput {
                body: text,
                properties: &text.properties,
                styles: &styles,
                fonts: &painter.context.theme.fonts,
                area: Rect::from_size(place.size()),
                field: &|_| None,
            },
        );
        let matrix = place.matrix();
        let angle = matrix.m12.atan2(matrix.m11);
        scene.transformed(&Rc::new(painter.text(&layout, angle)), matrix);
    }
    scene
}

/// The `dgm:relIds` of a part, each with the size of its frame.
fn diagrams(part: &Element) -> Vec<(Element, i64, i64)> {
    fn walk(element: &Element, size: (i64, i64), found: &mut Vec<(Element, i64, i64)>) {
        let length =
            |element: &Element, name| element.attr(name).and_then(|text| text.parse().ok());
        let mut size = size;
        for child in element.elements() {
            let own = match &*child.local {
                "extent" => Some(child),
                "xfrm" => child.child(Ns::A, "ext"),
                _ => None,
            };
            if let Some(own) = own {
                if let (Some(width), Some(height)) = (length(own, "cx"), length(own, "cy")) {
                    size = (width, height);
                }
            }
            if child.is(Ns::DGM, "relIds") {
                found.push((child.clone(), size.0, size.1));
            }
            walk(child, size, found);
        }
    }
    let mut found = Vec::new();
    walk(part, (5_486_400, 3_200_400), &mut found);
    found
}

/// A line for each shape, and how far it is from the saved one in the same place of the list.
fn compare(layout: &DiagramLayout, saved: &[DiagramShape], verbose: bool) -> i64 {
    let shapes = &layout.shapes;
    let mut worst = 0;
    let line = |shape: &DiagramShape| {
        let bounds = shape.properties.transform.unwrap_or_default().bounds;
        let size = shape
            .text
            .as_ref()
            .and_then(|text| text.paragraphs.first()?.runs.first()?.properties.size);
        let text: String = shape
            .text
            .as_ref()
            .map(|text| text.text())
            .unwrap_or_default()
            .chars()
            .take(12)
            .collect();
        (bounds, size.unwrap_or(0), text)
    };
    for (index, shape) in shapes.iter().enumerate() {
        let (own, size, text) = line(shape);
        let other = saved.get(index).map(line);
        let difference = other.as_ref().map(|(other, ..)| {
            [
                own.x - other.x,
                own.y - other.y,
                own.width - other.width,
                own.height - other.height,
            ]
        });
        worst = difference
            .iter()
            .flatten()
            .fold(worst, |worst: i64, difference| worst.max(difference.abs()));
        if verbose {
            println!(
                "    {:>8} {:>8} {:>8} {:>8} sz {size:<5} {text:<14?} {:<12} {}",
                own.x,
                own.y,
                own.width,
                own.height,
                layout.sources[index].name,
                match (difference, other) {
                    (Some(difference), Some((_, size, _))) =>
                        format!("off {difference:?} sz {size}"),
                    _ => String::new(),
                }
            );
        }
    }
    worst
}

/// A diagram with texts for its kind of layout.
fn example(kind: LayoutKind) -> Diagram {
    let texts: &[(usize, &str)] = match (kind.category(), kind) {
        (LayoutCategory::Hierarchy, LayoutKind::HierarchyList) => &[
            (0, "Plan"),
            (1, "Research"),
            (1, "Budget"),
            (0, "Build"),
            (1, "Design"),
            (1, "Test"),
        ],
        (LayoutCategory::Hierarchy, _) => &[
            (0, "Director"),
            (1, "Production"),
            (2, "Factory"),
            (2, "Transport"),
            (1, "Sales"),
            (2, "Shops"),
        ],
        (_, LayoutKind::BasicRadial | LayoutKind::DivergingRadial | LayoutKind::TitledMatrix) => &[
            (0, "Center"),
            (1, "North"),
            (1, "East"),
            (1, "South"),
            (1, "West"),
        ],
        (_, LayoutKind::TableList) => &[(0, "Title"), (1, "One"), (1, "Two"), (1, "Three")],
        (_, LayoutKind::Balance) => &[
            (0, "For"),
            (1, "Fast"),
            (1, "Cheap"),
            (1, "Good"),
            (0, "Against"),
            (1, "New"),
        ],
        (LayoutCategory::List, _)
        | (_, LayoutKind::SegmentedProcess | LayoutKind::VerticalChevronList) => &[
            (0, "Plan"),
            (1, "Research the market"),
            (1, "Write a budget"),
            (0, "Build"),
            (1, "Design and test"),
            (0, "Sell"),
            (1, "Tell everybody"),
        ],
        (LayoutCategory::Matrix, _) => &[(0, "One"), (0, "Two"), (0, "Three"), (0, "Four")],
        _ => &[(0, "Plan"), (0, "Build it well"), (0, "Sell")],
    };
    Diagram::create(kind, texts)
}

/// The diagrams that a word instead of a file stands for.
fn examples(word: &str) -> Option<Vec<(String, Diagram)>> {
    let of_kind = |&kind: &LayoutKind| (format!("gallery-{}", kind.short_id()), example(kind));
    Some(match word {
        "gallery" => LayoutKind::ALL.iter().map(of_kind).collect(),
        "reversed" => {
            let texts = [
                (0, "Plan"),
                (1, "Research the market"),
                (1, "Budget"),
                (2, "Money"),
                (0, "Build"),
                (1, "Design"),
                (0, "Sell"),
                (1, "Shops"),
                (1, "Internet"),
                (0, "Repair"),
                (0, "Learn from it"),
            ];
            let reversed = |&kind: &LayoutKind| {
                let mut diagram = Diagram::create(kind, &texts);
                diagram.set_reversed(true);
                (format!("reversed-{}", kind.short_id()), diagram)
            };
            LayoutKind::ALL.iter().map(reversed).collect()
        }
        "styles" => {
            let of_style = |&style: &StyleKind| {
                let mut diagram = example(LayoutKind::BasicProcess);
                diagram.set_style(style);
                (format!("style-{style:?}"), diagram)
            };
            StyleKind::ALL.iter().map(of_style).collect()
        }
        "colors" => {
            let of_colors = |colors: ColorsKind| {
                let mut diagram = example(LayoutKind::VerticalBlockList);
                diagram.set_colors(colors);
                (colors.name().replace(' ', ""), diagram)
            };
            ColorsKind::all().map(of_colors).collect()
        }
        _ => return None,
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1).peekable();
    let verbose = arguments.next_if(|argument| argument == "-v").is_some();
    let folder = arguments.next().unwrap_or_else(|| "target/diagrams".into());
    std::fs::create_dir_all(&folder)?;
    let renderer = Renderer::new()?;
    let locator = FerroLocator::current_mutable();
    locator
        .bind::<dyn IFontManagerImpl>()
        .to_constant(renderer.font_manager().clone());
    locator
        .bind::<dyn ITextShaperImpl>()
        .to_constant(renderer.text_shaper().ok_or("no shaper")?.clone());
    locator
        .bind::<dyn IPlatformRenderInterface>()
        .to_constant(renderer.render_interface().clone());
    let context = TextContext::new();
    let (map, images) = (ColorMap::default(), ImageCache::default());
    let save = |shapes: &[DiagramShape], size: (i64, i64), theme: ThemeContext<'_>, name: &str| {
        let painter = Painter {
            render: &**renderer.render_interface(),
            images: &images,
            source: &NoImages,
            context: theme,
        };
        let scene = scene(shapes, &painter, &context);
        let size = Size::new(size.0 as f64 / 9525.0, size.1 as f64 / 9525.0);
        let target = renderer.create_offscreen(size.width as u32 + 1, size.height as u32 + 1);
        target.draw(|canvas| {
            canvas.clear(Color::from_rgb(0xFF, 0xFF, 0xFF));
            canvas.with_transform(Matrix::IDENTITY, |canvas| {
                scene.draw_to(canvas.raw_context())
            });
        });
        target.save_png(format!("{folder}/{name}.png"))
    };
    for file in arguments {
        if let Some(diagrams) = examples(&file) {
            let theme = Theme::office();
            let theme = ThemeContext {
                theme: &theme,
                map: &map,
            };
            for (name, diagram) in diagrams {
                let size = (5_486_400, 3_200_400);
                let start = std::time::Instant::now();
                let layout = diagram.layout(size.0, size.1, theme, &context);
                println!(
                    "{name}: {} shapes, {:?}",
                    layout.shapes.len(),
                    start.elapsed()
                );
                compare(&layout, &[], verbose);
                save(&layout.shapes, size, theme, &name)?;
            }
            continue;
        }
        let package = match Package::open(std::fs::read(&file)?) {
            Ok(package) => package,
            Err(error) => {
                eprintln!("{file}: {error}");
                continue;
            }
        };
        let theme = package
            .parts()
            .iter()
            .filter(|part| part.uri().contains("/theme/theme"))
            .min_by_key(|part| part.uri().to_owned())
            .and_then(|part| Theme::parse(&part.data().ok()?).ok())
            .unwrap_or_else(Theme::office);
        let theme = ThemeContext {
            theme: &theme,
            map: &map,
        };
        let stem = Path::new(&file)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let mut number = 0;
        for part in package.parts() {
            let has_diagram = package
                .rels(part.uri())
                .iter()
                .any(|link| link.rel_type.ends_with("/diagramData"));
            let Ok(element) = part.element() else {
                continue;
            };
            for (ids, width, height) in diagrams(&element).into_iter().filter(|_| has_diagram) {
                number += 1;
                // In a sheet the cells say how big a frame is, which is not looked up here.
                let is_sized = width > 0 && height > 0;
                let (width, height) = if is_sized {
                    (width, height)
                } else {
                    (4_572_000, 2_743_200)
                };
                let diagram = match Diagram::read(&package, part.uri(), &ids) {
                    Ok(diagram) => diagram,
                    Err(error) => {
                        eprintln!("{file} {number}: {error}");
                        continue;
                    }
                };
                let start = std::time::Instant::now();
                let layout = diagram.layout(width, height, theme, &context);
                let time = start.elapsed();
                let saved = drawing_part(&package, part.uri(), &ids)
                    .and_then(|uri| package.part(&uri)?.element().ok())
                    .map(|element| drawing::read(&element))
                    .unwrap_or_default();
                let kind = diagram.layout.id().rsplit('/').next().unwrap_or_default();
                println!(
                    "{stem}-{number} {kind} {width}x{height}: {} shapes, {} saved, {time:?}",
                    layout.shapes.len(),
                    saved.len()
                );
                let worst = compare(&layout, &saved, verbose);
                if !saved.is_empty() {
                    println!("    at most {worst} EMU from the saved places");
                    save(
                        &saved,
                        (width, height),
                        theme,
                        &format!("{stem}-{number}-saved"),
                    )?;
                }
                save(
                    &layout.shapes,
                    (width, height),
                    theme,
                    &format!("{stem}-{number}"),
                )?;
            }
        }
    }
    Ok(())
}

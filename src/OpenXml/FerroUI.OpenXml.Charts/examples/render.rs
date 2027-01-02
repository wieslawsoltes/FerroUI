//! Draws the charts of Office files into images, to look at them after a change:
//!
//! ```sh
//! cargo run -p ferroui-openxml-charts --example render -- target/charts book.xlsx deck.pptx
//! ```
//!
//! `kinds` in the place of a file draws a new chart of every kind with its sample data.

use ferroui_document_text::TextContext;
use ferroui_drawingml::color::ColorMap;
use ferroui_drawingml::drawing::{ImageCache, NoImages, Painter};
use ferroui_drawingml::properties::ThemeContext;
use ferroui_drawingml::theme::Theme;
use ferroui_geometry::Size;
use ferroui_openxml::xml::Element;
use ferroui_openxml::{rel, Package};
use ferroui_openxml_charts::data::WorkbookData;
use ferroui_openxml_charts::edit::{create, series_of_table, SeriesIn};
use ferroui_openxml_charts::{draw, sample_workbook, ChartKind, ChartSpace, Defaults, Place};
use ferroui_platform_core::FerroLocator;
use ferroui_render::{Color, Matrix, Renderer};
use ferroui_rendering_contracts::platform::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};
use ferroui_spreadsheet_core::CalculationEnvironment;
use std::path::Path;

/// A new chart of each kind with its sample data.
fn kinds() -> Vec<(String, ChartSpace)> {
    let environment = CalculationEnvironment::default();
    let new = |kind: &ChartKind| {
        let (workbook, range) = sample_workbook(*kind);
        let sheet = workbook.sheet_at(0)?.id;
        let data = WorkbookData { workbook: &workbook, environment: &environment, sheet };
        let series = series_of_table(data, range, *kind, SeriesIn::Columns);
        let space = create(*kind, &series, Place::Worksheet, workbook.dates);
        Some((kind.name().to_owned(), ChartSpace::read(&space, Defaults::Later).ok()?))
    };
    ChartKind::ALL.iter().chain(ChartKind::EXTENDED).filter_map(new).collect()
}

/// The size that the page, sheet or slide with a chart gives it, if it says one in lengths.
fn frame(package: &Package, chart: &str) -> Option<Size> {
    for part in package.parts() {
        let Some(link) = package.rels(part.uri()).iter().find(|link| {
            link.target.ends_with(chart.rsplit('/').next().unwrap_or(chart))
                && package.resolve(part.uri(), &link.id).as_deref() == Some(chart)
        }) else {
            continue;
        };
        let text = String::from_utf8_lossy(&part.data().ok()?).into_owned();
        let at = text.find(&format!("\"{}\"", link.id))?;
        // The last length before the link belongs to its frame.
        let numbers = |tag: &str| {
            let start = text[..at].rfind(tag)?;
            let value = |name: &str| text[start..at].split(name).nth(1)?.split('"').nth(1)?.parse::<f64>().ok();
            Some(Size::new(value("cx=")? / 9525.0, value("cy=")? / 9525.0)).filter(|size| size.width > 1.0)
        };
        return ["wp:extent", "xdr:ext ", "a:ext "].into_iter().find_map(numbers);
    }
    None
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let folder = arguments.next().unwrap_or_else(|| "target/charts".into());
    std::fs::create_dir_all(&folder)?;
    let renderer = Renderer::new()?;
    let locator = FerroLocator::current_mutable();
    locator.bind::<dyn IFontManagerImpl>().to_constant(renderer.font_manager().clone());
    locator.bind::<dyn ITextShaperImpl>().to_constant(renderer.text_shaper().ok_or("no shaper")?.clone());
    locator.bind::<dyn IPlatformRenderInterface>().to_constant(renderer.render_interface().clone());
    let context = TextContext::new();
    let (map, images) = (ColorMap::default(), ImageCache::default());
    let save = |chart: &ChartSpace, size: Size, painter: &Painter<'_>, name: &str| {
        let start = std::time::Instant::now();
        let drawing = draw(chart, size, painter, &context);
        let time = start.elapsed();
        let scene = drawing.scene();
        let scale = 2.0;
        let target = renderer.create_offscreen((size.width * scale) as u32, (size.height * scale) as u32);
        target.draw(|canvas| {
            canvas.clear(Color::from_rgb(0xFF, 0xFF, 0xFF));
            canvas.with_transform(Matrix::create_scale(scale, scale), |canvas| scene.draw_to(canvas.raw_context()));
        });
        println!("{name}: {} parts, {} commands, {time:?}", drawing.parts.len(), scene.count());
        target.save_png(format!("{folder}/{name}"))
    };
    for file in arguments {
        if file == "kinds" {
            let theme = Theme::office();
            let painter = Painter {
                render: &**renderer.render_interface(),
                images: &images,
                source: &NoImages,
                context: ThemeContext { theme: &theme, map: &map },
            };
            for (index, (name, chart)) in kinds().iter().enumerate() {
                save(chart, Size::new(480.0, 288.0), &painter, &format!("{index:02} {name}.png"))?;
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
        let uris: Vec<String> = package.parts().iter().map(|part| part.uri().to_string()).collect();
        let read = |uri: &str| package.part(uri).and_then(|part| part.data().ok());
        let theme = uris
            .iter()
            .filter(|uri| uri.contains("/theme/theme"))
            .min()
            .and_then(|uri| Theme::parse(&read(uri)?).ok())
            .unwrap_or_else(Theme::office);
        let properties = read("/docProps/app.xml").map(|data| String::from_utf8_lossy(&data).into_owned());
        let version = properties.as_deref().and_then(|text| text.split("<AppVersion>").nth(1)?.split('<').next());
        let painter = Painter {
            render: &**renderer.render_interface(),
            images: &images,
            source: &NoImages,
            context: ThemeContext { theme: &theme, map: &map },
        };
        for uri in uris.iter().filter(|uri| uri.contains("/charts/chart") && uri.ends_with(".xml")) {
            let Some(data) = read(uri) else { continue };
            let style = package.rels(uri).iter().find(|link| link.rel_type == rel::CHART_STYLE);
            let style = style.and_then(|link| Element::parse_bytes(&read(&package.resolve(uri, &link.id)?)?).ok());
            let read = |data: &[u8]| {
                ChartSpace::read_styled(&Element::parse_bytes(data)?, style.as_ref(), Defaults::of_version(version))
            };
            let chart = match read(&data) {
                Ok(chart) => chart,
                Err(error) => {
                    eprintln!("{file}{uri}: {error}");
                    continue;
                }
            };
            let size = frame(&package, uri).unwrap_or(Size::new(480.0, 300.0));
            let stem = Path::new(&file).file_stem().unwrap_or_default().to_string_lossy();
            let name = format!("{stem}-{}.png", uri.rsplit('/').next().unwrap_or_default().trim_end_matches(".xml"));
            save(&chart, size, &painter, &name)?;
        }
    }
    Ok(())
}

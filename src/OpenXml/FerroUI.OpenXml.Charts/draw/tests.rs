use super::*;
use crate::Defaults;
use ferroui_drawingml::color::ColorMap;
use ferroui_drawingml::drawing::{ImageCache, NoImages};
use ferroui_drawingml::properties::ThemeContext;
use ferroui_drawingml::theme::Theme;
use ferroui_platform_core::FerroLocator;
use ferroui_render::Renderer;
use ferroui_rendering_contracts::platform::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};

const KINDS: [&str; 16] = [
    "barChart",
    "bar3DChart",
    "lineChart",
    "line3DChart",
    "areaChart",
    "area3DChart",
    "pieChart",
    "pie3DChart",
    "doughnutChart",
    "ofPieChart",
    "scatterChart",
    "bubbleChart",
    "radarChart",
    "stockChart",
    "surfaceChart",
    "surface3DChart",
];

fn series(index: usize, tag: &str, values: &[Option<f64>]) -> String {
    let points: String = values
        .iter()
        .enumerate()
        .filter_map(|(at, value)| Some(format!(r#"<c:pt idx="{at}"><c:v>{}</c:v></c:pt>"#, (*value)?)))
        .collect();
    let numbers = format!(r#"<c:numLit><c:ptCount val="{}"/>{points}</c:numLit>"#, values.len());
    let y = if matches!(tag, "scatterChart" | "bubbleChart") { "yVal" } else { "val" };
    let size = if tag == "bubbleChart" { format!("<c:bubbleSize>{numbers}</c:bubbleSize>") } else { String::new() };
    format!(
        r#"<c:ser><c:idx val="{index}"/><c:order val="{index}"/><c:tx><c:v>S{index}</c:v></c:tx>
        <c:dLbls><c:showVal val="1"/></c:dLbls>
        <c:trendline><c:trendlineType val="exp"/><c:dispEq val="1"/></c:trendline>
        <c:errBars><c:errBarType val="both"/><c:errValType val="stdErr"/></c:errBars><c:{y}>{numbers}</c:{y}>{size}</c:ser>"#
    )
}

fn chart(tag: &str, grouping: &str, columns: &[&[Option<f64>]]) -> ChartSpace {
    let all: String = columns.iter().enumerate().map(|(index, values)| series(index, tag, values)).collect();
    let first = if matches!(tag, "scatterChart" | "bubbleChart") { "valAx" } else { "catAx" };
    let grouping = if grouping.is_empty() { String::new() } else { format!(r#"<c:grouping val="{grouping}"/>"#) };
    let text = format!(
        r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart>
        <c:title/><c:plotArea><c:{tag}>{grouping}{all}<c:axId val="1"/><c:axId val="2"/><c:axId val="3"/></c:{tag}>
        <c:{first}><c:axId val="1"/><c:axPos val="b"/><c:crossAx val="2"/></c:{first}>
        <c:valAx><c:axId val="2"/><c:axPos val="l"/><c:majorGridlines/><c:crossAx val="1"/></c:valAx>
        <c:serAx><c:axId val="3"/><c:axPos val="b"/><c:crossAx val="1"/></c:serAx>
        <c:dTable><c:showKeys val="1"/></c:dTable></c:plotArea><c:legend/></c:chart></c:chartSpace>"#
    );
    ChartSpace::parse(text.as_bytes(), Defaults::Office2007).unwrap()
}

/// Runs a test with the fonts of the system. Nothing in the tests depends on which fonts it has.
fn with_painter(draw: impl FnOnce(&Painter<'_>, &TextContext)) {
    let _scope = FerroLocator::enter_scope();
    let renderer = Renderer::new().unwrap();
    let locator = FerroLocator::current_mutable();
    locator.bind::<dyn IFontManagerImpl>().to_constant(renderer.font_manager().clone());
    locator.bind::<dyn ITextShaperImpl>().to_constant(renderer.text_shaper().unwrap().clone());
    locator.bind::<dyn IPlatformRenderInterface>().to_constant(renderer.render_interface().clone());
    let (theme, map, images) = (Theme::office(), ColorMap::default(), ImageCache::default());
    let painter = Painter {
        render: &**renderer.render_interface(),
        images: &images,
        source: &NoImages,
        context: ThemeContext { theme: &theme, map: &map },
    };
    draw(&painter, &TextContext::new());
}

#[test]
fn every_kind_of_chart_draws_any_data() {
    let data: [&[&[Option<f64>]]; 7] = [
        &[&[Some(3.0), Some(1.0), Some(4.0)], &[Some(1.0), Some(5.0), Some(9.0)], &[Some(2.0), Some(6.0), Some(5.0)]],
        &[&[Some(-3.0), None, Some(4.0), Some(0.0)], &[Some(1.0)]],
        &[&[Some(7.0)]],
        &[&[]],
        &[],
        &[&[Some(0.0), Some(0.0)], &[Some(0.0), Some(0.0)]],
        &[&[Some(1e300), Some(-1e300)], &[Some(1e-300), Some(f64::MAX)]],
    ];
    with_painter(|painter, context| {
        for tag in KINDS {
            for grouping in ["", "standard", "clustered", "stacked", "percentStacked"] {
                for columns in data {
                    let chart = chart(tag, grouping, columns);
                    for size in [Size::new(480.0, 300.0), Size::new(20.0, 10.0), Size::default()] {
                        let drawing = draw(&chart, size, painter, context);
                        assert!(!drawing.parts.is_empty(), "{tag} {grouping} {columns:?}");
                        assert!(drawing.parts.len() < 3_000, "{tag} {grouping} {columns:?}");
                    }
                }
            }
        }
    });
}

#[test]
fn the_parts_of_a_chart_are_where_they_are_drawn() {
    with_painter(|painter, context| {
        let chart = chart("barChart", "clustered", &[&[Some(1.0), Some(3.0)], &[Some(2.0), Some(4.0)]]);
        let drawing = draw(&chart, Size::new(480.0, 300.0), painter, context);
        let part = Part::Point { group: 0, series: 1, point: 1 };
        let Some(Region::Rectangle(bar)) = drawing.regions(part).next().cloned() else { panic!("no bar") };
        assert_eq!(drawing.hit(bar.center()), Some(part));
        assert!(drawing.plot.inflate(1.0).contains_rect(bar));
        let Some(Region::Rectangle(lower)) = drawing.regions(Part::Point { group: 0, series: 0, point: 0 }).next().cloned()
        else {
            panic!("no bar")
        };
        // Four times the value, and four times the height.
        assert!((bar.height / lower.height - 4.0).abs() < 0.05, "{bar:?} {lower:?}");
        assert_eq!(drawing.hit(Point::new(-5.0, 10.0)), None);
    });
}

#[test]
fn a_long_title_goes_on_in_the_next_line() {
    let words = "A title that is a lot longer than the chart is wide, and so it has more than one line";
    let rich = format!(
        r#"<c:title><c:tx><c:rich><a:bodyPr/><a:p><a:pPr><a:defRPr sz="1400"/></a:pPr><a:r><a:t>{words}</a:t></a:r></a:p></c:rich></c:tx></c:title>"#
    );
    let cell = format!(
        r#"<c:title><c:tx><c:strRef><c:f>A1</c:f><c:strCache><c:pt idx="0"><c:v>{words}</c:v></c:pt></c:strCache></c:strRef></c:tx></c:title>"#
    );
    with_painter(|painter, context| {
        for title in [rich, cell] {
            let text = format!(
                r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"
                xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><c:chart>{title}<c:plotArea/></c:chart></c:chartSpace>"#
            );
            let space = ChartSpace::parse(text.as_bytes(), Defaults::Office2007).unwrap();
            let drawing = draw(&space, Size::new(400.0, 300.0), painter, context);
            let area = drawing.regions(Part::Title).next().and_then(Region::bounds).unwrap();
            assert!(area.width > 200.0 && area.width <= 400.0 * 0.8 + 20.0, "{area:?}");
            assert!(area.height > 40.0, "{area:?}");
        }
    });
}

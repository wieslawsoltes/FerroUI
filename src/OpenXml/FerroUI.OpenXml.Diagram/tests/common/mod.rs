//! What the tests share: the fonts of the system, without a window. Nothing in the tests depends on
//! which fonts these are.

use ferroui_document_text::TextContext;
use ferroui_drawingml::color::ColorMap;
use ferroui_drawingml::diagram::DiagramShape;
use ferroui_drawingml::properties::ThemeContext;
use ferroui_drawingml::theme::Theme;
use ferroui_geometry::Rect;
use ferroui_openxml_diagram::{Diagram, DiagramLayout};
use ferroui_platform_core::FerroLocator;
use ferroui_render::Renderer;
use ferroui_rendering_contracts::platform::{
    IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl,
};
use std::cell::OnceCell;

/// The size of the frame of most tests.
#[allow(dead_code)] // not all of the test programs need it
pub const FRAME: (i64, i64) = (5_486_400, 3_200_400);

struct Page {
    _renderer: Renderer,
    context: TextContext,
    theme: Theme,
    map: ColorMap,
}

/// Lays out a diagram. The fonts are looked up once for each thread.
pub fn lay_out(diagram: &Diagram, (width, height): (i64, i64)) -> DiagramLayout {
    ferroui_system::ferro_thread_local! {
        static PAGE: OnceCell<Page> = const { OnceCell::new() };
    }
    PAGE.with(|page| {
        let page = page.get_or_init(|| {
            let renderer = Renderer::new().unwrap();
            FerroLocator::current_mutable()
                .bind::<dyn IFontManagerImpl>()
                .to_constant(renderer.font_manager().clone())
                .bind::<dyn ITextShaperImpl>()
                .to_constant(renderer.text_shaper().unwrap().clone())
                .bind::<dyn IPlatformRenderInterface>()
                .to_constant(renderer.render_interface().clone());
            Page {
                _renderer: renderer,
                context: TextContext::new(),
                theme: Theme::office(),
                map: ColorMap::default(),
            }
        });
        let theme = ThemeContext {
            theme: &page.theme,
            map: &page.map,
        };
        diagram.layout(width, height, theme, &page.context)
    })
}

/// The box of a shape as it is seen, in EMU.
#[allow(dead_code)] // not all of the test programs need it
pub fn bounds(shape: &DiagramShape) -> Rect {
    let transform = shape.properties.transform.unwrap();
    let own = transform.bounds;
    let (x, y) = (own.x as f64, own.y as f64);
    let (width, height) = (own.width as f64, own.height as f64);
    let (sin, cos) = (f64::from(transform.rotation) / 60_000.0)
        .to_radians()
        .sin_cos();
    let (wide, high) = (
        width * cos.abs() + height * sin.abs(),
        width * sin.abs() + height * cos.abs(),
    );
    let (center_x, center_y) = (x + width / 2.0, y + height / 2.0);
    Rect::new(center_x - wide / 2.0, center_y - high / 2.0, wide, high)
}

/// The size of the first characters of a shape, in points.
#[allow(dead_code)] // not all of the test programs need it
pub fn font_size(shape: &DiagramShape) -> f64 {
    let run = &shape.text.as_ref().unwrap().paragraphs[0].runs[0];
    f64::from(run.properties.size.unwrap()) / 100.0
}

/// The shape of a layout node with a text.
#[allow(dead_code)] // not all of the test programs need it
pub fn shape_of<'l>(layout: &'l DiagramLayout, text: &str) -> &'l DiagramShape {
    let found = layout
        .shapes
        .iter()
        .find(|shape| shape.text.as_ref().is_some_and(|body| body.text() == text));
    found.unwrap_or_else(|| panic!("no shape for {text}"))
}

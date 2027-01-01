//! Draws equations into a PNG file, without a window:
//! `cargo run -p ferroui-openxml-math --example render -- out.png --size 24 document.docx`
//! draws all equations of a document under each other. Instead of documents there can be parts
//! of documents (`.xml`), and equations as they are typed: `--linear 'x=(-b±√(b^2-4ac))/2a'` and
//! `--latex '\frac{a}{b}'`.

use ferroui_drawingml::color::Rgba;
use ferroui_drawingml::drawing::{solid_brush, Scene};
use ferroui_geometry::Point;
use ferroui_openxml::{Element, Ns, Package};
use ferroui_openxml_math::{LayoutOptions, Math, MathContext, MathLayout, RunFormat, Selection};
use ferroui_platform_core::FerroLocator;
use ferroui_render::{Color, Matrix, Renderer};
use ferroui_rendering_contracts::platform::{
    IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl,
};
use std::error::Error;

struct Arguments {
    out: String,
    font: Option<String>,
    size: f64,
    width: f64,
    scale: f64,
    is_inline: bool,
    shows_rows: bool,
    equations: Vec<Math>,
}

fn arguments() -> Result<Arguments, Box<dyn Error>> {
    let mut given = std::env::args().skip(1);
    let out = given
        .next()
        .ok_or("a picture to write and equations are needed")?;
    let mut all = Arguments {
        out,
        font: None,
        size: 24.0,
        width: 700.0,
        scale: 1.0,
        is_inline: false,
        shows_rows: false,
        equations: Vec::new(),
    };
    while let Some(argument) = given.next() {
        let mut value = || given.next().ok_or(format!("{argument} needs a value"));
        match argument.as_str() {
            "--font" => all.font = Some(value()?),
            "--size" => all.size = value()?.parse()?,
            "--width" => all.width = value()?.parse()?,
            "--scale" => all.scale = value()?.parse()?,
            "--inline" => all.is_inline = true,
            "--rows" => all.shows_rows = true,
            "--linear" => all.equations.push(Math::from_linear(&value()?, true)),
            "--latex" => all.equations.push(Math::from_latex(&value()?, true)),
            // A file with an equation in each line, which is LaTeX when it begins with a `$`.
            "--lines" => {
                let text = std::fs::read_to_string(value()?)?;
                all.equations
                    .extend(text.lines().filter(|line| !line.is_empty()).map(|line| {
                        if line.starts_with('$') {
                            Math::from_latex(line, true)
                        } else {
                            Math::from_linear(line, true)
                        }
                    }));
            }
            file => {
                let bytes = std::fs::read(file)?;
                if file.ends_with(".xml") {
                    find(
                        &Element::parse(&String::from_utf8(bytes)?)?,
                        &mut all.equations,
                    );
                } else {
                    let package = Package::open(bytes)?;
                    for part in package
                        .parts()
                        .iter()
                        .filter(|part| part.uri().ends_with(".xml"))
                    {
                        find(&part.element()?, &mut all.equations);
                    }
                }
            }
        }
    }
    for math in &mut all.equations {
        math.is_display &= !all.is_inline;
    }
    Ok(all)
}

/// Reads all equations in an element.
fn find(element: &Element, equations: &mut Vec<Math>) {
    if element.ns == Ns::M && matches!(element.local.as_str(), "oMath" | "oMathPara") {
        equations.push(Math::read(element));
        return;
    }
    for child in element.elements() {
        find(child, equations);
    }
}

/// The place of each argument, to see what a caret goes through.
fn rows(math: &Math, layout: &MathLayout, render: &dyn IPlatformRenderInterface) -> Scene {
    let mut scene = Scene::new();
    let mut position = Some(math.start());
    while let Some(at) = position {
        if at.offset == 0 {
            for area in layout.selection(&Selection {
                anchor: at.clone(),
                focus: at.at(usize::MAX),
            }) {
                let brush = solid_brush(Rgba {
                    alpha: 0.15,
                    ..Rgba::from_rgb(0x0060FF)
                });
                scene.geometry(&render.create_rectangle_geometry(area), Some(brush), None);
            }
        }
        position = math.next(&at);
    }
    scene
}

fn main() -> Result<(), Box<dyn Error>> {
    let renderer = Renderer::new()?;
    FerroLocator::current_mutable()
        .bind::<dyn IFontManagerImpl>()
        .to_constant(renderer.font_manager().clone())
        .bind::<dyn ITextShaperImpl>()
        .to_constant(renderer.text_shaper().ok_or("no text shaper")?.clone())
        .bind::<dyn IPlatformRenderInterface>()
        .to_constant(renderer.render_interface().clone());
    let arguments = arguments()?;
    let context = MathContext::current();
    let mut options = LayoutOptions::new(RunFormat::new(
        arguments.size,
        Rgba::BLACK,
        "Times New Roman",
    ));
    options.font = arguments.font.as_deref().map(Into::into);
    options.width = arguments.width;
    println!(
        "font: {}",
        context.font_name(options.font.as_deref().unwrap_or("Cambria Math"))
    );

    let margin = arguments.size;
    let layouts: Vec<_> = arguments
        .equations
        .iter()
        .map(|math| context.lay_out(math, &options))
        .collect();
    let height: f64 = layouts.iter().map(|layout| layout.height() + margin).sum();
    let width = layouts
        .iter()
        .map(|layout| layout.width)
        .fold(arguments.width, f64::max)
        + margin * 2.0;
    let pixels = |length: f64| (length * arguments.scale).ceil().clamp(1.0, 16384.0) as u32;
    let target = renderer.create_offscreen(pixels(width), pixels(height + margin));
    target.draw(|canvas| {
        canvas.clear(Color::from_rgb(0xFF, 0xFF, 0xFF));
        let mut top = margin;
        for (math, layout) in arguments.equations.iter().zip(&layouts) {
            let origin = Point::new(margin, top + layout.ascent);
            let scale = Matrix::create_scale(arguments.scale, arguments.scale);
            let transform = Matrix::create_translation(origin.x, origin.y) * scale;
            canvas.with_transform(transform, |canvas| {
                if arguments.shows_rows {
                    rows(math, layout, &**renderer.render_interface())
                        .draw_to(canvas.raw_context());
                }
                layout.scene().draw_to(canvas.raw_context());
            });
            top += layout.height() + margin;
        }
    });
    target.save_png(&arguments.out)?;
    Ok(())
}

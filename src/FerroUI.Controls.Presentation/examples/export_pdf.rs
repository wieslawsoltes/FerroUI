//! Writes a presentation as PDF documents: its slides, its notes pages, handouts and its outline. The
//! slides are written as SVG pictures too.
//!
//! `cargo run -p ferroui-controls-presentation --example export_pdf -- PRESENTATION FOLDER`

use ferroui_base::threading::CancellationToken;
use ferroui_controls::{AppBuilder, Application};
use ferroui_controls_presentation::{
    ExportOptions, PresentationFluentTheme, PresentationPrintOptions, PresentationSession, PrintLayout,
};
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessUnitTestSession,
};
use ferroui_platform_integration::{HarfBuzzApplicationExtensions, VelloApplicationExtensions};
use ferroui_presentation::model::Presentation;
use ferroui_themes_fluent::FluentTheme;
use std::path::PathBuf;

fn main() {
    let mut arguments = std::env::args_os().skip(1);
    let path = PathBuf::from(arguments.next().expect("a presentation"));
    let folder = PathBuf::from(arguments.next().expect("a folder for the documents"));
    std::fs::create_dir_all(&folder).expect("the folder can be created");
    let document = Presentation::open(std::fs::read(&path).expect("the file can be read")).expect("a presentation");
    let session = HeadlessUnitTestSession::start_new(|| {
        AppBuilder::configure::<Application>()
            .use_vello()
            .use_harfbuzz()
            .use_headless(FerroHeadlessPlatformOptions { use_headless_drawing: false, ..Default::default() })
            .after_setup(|_| {
                let application = Application::current().expect("an application");
                application.styles().add(FluentTheme::new().as_style());
                application.styles().add(PresentationFluentTheme::new().as_style());
            })
    });
    let done = session.dispatch(
        move || {
            let session = PresentationSession::new(document);
            let slides = session.read(|editor| editor.document().slide_count());
            for slide in 0..slides {
                let picture = session.slide_svg(slide, ExportOptions::default()).expect("a slide");
                std::fs::write(folder.join(format!("slide{}.svg", slide + 1)), picture).expect("it can be written");
            }
            let layouts = [
                ("slides", PrintLayout::Slides),
                ("notes", PrintLayout::NotesPages),
                ("handouts-3", PrintLayout::Handouts(3)),
                ("handouts-6", PrintLayout::Handouts(6)),
                ("outline", PrintLayout::Outline),
            ];
            for (name, layout) in layouts {
                let begun = std::time::Instant::now();
                let data = session.pdf(&PresentationPrintOptions::new(layout), None).expect("a document");
                println!("{name}: {} kB in {:?}", data.len() / 1_000, begun.elapsed());
                std::fs::write(folder.join(format!("{name}.pdf")), data).expect("the document can be written");
            }
        },
        CancellationToken::none(),
    );
    done.wait().expect("the documents are made");
}

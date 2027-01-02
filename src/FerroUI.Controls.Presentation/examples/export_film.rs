//! Writes the show of a presentation as an animated picture or a video.
//!
//! `cargo run -p ferroui-controls-presentation --example export_film -- PRESENTATION FILM.gif|FILM.avi [HEIGHT]`

use ferroui_base::threading::CancellationToken;
use ferroui_controls::{AppBuilder, Application};
use ferroui_controls_presentation::{FilmExport, FilmFormat, FilmWriter, PresentationSession};
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessUnitTestSession,
};
use ferroui_platform_integration::{HarfBuzzApplicationExtensions, VelloApplicationExtensions};
use ferroui_presentation::model::Presentation;
use std::path::PathBuf;

fn main() {
    let mut arguments = std::env::args_os().skip(1);
    let path = PathBuf::from(arguments.next().expect("a presentation"));
    let film = PathBuf::from(arguments.next().expect("a file for the film"));
    let height = arguments.next().and_then(|height| height.to_str()?.parse().ok());
    let document = Presentation::open(std::fs::read(&path).expect("the file can be read")).expect("a presentation");
    let session = HeadlessUnitTestSession::start_new(|| {
        AppBuilder::configure::<Application>()
            .use_vello()
            .use_harfbuzz()
            .use_headless(FerroHeadlessPlatformOptions { use_headless_drawing: false, ..Default::default() })
    });
    let done = session.dispatch(
        move || {
            let session = PresentationSession::new(document);
            let is_video = film.extension().is_some_and(|extension| extension == "avi");
            let mut options = FilmExport::new(if is_video { FilmFormat::Avi } else { FilmFormat::Gif });
            options.height = height.unwrap_or(options.height);
            let begun = std::time::Instant::now();
            let mut writer = FilmWriter::new(&session, options).expect("the film can be begun");
            let mut frames = 0;
            while writer.step().expect("a frame") {
                frames += 1;
            }
            let data = writer.finish().expect("a film");
            println!("{frames} frames, {} kB in {:?}", data.len() / 1_000, begun.elapsed());
            std::fs::write(film, data).expect("the film can be written");
        },
        CancellationToken::none(),
    );
    done.wait().expect("the film is made");
}

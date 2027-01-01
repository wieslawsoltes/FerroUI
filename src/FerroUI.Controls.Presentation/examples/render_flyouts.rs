//! Draws what the flyouts of the editor have in them and saves what it looks like.
//!
//! `cargo run -p ferroui-controls-presentation --example render_flyouts -- FOLDER [PICTURE.png [NAME…]]`

use ferroui_base::media::imaging::{BitmapEncoderOptions, PngBitmapEncoderOptions};
use ferroui_base::threading::{CancellationToken, Dispatcher};
use ferroui_base::{Ref, Thickness};
use ferroui_controls::{AppBuilder, Application, Border, SizeToContent, Window};
use ferroui_controls_presentation::{
    EditorFlyout, ExportOptions, PresentationEditor, PresentationFluentTheme, PresentationSession,
};
use ferroui_drawingml::geometry::PresetShape;
use ferroui_drawingml::properties::Geometry;
use ferroui_drawingml::text::TextBody;
use ferroui_drawingml::transform::EmuRect;
use ferroui_openxml::units::EMU_PER_INCH;
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessUnitTestSession, HeadlessWindowExtensions,
};
use ferroui_platform_integration::{HarfBuzzApplicationExtensions, VelloApplicationExtensions};
use ferroui_presentation::edit::{Editor, Selection};
use ferroui_presentation::model::{Presentation, Shape};
use ferroui_presentation::timing::Preset;
use ferroui_presentation::transition::{Transition, TransitionKind};
use ferroui_themes_fluent::FluentTheme;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

fn save(window: &Ref<Window>, path: &Path) {
    Dispatcher::ui_thread().run_jobs(None);
    let frame = window.capture_rendered_frame().expect("a frame");
    let mut file = std::fs::File::create(path).expect("the picture can be created");
    let options = BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default());
    frame.save(&mut file, &options).expect("the picture can be saved");
}

/// What the flyouts are about.
struct Sample {
    shape: u32,
    picture: u32,
}

fn fill_slide(editor: &mut Editor, picture: &Arc<[u8]>) -> Sample {
    let shape = PresetShape::from_name("roundRect").expect("a shape");
    let place = EmuRect::new(EMU_PER_INCH, EMU_PER_INCH, EMU_PER_INCH * 3, EMU_PER_INCH * 2);
    let mut drawn = Shape::drawn(Geometry::preset(shape), place);
    *drawn.text_mut() = TextBody::new("One\nTwo\nThree");
    let shape = editor.insert_shape("Insert Shape", drawn, "Rectangle").expect("a shape");
    editor.animate(Some(&Preset::all()[3]), None, false);
    let kind = TransitionKind::all().iter().find(|variants| variants.len() > 3).expect("a transition")[0];
    editor.change_transition(false, |transition| *transition = Transition::new(kind));
    let picture = editor.insert_picture(picture, "Picture", None).expect("a picture");
    Sample { shape, picture }
}

fn main() {
    let mut arguments = std::env::args_os().skip(1);
    let folder = PathBuf::from(arguments.next().expect("a folder for the pictures"));
    std::fs::create_dir_all(&folder).expect("the folder can be created");
    let picture = arguments.next().map(|path| std::fs::read(path).expect("the picture can be read"));
    let only: Vec<_> = arguments.filter_map(|name| EditorFlyout::from_name(name.to_str()?)).collect();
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
            let session = PresentationSession::new(Presentation::new());
            let editor = PresentationEditor::new();
            editor.set_session(Some(&session));
            let host = Window::new();
            host.set_width(900.0);
            host.set_height(600.0);
            host.set_content(Some(Rc::new(editor.clone())));
            host.show();
            Dispatcher::ui_thread().run_jobs(None);
            // Without a picture of its own, the slide is the picture.
            let picture = picture.unwrap_or_else(|| {
                let options = ExportOptions::default();
                session.slide_png(0, options).expect("a picture of the slide")
            });
            let sample = session.edit(|editor| fill_slide(editor, &picture.into()));
            for flyout in EditorFlyout::ALL.iter().filter(|flyout| only.is_empty() || only.contains(flyout)) {
                use EditorFlyout as F;
                session.edit(|editor| match flyout {
                    F::PictureStyles | F::PictureCorrections | F::PictureColor | F::PictureTransparency => {
                        editor.select(Selection::shape(sample.picture));
                    }
                    F::TableStyles | F::CellShading if editor.selected_table().is_none() => {
                        editor.insert_table(4, 4, None, "{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}");
                    }
                    F::TableStyles | F::CellShading => {}
                    _ => editor.select(Selection::shape(sample.shape)),
                });
                let begun = std::time::Instant::now();
                let Some(content) = editor.flyout_content(*flyout, Rc::new(|| {})) else { continue };
                let made = begun.elapsed();
                let border = Border::new();
                border.set_padding(Thickness::uniform(8.0));
                border.set_child(Some(content));
                let window = Window::new();
                window.set_size_to_content(SizeToContent::WIDTH_AND_HEIGHT);
                window.set_content(Some(Rc::new(border)));
                window.show();
                save(&window, &folder.join(format!("{}.png", flyout.name())));
                println!("{}: made in {made:?}, shown after {:?}", flyout.name(), begun.elapsed());
                window.close();
            }
            editor.set_session(None);
            host.close();
        },
        CancellationToken::none(),
    );
    done.wait().expect("the pictures are drawn");
}

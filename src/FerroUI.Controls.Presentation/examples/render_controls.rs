//! Draws the controls without a window and saves what they look like.
//!
//! `cargo run -p ferroui-controls-presentation --example render_controls -- FOLDER [FILE.pptx]`

use ferroui_base::media::imaging::{BitmapEncoderOptions, PngBitmapEncoderOptions};
use ferroui_base::styling::ThemeVariant;
use ferroui_base::threading::CancellationToken;
use ferroui_base::threading::Dispatcher;
use ferroui_base::Ref;
use ferroui_controls::{AppBuilder, Application, Control, Window};
use ferroui_controls_presentation::{
    PresentationFluentTheme, PresentationSession, SlideEditor, SlideList, ViewOptions,
};
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessUnitTestSession, HeadlessWindowExtensions,
};
use ferroui_platform_integration::{HarfBuzzApplicationExtensions, VelloApplicationExtensions};
use ferroui_presentation::model::{Presentation, SheetRef};
use ferroui_themes_fluent::FluentTheme;
use std::path::{Path, PathBuf};
use std::rc::Rc;

fn save(window: &Ref<Window>, path: &Path) {
    Dispatcher::ui_thread().run_jobs(None);
    let frame = window.capture_rendered_frame().expect("a frame");
    let mut file = std::fs::File::create(path).expect("the picture can be created");
    let options = BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default());
    frame.save(&mut file, &options).expect("the picture can be saved");
}

fn show(control: impl ferroui_base::IntoRef<Control>, width: f64, height: f64) -> Ref<Window> {
    let window = Window::new();
    window.set_width(width);
    window.set_height(height);
    window.set_content(Some(Rc::new(control.into_ref())));
    window.show();
    Dispatcher::ui_thread().run_jobs(None);
    window
}

fn main() {
    let mut arguments = std::env::args_os().skip(1);
    let folder = PathBuf::from(arguments.next().expect("a folder for the pictures"));
    std::fs::create_dir_all(&folder).expect("the folder can be created");
    let file = arguments.next().map(|path| std::fs::read(path).expect("the presentation can be read"));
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
            let document =
                file.map_or_else(Presentation::new, |data| Presentation::open(data).expect("a presentation"));
            let session = PresentationSession::new(document);
            session.set_view_options(ViewOptions { shows_rulers: true, ..ViewOptions::default() });
            let editor = SlideEditor::new();
            editor.set_session(Some(&session));
            let window = show(editor.clone(), 1200.0, 800.0);
            session.edit(|editor| {
                let first = editor.sheet().shapes.iter().find(|shape| shape.can_have_text()).map(|shape| shape.id);
                if let Some(shape) = first {
                    editor.edit_shape(ferroui_presentation::edit::TextPlace { shape, cell: None }, true);
                }
            });
            save(&window, &folder.join("editor.png"));
            Application::current().unwrap().set_requested_theme_variant(Some(ThemeVariant::dark()));
            let count = session.read(|editor| editor.document().slide_count());
            session.edit(|editor| {
                editor.set_view(SheetRef::Slide(1.min(count - 1)));
                editor.select_all();
            });
            save(&window, &folder.join("editor-dark.png"));
            window.close();
            Application::current().unwrap().set_requested_theme_variant(Some(ThemeVariant::light()));

            session.edit(|editor| {
                editor.add_section(0, "Introduction");
                editor.add_section(3, "Details");
                editor.select_slides(&[1, 2], 1);
                editor.toggle_slides_hidden();
            });
            let list = SlideList::new();
            list.set_session(Some(&session));
            let window = show(list.clone(), 240.0, 800.0);
            save(&window, &folder.join("list.png"));
            window.set_content(None);
            window.close();
            list.set_is_sorter(true);
            let window = show(list, 1200.0, 800.0);
            save(&window, &folder.join("sorter.png"));
            window.close();
        },
        CancellationToken::none(),
    );
    done.wait().expect("the pictures are drawn");
}

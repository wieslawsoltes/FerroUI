//! Draws the controls without a window and saves what they look like.
//!
//! `cargo run -p ferroui-controls-presentation --example render_controls -- FOLDER [FILE.pptx]`

use ferroui_base::input::RawInputModifiers;
use ferroui_base::media::imaging::{BitmapEncoderOptions, PngBitmapEncoderOptions};
use ferroui_base::styling::ThemeVariant;
use ferroui_base::threading::CancellationToken;
use ferroui_base::threading::Dispatcher;
use ferroui_base::{Point, Ref};
use ferroui_controls::{AppBuilder, Application, Control, Window};
use ferroui_controls_presentation::{
    EditorCommand, EditorPane, EditorView, PresentationEditor, PresentationFluentTheme, PresentationSession,
    PresenterView, ShowSession, ShowTool, SlideList, SlideShowView, ViewOptions,
};
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessUnitTestSession, HeadlessWindowExtensions,
};
use ferroui_platform_integration::{HarfBuzzApplicationExtensions, VelloApplicationExtensions};
use ferroui_presentation::edit::{Editor, Selection};
use ferroui_presentation::model::{Presentation, SheetRef};
use ferroui_presentation::timing::{Preset, Target, Trigger};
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

fn show_in_window(control: impl ferroui_base::IntoRef<Control>, width: f64, height: f64) -> Ref<Window> {
    let window = Window::new();
    window.set_width(width);
    window.set_height(height);
    window.set_content(Some(Rc::new(control.into_ref())));
    window.show();
    Dispatcher::ui_thread().run_jobs(None);
    window
}

/// A show in the middle of it, and what its speaker sees.
fn save_show(session: &PresentationSession, folder: &Path) {
    let show = ShowSession::new(session.renderer(), Arc::new(session.document()));
    show.set_tool(ShowTool::Pen);
    let presenter = PresenterView::new();
    presenter.set_session(Some(&show), false);
    let window = show_in_window(presenter.clone(), 1400.0, 900.0);
    show.start(0);
    show.begin_stroke(Point::new(300.0, 300.0));
    for step in 0..20 {
        show.extend_stroke(Point::new(300.0 + 12.0 * f64::from(step), 300.0 + 20.0 * f64::from(step).sin()));
    }
    show.end_stroke();
    save(&window, &folder.join("presenter.png"));
    presenter.view().show_all_slides();
    save(&window, &folder.join("presenter-all-slides.png"));
    presenter.set_session(None, false);
    window.close();

    let view = SlideShowView::new();
    view.set_session(Some(&show));
    let window = show_in_window(view.clone(), 1400.0, 800.0);
    window.mouse_move(Point::new(300.0, 200.0), RawInputModifiers::NONE);
    save(&window, &folder.join("show.png"));
    view.set_session(None);
    window.close();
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
            let editor = PresentationEditor::new();
            editor.set_session(Some(&session));
            let window = show_in_window(editor.clone(), 1400.0, 900.0);
            session.edit(|editor| {
                let first = editor.sheet().shapes.iter().find(|shape| shape.can_have_text()).map(|shape| shape.id);
                if let Some(shape) = first {
                    editor.edit_shape(ferroui_presentation::edit::TextPlace { shape, cell: None }, true);
                }
            });
            editor.execute(EditorCommand::Replace);
            editor.show_pane(Some(EditorPane::Format));
            save(&window, &folder.join("editor.png"));
            editor.search_bar().close();
            let count = session.read(|editor| editor.document().slide_count());
            session.edit(|editor| {
                editor.set_view(SheetRef::Slide(1.min(count - 1)));
                let shapes = editor.sheet().shapes.iter().map(|shape| shape.id).collect::<Vec<_>>();
                for (index, shape) in shapes.iter().enumerate().take(3) {
                    editor.select(Selection::shape(*shape));
                    let preset = &Preset::all()[index * 7 + 1];
                    let trigger = if index == 1 { Trigger::After } else { Trigger::Click };
                    let effect = preset.build(&Target::Shape(*shape), None, trigger);
                    editor.change_timing("Add Animation", |timing| timing.effects.push(effect));
                }
                editor.add_comment("Ann Example", "AE", "Should this be larger? It is hard to read from the back.");
                let id = editor.comments()[0].id.to_string();
                editor.reply_to_comment(&id, "Bo Sample", "BS", "Yes, I will change it.");
            });
            editor.set_view(EditorView::Outline);
            editor.show_pane(Some(EditorPane::Animation));
            save(&window, &folder.join("outline-animation.png"));
            editor.show_pane(Some(EditorPane::Comments));
            editor.execute(EditorCommand::HeaderFooter);
            save(&window, &folder.join("comments-dialog.png"));
            editor.close_dialog();
            editor.set_view(EditorView::Normal);
            Application::current().unwrap().set_requested_theme_variant(Some(ThemeVariant::dark()));
            editor.show_pane(Some(EditorPane::Selection));
            session.edit(Editor::select_all);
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
            let window = show_in_window(list.clone(), 240.0, 800.0);
            save(&window, &folder.join("list.png"));
            window.set_content(None);
            window.close();
            list.set_is_sorter(true);
            let window = show_in_window(list, 1200.0, 800.0);
            save(&window, &folder.join("sorter.png"));
            window.close();
            save_show(&session, &folder);
        },
        CancellationToken::none(),
    );
    done.wait().expect("the pictures are drawn");
}

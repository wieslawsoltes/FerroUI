//! Draws the controls without a window and saves what they look like.
//!
//! `cargo run -p ferroui-controls-spreadsheet --example render_controls -- FOLDER [FILE.xlsx]`

use ferroui_base::input::{Key, PhysicalKey, RawInputModifiers};
use ferroui_base::media::imaging::{BitmapEncoderOptions, PngBitmapEncoderOptions};
use ferroui_base::threading::CancellationToken;
use ferroui_base::threading::Dispatcher;
use ferroui_base::Ref;
use ferroui_controls::{AppBuilder, Application, Control, Window};
use ferroui_controls_spreadsheet::{EditorCommand, SpreadsheetEditor, SpreadsheetFluentTheme, SpreadsheetSession};
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessUnitTestSession, HeadlessWindowExtensions,
};
use ferroui_platform_integration::{HarfBuzzApplicationExtensions, VelloApplicationExtensions};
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

fn show_in_window(control: impl ferroui_base::IntoRef<Control>, width: f64, height: f64) -> Ref<Window> {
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
    let path = arguments.next().map(PathBuf::from);
    let file = path.as_ref().map(|path| std::fs::read(path).expect("the workbook can be read"));
    let application = HeadlessUnitTestSession::start_new(|| {
        AppBuilder::configure::<Application>()
            .use_vello()
            .use_harfbuzz()
            .use_headless(FerroHeadlessPlatformOptions { use_headless_drawing: false, ..Default::default() })
            .after_setup(|_| {
                let application = Application::current().expect("an application");
                application.styles().add(FluentTheme::new().as_style());
                application.styles().add(SpreadsheetFluentTheme::new().as_style());
            })
    });
    let done = application.dispatch(
        move || {
            let session = SpreadsheetSession::new();
            if let Some(file) = file {
                session.open_bytes(file, path.as_deref()).expect("a workbook");
            }
            let editor = SpreadsheetEditor::new();
            editor.set_session(Some(&session));
            let window = show_in_window(editor.clone(), 1400.0, 800.0);
            let grid = editor.grid();
            editor.focus_cells();
            save(&window, &folder.join("editor.png"));
            window.key_press(Key::F2, RawInputModifiers::NONE, PhysicalKey::None, None);
            save(&window, &folder.join("typing-cell.png"));
            grid.cancel_edit();
            for character in "=SUM(A1:B3,AV".chars() {
                window.key_text_input(&character.to_string());
                Dispatcher::ui_thread().run_jobs(None);
            }
            save(&window, &folder.join("typing-formula.png"));
            grid.cancel_edit();
            // Every command that asks something, with the question.
            for command in EditorCommand::ALL.iter().copied().filter(|command| command.label().ends_with('…')) {
                editor.execute(command);
                Dispatcher::ui_thread().run_jobs(None);
                if editor.has_dialog() {
                    save(&window, &folder.join(format!("dialog-{}.png", command.name())));
                    editor.close_dialog();
                }
            }
            editor.set_session(None);
            window.close();
        },
        CancellationToken::none(),
    );
    done.wait().expect("the pictures are drawn");
}

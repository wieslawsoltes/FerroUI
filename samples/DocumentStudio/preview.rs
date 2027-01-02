//! Saves pictures of the window without a screen.
//!
//! `cargo run -p document-studio --no-default-features --features preview --bin document-studio-preview -- FOLDER [DOCUMENT]`

use document_studio::{theme, Studio};
use ferroui_base::media::imaging::{BitmapEncoderOptions, PngBitmapEncoderOptions};
use ferroui_base::styling::ThemeVariant;
use ferroui_base::threading::{
    CancellationToken, Dispatcher, DispatcherFrame, DispatcherPriority, DispatcherTimer,
};
use ferroui_controls::{AppBuilder, Application, Window};
use ferroui_controls_word::{WordCommand, WordFlyout};
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatform, FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions,
    HeadlessUnitTestSession, HeadlessWindowExtensions,
};
use ferroui_platform_integration::{HarfBuzzApplicationExtensions, VelloApplicationExtensions};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

/// Lets the application run for a while.
fn run(milliseconds: u64) {
    FerroHeadlessPlatform::force_render_timer_tick(1);
    let frame = DispatcherFrame::new();
    let end = frame.clone();
    let _timer = DispatcherTimer::run_once(
        move || end.set_continue(false),
        Duration::from_millis(milliseconds),
        DispatcherPriority::NORMAL,
    );
    Dispatcher::ui_thread().push_frame(&frame);
}

fn save(window: &Window, path: &Path) {
    run(150);
    let picture = window
        .capture_rendered_frame()
        .expect("a picture of the window");
    let mut file = std::fs::File::create(path).expect("the picture can be created");
    let options = BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default());
    picture
        .save(&mut file, &options)
        .expect("the picture can be written");
}

fn pictures(folder: &Path, path: Option<&Path>) {
    // Its waves are in the pictures when there is a dictionary.
    #[cfg(target_os = "linux")]
    ferroui_spelling::DictionaryChecker::register();
    let studio = Studio::new();
    let shell = studio.shell();
    if let Some(path) = path {
        assert!(studio.editor().open_path(path), "the document can be read");
    } else {
        let report = document_studio::templates::Template::all();
        let report = report.iter().find(|template| template.name == "Report");
        let document = report.expect("a template for reports").document();
        studio.session().open(document, None);
    }
    let window = shell.window().clone();
    window.show();
    run(500);
    let ribbon = shell.ribbon().ribbon().clone();
    let tabs = [
        "home",
        "insert",
        "draw",
        "design",
        "layout",
        "references",
        "mailings",
        "review",
        "view",
    ];
    for tab in tabs {
        ribbon.select_tab_id(tab);
        save(&window, &folder.join(format!("{tab}.png")));
    }
    studio.session().edit(|editor| {
        let end = editor.document().end_of(ferroui_word_model::StoryId::BODY);
        editor.set_caret(end);
        editor.insert_table(3, 3)
    });
    for tab in ["table-design", "table-layout"] {
        run(60);
        ribbon.select_tab_id(tab);
        save(&window, &folder.join(format!("{tab}.png")));
    }
    studio.editor().run(WordCommand::EditHeader);
    run(60);
    ribbon.select_tab_id("header");
    save(&window, &folder.join("header.png"));
    studio.editor().run(WordCommand::CloseHeader);
    studio.editor().run(WordCommand::InsertEquation);
    run(60);
    ribbon.select_tab_id("equation");
    save(&window, &folder.join("equation.png"));
    let insert = studio.editor().flyout_choices(WordFlyout::Chart);
    assert!(insert.expect("kinds of charts").pick(0), "a chart");
    run(60);
    for tab in ["chart-design", "chart"] {
        ribbon.select_tab_id(tab);
        save(&window, &folder.join(format!("{tab}.png")));
    }
    studio.editor().canvas().focus();
    // Behind the chart, which would be replaced else.
    studio.session().edit(|editor| {
        let end = editor.document().end_of(ferroui_word_model::StoryId::BODY);
        editor.set_caret(end);
    });
    let insert = studio.editor().flyout_choices(WordFlyout::Diagram);
    assert!(insert.expect("kinds of graphics").pick(0), "a graphic");
    run(300);
    for tab in ["diagram-design", "diagram"] {
        ribbon.select_tab_id(tab);
        save(&window, &folder.join(format!("{tab}.png")));
    }
    ribbon.select_tab_id("view");
    for (name, view) in [
        ("web", WordCommand::WebView),
        ("read", WordCommand::ReadView),
        ("draft", WordCommand::DraftView),
        ("outline", WordCommand::OutlineView),
        ("print", WordCommand::PrintView),
    ] {
        studio.editor().run(view);
        run(300);
        if name == "outline" {
            ribbon.select_tab_id("outline");
            run(60);
        }
        save(&window, &folder.join(format!("view-{name}.png")));
    }
    ribbon.set_is_backstage_open(true);
    run(200);
    for page in shell.backstage().pages() {
        shell.backstage().select(&page);
        run(300);
        save(
            &window,
            &folder.join(format!("file-{}.png", page.to_lowercase())),
        );
    }
    ribbon.set_is_backstage_open(false);
    studio.session().saved_to(None);
    window.close();
}

fn main() {
    let mut arguments = std::env::args_os().skip(1);
    let folder = PathBuf::from(arguments.next().expect("a folder for the pictures"));
    std::fs::create_dir_all(&folder).expect("the folder can be created");
    let path = arguments.next().map(PathBuf::from);
    let session = HeadlessUnitTestSession::start_new(|| {
        AppBuilder::configure::<Application>()
            .with(Rc::new(theme::font_options()))
            .use_vello()
            .use_harfbuzz()
            .use_headless(FerroHeadlessPlatformOptions {
                use_headless_drawing: false,
                ..Default::default()
            })
            .after_setup(|_| {
                let application = Application::current().expect("an application");
                application.set_requested_theme_variant(Some(ThemeVariant::light()));
                theme::install(&application);
            })
    });
    let done = session.dispatch(
        move || pictures(&folder, path.as_deref()),
        CancellationToken::none(),
    );
    done.wait().expect("the pictures are made");
}

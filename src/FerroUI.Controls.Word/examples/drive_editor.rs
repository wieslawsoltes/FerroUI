//! Edits a document without a window, by a script, and saves what the editor looks like.
//!
//! `cargo run -p ferroui-controls-word --example drive_editor -- FOLDER [FILE.docx] < SCRIPT`
//!
//! Every line of the script is a step: `click X Y [COUNT]`, `tap X Y [COUNT]` with a finger,
//! `menu X Y`, `drag X Y X Y`, `move X Y`, `draw X Y X Y …` along many points, `keys Ctrl+B`,
//! `type TEXT`, `run COMMAND` (by the name of the command), `zoom FACTOR`, `table ROWS COLUMNS`,
//! `image FILE`, `object FILE`, `insert FILE`, `tool NAME`, `page NUMBER`, `wait MILLISECONDS`,
//! `text`, `marks`, `rulers`, `dark`, `flyout NAME`, `choose NAME INDEX`, `compare FILE`,
//! `data FILE`, `picture NAME`, `save NAME`, `pdf NAME` and `archive NAME`. `Ctrl+`, `Shift+` and
//! `Alt+` can stand in front of `click` and `drag`; `hold` and `holddraw` leave the button down.

use ferroui_base::input::{
    Key, KeyGesture, KeyModifiers, MouseButton, PhysicalKey, RawInputModifiers,
};
use ferroui_base::media::imaging::{BitmapEncoderOptions, PngBitmapEncoderOptions};
use ferroui_base::styling::ThemeVariant;
use ferroui_base::threading::{CancellationToken, Dispatcher, DispatcherPriority};
use ferroui_base::{Point, Ref};
use ferroui_controls::{AppBuilder, Application, Border, Control, Dock, DockPanel, Window};
use ferroui_controls_word::{
    WordCommand, WordEditor, WordFluentTheme, WordFlyout, WordSession, WordTool,
};
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessUnitTestSession,
    HeadlessWindowExtensions,
};
use ferroui_platform_integration::{HarfBuzzApplicationExtensions, VelloApplicationExtensions};
use ferroui_themes_fluent::FluentTheme;
use ferroui_word_model::files::FileFormat;
use ferroui_word_model::{docx, Document};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::rc::Rc;

fn settle() {
    let dispatcher = Dispatcher::ui_thread();
    // Timers are only looked at with a job.
    dispatcher.post(|| {}, DispatcherPriority::INPUT);
    dispatcher.run_jobs(None);
}

fn save(window: &Ref<Window>, path: &Path) {
    settle();
    let frame = window.capture_rendered_frame().expect("a frame");
    let mut file = std::fs::File::create(path).expect("the picture can be created");
    let options = BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default());
    frame
        .save(&mut file, &options)
        .expect("the picture can be saved");
}

/// The modifiers in front of a word, and the word.
fn modifiers(mut word: &str) -> (RawInputModifiers, &str) {
    let mut all = RawInputModifiers::NONE;
    let known = [
        ("Ctrl+", RawInputModifiers::CONTROL),
        ("Shift+", RawInputModifiers::SHIFT),
        ("Alt+", RawInputModifiers::ALT),
    ];
    while let Some((rest, modifier)) = known
        .iter()
        .find_map(|(name, modifier)| Some((word.strip_prefix(name)?, *modifier)))
    {
        (word, all) = (rest, all | modifier);
    }
    (all, word)
}

fn press(window: &Ref<Window>, keys: &str) {
    let gesture = KeyGesture::parse(keys).expect("keys such as Ctrl+Shift+A");
    let mut raw = RawInputModifiers::NONE;
    for (modifier, other) in [
        (KeyModifiers::CONTROL, RawInputModifiers::CONTROL),
        (KeyModifiers::SHIFT, RawInputModifiers::SHIFT),
        (KeyModifiers::ALT, RawInputModifiers::ALT),
    ] {
        if gesture.key_modifiers().contains(modifier) {
            raw |= other;
        }
    }
    let key: Key = gesture.key();
    window.key_press(key, raw, PhysicalKey::None, None);
    window.key_release(key, raw, PhysicalKey::None, None);
}

fn step(line: &str, window: &Ref<Window>, editor: &Ref<WordEditor>, folder: &Path) {
    let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
    let (keys, word) = modifiers(word);
    let numbers: Vec<f64> = rest
        .split_whitespace()
        .filter_map(|number| number.parse().ok())
        .collect();
    let session = editor.session().expect("a session");
    match word {
        "click" => {
            let at = Point::new(numbers[0], numbers[1]);
            window.mouse_move(at, keys);
            for _ in 0..numbers.get(2).map_or(1, |count| *count as usize) {
                window.mouse_down(at, MouseButton::Left, keys);
                window.mouse_up(at, MouseButton::Left, keys);
            }
        }
        "tap" => {
            for _ in 0..numbers.get(2).map_or(1, |count| *count as usize) {
                let at = Point::new(numbers[0], numbers[1]);
                let finger = window.touch_begin(at, keys);
                window.touch_end(&*finger, at, keys);
            }
        }
        "menu" => {
            let at = Point::new(numbers[0], numbers[1]);
            window.mouse_move(at, keys);
            window.mouse_down(at, MouseButton::Right, keys);
            window.mouse_up(at, MouseButton::Right, keys);
        }
        "move" => window.mouse_move(Point::new(numbers[0], numbers[1]), keys),
        "drag" | "hold" => {
            let (from, to) = (
                Point::new(numbers[0], numbers[1]),
                Point::new(numbers[2], numbers[3]),
            );
            window.mouse_move(from, keys);
            window.mouse_down(from, MouseButton::Left, keys);
            for part in 1..=8 {
                let part = f64::from(part) / 8.0;
                let at = Point::new(
                    from.x + (to.x - from.x) * part,
                    from.y + (to.y - from.y) * part,
                );
                window.mouse_move(at, keys | RawInputModifiers::LEFT_MOUSE_BUTTON);
                settle();
            }
            if word == "drag" {
                window.mouse_up(to, MouseButton::Left, keys);
            }
        }
        "draw" | "holddraw" => {
            let points = numbers.as_chunks::<2>().0;
            let points: Vec<Point> = points.iter().map(|[x, y]| Point::new(*x, *y)).collect();
            window.mouse_move(points[0], keys);
            window.mouse_down(points[0], MouseButton::Left, keys);
            for at in &points[1..] {
                window.mouse_move(*at, keys | RawInputModifiers::LEFT_MOUSE_BUTTON);
            }
            if word == "draw" {
                window.mouse_up(points[points.len() - 1], MouseButton::Left, keys);
            }
        }
        "keys" => press(window, rest),
        "type" => rest
            .chars()
            .for_each(|char| window.key_text_input(&char.to_string())),
        "run" => {
            let named =
                |command: &&WordCommand| command.name() == rest || format!("{command:?}") == rest;
            let command = WordCommand::ALL
                .iter()
                .find(named)
                .expect("a command of this name");
            println!("{rest}: {}", editor.run(*command));
        }
        "table" => {
            session.edit(|editor| editor.insert_table(numbers[0] as usize, numbers[1] as usize));
        }
        "image" => {
            let data = std::fs::read(rest).expect("the picture can be read");
            assert!(session.insert_picture(data.into(), "Picture"), "a picture");
        }
        "object" => {
            let data = std::fs::read(rest).expect("the file can be read");
            let file = ferroui_openxml_encryption::embedded::EmbeddedFile::new(rest, data);
            assert!(session.insert_object(&file), "an object");
        }
        "insert" => {
            let data = std::fs::read(rest).expect("the file can be read");
            let file = ferroui_word_model::files::read(&data, Some(Path::new(rest)));
            session.insert_document(file.expect("a document"));
        }
        "tool" => editor.canvas().set_tool(match rest {
            "text" => WordTool::TextBox,
            "table" => WordTool::Table,
            "eraser" => WordTool::Eraser,
            "painter" => WordTool::FormatPainter { keeps: false },
            "pen" => WordTool::Pen(editor.canvas().pen(false)),
            "highlighter" => WordTool::Pen(editor.canvas().pen(true)),
            "ink-eraser" => WordTool::InkEraser(editor.canvas().ink_eraser()),
            shape => WordTool::Shape(shape.to_owned()),
        }),
        "wait" => {
            // Animations take the time of the clock.
            let end = std::time::Instant::now()
                + std::time::Duration::from_millis(
                    numbers.first().map_or(400, |time| *time as u64),
                );
            while std::time::Instant::now() < end {
                std::thread::sleep(std::time::Duration::from_millis(20));
                settle();
                let _ = window.capture_rendered_frame();
            }
        }
        "zoom" => editor.set_zoom_factor(numbers[0]),
        "page" => editor.canvas().show_page(numbers[0] as usize - 1),
        "marks" => {
            editor.run(WordCommand::ShowMarks);
        }
        "rulers" => {
            editor.run(WordCommand::ShowRulers);
        }
        "dark" => {
            let application = Application::current().expect("an application");
            application.set_requested_theme_variant(Some(ThemeVariant::dark()));
        }
        "compare" => {
            let data = std::fs::read(rest).expect("the other version");
            let old = ferroui_word_model::files::read(&data, Some(Path::new(rest)));
            let session = editor.session().expect("a session");
            let result = ferroui_word_model::Document::compare(
                &old.expect("a document"),
                &session.document(),
                &Default::default(),
            );
            editor.show_changes(result);
        }
        "data" => {
            let text = std::fs::read(rest).expect("the data can be read");
            let element = ferroui_openxml::Element::parse_bytes(&text).expect("it is XML");
            session.edit(|editor| editor.add_data(element));
        }
        "recipients" => {
            let data = std::fs::read(rest).expect("the list can be read");
            let list = ferroui_word_model::merge::MergeData::from_bytes(&data);
            session.set_recipients(list, Some(Path::new(rest)));
        }
        "flyout" => {
            let kind = WordFlyout::from_name(rest).expect("a flyout of this name");
            let content = window
                .content()
                .and_then(|content| Control::from_boxed(&content));
            let panel = content.and_then(|content| content.downcast::<DockPanel>().ok());
            let button = panel.expect("the panel of the window").children().get(0);
            editor.flyout(kind).show_at(&button);
            println!("{rest}: {}", editor.is_flyout_enabled(kind));
        }
        "choose" => {
            let (name, index) = rest.split_once(' ').expect("a name and a number");
            let kind = WordFlyout::from_name(name).expect("a flyout of this name");
            let choices = editor.flyout_choices(kind).expect("a gallery");
            let index = index.parse().expect("a number");
            println!(
                "{name} {index} of {}: {}",
                choices.count(),
                choices.pick(index)
            );
        }
        "picture" => save(window, &folder.join(format!("{rest}.png"))),
        "save" => {
            let format = FileFormat::of_path(Path::new(rest)).unwrap_or_default();
            let data = session.file_data(format).expect("a document");
            std::fs::write(folder.join(rest), data).expect("it can be saved");
        }
        "pdf" | "archive" => {
            let options = ferroui_controls_word::WordPrintOptions {
                is_archival: word == "archive",
                ..Default::default()
            };
            let data = session.pdf(&options).expect("it is printed");
            std::fs::write(folder.join(rest), data).expect("it can be saved");
        }
        "text" => session.read(|editor| {
            let document = editor.document();
            let selection = editor.selection();
            let text = document
                .paragraph(&selection.focus)
                .map(|known| known.text.clone());
            println!(
                "{selection:?}\n{:?}",
                text.map(|text| String::from_utf16_lossy(&text))
            );
        }),
        "" => {}
        _ => panic!("no step is called {word}"),
    }
    settle();
}

fn main() {
    let mut arguments = std::env::args_os().skip(1);
    let folder = PathBuf::from(arguments.next().expect("a folder for the pictures"));
    std::fs::create_dir_all(&folder).expect("the folder can be created");
    let file = arguments
        .next()
        .map(|path| std::fs::read(path).expect("the document can be read"));
    let mut script = String::new();
    std::io::stdin()
        .read_to_string(&mut script)
        .expect("a script");
    let session = HeadlessUnitTestSession::start_new(|| {
        AppBuilder::configure::<Application>()
            .use_vello()
            .use_harfbuzz()
            .use_headless(FerroHeadlessPlatformOptions {
                use_headless_drawing: false,
                ..Default::default()
            })
            .after_setup(|_| {
                let application = Application::current().expect("an application");
                application.styles().add(FluentTheme::new().as_style());
                application.styles().add(WordFluentTheme::new().as_style());
            })
    });
    let done = session.dispatch(
        move || {
            let document = file.map_or_else(Document::blank, |data| {
                docx::read_bytes(data).expect("a document of Word")
            });
            let editor = WordEditor::new();
            editor.set_session(Some(&WordSession::new(document)));
            let window = Window::new();
            window.set_width(1000.0);
            window.set_height(800.0);
            // Flyouts open at the strip above the editor, where a ribbon would be.
            let (panel, strip) = (DockPanel::new(), Border::new());
            strip.set_height(1.0);
            DockPanel::set_dock(&strip, Dock::Top);
            panel.children().add(strip);
            panel.children().add(editor.clone());
            window.set_content(Some(Rc::new(panel)));
            window.show();
            settle();
            editor.canvas().focus();
            for line in script.lines() {
                step(line, &window, &editor, &folder);
            }
            window.close();
        },
        CancellationToken::none(),
    );
    done.wait().expect("the script runs to its end");
}

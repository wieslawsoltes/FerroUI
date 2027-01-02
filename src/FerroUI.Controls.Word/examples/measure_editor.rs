//! Measures the editor with a large document: opening, layout, typing, scrolling and saving, and
//! how long every frame of it takes.
//!
//! `cargo run --release -p ferroui-controls-word --example measure_editor -- [PAGES | FILE.docx] [REPORT.md]`
//!
//! The window is drawn by the processor into memory. The time of the editor is that of the thread
//! of the user interface: the input, the change, the layout and what is recorded for the
//! compositor. The time to draw is that of the software renderer, which a GPU does not need. The
//! frames are shown over time and not only as an average, as `CONTRIBUTING.md` asks.

use ferroui_base::input::{Key, PhysicalKey, RawInputModifiers};
use ferroui_base::threading::{CancellationToken, Dispatcher, DispatcherPriority};
use ferroui_base::{Point, Ref, Vector};
use ferroui_controls::{AppBuilder, Application, Window};
use ferroui_controls_word::{WordCommand, WordEditor, WordFluentTheme, WordSession};
use ferroui_headless::{FerroHeadlessPlatform, HeadlessWindowImpl};
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessUnitTestSession,
};
use ferroui_platform_integration::{HarfBuzzApplicationExtensions, VelloApplicationExtensions};
use ferroui_themes_fluent::FluentTheme;
use ferroui_word_model::edit::{Editor, Selection, Toggle};
use ferroui_word_model::{docx, Document, Path, Position, StoryId};
use std::fmt::Write;
use std::rc::Rc;
use std::time::{Duration, Instant};

const WORDS: &str = "The harbour was quiet before the boats came back and the nets were hung up \
                     to dry while the gulls waited on the roof of the old fish market for what \
                     the crews would leave behind on the stones of the quay that morning";

/// A document with headings, text in several looks, lists and tables.
fn report(pages: usize) -> Document {
    let mut editor = Editor::new(Document::blank());
    let words: Vec<&str> = WORDS.split(' ').collect();
    // About nine of these parts are on a page.
    for part in 0..pages * 9 {
        let text = |count: usize, from: usize| {
            let mut text = String::new();
            for word in 0..count {
                let _ = write!(text, "{} ", words[(from + word) % words.len()]);
            }
            text
        };
        match part % 9 {
            0 => {
                editor.set_style("Heading1");
                editor.insert_text(&format!("Chapter {}", part / 9 + 1));
                editor.new_paragraph();
                editor.set_style("Normal");
            }
            4 => {
                editor.insert_table(4, 3);
                for cell in 0..12 {
                    editor.insert_text(&text(4, part + cell));
                    if cell < 11 {
                        editor.next_cell(true);
                    }
                }
                let end = editor.document().end_of(StoryId::BODY);
                editor.set_caret(end);
            }
            _ => {
                editor.insert_text(&text(30, part));
                editor.toggle(Toggle::Bold);
                editor.insert_text(&text(5, part * 7));
                editor.toggle(Toggle::Bold);
                editor.insert_text(&text(40, part * 3));
                editor.new_paragraph();
            }
        }
    }
    editor.into_document()
}

fn settle() {
    let dispatcher = Dispatcher::ui_thread();
    dispatcher.post(|| {}, DispatcherPriority::INPUT);
    dispatcher.run_jobs(None);
}

fn time<T>(run: impl FnOnce() -> T) -> (T, f64) {
    let start = Instant::now();
    let result = run();
    (result, start.elapsed().as_secs_f64() * 1000.0)
}

/// The times of the frames of a scene in milliseconds: of the editor, and until it was drawn.
struct Frames {
    name: &'static str,
    editor: Vec<f64>,
    whole: Vec<f64>,
}

/// What is said of a row of times.
struct Summary {
    median: f64,
    p95: f64,
    p99: f64,
    most: f64,
    /// The highest average of 16 frames one after the other.
    worst: f64,
    /// The last quarter in relation to the first.
    drift: f64,
    /// The averages of 24 parts of the time.
    buckets: Vec<f64>,
}

fn mean(times: &[f64]) -> f64 {
    times.iter().sum::<f64>() / times.len().max(1) as f64
}

impl Summary {
    fn of(times: &[f64]) -> Self {
        let mut sorted = times.to_vec();
        sorted.sort_by(f64::total_cmp);
        let at = |part: f64| sorted[((sorted.len() - 1) as f64 * part).round() as usize];
        let quarter = (times.len() / 4).max(1);
        let size = times.len().div_ceil(24).max(1);
        Self {
            median: at(0.5),
            p95: at(0.95),
            p99: at(0.99),
            most: at(1.0),
            worst: times
                .windows(16.min(times.len()))
                .map(mean)
                .fold(0.0, f64::max),
            drift: mean(&times[times.len() - quarter..]) / mean(&times[..quarter]).max(1e-6),
            buckets: times.chunks(size).map(mean).collect(),
        }
    }

    fn graph(&self) -> String {
        const BARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
        let most = self.buckets.iter().copied().fold(1e-6, f64::max);
        let bar = |value: &f64| BARS[((value / most) * 7.0).round() as usize];
        self.buckets.iter().map(bar).collect()
    }
}

/// The window with the editor that is measured.
struct Stage {
    window: Ref<Window>,
    session: Rc<WordSession>,
    editor: Ref<WordEditor>,
}

impl Stage {
    fn frames(&self, name: &'static str, count: usize, step: impl Fn(&Self, usize)) -> Frames {
        let mut frames = Frames {
            name,
            editor: Vec::with_capacity(count),
            whole: Vec::with_capacity(count),
        };
        self.draw();
        for index in 0..count {
            let start = Instant::now();
            step(self, index);
            settle();
            let editor = start.elapsed().as_secs_f64() * 1000.0;
            self.draw();
            frames.editor.push(editor);
            frames.whole.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        frames
    }

    /// Draws what was recorded, as the compositor does it for a display.
    fn draw(&self) {
        FerroHeadlessPlatform::advance_time(Duration::from_micros(16_667));
        FerroHeadlessPlatform::force_render_timer_tick(1);
    }

    /// Gives the window an input. Unlike the helpers for tests it draws nothing.
    fn input(&self, input: impl FnOnce(&HeadlessWindowImpl)) {
        let platform = self.window.platform_impl().expect("the window is open");
        let window = platform.as_any().downcast_ref::<HeadlessWindowImpl>();
        input(window.expect("a window in memory"));
    }

    fn key(&self, key: Key, modifiers: RawInputModifiers) {
        self.input(|window| {
            window.key_press(key, modifiers, PhysicalKey::None, None);
            window.key_release(key, modifiers, PhysicalKey::None, None);
        });
    }

    fn set_caret(&self, block: usize) {
        self.session.edit(|editor| {
            let at = Position::new(StoryId::BODY, Path::top(block), 0);
            editor.set_caret(at);
        });
        settle();
    }
}

fn measure(document: Document, report: &mut String) {
    let blocks = document.body().blocks.len();
    let (data, writing) = time(|| docx::write_bytes(&document, Default::default()));
    let data = data.expect("the document can be written");
    drop(document);
    let size = data.len() as f64 / 1e3;
    let (document, reading) = time(|| docx::read_bytes(data).expect("it can be read"));
    let (session, _) = time(|| WordSession::new(document.clone()));
    let (_, first) = time(|| session.layout(|layout, _| layout.ensure_page(0)));
    let (pages, rest) = time(|| {
        session.layout(|layout, _| {
            layout.finish();
            layout.page_count()
        })
    });
    let mut steps = vec![
        (format!("Write the file ({size:.0} kB)"), writing),
        ("Read the file".to_owned(), reading),
        ("Lay out the first page".to_owned(), first),
        (format!("Lay out all {pages} pages"), first + rest),
    ];

    // The window gets a session of its own, which has laid out nothing yet.
    let session = WordSession::new(document);
    let editor = WordEditor::new();
    let window = Window::new();
    window.set_width(1280.0);
    window.set_height(900.0);
    window.set_content(Some(Rc::new(editor.clone())));
    let ((), opening) = time(|| {
        editor.set_session(Some(&session));
        window.show();
        // The other pages are made later, while nothing else happens.
        Dispatcher::ui_thread().run_jobs(Some(DispatcherPriority::RENDER));
        FerroHeadlessPlatform::force_render_timer_tick(1);
    });
    steps.push(("Show the document in a window".to_owned(), opening));
    editor.canvas().focus();
    session.layout(|layout, _| layout.finish());
    settle();
    let stage = Stage {
        window,
        session,
        editor,
    };

    let none = RawInputModifiers::NONE;
    let middle = Point::new(600.0, 450.0);
    let mut scenes = vec![
        stage.frames("Scroll with the wheel", 480, |stage, _| {
            let delta = Vector::new(0.0, -1.0);
            stage.input(|window| window.mouse_wheel(middle, delta, none));
        }),
        stage.frames("Scroll by pages", 120, |stage, _| {
            stage.key(Key::PageDown, none);
        }),
    ];
    stage.set_caret(0);
    let letters: Vec<String> = WORDS.chars().map(String::from).collect();
    let typing = |stage: &Stage, index: usize| {
        stage.input(|window| window.text_input(&letters[index % letters.len()]));
    };
    stage.key(Key::End, none);
    scenes.push(stage.frames("Type on the first page", 480, typing));
    stage.set_caret(blocks / 2);
    scenes.push(stage.frames("Type in the middle", 480, typing));
    scenes.push(stage.frames("New lines in the middle", 120, |stage, _| {
        stage.key(Key::Enter, none);
    }));
    scenes.push(stage.frames("Take the lines away", 120, |stage, _| {
        stage.key(Key::Back, none);
    }));
    scenes.push(stage.frames("Select with the keys", 240, |stage, _| {
        stage.key(Key::Down, RawInputModifiers::SHIFT);
    }));

    let all = |stage: &Stage| {
        stage.session.edit(|editor| {
            let end = editor.document().end_of(StoryId::BODY);
            let start = Position::new(StoryId::BODY, Path::top(0), 0);
            editor.select(Selection::new(start, end));
        });
        settle();
    };
    all(&stage);
    for (name, command) in [
        ("Make all text italic", WordCommand::Italic),
        ("Undo it", WordCommand::Undo),
        ("Center all text", WordCommand::AlignCenter),
    ] {
        let ((), taken) = time(|| {
            stage.editor.run(command);
            settle();
            stage.draw();
        });
        steps.push((name.to_owned(), taken));
    }
    let ((), taken) = time(|| stage.session.layout(|layout, _| layout.finish()));
    steps.push(("Lay out all pages again".to_owned(), taken));
    stage.window.close();

    print(&steps, &scenes, pages, report);
}

fn print(steps: &[(String, f64)], scenes: &[Frames], pages: usize, report: &mut String) {
    let _ = writeln!(
        report,
        "A document of {pages} pages.\n\n| Step | ms |\n| --- | ---: |"
    );
    for (name, taken) in steps {
        println!("{name:<36} {taken:>9.1} ms");
        let _ = writeln!(report, "| {name} | {taken:.1} |");
    }
    let head = "| Frames of | Time | p50 | p95 | p99 | max | worst 16 | late/early | over time |";
    let _ = writeln!(
        report,
        "\n{head}\n| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |"
    );
    for scene in scenes {
        for (kind, times) in [("editor", &scene.editor), ("drawn", &scene.whole)] {
            let all = Summary::of(times);
            let (name, graph) = (scene.name, all.graph());
            println!(
                "{name:<26} {kind:<6} p50 {:>6.2}  p95 {:>6.2}  p99 {:>6.2}  max {:>6.2}  worst 16 \
                 {:>6.2}  late/early {:>4.2}  {graph}",
                all.median, all.p95, all.p99, all.most, all.worst, all.drift
            );
            let _ = writeln!(
                report,
                "| {name} ({} frames) | {kind} | {:.2} | {:.2} | {:.2} | {:.2} | {:.2} | {:.2} | \
                 `{graph}` |",
                times.len(),
                all.median,
                all.p95,
                all.p99,
                all.most,
                all.worst,
                all.drift
            );
        }
    }
    for scene in scenes {
        let all = Summary::of(&scene.editor);
        let list = |values: Vec<String>| values.join(", ");
        let marks = list((1..=all.buckets.len()).map(|at| at.to_string()).collect());
        let values = list(
            all.buckets
                .iter()
                .map(|time| format!("{time:.3}"))
                .collect(),
        );
        let _ = writeln!(
            report,
            "\n```mermaid\nxychart-beta\n    title \"{}: milliseconds of the editor for a frame\"\n    \
             x-axis [{marks}]\n    y-axis \"ms\" 0 --> {:.2}\n    line [{values}]\n```",
            scene.name,
            all.buckets.iter().copied().fold(0.1, f64::max) * 1.2
        );
    }
}

fn main() {
    let mut arguments = std::env::args().skip(1);
    let what = arguments.next().unwrap_or_else(|| "300".to_owned());
    let path = arguments.next();
    // A frame is drawn when one is asked for, and not in the middle of a measurement.
    FerroHeadlessPlatform::use_manual_time();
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
            let document = match what.parse() {
                Ok(pages) => report(pages),
                Err(_) => {
                    let data = std::fs::read(&what).expect("the document can be read");
                    docx::read_bytes(data).expect("a document of Word")
                }
            };
            let mut text = String::new();
            measure(document, &mut text);
            if let Some(path) = path {
                std::fs::write(path, text).expect("the report can be written");
            }
        },
        CancellationToken::none(),
    );
    done.wait().expect("everything is measured");
}

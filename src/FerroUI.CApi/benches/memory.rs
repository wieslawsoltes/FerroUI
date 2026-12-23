//! What an element costs: its bytes and its allocations (docs/element-memory.md).
//!
//! On the headless platform with the Fluent theme, in a shown window whose compositor and its server run; nothing is
//! drawn, so no renderer takes part. A case makes `COUNT` elements of a class after a few of them came and went, which
//! filled what is kept once for all. After each step it is said what one element holds and how many blocks were asked for:
//!
//! - **made**: the elements with their text or content, held by the program;
//! - **in a panel**: children of a panel that is in no window;
//! - **attached**: the panel is in the window: the parents, the styles that match;
//! - **laid out**: the templates, the texts and the first layout;
//! - **drawn**: the first frame, recorded and with its copy on the server;
//! - **at rest**: some frames later, when nothing waits any more;
//! - **gone**: what is left after the elements were dropped.
//!
//! With `MEMORY_OUT=<file>` each step also writes who asked for the blocks that are held, by the calls that led there;
//! `scripts/perf/element-memory.py` names them and makes the table of owners.
//!
//! The times are of a page of 10,000 elements (`scene::page`): made, added, attached, laid out, drawn and dropped, the
//! least of `ROUNDS` rounds, with the instructions of the process on macOS.
//!
//! `cargo bench -p ferroui-capi --no-default-features --features theme-units --bench memory`; `MEMORY_CASES` names the cases
//! (parts of names with `;` between them), `MEMORY_ONLY` is `bytes`, `times` or nothing for both.

#[path = "memory/heap.rs"]
mod heap;
#[path = "memory/scene.rs"]
mod scene;

use ferroui_base::Ref;
use ferroui_controls::primitives::UniformGrid;
use ferroui_controls::Control;
use heap::Counts;
use scene::{Rows, Scene};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::time::Instant;

/// The elements of a case.
const COUNT: usize = 400;
/// The elements of the timed page.
const PAGE: usize = 10_000;
const ROUNDS: usize = 7;

struct Report {
    out: Option<BufWriter<File>>,
    case: String,
    before: Counts,
}

impl Report {
    fn new() -> Self {
        let out = std::env::var_os("MEMORY_OUT").map(|path| BufWriter::new(File::create(path).expect("the file of MEMORY_OUT")));
        let mut report = Self { out, case: String::new(), before: Counts::default() };
        if let Some(out) = &mut report.out {
            let program = std::env::current_exe().expect("the program");
            writeln!(out, "image {} {:#x}", program.display(), heap::image_address()).expect("written");
        }
        report
    }

    fn begin(&mut self, case: &str) {
        self.case = case.to_string();
        if self.out.is_some() {
            heap::begin();
        }
        self.before = heap::counts();
    }

    /// What the elements hold after a step, for each of them.
    fn step(&mut self, step: &str) {
        let now = heap::counts().since(self.before);
        let per = |value: i64| value as f64 / COUNT as f64;
        println!(
            "held\t{}\t{step}\t{:.0}\t{:.0}\t{:.1}\t{:.1}",
            self.case, per(now.bytes), per(now.kept), per(now.blocks), per(now.made as i64)
        );
        if let Some(out) = &mut self.out {
            heap::end();
            writeln!(out, "step {COUNT}\t{}\t{step}", self.case).expect("written");
            heap::write_sites(out);
            // What the report itself allocated is not of the elements.
            let written = heap::counts().since(self.before);
            self.before.made += written.made - now.made;
            heap::resume();
        }
    }

    fn end(&mut self) {
        heap::end();
    }
}

fn panel_of(elements: &[Ref<Control>]) -> Ref<UniformGrid> {
    let panel = UniformGrid::new();
    for element in elements {
        panel.children().add(element);
    }
    panel
}

/// Elements an application makes itself.
fn elements(scene: &Scene, report: &mut Report, kind: &str) {
    // What is kept once for a class, a rule or a text layout is there before the count begins.
    for _ in 0..2 {
        let first: Vec<Ref<Control>> = (0..20).map(|index| scene::element(kind, COUNT + index)).collect();
        scene.host.set_child(panel_of(&first).upcast::<Control>());
        scene.lay_out();
        scene.settle();
        scene.host.set_child(None);
        scene.settle();
    }
    let panel = UniformGrid::new();
    let mut made: Vec<Ref<Control>> = Vec::with_capacity(COUNT);
    report.begin(kind);
    for index in 0..COUNT {
        made.push(scene::element(kind, index));
    }
    report.step("made");
    for element in &made {
        panel.children().add(element);
    }
    report.step("in a panel");
    scene.host.set_child(&panel);
    report.step("attached");
    scene.lay_out();
    report.step("laid out");
    scene.draw();
    report.step("drawn");
    scene.settle();
    report.step("at rest");
    scene.host.set_child(None);
    made.clear();
    drop(panel);
    scene.settle();
    report.step("gone");
    report.end();
}

/// Rows a list or a table makes for its items.
fn rows(scene: &Scene, report: &mut Report, kind: &str) {
    let rows = Rows::new(kind);
    scene.host.set_child(&rows.control());
    scene.lay_out();
    rows.show(Some(scene::items(kind, 20)));
    scene.settle();
    rows.show(None);
    scene.settle();
    report.begin(kind);
    let items = scene::items(kind, COUNT);
    report.step("made");
    rows.show(Some(items));
    scene.lay_out();
    report.step("laid out");
    scene.draw();
    report.step("drawn");
    scene.settle();
    report.step("at rest");
    assert_eq!(rows.shown(), COUNT, "every row of {kind} is shown");
    rows.show(None);
    scene.settle();
    report.step("gone");
    report.end();
    scene.host.set_child(None);
    scene.settle();
}

/// The same element through the C ABI, whose handle another language holds.
fn handles(report: &mut Report, class: &str) {
    // SAFETY: a pointer and the length of a Rust string.
    let id = unsafe { ferroui_capi::ferro_type_id(class.as_ptr().cast(), class.len() as i64) };
    assert!(id > 0, "{class}");
    let first: Vec<ferroui_capi::FerroHandle> = (0..20).map(|_| ferroui_capi::ferro_create(id)).collect();
    first.into_iter().for_each(|handle| assert_eq!(ferroui_capi::ferro_release(handle), ferroui_capi::FERRO_OK));
    let mut made: Vec<ferroui_capi::FerroHandle> = Vec::with_capacity(COUNT);
    report.begin(&format!("{class}, by handle"));
    made.extend((0..COUNT).map(|_| ferroui_capi::ferro_create(id)));
    report.step("made");
    made.drain(..).for_each(|handle| assert_eq!(ferroui_capi::ferro_release(handle), ferroui_capi::FERRO_OK));
    report.step("gone");
    report.end();
}

#[cfg(target_os = "macos")]
fn instructions() -> u64 {
    extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut u64) -> i32;
        fn getpid() -> i32;
    }
    let mut buffer = [0_u64; 64];
    // SAFETY: the buffer is longer than the structure of version 4, whose thirtieth 64-bit field after the identifier is
    // the count.
    unsafe { proc_pid_rusage(getpid(), 4, buffer.as_mut_ptr()) };
    buffer[31]
}

#[cfg(not(target_os = "macos"))]
fn instructions() -> u64 {
    0
}

/// The life of a page of 10,000 elements.
fn times(scene: &Scene) {
    const STEPS: [&str; 6] = ["make", "add", "attach", "lay out", "draw", "drop"];
    let mut least = [(f64::MAX, f64::MAX, f64::MAX); STEPS.len()];
    let mut totals = (f64::MAX, f64::MAX);
    for _ in 0..ROUNDS {
        let mut spent = Vec::with_capacity(STEPS.len());
        let mut timed = |step: &mut dyn FnMut()| {
            let (made, work, start) = (heap::counts().made, instructions(), Instant::now());
            step();
            let time = start.elapsed().as_nanos() as f64;
            spent.push((time, (instructions() - work) as f64, (heap::counts().made - made) as f64));
        };
        let (mut made, mut panel) = (Vec::new(), None);
        timed(&mut || made = scene::page(PAGE));
        timed(&mut || panel = Some(panel_of(&made)));
        timed(&mut || scene.host.set_child(panel.as_ref().expect("the panel")));
        timed(&mut || scene.lay_out());
        timed(&mut || scene.draw());
        timed(&mut || {
            scene.host.set_child(None);
            panel = None;
            made.clear();
            scene.draw();
        });
        scene.settle();
        for (known, found) in least.iter_mut().zip(&spent) {
            *known = (known.0.min(found.0), known.1.min(found.1), known.2.min(found.2));
        }
        totals.0 = totals.0.min(spent.iter().map(|step| step.0).sum());
        totals.1 = totals.1.min(spent.iter().map(|step| step.1).sum());
    }
    let per = PAGE as f64;
    for (step, (time, work, blocks)) in STEPS.iter().zip(least) {
        println!("time\t{step}\t{:.0}\t{:.0}\t{:.1}", time / per, work / per, blocks / per);
    }
    println!("time\tall\t{:.0}\t{:.0}\t", totals.0 / per, totals.1 / per);
}

/// The sizes of the layers of an element and of the classes, which the table of owners divides an object by.
fn sizes() {
    macro_rules! sizes {
        ($($name:literal: $class:ty),* $(,)?) => {$(println!("size\t{}\t{}", $name, std::mem::size_of::<$class>());)*};
    }
    sizes!(
        "FerroObject": ferroui_base::FerroObject, "Animatable": ferroui_base::animation::Animatable,
        "StyledElement": ferroui_base::StyledElement, "Visual": ferroui_base::Visual,
        "Layoutable": ferroui_base::layout::Layoutable, "Interactive": ferroui_base::interactivity::Interactive,
        "InputElement": ferroui_base::input::InputElement, "Control": Control,
        "TemplatedControl": ferroui_controls::primitives::TemplatedControl, "TextBlock": ferroui_controls::TextBlock,
        "Border": ferroui_controls::Border, "StackPanel": ferroui_controls::StackPanel, "Button": ferroui_controls::Button,
        "TextBox": ferroui_controls::TextBox, "ListBoxItem": ferroui_controls::ListBoxItem,
        "TableViewRow": ferroui_controls::TableViewRow, "TableViewCell": ferroui_controls::TableViewCell,
        "ContentPresenter": ferroui_controls::presenters::ContentPresenter,
        "CompositionVisual": ferroui_base::rendering::composition::CompositionVisual,
    );
}

fn main() {
    let only = std::env::var("MEMORY_ONLY").unwrap_or_default();
    let cases = std::env::var("MEMORY_CASES").unwrap_or_default();
    let asked = |name: &str| cases.split(';').any(|part| name.contains(part));
    let scene = Scene::new();
    if only != "times" {
        let mut report = Report::new();
        sizes();
        for class in ["TextBlock", "Button"] {
            if asked("by handle") {
                handles(&mut report, class);
            }
        }
        for kind in scene::KINDS.into_iter().filter(|kind| asked(kind)) {
            elements(&scene, &mut report, kind);
        }
        for kind in ["ListBox row", "TableView row"].into_iter().filter(|kind| asked(kind)) {
            rows(&scene, &mut report, kind);
        }
        if let Some(mut out) = report.out.take() {
            out.flush().expect("written");
        }
    }
    if only != "bytes" {
        times(&scene);
    }
    scene.window.close();
}

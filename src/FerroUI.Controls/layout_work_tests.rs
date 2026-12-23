//! How much work the layout does for one change, counted (`perf-counters`): the numbers do not
//! depend on the machine.

use crate::test_support::TestRoot;
use crate::text_box_tests::{create_themed_template, raise_text_event, test_scope};
use crate::virtualizing_stack_panel_tests::list_of_texts;
use crate::{Border, StackPanel, TextBlock, TextBox};
use ferroui_base::diagnostics::perf_counters::{self, PerfCounter, PerfCountersSnapshot};
use ferroui_base::media::{Brushes, TextWrapping};
use ferroui_base::{Ref, Size, Vector};

/// The work of `change` and of the layout pass after it.
fn work(root: &Ref<TestRoot>, change: impl FnOnce()) -> PerfCountersSnapshot {
    let before = perf_counters::snapshot();
    change();
    root.layout_manager().execute_layout_pass();
    perf_counters::snapshot().since(&before)
}

fn print(name: &str, root: &Ref<TestRoot>, mut change: impl FnMut(i32)) {
    for i in 0..3 {
        change(i);
        root.layout_manager().execute_layout_pass();
    }
    let counted = work(root, || change(3));
    let (started, before) = (std::time::Instant::now(), instructions());
    for i in 0..20 {
        change(4 + i);
        root.layout_manager().execute_layout_pass();
    }
    let instructions = (instructions() - before) / 20;
    let time = started.elapsed().as_secs_f64() * 1e6 / 20.0;
    println!("WORK {name}: {instructions} instructions, {time:.1} us; {}", counts(&counted));
}

/// The instructions the calling thread retired up to now, where the system counts them for a thread
/// (macOS on Apple silicon), else zero.
#[cfg(target_os = "macos")]
fn instructions() -> u64 {
    /// Asks for the pair of the instructions and the cycles.
    const INSTRUCTIONS_AND_CYCLES: i32 = 1;
    unsafe extern "C" {
        fn thread_selfcounts(kind: i32, buffer: *mut u64, bytes: usize) -> i32;
    }
    let mut counts = [0_u64; 2];
    // SAFETY: the call writes the two 64-bit counts it is asked for, and the buffer has room for both.
    let status = unsafe { thread_selfcounts(INSTRUCTIONS_AND_CYCLES, counts.as_mut_ptr(), std::mem::size_of_val(&counts)) };
    if status == 0 { counts[0] } else { 0 }
}

#[cfg(not(target_os = "macos"))]
fn instructions() -> u64 {
    0
}

fn counts(counted: &PerfCountersSnapshot) -> String {
    [
        ("measures", PerfCounter::MeasuresExecuted),
        ("arranges", PerfCounter::ArrangesExecuted),
        ("rounds", PerfCounter::LayoutPassRounds),
        ("layouts", PerfCounter::TextLayoutsCreated),
        ("lines", PerfCounter::TextLinesFormatted),
        ("shaped", PerfCounter::TextRunsShaped),
        ("run cache hits", PerfCounter::TextRunCacheHits),
        ("edits kept", PerfCounter::TextShapingEditsKept),
        ("changes", PerfCounter::PropertyChangesRaised),
        ("created", PerfCounter::ContainersCreated),
        ("reused", PerfCounter::ContainersReused),
    ]
    .iter()
    .map(|(name, counter)| (name, counted.get(*counter)))
    .filter(|(_, count)| *count != 0)
    .map(|(name, count)| format!("{name} {count}"))
    .collect::<Vec<_>>()
    .join(", ")
}

/// `length` characters of words, as one paragraph or as paragraphs of `paragraph` characters.
fn words(length: usize, paragraph: Option<usize>) -> String {
    const WORDS: [&str; 8] = ["layout", "of", "a", "text", "that", "changes", "with", "every key"];
    let mut text = String::with_capacity(length + 16);
    let mut line = 0;
    let mut i = 0;
    while text.len() < length {
        let word = WORDS[(i * 5 + i / 7) % WORDS.len()];
        i += 1;
        text.push_str(word);
        line += word.len() + 1;
        if paragraph.is_some_and(|paragraph| line >= paragraph) {
            text.push('\n');
            line = 0;
        } else {
            text.push(' ');
        }
    }
    text
}

fn text_box(text: &str, wrapping: TextWrapping) -> (Ref<TestRoot>, Ref<TextBox>) {
    let target = TextBox::new();
    target.set_template(create_themed_template());
    target.set_accepts_return(true);
    target.set_text_wrapping(wrapping);
    target.set_text(Some(text));
    target.set_selection_foreground_brush(Some(Brushes::white()));
    let root = TestRoot::with_child(target.clone());
    root.execute_initial_layout_pass();
    let presenter = target.presenter().expect("the template has a presenter");
    presenter.set_text_wrapping(wrapping);
    presenter.set_selection_foreground_brush(Some(Brushes::white()));
    root.layout_manager().execute_layout_pass();
    (root, target)
}

#[test]
#[ignore = "prints what a change costs"]
fn report() {
    let _scope = test_scope();
    for (name, paragraph) in [("one paragraph", None), ("paragraphs of 100", Some(100)), ("paragraphs of 1,000", Some(1000))] {
        for wrapping in [TextWrapping::NoWrap, TextWrapping::Wrap] {
            let text = words(100_000, paragraph);
            let (root, target) = text_box(&text, wrapping);
            target.set_caret_index(50_000);
            root.layout_manager().execute_layout_pass();
            print(&format!("text box, {name}, {wrapping:?}, a character"), &root, |_| raise_text_event(&target, "x"));
            print(&format!("text box, {name}, {wrapping:?}, the caret"), &root, |i| target.set_caret_index(50_100 + i));
            print(&format!("text box, {name}, {wrapping:?}, the selection"), &root, |i| {
                target.set_selection_end(50_200 + i)
            });
        }
    }

    let texts: Vec<Ref<TextBlock>> = (0..10_000)
        .map(|i| {
            let text = TextBlock::new();
            text.set_text(Some(&format!("text {i:05}")));
            text
        })
        .collect();
    let root = TestRoot::with_child(rows(&texts));
    root.execute_initial_layout_pass();
    print("one text of 10,000, the same size", &root, |i| texts[5000].set_text(Some(&format!("text {i:05}"))));
    print("one text of 10,000, another size", &root, |i| texts[5000].set_text(Some(&"x".repeat(5 + i as usize))));
    print("each text of 10,000, the same size", &root, |i| {
        for (n, text) in texts.iter().enumerate() {
            text.set_text(Some(&format!("text {:05}", (n as i32 * 7 + i) % 99_999)));
        }
    });
    print("a window of 10,000 texts by a pixel", &root, |i| {
        root.set_client_size(Size::new(1000.0 + i as f64, 1000.0));
        root.invalidate_measure();
    });
    let started = std::time::Instant::now();
    let before = perf_counters::snapshot();
    let blocks: Vec<Ref<TextBlock>> = (0..20_000).map(|i| {
        let text = TextBlock::new();
        text.set_text(Some(if i % 2 == 0 { "even" } else { "odd" }));
        text
    }).collect();
    let made = started.elapsed();
    let root = TestRoot::with_child(rows(&blocks));
    let attached = started.elapsed();
    root.execute_initial_layout_pass();
    println!(
        "WORK a tree of 60,000: made {made:?}, attached {:?}, laid out {:?}; {}",
        attached - made,
        started.elapsed() - attached,
        counts(&perf_counters::snapshot().since(&before))
    );

    for count in [1_000, 100_000] {
        let (root, scroll, items) = list_of_texts(count);
        let to = |y: f64| scroll.set_offset(Vector::new(0.0, y));
        print(&format!("a list of {count}, scrolled by a line"), &root, |i| to(200.0 + 20.0 * f64::from(i)));
        print(&format!("a list of {count}, scrolled by a page"), &root, |i| to(400.0 + 400.0 * f64::from(i)));
        print(&format!("a list of {count}, an item in front, seen from the front"), &root, |i| {
            to(0.0);
            items.insert(0, format!("New {i}"));
        });
        to(4_000.0);
        print(&format!("a list of {count}, an item in front, seen from further down"), &root, |i| {
            items.insert(0, format!("New {i}"));
        });
    }

    for inlines in [100, 1000] {
        let paragraph = TextBlock::new();
        paragraph.set_text_wrapping(TextWrapping::Wrap);
        let runs: Vec<_> = (0..inlines)
            .map(|i| {
                let run = crate::documents::Run::with_text(Some(&format!("the inline {i} of the text ")));
                paragraph.inlines().expect("a text block has inlines").add(run.clone());
                run
            })
            .collect();
        let root = TestRoot::with_child(paragraph);
        root.execute_initial_layout_pass();
        print(&format!("a paragraph of {inlines} inlines, one changes"), &root, |i| {
            runs[inlines / 2].set_text(Some(&format!("the changed {i} of the text ")))
        });
        print(&format!("a paragraph of {inlines} inlines, one changes its color"), &root, |i| {
            let brush = if i % 2 == 0 { Brushes::red() } else { Brushes::blue() };
            runs[inlines / 2].set_foreground(Some(brush))
        });
    }
}

/// A column of rows of a border around ten texts.
fn rows(texts: &[Ref<TextBlock>]) -> Ref<StackPanel> {
    let column = StackPanel::new();
    for row in texts.chunks(10) {
        let panel = StackPanel::new();
        panel.set_orientation(ferroui_base::layout::Orientation::Horizontal);
        for text in row {
            let border = Border::new();
            border.set_child(text.clone());
            panel.children().add(border);
        }
        column.children().add(panel);
    }
    column
}

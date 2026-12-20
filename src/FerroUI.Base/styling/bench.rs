//! The benchmarks of the style engine: one mechanism each, small trees, all of them in under a
//! minute. `scripts/perf/style-engine.sh [filter]` builds and runs them; a case whose name
//! contains the filter runs.
//!
//! The least and the middle time of an operation, the instructions, and the bytes and blocks
//! allocated. Cases whose name ends with a number are there at two sizes or more: what grows
//! faster than the size shows.

use super::test_support::*;
use crate::styling::{ControlTheme, Selectors, Setter, Style};
use crate::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::hint::black_box;
use std::rc::Rc;
use std::time::Instant;

thread_local! {
    static BLOCKS: Cell<(u64, u64)> = const { Cell::new((0, 0)) };
}

struct Counting;

// SAFETY: every call goes to the system allocator as it came; the count beside it allocates nothing.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = BLOCKS.try_with(|b| b.set((b.get().0 + 1, b.get().1 + layout.size() as u64)));
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let _ = BLOCKS.try_with(|b| b.set((b.get().0 + 1, b.get().1 + size.saturating_sub(layout.size()) as u64)));
        unsafe { System.realloc(ptr, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[cfg(target_os = "macos")]
fn instructions() -> u64 {
    extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut u64) -> i32;
        fn getpid() -> i32;
    }
    let mut buffer = [0_u64; 64];
    // SAFETY: the buffer is longer than the structure of version 4, whose thirtieth 64-bit field after the
    // identifier is the count.
    unsafe { proc_pid_rusage(getpid(), 4, buffer.as_mut_ptr()) };
    buffer[31]
}

#[cfg(not(target_os = "macos"))]
fn instructions() -> u64 {
    0
}

/// What a case does: `prepare` is not measured, `run` is, and does `operations` of them.
struct Case {
    operations: usize,
    prepare: Box<dyn FnMut()>,
    run: Box<dyn FnMut()>,
}

impl Case {
    fn new(operations: usize, prepare: impl FnMut() + 'static, run: impl FnMut() + 'static) -> Self {
        Self { operations, prepare: Box::new(prepare), run: Box::new(run) }
    }
}

#[derive(Clone, Copy, Default)]
struct Figures {
    least: f64,
    middle: f64,
    instructions: f64,
    bytes: f64,
    blocks: f64,
}

fn measure(case: &mut Case) -> Figures {
    const ROUNDS: usize = 15;
    let mut times = Vec::new();
    let mut figures = Figures { instructions: f64::MAX, ..Figures::default() };
    let per = case.operations as f64;
    // The first rounds fill what is kept from one to the next.
    for _ in 0..3 {
        (case.prepare)();
        (case.run)();
    }
    let began = Instant::now();
    while times.len() < ROUNDS && (times.len() < 3 || began.elapsed().as_millis() < 400) {
        (case.prepare)();
        let blocks = BLOCKS.with(Cell::get);
        let work = instructions();
        let start = Instant::now();
        (case.run)();
        let time = start.elapsed().as_nanos() as f64;
        let work = instructions() - work;
        let after = BLOCKS.with(Cell::get);
        times.push(time / per);
        figures.instructions = figures.instructions.min(work as f64 / per);
        figures.blocks = (after.0 - blocks.0) as f64 / per;
        figures.bytes = (after.1 - blocks.1) as f64 / per;
    }
    times.sort_by(f64::total_cmp);
    figures.least = times[0];
    figures.middle = times[times.len() / 2];
    figures
}

const ELEMENTS: usize = 1_000;

/// A root with a panel of `count` elements; the styles of the root are the application's.
struct Tree {
    root: Ref<TestRoot>,
    panel: Ref<TestPanel>,
    items: Rc<Vec<Ref<Class1>>>,
}

impl Tree {
    fn new(count: usize, styles: impl FnOnce(&TestRoot)) -> Self {
        Self::with(count, styles, |_, _| {})
    }

    fn with(count: usize, styles: impl FnOnce(&TestRoot), item: impl Fn(usize, &Ref<Class1>)) -> Self {
        let root = TestRoot::new();
        styles(&root);
        let panel = TestPanel::new();
        let items: Vec<_> = (0..count)
            .map(|index| {
                let element = Class1::new();
                item(index, &element);
                panel.logical_children().add(element.clone().upcast());
                element
            })
            .collect();
        set_child(&root, &panel);
        Self { root, panel, items: Rc::new(items) }
    }

    /// The styles of each element are taken off.
    fn off(&self) -> impl FnMut() + 'static {
        let items = self.items.clone();
        let keep = (self.root.clone(), self.panel.clone());
        move || {
            let _ = &keep;
            items.iter().for_each(|item| item.invalidate_styles(false));
        }
    }

    /// The styles of each element are applied.
    fn on(&self) -> impl FnMut() + 'static {
        let items = self.items.clone();
        move || items.iter().for_each(|item| { black_box(item.apply_styling()); })
    }

    fn attach(&self) -> Case {
        Case::new(self.items.len(), self.off(), self.on())
    }

    fn detach(&self) -> Case {
        Case::new(self.items.len(), self.on(), self.off())
    }

    fn class(&self, name: &'static str, value: bool) -> impl FnMut() + 'static {
        let items = self.items.clone();
        let keep = (self.root.clone(), self.panel.clone());
        move || {
            let _ = &keep;
            items.iter().for_each(|item| item.set_pseudo_class(name, value));
        }
    }

    fn turn(&self, name: &'static str) -> Case {
        Case::new(self.items.len(), self.class(name, false), self.class(name, true))
    }

    fn turn_back(&self, name: &'static str) -> Case {
        Case::new(self.items.len(), self.class(name, true), self.class(name, false))
    }
}

fn rule(selector: Selector, setters: &[Rc<Setter>]) -> Ref<Style> {
    let style = Style::with_setters(selector, setters.iter().cloned());
    style.enable_selector_index();
    style
}

use crate::styling::Selector;

fn class1() -> Selector {
    Selectors::of_type::<Class1>()
}

fn two() -> Vec<Rc<Setter>> {
    vec![Setter::new(Class1::foo_property(), "styled".to_string()), Setter::new(Class1::double_property(), 2.0)]
}

/// Three values nobody in the base classes reacts to much.
fn three() -> Vec<Rc<Setter>> {
    vec![
        Setter::new(Class1::foo_property(), "hover".to_string()),
        Setter::new(Class1::double_property(), 3.0),
        Setter::new(Class1::child_property(), None),
    ]
}

fn type_rule(root: &TestRoot) {
    root.styles().add(rule(class1(), &two()));
}

/// `count` rules for the type of the elements, each for a class no element has.
fn same_type_rules(count: usize) -> impl FnOnce(&TestRoot) {
    move |root| {
        type_rule(root);
        for index in 0..count {
            root.styles().add(rule(class1().class(&format!("c{index}")), &two()));
        }
    }
}

/// `count` rules for another type.
fn other_type_rules(count: usize) -> impl FnOnce(&TestRoot) {
    move |root| {
        type_rule(root);
        for index in 0..count {
            root.styles().add(rule(Selectors::of_type::<Class3>().class(&format!("c{index}")), &two()));
        }
    }
}

fn hover(root: &TestRoot) {
    type_rule(root);
    root.styles().add(rule(class1().class(":pointerover"), &three()));
    root.styles().add(rule(class1().class(":pressed"), &three()));
    root.styles().add(rule(class1().class(":pointerover").class(":pressed"), &two()));
}

/// A theme as those of controls are: values of the control, and nested styles for its states.
fn theme(states: usize) -> Ref<ControlTheme> {
    let theme = ControlTheme::for_type::<Class1>();
    two().into_iter().for_each(|setter| theme.add_setter(setter));
    for index in 0..states {
        let name = [":pointerover", ":pressed", ":disabled", ":focus", ":selected", ":checked"][index % 6];
        let style = rule(Selectors::nesting(None).class(name), &three());
        theme.add_style(style);
    }
    theme
}

fn themed(states: usize) -> Tree {
    let theme = theme(states);
    let tree = Tree::with(ELEMENTS, |_| {}, move |_, item| item.set_theme(theme.clone()));
    tree.on()();
    tree
}

fn theme_case(states: usize, attach: bool) -> Case {
    let tree = themed(states);
    let off = {
        let items = tree.items.clone();
        let keep = (tree.root.clone(), tree.panel.clone());
        move || {
            let _ = &keep;
            items.iter().for_each(|item| item.on_control_theme_changed());
        }
    };
    if attach { Case::new(ELEMENTS, off, tree.on()) } else { Case::new(ELEMENTS, tree.on(), off) }
}

/// Elements that are the parts of controls: a nested style of the theme of the control names them
/// behind `/template/`.
fn template(states: usize) -> (Rc<Vec<Ref<Class1>>>, Rc<Vec<Ref<Class3>>>, Ref<TestRoot>) {
    let theme = theme(0);
    for index in 0..states {
        let name = [":pointerover", ":pressed", ":disabled", ":focus", ":selected", ":checked"][index % 6];
        let selector = Selectors::nesting(None).class(name).template().of_type::<Class3>();
        theme.add_style(rule(selector, &[Setter::new(crate::Visual::opacity_property(), 0.5)]));
    }
    let root = TestRoot::new();
    let panel = TestPanel::new();
    let mut controls = Vec::new();
    let mut parts = Vec::new();
    for _ in 0..ELEMENTS {
        let control = Class1::new();
        control.set_theme(theme.clone());
        let part = Class3::new();
        part.set_templated_parent(control.clone().upcast::<FerroObject>());
        set_child(&control, &part);
        panel.logical_children().add(control.clone().upcast());
        controls.push(control);
        parts.push(part);
    }
    set_child(&root, &panel);
    (Rc::new(controls), Rc::new(parts), root)
}

fn template_attach(states: usize) -> Case {
    let (_controls, parts, root) = template(states);
    let on = parts.clone();
    Case::new(
        ELEMENTS,
        move || {
            let _ = (&root, &_controls);
            parts.iter().for_each(|part| part.on_templated_parent_control_theme_changed());
        },
        move || on.iter().for_each(|part| { part.apply_styling(); }),
    )
}

fn template_hover(states: usize) -> Case {
    let (controls, parts, root) = template(states);
    let on = controls.clone();
    Case::new(
        ELEMENTS,
        move || {
            let _ = (&root, &parts);
            controls.iter().for_each(|control| control.set_pseudo_class(":pointerover", false));
        },
        move || on.iter().for_each(|control| control.set_pseudo_class(":pointerover", true)),
    )
}

/// A style that comes to and goes from the styles of the root: all elements are styled again.
fn style_added(at: fn(usize) -> usize, rules: usize) -> Case {
    let tree = Tree::new(ELEMENTS, same_type_rules(rules));
    let style = rule(class1(), &three());
    let (root, items, style_off) = (tree.root.clone(), tree.items.clone(), style.clone());
    let keep = tree.root.clone();
    let on = tree.items.clone();
    Case::new(
        ELEMENTS,
        move || {
            keep.styles().remove(&style_off);
            items.iter().for_each(|item| { item.apply_styling(); });
        },
        move || {
            root.styles().insert(at(rules), &style);
            on.iter().for_each(|item| { item.apply_styling(); });
        },
    )
}

type Make = Box<dyn Fn() -> Case>;

fn cases() -> Vec<(String, Make)> {
    let mut cases: Vec<(String, Make)> = Vec::new();
    let mut add = |name: &str, make: Box<dyn Fn() -> Case>| cases.push((name.to_string(), make));

    add("attach.type_two_values", Box::new(|| Tree::new(ELEMENTS, type_rule).attach()));
    add("detach.type_two_values", Box::new(|| Tree::new(ELEMENTS, type_rule).detach()));
    add("attach.no_rule", Box::new(|| Tree::new(ELEMENTS, |root| root.styles().add(rule(Selectors::of_type::<Class3>(), &two()))).attach()));
    add("attach.local_over_style", Box::new(|| Tree::with(ELEMENTS, type_rule, |_, item| item.set_foo("own")).attach()));
    add("attach.name", Box::new(|| {
        Tree::with(
            ELEMENTS,
            |root| root.styles().add(rule(class1().name("only"), &two())),
            |index, item| item.set_name(Some(if index % 2 == 0 { "only".into() } else { "other".into() })),
        )
        .attach()
    }));
    for size in [10, 100, 1_000, 10_000] {
        add(&format!("attach.rules_same_type.{size}"), Box::new(move || Tree::new(ELEMENTS.min(1_000_000 / size), same_type_rules(size)).attach()));
        add(&format!("attach.rules_other_type.{size}"), Box::new(move || Tree::new(ELEMENTS, other_type_rules(size)).attach()));
    }
    add("attach.child_selector", Box::new(|| {
        Tree::new(ELEMENTS, |root| root.styles().add(rule(Selectors::of_type::<TestPanel>().child().of_type::<Class1>(), &two()))).attach()
    }));
    add("attach.descendant_selector", Box::new(|| {
        Tree::new(ELEMENTS, |root| root.styles().add(rule(Selectors::of_type::<TestRoot>().descendant().of_type::<Class1>(), &two()))).attach()
    }));
    add("attach.descendant_no_match", Box::new(|| {
        Tree::new(ELEMENTS, |root| root.styles().add(rule(Selectors::of_type::<Class3>().descendant().of_type::<Class1>(), &two()))).attach()
    }));
    add("attach.property_equals", Box::new(|| {
        Tree::new(ELEMENTS, |root| root.styles().add(rule(class1().property_equals(crate::Visual::is_visible_property(), true), &two()))).attach()
    }));
    add("attach.nth_child", Box::new(|| {
        Tree::new(100, |root| root.styles().add(rule(class1().nth_child(2, 0), &two()))).attach()
    }));
    add("attach.not_and_or", Box::new(|| {
        Tree::new(ELEMENTS, |root| {
            root.styles().add(rule(class1().not_with(|s| Selectors::class(s, "x")), &two()));
            root.styles().add(rule(Selectors::or([class1().class("a"), class1().class("b")]), &three()));
        })
        .attach()
    }));

    for states in [6, 24] {
        add(&format!("attach.theme_states.{states}"), Box::new(move || theme_case(states, true)));
        add(&format!("detach.theme_states.{states}"), Box::new(move || theme_case(states, false)));
        add(&format!("attach.template_states.{states}"), Box::new(move || template_attach(states)));
        add(&format!("class.template_hover.{states}"), Box::new(move || template_hover(states)));
    }

    add("class.hover_on_three_values", Box::new(|| Tree::new(ELEMENTS, hover).turn(":pointerover")));
    add("class.hover_off_three_values", Box::new(|| Tree::new(ELEMENTS, hover).turn_back(":pointerover")));
    add("class.nobody_asks", Box::new(|| Tree::new(ELEMENTS, hover).turn(":focus")));
    for size in [100, 10_000] {
        add(&format!("class.hover_among_rules.{size}"), Box::new(move || {
            Tree::new(ELEMENTS.min(1_000_000 / size), |root| {
                same_type_rules(size)(root);
                hover(root);
            })
            .turn(":pointerover")
        }));
    }

    for size in [10, 1_000] {
        add(&format!("style.added_last.{size}"), Box::new(move || style_added(|_| 0, size)));
        add(&format!("style.added_first.{size}"), Box::new(move || style_added(|rules| rules, size)));
    }

    for size in [1_000, 10_000] {
        add(&format!("tree.attached.{size}"), Box::new(move || {
            let theme = theme(6);
            let root = TestRoot::new();
            hover(&root);
            let panel = TestPanel::new();
            for _ in 0..size {
                let item = Class1::new();
                item.set_theme(theme.clone());
                panel.logical_children().add(item.upcast());
            }
            let (off, again) = (root.clone(), panel.clone());
            Case::new(
                size,
                move || { off.logical_children().remove(&again.clone().upcast()); },
                move || root.logical_children().add(panel.clone().upcast()),
            )
        }));
    }

    // Rows that have styles of their own, beside a theme and the styles of the application. What is kept for one row must
    // not take away what the others use.
    for is_new in [false, true] {
        let name = if is_new { "recycle.new_rows_with_own_styles" } else { "recycle.rows_with_own_styles" };
        add(name, Box::new(move || {
            let theme = theme(6);
            let root = TestRoot::new();
            same_type_rules(100)(&root);
            hover(&root);
            let panel = TestPanel::new();
            set_child(&root, &panel);
            let row = move || {
                let row = Class1::new();
                row.set_theme(theme.clone());
                row.styles().add(rule(class1().class("own"), &two()));
                row
            };
            let rows = Rc::new(std::cell::RefCell::new((0..ELEMENTS).map(|_| row()).collect::<Vec<_>>()));
            let (on, above) = (rows.clone(), panel.clone());
            Case::new(
                ELEMENTS,
                move || {
                    let _ = &root;
                    panel.logical_children().clear();
                    if is_new {
                        *rows.borrow_mut() = (0..ELEMENTS).map(|_| row()).collect();
                    }
                },
                move || on.borrow().iter().for_each(|row| above.logical_children().add(row.clone().upcast())),
            )
        }));
    }

    add("startup.theme_of_1000_rules", Box::new(|| {
        let made = Rc::new(std::cell::RefCell::new(None));
        let put = made.clone();
        Case::new(
            1_000,
            move || {
                let root = TestRoot::new();
                same_type_rules(1_000)(&root);
                let item = Class1::new();
                *put.borrow_mut() = Some((root, item));
            },
            move || {
                let (root, item) = made.borrow_mut().take().expect("prepared");
                set_child(&root, &item);
                black_box(item.double());
            },
        )
    }));
    cases
}

/// Bytes an element keeps for its styles: a themed element beside one without.
fn memory(engine: &str) {
    let held = |with: bool| {
        let theme = theme(6);
        let tree = Tree::with(ELEMENTS, |root| if with { hover(root) }, |_, item| if with { item.set_theme(theme.clone()) });
        let before = live();
        tree.off()();
        tree.items.iter().for_each(|item| item.on_control_theme_changed());
        let without = live();
        (before - without) as f64 / ELEMENTS as f64
    };
    println!("{engine:>4}  memory.themed_element                 {:8.0} bytes for an element", held(true) - held(false));
}

/// The bytes in use.
fn live() -> i64 {
    #[cfg(target_os = "macos")]
    {
        #[repr(C)]
        #[derive(Default)]
        struct Statistics { blocks: u32, in_use: usize, most: usize, allocated: usize }
        extern "C" { fn malloc_zone_statistics(zone: *mut u8, statistics: *mut Statistics); }
        let mut statistics = Statistics::default();
        // SAFETY: a null zone asks for all; the call fills the structure.
        unsafe { malloc_zone_statistics(std::ptr::null_mut(), &mut statistics) };
        statistics.in_use as i64
    }
    #[cfg(not(target_os = "macos"))]
    0
}

#[test]
#[ignore = "a benchmark: scripts/perf/style-engine.sh"]
fn style_engine_benchmarks() {
    let filter = std::env::var("FERROUI_STYLE_BENCH").unwrap_or_default();
    let only = std::env::var("FERROUI_STYLE_ENGINE").unwrap_or_default();
    let engines: Vec<(&str, bool)> = [("old", false), ("new", true)].into_iter().filter(|(name, _)| only.is_empty() || only == *name).collect();
    println!("{:40} {:>4} {:>10} {:>10} {:>9} {:>8} {:>7} {:>7}", "case", "", "least ns", "middle ns", "instr.", "bytes", "blocks", "factor");
    for (name, make) in cases() {
        if !filter.split(',').any(|part| name.contains(part)) {
            continue;
        }
        let mut first = None;
        for (engine, _new) in &engines {
            super::testing::use_new_engine(*_new);
            let mut case = make();
            let f = measure(&mut case);
            let factor = first.map_or(String::new(), |old: f64| format!("{:.1}x", old / f.least));
            first.get_or_insert(f.least);
            println!(
                "{name:40} {engine:>4} {:10.1} {:10.1} {:9.0} {:8.0} {:7.1} {factor:>7}",
                f.least, f.middle, f.instructions, f.bytes, f.blocks
            );
        }
    }
    for (engine, new) in &engines {
        super::testing::use_new_engine(*new);
        memory(engine);
    }
}

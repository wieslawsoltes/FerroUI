//! What the life of an element takes, step by step: its time, its instructions and the blocks of memory it asks for.
//!
//! On the headless platform with the Fluent theme, in a shown window, as in the memory benchmark. Of each class a thousand
//! elements (fewer of the large ones) go through all steps together, and the least of many rounds counts:
//!
//! - **make**: the constructor of the class;
//! - **values**: the first five local values: two lengths, two limits and a margin;
//! - **add**: into a panel that is in no window;
//! - **attach**: the panel comes into the window: the parents, the styles that match, the values that are inherited;
//! - **lay out**: the template with its elements, and the first layout;
//! - **detach**: the panel is taken out of the window;
//! - **drop**: the last reference goes;
//! - **by handle**: made and released through the C ABI, whose handle another language holds.
//!
//! The memory comes from `ferroui_system::memory::ThreadMemory`, as an application takes it that makes many elements: what
//! is measured is FerroUI, not the allocator of the system.
//!
//! `cargo bench -p ferroui-capi --no-default-features --features theme-units,language-binding --bench making`, where the binding
//! is one that hears nothing, or without `language-binding` for an application in Rust; `MAKING_CLASSES` names the
//! classes (parts of names with `;` between them), `MAKING_ROUNDS` how many rounds there are, and with `MAKING_STEPS=attach`
//! nothing is laid out: for a look at the steps before with a sampling tool.

#[path = "memory/scene.rs"]
#[allow(dead_code)]
mod scene;

use ferroui_base::memory::ThreadMemory;
use ferroui_base::{Ref, Thickness};
use ferroui_controls::primitives::UniformGrid;
use ferroui_controls::{Border, Button, CheckBox, ContentControl, Control, ListBoxItem, StackPanel, TextBlock, TextBox};
use scene::Scene;
use std::alloc::{GlobalAlloc, Layout};
use std::cell::Cell;
use std::time::Instant;

/// The memory of a thread that gives what it frees to what it makes next, with a count of the blocks asked for.
struct Counting(ThreadMemory);

ferroui_base::ferro_thread_local! {
    static MADE: Cell<u64> = const { Cell::new(0) };
}

fn count() {
    let _ = MADE.try_with(|made| made.set(made.get() + 1));
}

// SAFETY: every call goes on to the allocator inside.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        // SAFETY: the caller upholds the contract.
        unsafe { self.0.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count();
        // SAFETY: the caller upholds the contract.
        unsafe { self.0.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: the caller upholds the contract.
        unsafe { self.0.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count();
        // SAFETY: the caller upholds the contract.
        unsafe { self.0.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting(ThreadMemory::new());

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

/// A class: its name, how many of its elements go through the steps together, and its constructor.
type Class = (&'static str, usize, fn() -> Ref<Control>);

const CLASSES: [Class; 8] = [
    ("Border", 1000, || Border::new().upcast()),
    ("StackPanel", 1000, || StackPanel::new().upcast()),
    ("TextBlock", 1000, || TextBlock::new().upcast()),
    ("ContentControl", 1000, || ContentControl::new().upcast()),
    ("Button", 400, || Button::new().upcast()),
    ("CheckBox", 200, || CheckBox::new().upcast()),
    ("ListBoxItem", 400, || ListBoxItem::new().upcast()),
    ("TextBox", 100, || TextBox::new().upcast()),
];

const STEPS: [&str; 8] = ["make", "values", "add", "attach", "lay out", "detach", "drop", "by handle"];

/// The least time, instructions and blocks of each step.
struct Least([(f64, f64, f64); STEPS.len()]);

impl Least {
    fn time(&mut self, step: usize, run: impl FnOnce()) {
        let (made, work, start) = (MADE.with(Cell::get), instructions(), Instant::now());
        run();
        let time = start.elapsed().as_nanos() as f64;
        let found = (time, (instructions() - work) as f64, (MADE.with(Cell::get) - made) as f64);
        let known = &mut self.0[step];
        *known = (known.0.min(found.0), known.1.min(found.1), known.2.min(found.2));
    }
}

// Each step is a function of its own, so that a sampling tool shows it as one.

#[inline(never)]
fn make(count: usize, new: fn() -> Ref<Control>, made: &mut Vec<Ref<Control>>) {
    made.extend((0..count).map(|_| new()));
}

#[inline(never)]
fn give_values(made: &[Ref<Control>]) {
    for element in made {
        element.set_width(40.0);
        element.set_height(20.0);
        element.set_min_width(1.0);
        element.set_min_height(2.0);
        element.set_margin(Thickness::uniform(1.0));
    }
}

#[inline(never)]
fn add(panel: &UniformGrid, made: &[Ref<Control>]) {
    let children = panel.children();
    made.iter().for_each(|element| children.add(element));
}

#[inline(never)]
fn attach(scene: &Scene, panel: &Ref<UniformGrid>) {
    scene.host.set_child(panel);
}

#[inline(never)]
fn lay_out(scene: &Scene) {
    scene.lay_out();
}

#[inline(never)]
fn detach(scene: &Scene) {
    scene.host.set_child(None);
}

#[inline(never)]
fn let_go(made: &mut Vec<Ref<Control>>) {
    made.clear();
}

#[inline(never)]
fn by_handle(count: usize, id: i64, handles: &mut Vec<ferroui_capi::FerroHandle>) {
    handles.extend((0..count).map(|_| ferroui_capi::ferro_create(id)));
    handles.drain(..).for_each(|handle| assert_eq!(ferroui_capi::ferro_release(handle), ferroui_capi::FERRO_OK));
}

fn run(scene: &Scene, (name, count, new): Class, rounds: usize, lays_out: bool) {
    // SAFETY: a pointer and the length of a Rust string.
    let id = unsafe { ferroui_capi::ferro_type_id(name.as_ptr().cast(), name.len() as i64) };
    assert!(id > 0, "{name}");
    let mut least = Least([(f64::MAX, f64::MAX, f64::MAX); STEPS.len()]);
    let (mut made, mut handles) = (Vec::with_capacity(count), Vec::with_capacity(count));
    // The first round fills what is kept once for all.
    for round in 0..=rounds {
        if round == 1 {
            least = Least([(f64::MAX, f64::MAX, f64::MAX); STEPS.len()]);
        }
        let panel = UniformGrid::new();
        least.time(0, || make(count, new, &mut made));
        least.time(1, || give_values(&made));
        least.time(2, || add(&panel, &made));
        least.time(3, || attach(scene, &panel));
        if lays_out {
            least.time(4, || lay_out(scene));
        }
        least.time(5, || detach(scene));
        panel.children().clear();
        // What was posted holds elements still.
        scene.draw();
        least.time(6, || let_go(&mut made));
        least.time(7, || by_handle(count, id, &mut handles));
    }
    for (step, (time, work, blocks)) in STEPS.iter().zip(least.0).filter(|(_, found)| found.0 != f64::MAX) {
        let count = count as f64;
        println!("{name}\t{step}\t{:.1}\t{:.0}\t{:.2}", time / count, work / count, blocks / count);
    }
}

/// A binding that has no class of its own and hears nothing, as that of .NET is for elements nobody listens to.
#[cfg(feature = "language-binding")]
static HEARS_NOTHING: ferroui_base::language_binding::Hooks = {
    use ferroui_base::language_binding::{Hears, Marks};
    ferroui_base::language_binding::Hooks {
        watch: |_, _| {},
        look: || {},
        is_own: |_| false,
        hears: |_, _| false,
        hearer: |_| Some((1, Marks { low: 0, high: 0 })),
        hears_on: |_, _| Hears::No,
        hears_inherited: |_, _| false,
        asks_inherited: |_, _| false,
        assets: |_, _| None,
        keys: |_, _| {},
    }
};

fn main() {
    let classes = std::env::var("MAKING_CLASSES").unwrap_or_default();
    let rounds = std::env::var("MAKING_ROUNDS").ok().and_then(|rounds| rounds.parse().ok()).unwrap_or(40);
    let lays_out = !matches!(std::env::var("MAKING_STEPS").as_deref(), Ok("attach"));
    #[cfg(feature = "language-binding")]
    ferroui_base::language_binding::set_hooks(&HEARS_NOTHING);
    let scene = Scene::new();
    println!("class\tstep\tns\tinstructions\tblocks");
    for class in CLASSES.into_iter().filter(|class| classes.split(';').any(|part| class.0.contains(part))) {
        run(&scene, class, rounds, lays_out);
    }
    scene.window.close();
}

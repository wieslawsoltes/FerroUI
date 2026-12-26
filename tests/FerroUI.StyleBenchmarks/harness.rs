//! What the benchmarks of the style engine share: a case, its measurement, and the lines that
//! `scripts/perf/style-engine.py` reads. The tests of the engine in the base library include this file too.

use super::memory::ThreadMemory;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Instant;

thread_local! {
    /// The blocks and bytes allocated so far, and the bytes held.
    static BLOCKS: Cell<(u64, u64, i64)> = const { Cell::new((0, 0, 0)) };
}

struct Counting;

fn count(blocks: u64, bytes: usize, held: i64) {
    let _ = BLOCKS.try_with(|all| {
        let (known, allocated, in_use) = all.get();
        all.set((known + blocks, allocated + bytes as u64, in_use + held));
    });
}

static MEMORY: ThreadMemory = ThreadMemory::new();

/// Whether `FERROUI_BENCH_MEMORY=thread` asks for the allocator of `ferroui_system::memory`: asked with the first block, as
/// both have to free what they gave.
fn is_of_thread() -> bool {
    static ASKED: AtomicU8 = AtomicU8::new(0);
    match ASKED.load(Ordering::Relaxed) {
        0 => {
            #[cfg(unix)]
            let is_asked = {
                extern "C" {
                    fn getenv(name: *const std::ffi::c_char) -> *const std::ffi::c_char;
                }
                // SAFETY: both are strings that end with a zero; the environment is not changed meanwhile.
                let value = unsafe { getenv(c"FERROUI_BENCH_MEMORY".as_ptr()) };
                !value.is_null() && unsafe { std::ffi::CStr::from_ptr(value) } == c"thread"
            };
            #[cfg(not(unix))]
            let is_asked = false;
            ASKED.store(1 + u8::from(is_asked), Ordering::Relaxed);
            is_asked
        }
        asked => asked == 2,
    }
}

// SAFETY: every call goes to one of two allocators as it came, to the same one from the first to the last; the count beside
// it allocates nothing.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(1, layout.size(), layout.size() as i64);
        if is_of_thread() { unsafe { MEMORY.alloc(layout) } } else { unsafe { System.alloc(layout) } }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        count(0, 0, -(layout.size() as i64));
        if is_of_thread() { unsafe { MEMORY.dealloc(ptr, layout) } } else { unsafe { System.dealloc(ptr, layout) } }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count(1, size.saturating_sub(layout.size()), size as i64 - layout.size() as i64);
        if is_of_thread() { unsafe { MEMORY.realloc(ptr, layout, size) } } else { unsafe { System.realloc(ptr, layout, size) } }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The blocks and the bytes that the thread asks for while `run` runs, also those that it gives back: for the tests
/// of the base library.
#[cfg(test)]
#[allow(dead_code)]
pub(crate) fn asked_by(run: impl FnOnce()) -> (u64, u64) {
    let before = BLOCKS.with(Cell::get);
    run();
    let after = BLOCKS.with(Cell::get);
    (after.0 - before.0, after.1 - before.1)
}

/// The bytes the thread holds.
pub(crate) fn live() -> i64 {
    BLOCKS.with(Cell::get).2
}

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
pub(crate) struct Case {
    operations: usize,
    prepare: Box<dyn FnMut()>,
    run: Box<dyn FnMut()>,
}

impl Case {
    pub(crate) fn new(operations: usize, prepare: impl FnMut() + 'static, run: impl FnMut() + 'static) -> Self {
        Self { operations, prepare: Box::new(prepare), run: Box::new(run) }
    }
}

struct Figures {
    least: f64,
    middle: f64,
    instructions: f64,
    bytes: f64,
    blocks: f64,
}

/// The measured operations of a case, by a name of its own: a profiler collects them alone
/// (`valgrind --tool=callgrind --toggle-collect='*run_measured*'`).
#[inline(never)]
fn run_measured(case: &mut Case) {
    (case.run)();
}

fn measure(case: &mut Case, rounds: usize, budget: u128) -> Figures {
    let mut times = Vec::new();
    let per = case.operations as f64;
    let mut figures = Figures { least: 0.0, middle: 0.0, instructions: f64::MAX, bytes: f64::MAX, blocks: f64::MAX };
    // The first rounds fill what is kept from one to the next.
    let began = Instant::now();
    for _ in 0..2 {
        (case.prepare)();
        (case.run)();
    }
    while times.len() < rounds && (times.len() < 3 || began.elapsed().as_millis() < budget) {
        (case.prepare)();
        let blocks = BLOCKS.with(Cell::get);
        let work = instructions();
        let start = Instant::now();
        run_measured(case);
        let time = start.elapsed().as_nanos() as f64;
        let work = instructions() - work;
        let after = BLOCKS.with(Cell::get);
        times.push(time / per);
        figures.instructions = figures.instructions.min(work as f64 / per);
        figures.blocks = figures.blocks.min((after.0 - blocks.0) as f64 / per);
        figures.bytes = figures.bytes.min((after.1 - blocks.1) as f64 / per);
    }
    times.sort_by(f64::total_cmp);
    figures.least = times[0];
    figures.middle = times[times.len() / 2];
    figures
}

/// A run of one of the two engines, or of both in the order they are named: `FERROUI_STYLE_ENGINE` (old, new, or "new old"), the cases whose names contain one of
/// the parts in `FERROUI_STYLE_BENCH`, `FERROUI_STYLE_BENCH_MS` milliseconds for a case and at most
/// `FERROUI_STYLE_BENCH_ROUNDS` rounds (15).
pub(crate) struct Run {
    parts: Vec<String>,
    engines: Vec<(&'static str, bool)>,
    milliseconds: u128,
    rounds: usize,
    choose: fn(bool),
}

impl Run {
    pub(crate) fn of_environment(choose: fn(bool)) -> Self {
        let of = |name: &str| std::env::var(name).unwrap_or_default();
        let named = of("FERROUI_STYLE_ENGINE");
        let named = if named.is_empty() { "old new" } else { &named };
        Self {
            parts: of("FERROUI_STYLE_BENCH").split(';').map(str::to_string).collect(),
            engines: named.split(' ').filter_map(|name| [("old", false), ("new", true)].into_iter().find(|(known, _)| *known == name)).collect(),
            milliseconds: of("FERROUI_STYLE_BENCH_MS").parse().unwrap_or(120),
            rounds: of("FERROUI_STYLE_BENCH_ROUNDS").parse().unwrap_or(15),
            choose,
        }
    }

    fn asks_for(&self, name: &str) -> bool {
        self.parts.iter().any(|part| name.contains(part.as_str()))
    }

    /// Measures a case with each engine. A line is the name, the engine, the least and the middle time, the instructions,
    /// the bytes and the blocks of an operation, with tabs between them.
    pub(crate) fn case(&self, name: &str, make: impl Fn() -> Case) {
        for (engine, is_new) in self.engines.iter().filter(|_| self.asks_for(name)) {
            (self.choose)(*is_new);
            // A case that fails says so, and the others run.
            let found = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| measure(&mut make(), self.rounds, self.milliseconds)));
            let Ok(f) = found else {
                println!("failed\t{name}\t{engine}");
                continue;
            };
            println!(
                "case\t{name}\t{engine}\t{:.1}\t{:.1}\t{:.0}\t{:.0}\t{:.2}",
                f.least, f.middle, f.instructions, f.bytes, f.blocks
            );
        }
    }

    /// The bytes that something holds, with each engine.
    pub(crate) fn held(&self, name: &str, bytes: impl Fn() -> f64) {
        for (engine, is_new) in self.engines.iter().filter(|_| self.asks_for(name)) {
            (self.choose)(*is_new);
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(&bytes)) {
                Ok(bytes) => println!("held\t{name}\t{engine}\t{bytes:.0}"),
                Err(_) => println!("failed\t{name}\t{engine}"),
            }
        }
    }
}

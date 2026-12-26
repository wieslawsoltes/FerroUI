//! The instructions of every thread of this process, where the system counts them for a thread
//! (macOS on Apple silicon): what the UI thread, the render thread, the threads that draw the
//! bands of a frame and all the others did in the frames that are measured. Two of the threads
//! count themselves while they work (`thread_selfcounts`); the others are read from outside, with
//! the calls `proc_pidinfo` has for the threads of a process.

/// How the names of the threads begin that each draw a band of a frame (the pipelined layer of
/// Skia, `src/Skia/FerroUI.Skia.Graphite/graphite/pipelined_layer.rs`).
const BAND_THREAD: &str = "ferroui-skia-band";

/// A thread as it was read: its number, its name (empty when it has none) and the instructions it
/// retired since it began.
struct ThreadCount {
    id: u64,
    name: String,
    instructions: u64,
}

/// What the calling thread did up to now ([`own`]), or between two such readings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Own {
    /// The instructions it retired.
    pub instructions: u64,
    /// The cycles they took: more when the same instructions wait longer for the memory, and the
    /// same at any pace of the processor, which a time is not.
    pub cycles: u64,
}

impl Own {
    /// What was added since `before`.
    pub fn since(self, before: Own) -> Own {
        Own {
            instructions: self.instructions.saturating_sub(before.instructions),
            cycles: self.cycles.saturating_sub(before.cycles),
        }
    }

    pub fn add(&mut self, more: Own) {
        self.instructions += more.instructions;
        self.cycles += more.cycles;
    }
}

/// The counts before the measured frames ([`begin`]).
pub struct Before {
    render_thread: u64,
    ui_thread: u64,
    threads: Vec<ThreadCount>,
    ui: u64,
    process: u64,
}

/// The instructions the measured frames took, by thread ([`Before::end`]). The parts and the
/// waiting of the harness add up to those of the process.
pub struct Parts {
    process: u64,
    /// The whole of the UI thread and of the render thread, with what the harness does on them
    /// between the jobs and the ticks.
    ui: u64,
    render: u64,
    /// The threads of the bands, and how many of them did anything.
    bands: u64,
    band_threads: usize,
    /// The other threads, by name, those with the most work first.
    others: Vec<(String, u64)>,
}

/// Reads the counts, on the UI thread, before the frames that are measured. Nothing where the
/// system does not count.
pub fn begin(render_thread: u64) -> Option<Before> {
    let threads = system::threads()?;
    // The own count and that of the process last: the reading of the threads is in neither.
    let ui = system::own().instructions;
    let process = process_instructions()?;
    Some(Before { render_thread, ui_thread: current(), threads, ui, process })
}

/// The number of the calling thread, as the system gives it; zero where it is not known.
pub fn current() -> u64 {
    system::current_thread()
}

/// What the calling thread did up to now, where the system counts it for a thread (macOS on Apple
/// silicon), else zero. The UI thread of a still screen takes a few microseconds a
/// frame beside the milliseconds of the render thread: only a count of its own shows what was added.
pub fn own() -> Own {
    system::own()
}

/// The instructions of every thread of the process up to now, the ended ones included, where the
/// system counts them.
pub fn process_instructions() -> Option<u64> {
    system::process_instructions()
}

impl Before {
    /// Reads the counts again after the measured frames, on the UI thread.
    pub fn end(self) -> Option<Parts> {
        let process = process_instructions()?.saturating_sub(self.process);
        let ui = system::own().instructions.saturating_sub(self.ui);
        let mut parts = Parts { process, ui, render: 0, bands: 0, band_threads: 0, others: Vec::new() };
        for thread in system::threads()? {
            // A thread that is new began with nothing.
            let from = self.threads.iter().find(|before| before.id == thread.id).map_or(0, |before| before.instructions);
            let count = thread.instructions.saturating_sub(from);
            if thread.id == self.ui_thread || count == 0 {
                continue;
            }
            if thread.id == self.render_thread {
                parts.render = count;
            } else if thread.name.starts_with(BAND_THREAD) {
                parts.bands += count;
                parts.band_threads += 1;
            } else {
                parts.others.push((thread.name, count));
            }
        }
        parts.others.sort_by(|a, b| b.1.cmp(&a.1));
        // The system adds what a thread did to the count of the process when the thread stops or its turn
        // is over, so the process can have less than its threads together: it has at least as much.
        let threads = parts.ui + parts.render + parts.bands + parts.others.iter().map(|(_, count)| count).sum::<u64>();
        parts.process = parts.process.max(threads);
        Some(parts)
    }
}

impl Parts {
    /// What every thread but the UI thread, the render thread and those of the bands did, the
    /// threads included that ended before the second reading: what is left of the process.
    fn rest(&self) -> u64 {
        self.process.saturating_sub(self.ui + self.render + self.bands)
    }

    /// The fields of the line of the gate for `frames` frames, of which the UI thread took `jobs`
    /// instructions in its jobs and the render thread `ticks` in its ticks:
    ///
    /// - `instructions_per_frame`: the process, every thread;
    /// - `bands_instructions_per_frame`, `band_threads`: the threads of the bands;
    /// - `rest_instructions_per_frame`: every thread but the UI thread, the render thread and those
    ///   of the bands;
    /// - `harness_instructions_per_frame`: what the UI thread and the render thread did outside of
    ///   their jobs and ticks. That is the harness waiting, longer when a frame takes longer, and no
    ///   work of a frame: the total of a frame is `instructions_per_frame` without it.
    pub fn fields(&self, frames: u32, jobs: u64, ticks: u64) -> String {
        let per_frame = |count: u64| count / u64::from(frames.max(1));
        let harness = self.ui.saturating_sub(jobs) + self.render.saturating_sub(ticks);
        format!(
            ",\"instructions_per_frame\":{},\"bands_instructions_per_frame\":{},\"band_threads\":{},\
             \"rest_instructions_per_frame\":{},\"harness_instructions_per_frame\":{}",
            per_frame(self.process),
            per_frame(self.bands),
            self.band_threads,
            per_frame(self.rest()),
            per_frame(harness)
        )
    }

    /// The threads by name, for a reader: the instructions of a frame on each.
    pub fn summary(&self, frames: u32) -> String {
        let per_frame = |count: u64| count as f64 / f64::from(frames.max(1)) / 1.0e6;
        let mut text = format!(
            "the UI thread {:.3} M, the render thread {:.3} M, {} threads of bands {:.3} M, the rest {:.3} M",
            per_frame(self.ui),
            per_frame(self.render),
            self.band_threads,
            per_frame(self.bands),
            per_frame(self.rest())
        );
        for (name, count) in &self.others {
            let name = if name.is_empty() { "without a name" } else { name };
            text += &format!("; {name} {:.3} M", per_frame(*count));
        }
        text
    }
}

#[cfg(target_os = "macos")]
mod system {
    use super::{Own, ThreadCount};
    use std::ffi::{c_int, c_void};

    /// `PROC_PIDLISTTHREADIDS`: the numbers of the threads of a process.
    const THREAD_IDS: c_int = 28;
    /// `PROC_PIDTHREADID64INFO`: what the system knows about the thread with a number. The name is
    /// the last field of the structure, 64 bytes with a zero after its end.
    const THREAD_INFO: c_int = 15;
    const THREAD_INFO_BYTES: usize = 112;
    const NAME_BYTES: usize = 64;
    /// `PROC_PIDTHREADCOUNTS`: a header of eight bytes and, for each kind of core, the instructions,
    /// the cycles, the time in the program, the time in the system and the energy of a thread.
    const THREAD_COUNTS: c_int = 34;
    const COUNTS_OF_A_CORE: usize = 5;
    /// The most kinds of cores that are read.
    const KINDS_OF_CORES: usize = 4;
    /// The most threads that are read; a process of the gate has a few dozen.
    const THREADS: usize = 512;

    unsafe extern "C" {
        fn getpid() -> c_int;
        fn proc_pidinfo(pid: c_int, flavor: c_int, argument: u64, buffer: *mut c_void, bytes: c_int) -> c_int;
        fn proc_pid_rusage(pid: c_int, flavor: c_int, buffer: *mut u64) -> c_int;
        fn pthread_threadid_np(thread: *mut c_void, id: *mut u64) -> c_int;
        fn thread_selfcounts(kind: c_int, buffer: *mut u64, bytes: usize) -> c_int;
    }

    /// Calls `proc_pidinfo` for this process and returns the bytes it wrote.
    fn information<T>(flavor: c_int, argument: u64, buffer: &mut [T]) -> usize {
        let bytes = size_of_val(buffer) as c_int;
        // SAFETY: the buffer is as long as the call is told, and holds whole numbers, for which every
        // pattern of bits is a value.
        let written = unsafe { proc_pidinfo(getpid(), flavor, argument, buffer.as_mut_ptr().cast(), bytes) };
        usize::try_from(written).unwrap_or(0)
    }

    pub fn threads() -> Option<Vec<ThreadCount>> {
        let mut ids = vec![0_u64; THREADS];
        let count = information(THREAD_IDS, 0, &mut ids) / size_of::<u64>();
        assert!(count < THREADS, "the process has more threads than the gate reads");
        let mut threads = Vec::with_capacity(count);
        for &id in &ids[..count] {
            let mut counts = [0_u64; 1 + KINDS_OF_CORES * COUNTS_OF_A_CORE];
            let written = information(THREAD_COUNTS, id, &mut counts) / size_of::<u64>();
            // A thread that ended after the list was made, or a system that does not count.
            if written <= COUNTS_OF_A_CORE {
                continue;
            }
            let instructions = counts[1..written].chunks_exact(COUNTS_OF_A_CORE).map(|core| core[0]).sum();
            let mut info = [0_u8; THREAD_INFO_BYTES];
            let written = information(THREAD_INFO, id, &mut info);
            let name = if written == THREAD_INFO_BYTES { &info[THREAD_INFO_BYTES - NAME_BYTES..] } else { &[] };
            let name = name.split(|byte| *byte == 0).next().unwrap_or_default();
            threads.push(ThreadCount { id, name: String::from_utf8_lossy(name).into_owned(), instructions });
        }
        (!threads.is_empty()).then_some(threads)
    }

    pub fn current_thread() -> u64 {
        let mut id = 0;
        // SAFETY: no thread stands for the calling one, and the number is written where it is asked to.
        let status = unsafe { pthread_threadid_np(std::ptr::null_mut(), &raw mut id) };
        if status == 0 { id } else { 0 }
    }

    pub fn own() -> Own {
        /// Asks for the pair of the instructions and the cycles.
        const INSTRUCTIONS_AND_CYCLES: c_int = 1;
        let mut counts = [0_u64; 2];
        // SAFETY: the call writes the two 64-bit counts it is asked for, and the buffer has room for both.
        let status = unsafe { thread_selfcounts(INSTRUCTIONS_AND_CYCLES, counts.as_mut_ptr(), size_of_val(&counts)) };
        if status == 0 { Own { instructions: counts[0], cycles: counts[1] } } else { Own::default() }
    }

    /// `proc_pid_rusage` with `RUSAGE_INFO_V4`, whose thirtieth 64-bit field after the identifier the
    /// instructions are, as the harness of the benchmarks reads them.
    pub fn process_instructions() -> Option<u64> {
        const FLAVOR: c_int = 4;
        const INSTRUCTIONS: usize = 2 + 29;
        let mut buffer = [0_u64; 64];
        // SAFETY: the buffer is longer than the structure of the flavor asked for and aligned as its
        // 64-bit fields are; the call writes that structure and nothing else.
        let status = unsafe { proc_pid_rusage(getpid(), FLAVOR, buffer.as_mut_ptr()) };
        (status == 0 && buffer[INSTRUCTIONS] != 0).then_some(buffer[INSTRUCTIONS])
    }
}

#[cfg(not(target_os = "macos"))]
mod system {
    use super::{Own, ThreadCount};

    pub fn threads() -> Option<Vec<ThreadCount>> {
        None
    }

    pub fn current_thread() -> u64 {
        0
    }

    pub fn own() -> Own {
        Own::default()
    }

    pub fn process_instructions() -> Option<u64> {
        None
    }
}

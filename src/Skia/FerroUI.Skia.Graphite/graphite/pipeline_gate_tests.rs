//! The gate between the compiles of pipelines and the effects of a context, on gates of contexts nobody has.

use super::pipeline_gate::{compile_job, effect_waits, ContextGate, Gate, JobCalls};
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Waits until so many threads wait at the gate to be alone.
fn until_waiting(gate: &Gate, count: usize) {
    let end = Instant::now() + Duration::from_secs(20);
    while gate.waiting() != count {
        assert!(Instant::now() < end, "{} wait at the gate, not {count}", gate.waiting());
        std::thread::yield_now();
    }
}

/// Whether another thread could be alone now.
fn is_free(gate: &'static Gate) -> bool {
    std::thread::scope(|threads| threads.spawn(|| gate.try_alone().is_some()).join().unwrap())
}

/// An effect waits for the compiles that run, and no other begins before it was added: with compiles that follow
/// each other without a pause it would wait for ever.
#[test]
fn an_effect_waits_for_the_compiles_that_run_and_no_other_begins_before_it() {
    let owner = ContextGate::default();
    let gate = owner.get();
    let log: Arc<Mutex<Vec<&str>>> = Arc::default();
    let first = gate.hold_to_compile();
    std::thread::scope(|threads| {
        let effect_log = log.clone();
        let (go, went) = mpsc::channel::<()>();
        threads.spawn(move || {
            let _alone = gate.alone();
            effect_log.lock().unwrap().push("the effect is added");
            // Its place in the log is its own even when the compile below is let in at once.
            went.recv().unwrap();
            effect_log.lock().unwrap().push("the effect is done");
        });
        until_waiting(gate, 1);
        let compile_log = log.clone();
        let (begins, begun) = mpsc::channel();
        threads.spawn(move || {
            begins.send(()).unwrap();
            gate.compiling(|| compile_log.lock().unwrap().push("the next compile"));
        });
        begun.recv().unwrap();
        // The next compile is at the gate, and the first one still runs.
        std::thread::sleep(Duration::from_millis(5));
        assert!(log.lock().unwrap().is_empty(), "{:?}", log.lock().unwrap());
        drop(first);
        go.send(()).unwrap();
    });
    assert_eq!(*log.lock().unwrap(), ["the effect is added", "the effect is done", "the next compile"]);
    let (count, all, longest) = effect_waits();
    assert!(count >= 1 && all >= longest && longest > Duration::ZERO, "{count} waits, {all:?}, {longest:?}");
}

/// Compiles run beside each other.
#[test]
fn compiles_do_not_wait_for_each_other() {
    let owner = ContextGate::default();
    let gate = owner.get();
    let _first = gate.hold_to_compile();
    std::thread::scope(|threads| threads.spawn(|| gate.compiling(|| ())).join().unwrap());
}

/// What is drawn ahead of its first use only asks: it never waits, neither for a compile nor for somebody who waits
/// or is alone.
#[test]
fn what_is_drawn_ahead_asks_and_does_not_wait() {
    let owner = ContextGate::default();
    let gate = owner.get();
    let asks = || is_free(gate);
    assert!(asks());

    let compiles = gate.hold_to_compile();
    assert!(!asks(), "while a pipeline compiles");
    assert!(gate.try_alone().is_none(), "a thread that compiles itself");
    std::thread::scope(|threads| {
        let effect = threads.spawn(|| drop(gate.alone()));
        until_waiting(gate, 1);
        assert!(!asks(), "while an effect waits");
        drop(compiles);
        effect.join().unwrap();
    });
    assert!(asks());

    let alone = gate.try_alone().expect("nothing compiles");
    assert!(!asks(), "while somebody is alone");
    drop(alone);
    assert!(asks());
}

/// A hold inside another one of the same thread is that one, and ends with the last of its values.
#[test]
fn a_hold_ends_with_the_last_of_its_values() {
    let owner = ContextGate::default();
    let gate = owner.get();
    let is_free = || is_free(gate);

    let first = gate.alone();
    let second = gate.try_alone().expect("this thread is alone already");
    let compiles = gate.hold_to_compile();
    drop(first);
    assert!(!is_free());
    drop(compiles);
    assert!(!is_free());
    drop(second);
    assert!(is_free());

    let first = gate.hold_to_compile();
    let second = gate.hold_to_compile();
    drop(first);
    assert!(!is_free());
    drop(second);
    assert!(is_free());
}

/// A flush by a thread that is alone, for the client of a lease, lets the others compile, for which it waits, and
/// the thread is alone again when it ends.
#[test]
fn a_flush_lets_the_others_compile() {
    let owner = ContextGate::default();
    let gate = owner.get();
    let compile = || std::thread::scope(|threads| threads.spawn(|| gate.compiling(|| ())).join().unwrap());
    let is_free = || is_free(gate);

    let first = gate.alone();
    let second = gate.alone();
    {
        let _others = gate.let_others();
        compile();
        let _inside = gate.let_others();
        compile();
    }
    assert!(!is_free(), "alone again");
    drop(first);
    assert!(!is_free());
    drop(second);
    assert!(is_free());

    // A thread that is not alone has nothing to let go of.
    drop(gate.let_others());
    assert!(is_free());
}

/// Many threads that compile and add effects: whoever is alone, is.
#[test]
fn nobody_compiles_while_an_effect_is_added() {
    let owner = ContextGate::default();
    let gate = owner.get();
    let entries = AtomicUsize::new(0);
    let read = |begun: usize| {
        for _ in 0..50 {
            assert_eq!(begun, entries.load(Ordering::Relaxed), "the entries moved");
            std::hint::spin_loop();
        }
    };
    std::thread::scope(|threads| {
        for thread in 0..8 {
            let (entries, read) = (&entries, &read);
            threads.spawn(move || {
                for turn in 0..2000 {
                    if (turn + thread) % 16 == 0 {
                        let Some(_alone) = (if turn % 3 == 0 { gate.try_alone() } else { Some(gate.alone()) }) else {
                            continue;
                        };
                        // Two steps, so that one at the same time is lost and one in between is seen.
                        let count = entries.load(Ordering::Relaxed);
                        entries.store(usize::MAX, Ordering::Relaxed);
                        entries.store(count + 1, Ordering::Relaxed);
                    } else {
                        gate.compiling(|| read(entries.load(Ordering::Relaxed)));
                    }
                }
            });
        }
    });
    let count = entries.load(Ordering::Relaxed);
    assert!((1..=1000).contains(&count), "{count}");
}

/// Each context has a gate of its own: who is alone at one holds nothing up at another.
#[test]
fn a_context_does_not_wait_for_another_one() {
    let (leasing, drawing) = (ContextGate::default(), ContextGate::default());
    let _alone = leasing.get().alone();
    std::thread::scope(|threads| {
        threads.spawn(|| drawing.get().compiling(|| assert!(leasing.get().try_alone().is_none()))).join().unwrap();
    });
    // Nor does the thread that is alone: it may draw on another context, compile there and be alone there.
    drawing.get().compiling(|| ());
    let _both = drawing.get().alone();
    assert!(!is_free(leasing.get()) && !is_free(drawing.get()));
}

/// What a thread holds ends with the thread, whatever became of the values.
#[test]
fn a_thread_that_ends_lets_go_of_the_gate() {
    let owner = ContextGate::default();
    let gate = owner.get();
    let hold = |hold: fn(&'static Gate)| std::thread::spawn(move || hold(gate)).join();
    hold(|gate| std::mem::forget((gate.alone(), gate.alone()))).unwrap();
    assert!(is_free(gate));
    hold(|gate| std::mem::forget(gate.hold_to_compile())).unwrap();
    assert!(is_free(gate));
    // A panic with the value on its way.
    hold(|gate| {
        let _alone = gate.alone();
        std::panic::resume_unwind(Box::new(()));
    })
    .unwrap_err();
    assert!(is_free(gate));
}

/// The end of a context lets go of its gate, whose next owner is not touched by the values of the one before.
#[test]
fn a_hold_that_was_let_go_ends_no_later_one() {
    let owner = ContextGate::default();
    let gate = owner.get();
    let old = gate.alone();
    gate.let_go();
    assert!(is_free(gate));
    let new = gate.alone();
    drop(old);
    assert!(!is_free(gate));
    drop(new);
    assert!(is_free(gate));
}

/// A job of the pool does not wait for somebody who is alone, or waits to be: its thread goes on with those of other
/// contexts, and the job comes back when the last of them has ended.
#[test]
fn a_job_is_put_off_while_somebody_is_alone() {
    /// How often the job was run, kept, and handed to the pool again.
    #[derive(Default)]
    struct Job([AtomicUsize; 3]);
    fn note(job: *mut c_void, what: usize) -> *mut c_void {
        // SAFETY: the job of the test, which outlives its calls.
        unsafe { &*job.cast::<Job>() }.0[what].fetch_add(1, Ordering::SeqCst);
        job
    }
    extern "C" fn run(job: *mut c_void) {
        note(job, 0);
    }
    extern "C" fn keep(job: *mut c_void) -> *mut c_void {
        note(job, 1)
    }
    extern "C" fn again(job: *mut c_void) {
        note(job, 2);
    }
    let calls = JobCalls { run, keep, again };
    let owner = ContextGate::default();
    let gate = owner.get();
    let job = Job::default();
    let compile = || {
        let (calls, job) = (&calls, &job);
        std::thread::scope(|threads| {
            threads.spawn(move || compile_job(calls, (job as *const Job).cast_mut().cast(), (gate as *const Gate).cast()));
        });
        job.0.each_ref().map(|count| count.load(Ordering::SeqCst))
    };
    assert_eq!([1, 0, 0], compile());

    let first = gate.alone();
    assert_eq!([1, 1, 0], compile());
    std::thread::scope(|threads| {
        let (ends, end) = mpsc::channel::<()>();
        let second = threads.spawn(move || {
            let _alone = gate.alone();
            end.recv().unwrap();
        });
        until_waiting(gate, 1);
        drop(first);
        until_waiting(gate, 0);
        assert_eq!([1, 2, 0], compile(), "another one is alone now");
        ends.send(()).unwrap();
        second.join().unwrap();
    });
    assert_eq!(2, job.0[2].load(Ordering::SeqCst), "both came back");
    assert_eq!([2, 2, 2], compile());
}

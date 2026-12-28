//! What a host needs whose jobs are written in another language. It keeps the jobs, and each has a turn in the queue of a dispatcher: that of its
//! thread, among the jobs of FerroUI, or one beside it, whose platform is the host's too.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Weak};

use super::dispatcher::DispatcherLocal;
use super::{Dispatcher, DispatcherPriority, DispatcherTimer, IDispatcherImpl};

/// Who has turns in the queue of a dispatcher ([`Dispatcher::post_turn`]).
pub trait TurnHost: Send + Sync {
    /// The turn of a job has come: of the first one with this priority. Called on the thread of the dispatcher.
    fn turn(&self, priority: DispatcherPriority);

    /// Whether the turns are in a dispatcher beside that of the thread, whose jobs are looked for before each one: no turn follows another one at once then.
    fn is_beside(&self) -> bool {
        false
    }

    /// The turns come to this host, after another one of the thread had them: it queues one for each job that waits. Whether it is still there to do so.
    fn place_all(&self) -> bool {
        true
    }
}

crate::ferro_thread_local! {
    /// The dispatchers beside that of this thread, with what they have on it.
    static BESIDE: RefCell<Vec<(Weak<Dispatcher>, Rc<DispatcherLocal>)>> = const { RefCell::new(Vec::new()) };
}

impl Dispatcher {
    /// The dispatcher of the calling thread, which is created when the thread has none. It does not become that of the UI thread by being the first
    /// one in the process: the host says which thread that is, with the first use of [`ui_thread`](Self::ui_thread) on it.
    pub fn of_this_thread() -> Arc<Dispatcher> {
        Self::try_current_dispatcher().unwrap_or_else(|| Self::new_for_thread(None, false))
    }

    /// Creates a dispatcher of this thread beside the one the thread has: neither [`current_dispatcher`](Self::current_dispatcher) nor
    /// [`ui_thread`](Self::ui_thread) finds it. It needs [`close_beside`](Self::close_beside).
    pub fn beside(impl_: Rc<dyn IDispatcherImpl>) -> Arc<Dispatcher> {
        let dispatcher = Self::unregistered();
        let ended: Vec<_> = BESIDE.with_borrow_mut(|all| {
            // One that another thread closed keeps itself with what it has on this one.
            let ended = all.extract_if(.., |(of, _)| of.upgrade().is_none_or(|of| of.lock().has_shutdown_finished)).collect();
            all.push((Arc::downgrade(&dispatcher), Rc::new(DispatcherLocal::new(dispatcher.id))));
            ended
        });
        // What they had is dropped when nothing is borrowed.
        drop(ended);
        dispatcher.replace_implementation(Some(impl_));
        dispatcher
    }

    /// Runs the jobs of the dispatcher the calling thread has itself, down to a priority and as long as `goes_on` says so: for one [`beside`](Self::beside)
    /// it, whose platform calls for both. Nothing runs where the thread has none, or while that one processes no jobs.
    pub fn run_jobs_of_this_thread(priority: DispatcherPriority, goes_on: impl Fn() -> bool) {
        if let Some(own) = Self::try_current_dispatcher().filter(|own| own.lock().disabled_processing_count == 0) {
            own.run_jobs_while(Some(priority), goes_on);
        }
    }

    /// Ends a dispatcher made by [`beside`](Self::beside): its turns and timers are dropped, and it hears nothing of its platform any more. Any thread.
    pub fn close_beside(&self) {
        self.abandon();
        // The schedules of its tasks keep it.
        let schedules = self.try_local().map(|local| std::mem::take(&mut *local.schedules.borrow_mut()));
        drop(schedules);
    }

    pub(crate) fn local_beside(id: u64) -> Option<Rc<DispatcherLocal>> {
        BESIDE.try_with(|all| all.borrow().iter().find(|(_, local)| local.dispatcher_id == id).map(|(_, local)| local.clone())).ok().flatten()
    }

    /// Says whose turns are in the queue. The turns of the one before are nobody's, or those of the new one, who knows whether it has a job for each.
    pub fn set_turn_host(&self, host: Option<Arc<dyn TurnHost>>) {
        let before = {
            let mut state = self.lock();
            state.queue.set_turns_of(self.weak_self.clone());
            std::mem::replace(&mut state.turn_host, host)
        };
        drop(before);
    }

    /// Takes the turns from a host, unless another one has them by now. Any thread.
    pub fn take_turn_host(&self, host: &Arc<dyn TurnHost>) {
        let before = {
            let mut state = self.lock();
            let is_host = state.turn_host.as_ref().is_some_and(|one| std::ptr::addr_eq(Arc::as_ptr(one), Arc::as_ptr(host)));
            if is_host { state.turn_host.take() } else { None }
        };
        drop(before);
    }

    /// Has the turns come to a host, and gives the one that had them until now, unless they are its already or it is gone. A thread may have more than one
    /// dispatcher of a language binding, each with jobs of its own: whoever runs a loop has the turns until it is back. The thread of the dispatcher only.
    pub fn give_turns(&self, host: &Arc<dyn TurnHost>) -> Option<Arc<dyn TurnHost>> {
        let is_host = self.lock().turn_host.as_ref().is_some_and(|one| std::ptr::addr_eq(Arc::as_ptr(one), Arc::as_ptr(host)));
        if is_host || !host.place_all() {
            return None;
        }
        self.lock().turn_host.replace(host.clone())
    }

    /// Has `take` run before the dispatcher looks at its timers the next time: a host in another language notes what becomes of its timers, and that counts as
    /// if the host had said it at once. At the latest it runs as a job of the highest priority, for the platform to hear of the timers. No look follows that
    /// job, which is none of the program: a timer that is due ticks after one of those, or when the platform calls for it, and who runs the jobs that are
    /// there, and has none, hears of no timer. The thread of the dispatcher only.
    pub fn before_timers(&self, take: impl FnOnce() + 'static) {
        let Some(local) = self.try_local() else { return };
        local.before_timers.borrow_mut().push(Box::new(take));
        self.lock().waits_for_timers = true;
        // A look follows the job that runs, also where another one of its priority waits.
        self.end_row();
        let dispatcher = self.to_arc();
        let run = move || {
            if let Some(local) = dispatcher.try_local() {
                dispatcher.take_what_waits_for_timers(&local);
                local.passes_timers.set(true);
            }
        };
        self.post_local(run, DispatcherPriority::SEND);
    }

    /// Runs what waits for the next look at the timers.
    #[inline]
    pub(crate) fn take_what_waits_for_timers(&self, local: &DispatcherLocal) {
        if !local.before_timers.borrow().is_empty() {
            self.lock().waits_for_timers = false;
            let all = local.before_timers.take();
            all.into_iter().for_each(|take| take());
        }
    }

    /// The milliseconds until a timer is due: 0 where one is, and many where none runs. The thread of the dispatcher only.
    #[doc(hidden)]
    pub fn until_timer(&self) -> i64 {
        const MANY: i64 = i32::MAX as i64;
        let state = self.lock();
        let due = state.due_time_found.then_some(state.due_time_in_ms);
        drop(state);
        due.map_or(MANY, |due| due.wrapping_sub(self.now()).clamp(0, MANY))
    }

    /// Asks the platform to call for the jobs that wait. Any thread.
    pub fn wake(&self) {
        let mut st = self.lock();
        if !st.has_shutdown_finished {
            self.request_processing_locked(&mut st);
        }
    }
}

impl DispatcherTimer {
    /// What the clock of the dispatcher showed when the time until the next tick began; none where the timer does not run.
    #[doc(hidden)]
    pub fn since(&self) -> Option<i64> {
        self.is_enabled().then(|| self.due_time_in_ms().wrapping_sub(self.interval().as_millis() as i64))
    }

    /// Has the time until the next tick begin when the clock of the dispatcher showed `since`, and starts the timer where it does not run. Who hears of a timer
    /// after it was started gives the time of that: one of now for each would have those that were started one after another tick in another order.
    #[doc(hidden)]
    pub fn start_since(&self, since: i64) {
        self.start();
        let late = self.since().map_or(0, |began| since.wrapping_sub(began));
        if late != 0 {
            self.shift_due_time(late);
            self.dispatcher().update_timer_due_time(self);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::i_dispatcher_impl::{DetachedDispatcherImpl, DispatcherImplEvent, IDispatcherImplWithPendingInput, IDispatcherSignal};
    use super::super::dispatcher_priority_queue::{chain_index, QueueWords, HAS_ITEM, IS_FIRST, IS_TAKEN, TURNS};
    use super::*;
    use std::cell::Cell;
    use std::collections::{HashMap, VecDeque};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    /// Starts a timer that is due now.
    fn start_due(timer: &DispatcherTimer) {
        timer.start_since(timer.dispatcher().now() - timer.interval().as_millis() as i64);
    }

    #[derive(Default)]
    struct Turns(Mutex<Vec<DispatcherPriority>>);

    impl Turns {
        fn taken(&self) -> Vec<DispatcherPriority> {
            std::mem::take(&mut self.0.lock().unwrap())
        }
    }

    impl TurnHost for Turns {
        fn turn(&self, priority: DispatcherPriority) {
            self.0.lock().unwrap().push(priority);
        }
    }

    #[test]
    fn a_timer_starts_with_the_time_another_one_has_left() {
        let _scope = Dispatcher::unit_test_scope();
        let dispatcher = Dispatcher::of_this_thread();
        let timer = DispatcherTimer::with_priority_and_dispatcher(DispatcherPriority::NORMAL, &dispatcher);
        assert_eq!(timer.since(), None);
        timer.set_interval(std::time::Duration::from_secs(1000));
        let since = dispatcher.now() - 995_000;
        timer.start_since(since);
        assert_eq!(timer.since(), Some(since));
        assert!((4_000..=5_000).contains(&dispatcher.until_timer()));
        timer.stop();
        assert_eq!(timer.since(), None);
    }

    #[test]
    fn what_a_host_notes_of_its_timers_counts_after_the_job_that_runs_and_is_no_job_itself() {
        let _scope = Dispatcher::unit_test_scope();
        let dispatcher = Dispatcher::of_this_thread();
        let ran = Rc::new(RefCell::new(Vec::new()));
        let note = |name: &'static str| {
            let ran = ran.clone();
            move || ran.borrow_mut().push(name)
        };
        let timer = DispatcherTimer::with_priority_and_dispatcher(DispatcherPriority::SEND, &dispatcher);
        timer.set_interval(std::time::Duration::from_secs(1000));
        let ticks = note("tick");
        timer
            .tick(move |timer| {
                ticks();
                timer.stop();
            })
            .detach();
        let starts = || {
            let timer = timer.clone();
            let of = dispatcher.clone();
            move || of.before_timers(move || start_due(&timer))
        };
        let runs = |expected: &[&str]| {
            dispatcher.run_jobs(None);
            assert_eq!(std::mem::take(&mut *ran.borrow_mut()), expected);
        };
        // Nobody has a job: the timer is due, and the platform calls for it.
        starts()();
        runs(&[]);
        assert!(timer.is_enabled() && dispatcher.lock().os_timer_set_to.is_some());
        dispatcher.post_local(note("job"), DispatcherPriority::BACKGROUND);
        runs(&["job", "tick"]);
        // One that waits already, before and behind the note.
        for priority in [DispatcherPriority::SEND, DispatcherPriority::BACKGROUND] {
            dispatcher.post_local(note("job"), priority);
            starts()();
            dispatcher.post_local(note("next"), DispatcherPriority::BACKGROUND);
            runs(&["job", "tick", "next"]);
        }
        // Within a job, where another one of the highest priority waits: the tick is behind it.
        dispatcher.post_local(starts(), DispatcherPriority::SEND);
        dispatcher.post_local(note("job"), DispatcherPriority::SEND);
        dispatcher.post_local(note("next"), DispatcherPriority::NORMAL);
        runs(&["job", "tick", "next"]);
    }

    #[test]
    fn a_dispatcher_beside_that_of_the_thread_has_its_own_turns() {
        let _scope = Dispatcher::unit_test_scope();
        let current = Dispatcher::of_this_thread();
        let beside = Dispatcher::beside(Rc::new(DetachedDispatcherImpl::new()));
        assert!(Arc::ptr_eq(&current, &Dispatcher::current_dispatcher()));
        let (of_current, of_beside) = (Arc::new(Turns::default()), Arc::new(Turns::default()));
        current.set_turn_host(Some(of_current.clone()));
        beside.set_turn_host(Some(of_beside.clone()));
        current.post_turn(DispatcherPriority::NORMAL);
        for priority in [DispatcherPriority::BACKGROUND, DispatcherPriority::SEND, DispatcherPriority::NORMAL] {
            beside.post_turn(priority);
        }
        let turns = of_beside.clone();
        beside.run_jobs_while(None, move || turns.0.lock().unwrap().len() < 2);
        assert_eq!(of_beside.taken(), [DispatcherPriority::SEND, DispatcherPriority::NORMAL]);
        beside.run_jobs(None);
        assert_eq!(of_beside.taken(), [DispatcherPriority::BACKGROUND]);
        assert!(of_current.taken().is_empty());
        Dispatcher::run_jobs_of_this_thread(DispatcherPriority::SEND, || true);
        assert!(of_current.taken().is_empty());
        Dispatcher::run_jobs_of_this_thread(DispatcherPriority::NORMAL, || true);
        assert_eq!(of_current.taken(), [DispatcherPriority::NORMAL]);
        beside.post_turn(DispatcherPriority::NORMAL);
        beside.close_beside();
        beside.post_turn(DispatcherPriority::NORMAL);
        beside.run_jobs(None);
        assert!(of_beside.taken().is_empty());
        let ended = Arc::downgrade(&beside);
        drop(beside);
        assert!(ended.upgrade().is_none());
    }

    /// A binding with jobs of its own, which adds turns and goes on with the next job as that of .NET does: a job is a number, and what it does when it runs.
    struct Binding {
        dispatcher: Arc<Dispatcher>,
        words: Arc<QueueWords>,
        jobs: Mutex<HashMap<i32, VecDeque<u32>>>,
        done: Mutex<Vec<(DispatcherPriority, u32)>>,
        wakes: AtomicUsize,
        turns: AtomicUsize,
        /// What ends a row: 0 nothing but the dispatcher, 1 a job of another priority too, 2 each job.
        ends: AtomicUsize,
        run: fn(&Binding, u32),
    }

    impl Binding {
        fn new(dispatcher: &Arc<Dispatcher>, run: fn(&Binding, u32)) -> Arc<Self> {
            let words = dispatcher.queue_words();
            let (jobs, done, wakes, turns, ends) = Default::default();
            let binding = Arc::new(Self { dispatcher: dispatcher.clone(), words, jobs, done, wakes, turns, ends, run });
            dispatcher.set_turn_host(Some(binding.clone()));
            binding
        }

        /// Takes the next turn where it follows at once: its priority.
        fn next(&self, priority: DispatcherPriority) -> Option<DispatcherPriority> {
            let goes_on = self.words.goes_on.load(Ordering::Relaxed);
            if goes_on == 0 || goes_on == 1 && self.dispatcher.until_timer() == 0 {
                return None;
            }
            let mut chains = self.words.arrived.load(Ordering::Acquire) | self.words.waiting.load(Ordering::Acquire);
            match self.ends.load(Ordering::Relaxed) {
                0 => {}
                1 if chains >> chain_index(priority) == 1 => {}
                _ => return None,
            }
            while chains != 0 {
                let chain = 31 - chains.leading_zeros();
                chains &= !(1 << chain);
                let turns = &self.words.turns[chain as usize];
                let seen = turns.load(Ordering::Acquire);
                if seen & IS_FIRST == 0 && self.words.waiting.load(Ordering::Acquire) >> chain & 1 != 0 {
                    return None;
                }
                if seen & TURNS != 0 {
                    let left = (seen - 1) | if seen & HAS_ITEM != 0 { IS_TAKEN } else { 0 };
                    let is_taken = chain >= self.words.lowest.load(Ordering::Relaxed) && turns.compare_exchange(seen, left, Ordering::AcqRel, Ordering::Acquire).is_ok();
                    return is_taken.then(|| DispatcherPriority::from_value(chain as i32 + DispatcherPriority::INVALID.value()));
                }
            }
            None
        }

        fn post(&self, priority: DispatcherPriority, job: u32) {
            let mut jobs = self.jobs.lock().unwrap();
            jobs.entry(priority.value()).or_default().push_back(job);
            assert!(self.words.add(chain_index(priority)));
            if self.words.calls.load(Ordering::Acquire) >> chain_index(priority) & 1 == 0 {
                self.wakes.fetch_add(1, Ordering::Relaxed);
                self.dispatcher.wake();
            }
        }
    }

    impl TurnHost for Binding {
        fn turn(&self, mut priority: DispatcherPriority) {
            self.turns.fetch_add(1, Ordering::Relaxed);
            loop {
                assert_eq!(Dispatcher::current_priority(), Some(priority), "what the job starts goes on with its priority");
                let job = self.jobs.lock().unwrap().get_mut(&priority.value()).and_then(VecDeque::pop_front).expect("a job for each turn");
                self.done.lock().unwrap().push((priority, job));
                (self.run)(self, job);
                let Some(next) = self.next(priority) else { return };
                if next != priority {
                    Dispatcher::set_current_priority(Some(next));
                    priority = next;
                }
            }
        }
    }

    const HIGH: DispatcherPriority = DispatcherPriority::NORMAL;
    const LOW: DispatcherPriority = DispatcherPriority::BACKGROUND;

    #[test]
    fn jobs_of_two_priorities_in_turns_are_one_call() {
        let _scope = Dispatcher::unit_test_scope();
        let dispatcher = Dispatcher::of_this_thread();
        let binding = Binding::new(&dispatcher, |_, _| {});
        for job in 0..100 {
            binding.post(if job % 2 == 0 { HIGH } else { LOW }, job);
        }
        dispatcher.run_jobs(None);
        let expected: Vec<_> = (0..100).step_by(2).map(|job| (HIGH, job)).chain((1..100).step_by(2).map(|job| (LOW, job))).collect();
        assert_eq!(*binding.done.lock().unwrap(), expected);
        assert_eq!((binding.wakes.load(Ordering::Relaxed), binding.turns.load(Ordering::Relaxed)), (1, 1));
    }

    crate::ferro_thread_local! {
        static TIMER: RefCell<Option<Rc<DispatcherTimer>>> = const { RefCell::new(None) };
    }

    /// A timer ticks after the job it is due at the end of, as if each had a turn of its own: one that was due before the first job, for nobody ran one for a
    /// while, and one that a job of the row starts, or a host notes in it.
    #[test]
    fn a_timer_that_is_due_ends_the_row_of_the_job_that_runs() {
        let _scope = Dispatcher::unit_test_scope();
        let dispatcher = Dispatcher::of_this_thread();
        let binding = Binding::new(&dispatcher, |binding, job| {
            let started = || TIMER.with_borrow(|timer| timer.clone().unwrap());
            match job {
                4 => binding.post(DispatcherPriority::SEND, 5),
                6 => start_due(&started()),
                7 => {
                    let started = started();
                    binding.dispatcher.before_timers(move || start_due(&started));
                }
                _ => {}
            }
        });
        const TICK: (DispatcherPriority, u32) = (DispatcherPriority::SEND, 9);
        let timer = DispatcherTimer::with_priority_and_dispatcher(TICK.0, &dispatcher);
        timer.set_interval(std::time::Duration::from_secs(1000));
        let heard = Arc::downgrade(&binding);
        timer
            .tick(move |timer| {
                heard.upgrade().unwrap().done.lock().unwrap().push(TICK);
                timer.stop();
            })
            .detach();
        TIMER.set(Some(timer.clone()));
        for (is_started, is_noted, jobs, expected) in [
            (true, false, [(HIGH, 0), (HIGH, 1)], vec![(HIGH, 0), TICK, (HIGH, 1)]),
            (false, true, [(LOW, 0), (LOW, 1)], vec![(LOW, 0), TICK, (LOW, 1)]),
            (false, true, [(TICK.0, 3), (TICK.0, 4)], vec![(TICK.0, 3), (TICK.0, 4), TICK, (TICK.0, 5)]),
            (false, false, [(HIGH, 6), (HIGH, 1)], vec![(HIGH, 6), TICK, (HIGH, 1)]),
            (false, false, [(HIGH, 7), (HIGH, 1)], vec![(HIGH, 7), TICK, (HIGH, 1)]),
            // Nothing is due: one row.
            (false, false, [(HIGH, 0), (HIGH, 1)], vec![(HIGH, 0), (HIGH, 1)]),
        ] {
            for (priority, job) in jobs {
                binding.post(priority, job);
            }
            let started = timer.clone();
            if is_noted {
                dispatcher.before_timers(move || start_due(&started));
            } else if is_started {
                start_due(&started);
            }
            binding.turns.store(0, Ordering::Relaxed);
            dispatcher.run_jobs(None);
            assert_eq!(std::mem::take(&mut *binding.done.lock().unwrap()), expected);
            assert_eq!(binding.turns.load(Ordering::Relaxed) == 1, !expected.contains(&TICK));
        }
        TIMER.take();
    }

    #[test]
    fn a_job_that_posts_the_next_one_of_its_priority_needs_no_call_for_it() {
        let _scope = Dispatcher::unit_test_scope();
        let dispatcher = Dispatcher::of_this_thread();
        let binding = Binding::new(&dispatcher, |binding, job| {
            if job < 100 {
                binding.post(HIGH, job + 1);
            }
        });
        binding.post(HIGH, 0);
        dispatcher.run_jobs(None);
        assert_eq!(*binding.done.lock().unwrap(), (0..=100).map(|job| (HIGH, job)).collect::<Vec<_>>());
        assert_eq!((binding.wakes.load(Ordering::Relaxed), binding.turns.load(Ordering::Relaxed)), (1, 1));
        assert!(!dispatcher.has_jobs_with_priority(DispatcherPriority::SYSTEM_IDLE));
    }

    /// As a job that is awaited does it, and what comes after the wait: one of the two has an item, and the turns of the other never get one.
    #[test]
    fn jobs_of_two_priorities_that_post_each_other_need_no_call_for_it() {
        let _scope = Dispatcher::unit_test_scope();
        let dispatcher = Dispatcher::of_this_thread();
        let binding = Binding::new(&dispatcher, |binding, job| {
            if job < 100 {
                binding.post(if job % 2 == 0 { LOW } else { HIGH }, job + 1);
            }
        });
        binding.post(HIGH, 0);
        dispatcher.run_jobs(None);
        assert_eq!(*binding.done.lock().unwrap(), (0..=100).map(|job| (if job % 2 == 0 { HIGH } else { LOW }, job)).collect::<Vec<_>>());
        assert_eq!((binding.wakes.load(Ordering::Relaxed), binding.turns.load(Ordering::Relaxed)), (1, 1));
        assert!(!dispatcher.has_jobs_with_priority(DispatcherPriority::SYSTEM_IDLE));
    }

    /// A platform of the system: it calls once for all that asked it since it did.
    struct System {
        signal: Arc<Signal>,
        signaled: DispatcherImplEvent,
        timer: DispatcherImplEvent,
    }

    #[derive(Default)]
    struct Signal(AtomicUsize);

    impl IDispatcherSignal for Signal {
        fn signal(&self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    impl System {
        /// A loop of the system, which ends when nobody has asked for a call.
        fn run(&self) {
            while self.signal.0.swap(0, Ordering::SeqCst) != 0 {
                self.signaled.raise();
            }
        }
    }

    impl IDispatcherImpl for System {
        fn current_thread_is_loop_thread(&self) -> bool {
            true
        }

        fn signal(&self) {
            self.signal.signal();
        }

        fn signal_handle(&self) -> Arc<dyn IDispatcherSignal> {
            self.signal.clone()
        }

        fn signaled(&self) -> &DispatcherImplEvent {
            &self.signaled
        }

        fn timer(&self) -> &DispatcherImplEvent {
            &self.timer
        }

        fn now(&self) -> i64 {
            0
        }

        fn update_timer(&self, _due_time_in_ms: Option<i64>) {}
    }

    /// A platform with input, and a clock that jobs move on.
    struct Desk {
        signal: Arc<Signal>,
        signaled: DispatcherImplEvent,
        timer: DispatcherImplEvent,
        now: Cell<i64>,
        due: Cell<Option<i64>>,
        has_input: Cell<bool>,
        says_input: bool,
        priorities: [DispatcherPriority; 2],
        /// What happened, with the time.
        seen: RefCell<Vec<(&'static str, i64)>>,
    }

    impl Desk {
        fn see(&self, what: &'static str) {
            self.seen.borrow_mut().push((what, self.now.get()));
        }

        /// A loop of the system: input comes before what was asked for, and the time goes on where there is nothing else. It ends when nobody waits.
        fn run(&self) {
            for _ in 0..1_000 {
                if self.has_input.replace(false) {
                    self.see("input");
                } else if self.signal.0.swap(0, Ordering::SeqCst) != 0 {
                    self.signaled.raise();
                } else if let Some(due) = self.due.get() {
                    if due <= self.now.get() {
                        self.due.set(None);
                        self.timer.raise();
                    } else {
                        self.now.set(due);
                    }
                } else {
                    return;
                }
            }
            panic!("the loop does not end");
        }
    }

    impl IDispatcherImpl for Desk {
        fn current_thread_is_loop_thread(&self) -> bool {
            true
        }

        fn signal(&self) {
            self.signal.signal();
        }

        fn signal_handle(&self) -> Arc<dyn IDispatcherSignal> {
            self.signal.clone()
        }

        fn signaled(&self) -> &DispatcherImplEvent {
            &self.signaled
        }

        fn timer(&self) -> &DispatcherImplEvent {
            &self.timer
        }

        fn now(&self) -> i64 {
            self.now.get()
        }

        fn update_timer(&self, due_time_in_ms: Option<i64>) {
            self.due.set(due_time_in_ms);
        }

        fn as_pending_input(&self) -> Option<&dyn IDispatcherImplWithPendingInput> {
            Some(self)
        }
    }

    impl IDispatcherImplWithPendingInput for Desk {
        fn can_query_pending_input(&self) -> bool {
            self.says_input
        }

        fn has_pending_input(&self) -> bool {
            self.has_input.get()
        }
    }

    crate::ferro_thread_local! {
        static DESK: RefCell<Option<Rc<Desk>>> = const { RefCell::new(None) };
    }

    impl Desk {
        fn new(now: i64, priorities: [DispatcherPriority; 2], says_input: bool) -> Rc<Self> {
            let (signal, signaled, timer) = (Arc::default(), DispatcherImplEvent::new(), DispatcherImplEvent::new());
            let (due, has_input, seen) = Default::default();
            Rc::new(Self { signal, signaled, timer, now: Cell::new(now), due, has_input, says_input, priorities, seen })
        }
    }

    /// A host hears of its timers late, some of them later than others, and the clock is another one before it does: each has the time it was started at.
    #[test]
    fn timers_a_host_notes_are_due_in_the_order_they_were_started_whatever_the_clock_shows_since() {
        let _scope = Dispatcher::unit_test_scope();
        let dispatcher = Dispatcher::of_this_thread();
        let [first, second] = [1_000_000, 50].map(|now| Desk::new(now, [HIGH, LOW], false));
        dispatcher.replace_implementation(Some(first.clone()));
        let ticks = Rc::new(RefCell::new(Vec::new()));
        let timers: Vec<_> = (0..40)
            .map(|number| {
                let ticks = ticks.clone();
                let timer = DispatcherTimer::with_priority_and_dispatcher(HIGH, &dispatcher);
                timer.set_interval(std::time::Duration::from_millis(5));
                timer
                    .tick(move |timer| {
                        ticks.borrow_mut().push((number, timer.dispatcher().now()));
                        timer.stop();
                    })
                    .detach();
                timer
            })
            .collect();
        // The first 17 were started at one time, and the others a millisecond later. The dispatcher hears of 16 just then.
        let since = |number: usize| 1_000_000 + i64::from(number > 16);
        for (number, timer) in timers.iter().enumerate().take(16) {
            first.now.set(1_000_001);
            timer.start_since(since(number));
        }
        first.now.set(1_000_003);
        let others: Vec<_> = timers.iter().enumerate().skip(16).map(|(number, timer)| (since(number), timer.clone())).collect();
        dispatcher.before_timers(move || others.iter().for_each(|(since, timer)| timer.start_since(*since)));
        // The time goes on where it was on the other clock: 3 of the 5 milliseconds have gone, and 2 for the others.
        dispatcher.replace_implementation(Some(second.clone()));
        assert!(timers.iter().enumerate().all(|(number, timer)| timer.since() == Some(47 + i64::from(number > 16))));
        assert!(timers.windows(2).all(|two| two[0].place() < two[1].place()));
        second.run();
        assert_eq!(*ticks.borrow(), (0..40).map(|number| (number, 52 + i64::from(number > 16))).collect::<Vec<_>>());
    }

    fn see(what: &'static str) {
        DESK.with_borrow(|desk| desk.as_ref().expect("the test runs").see(what));
    }

    /// Two jobs that post each other for longer than input, a frame, a job for input and a timer wait. Each of these comes at the same time, whether the
    /// dispatcher looks at its queue after each job, where the priority changes, or where it has to.
    #[test]
    fn what_waits_while_jobs_post_each_other_comes_as_early_as_after_each_job() {
        const JOBS: u32 = 60;
        fn run(binding: &Binding, job: u32) {
            let desk = DESK.with_borrow(Clone::clone).expect("the test runs");
            desk.see("job");
            desk.now.set(desk.now.get() + 1);
            match job {
                9 | 31 => desk.has_input.set(true),
                15 | 40 => {
                    let post = || binding.dispatcher.post(|| see("frame"), DispatcherPriority::RENDER);
                    std::thread::scope(|scope| scope.spawn(post).join()).unwrap();
                }
                21 => binding.dispatcher.post_local(|| see("job for input"), DispatcherPriority::INPUT),
                _ => {}
            }
            if job < JOBS {
                binding.post(desk.priorities[job as usize % 2], job + 1);
            }
        }
        /// What was seen, and the calls for jobs.
        fn seen(priorities: [DispatcherPriority; 2], says_input: bool, ends: usize) -> (Vec<(&'static str, i64)>, usize) {
            let _scope = Dispatcher::unit_test_scope();
            let desk = Desk::new(0, priorities, says_input);
            DESK.set(Some(desk.clone()));
            let dispatcher = Dispatcher::of_this_thread();
            dispatcher.replace_implementation(Some(desk.clone()));
            let binding = Binding::new(&dispatcher, run);
            binding.ends.store(ends, Ordering::Relaxed);
            let ticks = Cell::new(0);
            let timer = DispatcherTimer::with_priority_and_dispatcher(HIGH, &dispatcher);
            timer.set_interval(std::time::Duration::from_millis(17));
            timer
                .tick(move |timer| {
                    see("tick");
                    ticks.set(ticks.get() + 1);
                    if ticks.get() == 4 {
                        timer.stop();
                    }
                })
                .detach();
            timer.start();
            binding.post(priorities[0], 0);
            desk.run();
            DESK.set(None);
            let calls = binding.turns.load(Ordering::Relaxed);
            (desk.seen.take(), calls)
        }
        let all = [
            DispatcherPriority::SEND,
            DispatcherPriority::NORMAL,
            DispatcherPriority::RENDER,
            DispatcherPriority::DEFAULT,
            DispatcherPriority::INPUT,
            DispatcherPriority::BACKGROUND,
            DispatcherPriority::SYSTEM_IDLE,
        ];
        for (first, second, says_input) in all.into_iter().flat_map(|first| all.into_iter().flat_map(move |second| [(first, second, true), (first, second, false)])) {
            let (expected, each) = seen([first, second], says_input, 2);
            let count = |name: &str| expected.iter().filter(|(what, _)| *what == name).count();
            assert_eq!(["job", "frame", "job for input", "tick"].map(count), [each, 2, 1, 4]);
            // The second one joins the first where the platform does not come to it in between.
            assert!(each == 61 && (1..=2).contains(&count("input")));
            let (same, of_a_priority) = seen([first, second], says_input, 1);
            assert_eq!(same, expected, "{first:?} and {second:?}, with rows of one priority");
            let (any, calls) = seen([first, second], says_input, 0);
            assert_eq!(any, expected, "{first:?} and {second:?}");
            assert!(calls <= of_a_priority && of_a_priority <= each, "{calls}, {of_a_priority}, {each}");
            if first >= DispatcherPriority::DEFAULT && second >= DispatcherPriority::DEFAULT {
                assert!(calls <= 10, "{calls} calls for {first:?} and {second:?}");
            }
        }
    }

    /// Another thread gives a job of FerroUI up: its values are released at the next look at the queue, which comes after the job that runs.
    #[test]
    fn what_another_thread_gives_up_ends_the_row() {
        let _scope = Dispatcher::unit_test_scope();
        let dispatcher = Dispatcher::of_this_thread();
        let binding = Binding::new(&dispatcher, |binding, job| {
            assert!(binding.dispatcher.lock().dead_local_operations.is_empty(), "before job {job}");
            if job == 5 {
                std::thread::scope(|scope| scope.spawn(|| binding.dispatcher.discard_local_operation(u64::MAX)).join()).unwrap();
            }
            if job < 10 {
                binding.post(if job % 2 == 0 { DispatcherPriority::NORMAL } else { DispatcherPriority::DEFAULT }, job + 1);
            }
        });
        binding.post(DispatcherPriority::DEFAULT, 0);
        dispatcher.run_jobs(None);
        assert_eq!((binding.done.lock().unwrap().len(), binding.turns.load(Ordering::Relaxed)), (11, 2));
    }

    #[test]
    fn a_turn_says_whether_a_timer_runs_and_one_that_starts_ends_the_row() {
        let _scope = Dispatcher::unit_test_scope();
        let dispatcher = Dispatcher::of_this_thread();
        let binding = Binding::new(&dispatcher, |binding, job| {
            let says = || binding.words.goes_on.load(Ordering::Relaxed);
            let before = says();
            let timer = DispatcherTimer::with_priority_and_dispatcher(HIGH, &binding.dispatcher);
            timer.set_interval(std::time::Duration::from_secs(1000));
            if job == 1 {
                timer.start();
            }
            binding.done.lock().unwrap().push((HIGH, before * 10 + says()));
            timer.stop();
        });
        let timer = DispatcherTimer::with_priority_and_dispatcher(HIGH, &dispatcher);
        timer.set_interval(std::time::Duration::from_secs(2000));
        for job in [0, 1, 0] {
            if job == 0 {
                timer.start();
            }
            binding.post(HIGH, job);
            dispatcher.run_jobs(None);
            timer.stop();
        }
        let says: Vec<_> = binding.done.lock().unwrap().iter().map(|(_, job)| *job).filter(|job| *job > 1).collect();
        assert_eq!(says, [11, 20, 11]);
    }

    crate::ferro_thread_local! {
        static SYSTEM: RefCell<Option<Rc<System>>> = const { RefCell::new(None) };
    }

    /// A job may be in a loop of the system, a message box for example, where the platform has to be asked for what comes meanwhile.
    #[test]
    fn jobs_posted_by_one_that_is_in_a_loop_of_the_system_run_in_that_loop() {
        let _scope = Dispatcher::unit_test_scope();
        let system = Rc::new(System { signal: Arc::default(), signaled: DispatcherImplEvent::new(), timer: DispatcherImplEvent::new() });
        SYSTEM.set(Some(system.clone()));
        let dispatcher = Dispatcher::beside(system.clone());
        let binding = Binding::new(&dispatcher, |binding, job| {
            if job % 10 != 0 {
                return;
            }
            // One of its own priority, and one from another thread, which joins the first.
            binding.post(HIGH, job + 1);
            std::thread::scope(|scope| scope.spawn(|| binding.post(HIGH, job + 2)).join()).unwrap();
            let system = SYSTEM.with_borrow(Clone::clone).unwrap();
            system.run();
            binding.done.lock().unwrap().push((HIGH, job + 9));
        });
        for job in [10, 20] {
            binding.post(HIGH, job);
        }
        system.run();
        let done: Vec<_> = binding.done.lock().unwrap().iter().map(|(_, job)| *job).collect();
        // The loop inside the first job runs the second one, which has a loop too.
        assert_eq!(done, [10, 20, 11, 12, 21, 22, 29, 19]);
        assert_eq!(binding.wakes.load(Ordering::Relaxed), 3);
        SYSTEM.set(None);
        dispatcher.close_beside();
    }

    /// Turns come at any moment of a call of the platform: at its begin, between two jobs, when it has found nothing more. The platform is asked for each that
    /// it would not find.
    #[test]
    fn no_turn_is_left_when_the_platform_is_not_asked_any_more() {
        const JOBS: u32 = 2_000;
        let _scope = Dispatcher::unit_test_scope();
        let system = Rc::new(System { signal: Arc::default(), signaled: DispatcherImplEvent::new(), timer: DispatcherImplEvent::new() });
        let dispatcher = Dispatcher::beside(system.clone());
        let binding = Binding::new(&dispatcher, |_, _| {});
        let priorities = [HIGH, DispatcherPriority::RENDER, DispatcherPriority::SEND];
        for round in 0..5 {
            let ended = AtomicUsize::new(0);
            std::thread::scope(|scope| {
                for thread in 0..3 {
                    let (binding, ended) = (&binding, &ended);
                    scope.spawn(move || {
                        for job in 0..JOBS {
                            binding.post(priorities[((job + thread) % 3) as usize], job);
                            if job % 16 == 0 {
                                std::thread::yield_now();
                            }
                        }
                        ended.fetch_add(1, Ordering::Release);
                    });
                }
                while ended.load(Ordering::Acquire) < 3 {
                    system.run();
                }
            });
            system.run();
            assert_eq!(binding.done.lock().unwrap().len(), (round + 1) * 3 * JOBS as usize);
        }
        dispatcher.close_beside();
    }

    #[test]
    fn a_job_that_posts_others_has_them_in_the_order_of_their_priorities() {
        let _scope = Dispatcher::unit_test_scope();
        let dispatcher = Dispatcher::of_this_thread();
        let binding = Binding::new(&dispatcher, |binding, job| {
            if job == 0 {
                for (priority, job) in [(LOW, 10), (HIGH, 11), (DispatcherPriority::SEND, 12), (LOW, 13)] {
                    binding.post(priority, job);
                }
            }
        });
        for (priority, job) in [(LOW, 1), (HIGH, 0), (HIGH, 2), (LOW, 3)] {
            binding.post(priority, job);
        }
        dispatcher.run_jobs(None);
        let done: Vec<_> = binding.done.lock().unwrap().iter().map(|(_, job)| *job).collect();
        assert_eq!(done, [0, 12, 2, 11, 1, 3, 10, 13]);
    }

    /// A row has turns of other priorities too, but none below the least one that is to run, or below input, and none after a job of FerroUI that waits.
    #[test]
    fn a_row_ends_where_ferroui_has_to_look() {
        let _scope = Dispatcher::unit_test_scope();
        let dispatcher = Dispatcher::of_this_thread();
        let binding = Binding::new(&dispatcher, |binding, job| {
            if job == 10 {
                binding.post(LOW, 11);
                binding.post(HIGH, 12);
            }
        });
        let ran = |least: DispatcherPriority| {
            binding.turns.store(0, Ordering::Relaxed);
            dispatcher.run_jobs(Some(least));
            let done: Vec<_> = binding.done.lock().unwrap().drain(..).map(|(_, job)| job).collect();
            (done, binding.turns.load(Ordering::Relaxed))
        };
        binding.post(DispatcherPriority::DEFAULT, 10);
        assert_eq!(ran(DispatcherPriority::DEFAULT), (vec![10, 12], 1));
        assert_eq!(Dispatcher::current_priority(), None);
        assert_eq!(ran(LOW), (vec![11], 1));

        // One of FerroUI at the lower priority: it comes before the turn that is behind it, and after the one before it.
        let own = |job: u32| {
            let binding = binding.clone();
            dispatcher.invoke_async_local_with_priority(move || binding.done.lock().unwrap().push((LOW, job)), LOW)
        };
        binding.post(HIGH, 0);
        binding.post(LOW, 1);
        let _between = own(2);
        binding.post(LOW, 3);
        assert_eq!(ran(LOW), (vec![0, 1, 2, 3], 3));
    }

    /// What a job posts, by its number alone: with which priority, its number, and whether it is one of FerroUI.
    fn posted_by(job: u32) -> Vec<(DispatcherPriority, u32, bool)> {
        const PRIORITIES: [DispatcherPriority; 4] = [LOW, DispatcherPriority::DEFAULT, HIGH, DispatcherPriority::SEND];
        let mut number = job.wrapping_mul(0x9E37_79B9) | 1;
        let mut any = |below: u32| {
            number ^= number << 13;
            number ^= number >> 17;
            number ^= number << 5;
            number % below
        };
        (1..=any(4)).map(|child| (PRIORITIES[any(4) as usize], job * 4 + child, any(4) == 0)).filter(|(_, job, _)| *job < 20_000).collect()
    }

    crate::ferro_thread_local! {
        static BINDING: RefCell<Option<Arc<Binding>>> = const { RefCell::new(None) };
    }

    /// The jobs of the binding and those of FerroUI are in one order, whatever they post while they run and however few looks at the queue there are.
    #[test]
    fn jobs_of_many_priorities_run_in_the_order_of_a_queue() {
        fn post_all(binding: &Binding, job: u32) {
            for (priority, job, is_own) in posted_by(job) {
                if !is_own {
                    binding.post(priority, job);
                    continue;
                }
                let run = move || {
                    let binding = BINDING.with_borrow(Clone::clone).expect("the test runs");
                    binding.done.lock().unwrap().push((priority, job));
                    post_all(&binding, job);
                };
                binding.dispatcher.post_local(run, priority);
            }
        }
        let _scope = Dispatcher::unit_test_scope();
        let dispatcher = Dispatcher::of_this_thread();
        let binding = Binding::new(&dispatcher, post_all);
        BINDING.set(Some(binding.clone()));
        let mut count = 0;
        for first in 1..60 {
            // The first of the highest priority runs next.
            let (mut waiting, mut expected) = (posted_by(first), Vec::new());
            while let Some(highest) = waiting.iter().map(|(priority, ..)| *priority).max() {
                let at = waiting.iter().position(|(priority, ..)| *priority == highest).unwrap();
                let (priority, job, _) = waiting.remove(at);
                expected.push((priority, job));
                waiting.extend(posted_by(job));
            }
            post_all(&binding, first);
            dispatcher.run_jobs(None);
            assert_eq!(std::mem::take(&mut *binding.done.lock().unwrap()), expected, "after job {first}");
            count += expected.len();
        }
        BINDING.set(None);
        let turns = binding.turns.load(Ordering::Relaxed);
        assert!(count > 1_000 && turns < count / 2, "{turns} calls for {count} jobs");
    }

    #[test]
    fn a_job_of_ferroui_keeps_its_place_among_the_turns() {
        let _scope = Dispatcher::unit_test_scope();
        let dispatcher = Dispatcher::of_this_thread();
        let binding = Binding::new(&dispatcher, |_, _| {});
        let own = |priority: DispatcherPriority, job: u32| {
            let binding = binding.clone();
            dispatcher.invoke_async_local_with_priority(move || binding.done.lock().unwrap().push((priority, job)), priority)
        };
        binding.post(HIGH, 0);
        binding.post(LOW, 1);
        let moved = own(LOW, 2);
        binding.post(HIGH, 3);
        binding.post(LOW, 4);
        let _last = own(HIGH, 5);
        binding.post(HIGH, 6);
        // It goes where it had been with this priority from the start: behind the first job, before the second one.
        moved.set_priority(HIGH);
        binding.post(HIGH, 7);
        dispatcher.run_jobs(None);
        let done: Vec<_> = binding.done.lock().unwrap().iter().map(|(_, job)| *job).collect();
        assert_eq!(done, [0, 2, 3, 5, 6, 7, 1, 4]);
    }

    #[test]
    fn jobs_other_threads_post_run_once_and_in_the_order_of_each_thread() {
        const JOBS: u32 = 3_000;
        let _scope = Dispatcher::unit_test_scope();
        let dispatcher = Dispatcher::of_this_thread();
        let binding = Binding::new(&dispatcher, |_, _| {});
        let priorities = [HIGH, LOW, DispatcherPriority::SEND];
        let threads: Vec<_> = (0..4_u32)
            .map(|thread| {
                let binding = binding.clone();
                std::thread::spawn(move || (0..JOBS).for_each(|job| binding.post(priorities[(job % 3) as usize], thread << 16 | job)))
            })
            .collect();
        while !threads.iter().all(|thread| thread.is_finished()) {
            dispatcher.run_jobs(None);
        }
        for thread in threads {
            thread.join().unwrap();
        }
        dispatcher.run_jobs(None);
        let done = binding.done.lock().unwrap();
        assert_eq!(done.len(), 4 * JOBS as usize);
        for thread in 0..4 {
            for (at, priority) in priorities.iter().enumerate() {
                let jobs: Vec<_> = done.iter().filter(|(of, job)| of == priority && job >> 16 == thread).map(|(_, job)| job & 0xFFFF).collect();
                assert!(jobs.iter().copied().eq((at as u32..JOBS).step_by(3)), "each job once, in the order they came");
            }
        }
        assert!(binding.wakes.load(Ordering::Relaxed) <= done.len());
    }
}

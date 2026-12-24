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
        let before = std::mem::replace(&mut self.lock().turn_host, host);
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

    /// Asks the platform to call for the jobs that wait. Any thread.
    pub fn wake(&self) {
        self.request_processing();
    }
}

impl DispatcherTimer {
    /// The milliseconds until the next tick, below zero for one that waits in the queue; none where the timer does not run.
    pub fn time_left(&self) -> Option<i64> {
        self.is_enabled().then(|| self.due_time_in_ms().wrapping_sub(self.dispatcher().now()))
    }

    /// Starts the timer with another time until its first tick than its interval.
    pub fn start_after(&self, time_in_ms: i64) {
        self.start();
        self.shift_due_time(time_in_ms.wrapping_sub(self.interval().as_millis() as i64));
        self.dispatcher().update_timer_due_time(self);
    }
}

#[cfg(test)]
mod tests {
    use super::super::i_dispatcher_impl::{DetachedDispatcherImpl, DispatcherImplEvent, IDispatcherSignal};
    use super::super::dispatcher_priority_queue::{chain_index, QueueWords, IS_FIRST, IS_TAKEN};
    use super::*;
    use std::collections::{HashMap, VecDeque};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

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
        assert_eq!(timer.time_left(), None);
        timer.set_interval(std::time::Duration::from_secs(1000));
        timer.start_after(5_000);
        assert!(timer.time_left().is_some_and(|left| (4_000..=5_000).contains(&left)));
        timer.stop();
        assert_eq!(timer.time_left(), None);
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
        posts: AtomicUsize,
        wakes: AtomicUsize,
        turns: AtomicUsize,
        run: fn(&Binding, u32),
    }

    impl Binding {
        fn new(dispatcher: &Arc<Dispatcher>, run: fn(&Binding, u32)) -> Arc<Self> {
            let words = dispatcher.queue_words();
            let (jobs, done, posts, wakes, turns) = Default::default();
            let binding = Arc::new(Self { dispatcher: dispatcher.clone(), words, jobs, done, posts, wakes, turns, run });
            dispatcher.set_turn_host(Some(binding.clone()));
            binding
        }

        fn post(&self, priority: DispatcherPriority, job: u32) {
            let mut jobs = self.jobs.lock().unwrap();
            jobs.entry(priority.value()).or_default().push_back(job);
            if !self.words.join(chain_index(priority)) {
                self.posts.fetch_add(1, Ordering::Relaxed);
                self.dispatcher.post_turn(priority);
            } else if self.words.calls.load(Ordering::Acquire) >> chain_index(priority) & 1 == 0 {
                self.wakes.fetch_add(1, Ordering::Relaxed);
                self.dispatcher.wake();
            }
        }
    }

    impl TurnHost for Binding {
        fn turn(&self, priority: DispatcherPriority) {
            self.turns.fetch_add(1, Ordering::Relaxed);
            loop {
                let job = self.jobs.lock().unwrap().get_mut(&priority.value()).and_then(VecDeque::pop_front).expect("a job for each turn");
                self.done.lock().unwrap().push((priority, job));
                (self.run)(self, job);
                let turns = &self.words.turns[chain_index(priority)];
                let seen = turns.load(Ordering::Acquire);
                let is_next = seen & !IS_TAKEN > IS_FIRST
                    && self.words.goes_on.load(Ordering::Relaxed) != 0
                    && 31 - self.words.waiting.load(Ordering::Acquire).leading_zeros() as usize == chain_index(priority);
                if !is_next || turns.compare_exchange(seen, (seen - 1) | IS_TAKEN, Ordering::AcqRel, Ordering::Acquire).is_err() {
                    return;
                }
            }
        }
    }

    const HIGH: DispatcherPriority = DispatcherPriority::NORMAL;
    const LOW: DispatcherPriority = DispatcherPriority::BACKGROUND;

    #[test]
    fn jobs_of_two_priorities_in_turns_are_a_call_for_each_priority() {
        let _scope = Dispatcher::unit_test_scope();
        let dispatcher = Dispatcher::of_this_thread();
        let binding = Binding::new(&dispatcher, |_, _| {});
        for job in 0..100 {
            binding.post(if job % 2 == 0 { HIGH } else { LOW }, job);
        }
        dispatcher.run_jobs(None);
        let expected: Vec<_> = (0..100).step_by(2).map(|job| (HIGH, job)).chain((1..100).step_by(2).map(|job| (LOW, job))).collect();
        assert_eq!(*binding.done.lock().unwrap(), expected);
        assert_eq!((binding.posts.load(Ordering::Relaxed), binding.turns.load(Ordering::Relaxed)), (2, 2));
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
        assert_eq!((binding.posts.load(Ordering::Relaxed), binding.wakes.load(Ordering::Relaxed), binding.turns.load(Ordering::Relaxed)), (1, 0, 1));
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
        assert_eq!((binding.posts.load(Ordering::Relaxed), binding.wakes.load(Ordering::Relaxed)), (1, 2));
        SYSTEM.set(None);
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
        assert!(binding.posts.load(Ordering::Relaxed) <= done.len());
    }
}

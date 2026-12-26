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
    use super::super::i_dispatcher_impl::DetachedDispatcherImpl;
    use super::*;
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
}

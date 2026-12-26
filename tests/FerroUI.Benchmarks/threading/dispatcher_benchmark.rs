//! What the queue of the dispatcher costs a program: jobs that are posted and run, in one priority
//! and in two, jobs that are awaited, a future that lets others go first, and a timer that is
//! started and stopped.

use crate::harness::Registry;
use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

/// The jobs of one invocation, so that the look for the next one counts and not the way in.
const JOBS: usize = 10;

pub struct DispatcherBenchmark {
    dispatcher: Arc<Dispatcher>,
    ran: Rc<Cell<usize>>,
    timer: Rc<DispatcherTimer>,
}

impl DispatcherBenchmark {
    pub fn new() -> Self {
        let dispatcher = Dispatcher::current_dispatcher();
        let timer = DispatcherTimer::with_interval(Duration::from_secs(60), DispatcherPriority::BACKGROUND, &dispatcher);
        Self { dispatcher, ran: Rc::default(), timer }
    }

    fn post(&self, priority: DispatcherPriority) {
        let ran = self.ran.clone();
        self.dispatcher.post_local(move || ran.set(ran.get() + 1), priority);
    }

    /// Runs what is queued, and says how many jobs that were.
    fn run(&self) -> usize {
        self.dispatcher.run_jobs(None);
        self.ran.take()
    }

    pub fn a_job(&self) -> usize {
        self.post(DispatcherPriority::NORMAL);
        self.run()
    }

    pub fn jobs_of_one_priority(&self) -> usize {
        for _ in 0..JOBS {
            self.post(DispatcherPriority::NORMAL);
        }
        self.run()
    }

    pub fn jobs_of_two_priorities_in_turns(&self) -> usize {
        for i in 0..JOBS {
            self.post(if i % 2 == 0 { DispatcherPriority::NORMAL } else { DispatcherPriority::BACKGROUND });
        }
        self.run()
    }

    /// Each job is posted when the one before has run.
    pub fn jobs_that_are_awaited(&self) -> usize {
        let (dispatcher, ran) = (self.dispatcher.clone(), self.ran.clone());
        self.dispatcher.spawn_local(async move {
            for _ in 0..JOBS {
                let done = dispatcher.invoke_async_local(|| 1).await.unwrap_or(0);
                ran.set(ran.get() + done);
            }
        });
        self.run()
    }

    pub fn a_future_that_lets_others_go_first(&self) -> usize {
        let ran = self.ran.clone();
        self.dispatcher.spawn_local(async move {
            for _ in 0..JOBS {
                Dispatcher::yield_with_priority(DispatcherPriority::BACKGROUND).await;
                ran.set(ran.get() + 1);
            }
        });
        self.run()
    }

    pub fn a_timer_started_and_stopped(&self) -> bool {
        self.timer.start();
        self.timer.stop();
        self.timer.is_enabled()
    }
}

impl Default for DispatcherBenchmark {
    fn default() -> Self {
        Self::new()
    }
}

pub fn register(registry: &mut Registry) {
    let mut class = registry.class("threading", "DispatcherBenchmark");
    class.benchmark("a_job", "", DispatcherBenchmark::new, |b| b.a_job());
    class.benchmark("jobs_of_one_priority", "", DispatcherBenchmark::new, |b| b.jobs_of_one_priority()).operations_per_invoke(JOBS as u32);
    class
        .benchmark("jobs_of_two_priorities_in_turns", "", DispatcherBenchmark::new, |b| b.jobs_of_two_priorities_in_turns())
        .operations_per_invoke(JOBS as u32);
    class
        .benchmark("jobs_that_are_awaited", "", DispatcherBenchmark::new, |b| b.jobs_that_are_awaited())
        .operations_per_invoke(JOBS as u32);
    class
        .benchmark("a_future_that_lets_others_go_first", "", DispatcherBenchmark::new, |b| {
            b.a_future_that_lets_others_go_first()
        })
        .operations_per_invoke(JOBS as u32);
    class.benchmark("a_timer_started_and_stopped", "", DispatcherBenchmark::new, |b| b.a_timer_started_and_stopped());
}

#[cfg(test)]
mod tests {
    use super::{DispatcherBenchmark, JOBS};

    #[test]
    fn dispatcher_benchmark() {
        crate::harness::smoke_class(super::register, "DispatcherBenchmark");
    }

    /// A benchmark whose jobs do not run would be a fast one.
    #[test]
    fn each_invocation_runs_all_of_its_jobs() {
        let b = DispatcherBenchmark::new();
        assert_eq!(b.a_job(), 1);
        assert_eq!(b.jobs_of_one_priority(), JOBS);
        assert_eq!(b.jobs_of_two_priorities_in_turns(), JOBS);
        assert_eq!(b.jobs_that_are_awaited(), JOBS);
        assert_eq!(b.a_future_that_lets_others_go_first(), JOBS);
    }
}

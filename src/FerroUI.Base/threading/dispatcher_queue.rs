use std::sync::atomic::Ordering;
use std::sync::Arc;

use super::dispatcher::DispatcherState;
use super::dispatcher_operation::OperationCore;
#[cfg(feature = "language-binding")]
use super::dispatcher_priority_queue::{chain_index, QueueWords};
use super::{CancellationToken, Dispatcher, DispatcherOperationStatus, DispatcherPriority, IDispatcherImpl};

impl Dispatcher {
    pub(crate) const MAXIMUM_INPUT_STARVATION_TIME_IN_FALLBACK_MODE: i64 = 50;
    pub(crate) const MAXIMUM_INPUT_STARVATION_TIME_IN_EXPLICIT_PROCESSING_EXPLICIT_MODE: i64 = 50;

    pub(crate) fn request_background_processing_locked(&self, st: &mut DispatcherState) {
        // Dispatcher thread only.
        let Some(impl_) = self.local_impl() else {
            return;
        };
        if let Some(background) = impl_.as_explicit_background_processing() {
            if st.explicit_background_processing_requested {
                return;
            }
            st.explicit_background_processing_requested = true;
            Self::say_who_is_called(st);
            background.request_background_processing();
        } else if st.due_time_for_background_processing.is_none() {
            st.due_time_for_background_processing = Some(impl_.now() + 1);
            Self::say_who_is_called(st);
            self.update_os_timer_locked(st);
        }
    }

    /// Says a language binding for which jobs the platform is asked to call ([`QueueWords::calls`]).
    #[inline]
    fn say_who_is_called(st: &DispatcherState) {
        #[cfg(feature = "language-binding")]
        st.queue.set_calls(if st.signaled {
            DispatcherPriority::MAX_VALUE
        } else if st.explicit_background_processing_requested || st.due_time_for_background_processing.is_some() {
            DispatcherPriority::INPUT
        } else {
            DispatcherPriority::INVALID
        });
        #[cfg(not(feature = "language-binding"))]
        let _ = st;
    }

    pub(crate) fn on_ready_for_explicit_background_processing(&self) {
        crate::count_activity!(turns);
        self.lock().explicit_background_processing_requested = false;
        self.execute_jobs_core(true);
    }

    /// Force-runs all dispatcher operations ignoring any pending OS events,
    /// use with caution.
    ///
    /// `None` runs every active job.
    pub fn run_jobs(&self, priority: Option<DispatcherPriority>) {
        self.run_jobs_with_cancellation(priority, &CancellationToken::none());
    }

    pub(crate) fn run_jobs_with_cancellation(
        &self,
        priority: Option<DispatcherPriority>,
        cancellation_token: &CancellationToken,
    ) {
        self.run_jobs_while(priority, || !cancellation_token.is_cancelled());
    }

    /// Runs the jobs down to a priority as long as `goes_on` says so before each one: a language binding ends this where one of its own jobs failed.
    #[doc(hidden)]
    pub fn run_jobs_while(&self, priority: Option<DispatcherPriority>, goes_on: impl Fn() -> bool) {
        if self.lock().disabled_processing_count > 0 {
            crate::refuse!(State, return, "Cannot perform this operation while dispatcher processing is suspended.");
        }

        let mut priority = priority.unwrap_or(DispatcherPriority::MINIMUM_ACTIVE_VALUE);
        if priority < DispatcherPriority::MINIMUM_ACTIVE_VALUE {
            priority = DispatcherPriority::MINIMUM_ACTIVE_VALUE;
        }
        loop {
            // The look comes first: an item whose last turn has run goes with it, also where nothing else runs.
            let job = self.lock().queue.peek();
            let Some(job) = job.filter(|_| goes_on()) else {
                return;
            };
            if job.priority() < priority {
                return;
            }
            // Nobody asks for input here.
            #[cfg(feature = "language-binding")]
            if job.is_turns() {
                self.execute_turn(&job, priority);
                continue;
            }
            self.execute_job(&job);
        }
    }

    pub(crate) fn execute_job(&self, job: &Arc<OperationCore>) {
        #[cfg(feature = "language-binding")]
        if job.is_turns() {
            return self.execute_turn(job, DispatcherPriority::DEFAULT);
        }
        self.end_row();
        let dead_local_operations = {
            let mut st = self.lock();
            if job.status() != DispatcherOperationStatus::Pending {
                return;
            }

            st.queue.remove_item(job);
            job.set_status(DispatcherOperationStatus::Executing);
            std::mem::take(&mut st.dead_local_operations)
        };
        for operation_id in dead_local_operations {
            self.discard_local_operation(operation_id);
        }

        job.execute();
        // The backend might be firing timers with a low priority,
        // so we manually check if our high priority timers are due for execution
        self.promote_timers();
    }

    /// Runs one turn of an item. The host keeps what fails in it, and calls back for nothing else, so there is no panic to filter. A turn with a priority below
    /// `lowest` does not follow at once, and none follows such a one: the platform is asked for input before it, or it is not to run now.
    #[cfg(feature = "language-binding")]
    fn execute_turn(&self, item: &Arc<OperationCore>, lowest: DispatcherPriority) {
        // The item may have its next use, with another priority, as soon as its last turn is taken.
        let priority = item.priority();
        let (dead_local_operations, host) = {
            let mut st = self.lock();
            // One that was added after the end does not run.
            if st.has_shutdown_finished {
                st.queue.remove_item(item);
                return;
            }
            if !st.queue.take_turn(item) {
                return;
            }
            let goes_on = priority >= lowest
                && !st.waits_for_timers
                && !self.has_shutdown_started()
                && !st.turn_host.as_ref().is_some_and(|host| host.is_beside());
            self.words.until.store(0, Ordering::Relaxed);
            self.words.lowest.store(chain_index(lowest) as u32, Ordering::Relaxed);
            self.words.goes_on.store(if !goes_on { 0 } else if st.due_time_found { 1 } else { 2 }, Ordering::Relaxed);
            (std::mem::take(&mut st.dead_local_operations), st.turn_host.clone())
        };
        for operation_id in dead_local_operations {
            self.discard_local_operation(operation_id);
        }
        if let Some(host) = host {
            let _restore = self.enter_job(priority);
            host.turn(priority);
            // Another one of the row may have had another priority.
            if Self::current_priority() != Some(priority) {
                Self::set_current_priority(Some(priority));
            }
        }
        // Where this was within another turn, that one is followed by a look at the queue.
        self.end_row();
        self.promote_timers();
    }

    /// The turn of a language binding that runs is not followed by another one at once ([`QueueWords::goes_on`]).
    #[inline]
    pub(crate) fn end_row(&self) {
        #[cfg(feature = "language-binding")]
        self.words.goes_on.store(0, Ordering::Relaxed);
    }

    /// Queues a turn of the host ([`set_turn_host`](Self::set_turn_host)): a job the host keeps. Any thread. The host does it without this where the number
    /// of its priority has room ([`QueueWords::turns`]).
    #[cfg(feature = "language-binding")]
    #[doc(hidden)]
    pub fn post_turn(&self, priority: DispatcherPriority) {
        let mut st = self.lock();
        if !st.has_shutdown_finished {
            st.queue.enqueue_turn(priority);
            self.request_processing_locked(&mut st);
        }
    }

    pub(crate) fn signaled(&self) {
        crate::count_activity!(turns);
        self.lock().signaled = false;

        self.execute_jobs_core(false);
    }

    pub(crate) fn execute_jobs_core(&self, from_explicit_background_processing_callback: bool) {
        let mut background_job_execution_started_at: Option<i64> = None;
        // The platform has called: who adds a turn from now on asks it again.
        #[cfg(feature = "language-binding")]
        Self::say_who_is_called(&self.lock());
        loop {
            let (job, maximum_input_starvation_time) = {
                let mut st = self.lock();
                (st.queue.peek(), st.maximum_input_starvation_time)
            };
            let Some(impl_) = self.local_impl() else {
                return;
            };

            let Some(job) = job else {
                return;
            };
            if job.priority() < DispatcherPriority::MINIMUM_ACTIVE_VALUE {
                return;
            }

            let pending_input = impl_.as_pending_input().filter(|pending| pending.can_query_pending_input());

            // We don't stop for executing jobs queued with >Input priority
            if job.priority() > DispatcherPriority::INPUT {
                self.execute_job(&job);
            }
            // If platform supports pending input query, ask the platform if we can continue running low priority jobs
            else if let Some(pending_input) = pending_input {
                if !pending_input.has_pending_input() {
                    self.execute_job(&job);
                } else {
                    self.request_background_processing_locked(&mut self.lock());
                    return;
                }
            }
            // We can't ask if the implementation has pending input, so we should let it to call us back
            // Once it thinks that input is handled
            else if impl_.as_explicit_background_processing().is_some()
                && !from_explicit_background_processing_callback
            {
                self.request_background_processing_locked(&mut self.lock());
                return;
            }
            // We can't check if there is pending input, but still need to enforce interactivity
            // so we stop processing background jobs after some timeout and start a timer to continue later
            else {
                let started_at = *background_job_execution_started_at.get_or_insert_with(|| impl_.now());

                if impl_.now() - started_at > maximum_input_starvation_time {
                    self.request_background_processing_locked(&mut self.lock());
                    return;
                } else {
                    self.execute_job(&job);
                }
            }

            // Yield after each job once shutdown has started, so frames that were asked to exit
            // can unwind before the next job runs; shutdown_impl then aborts whatever is left
            if self.has_shutdown_started() {
                // Dispatcher thread
                let has_shutdown_finished = self.lock().has_shutdown_finished;
                if !has_shutdown_finished && self.has_jobs_with_priority(DispatcherPriority::MINIMUM_ACTIVE_VALUE) {
                    self.request_processing();
                }
                return;
            }
        }
    }

    pub(crate) fn request_processing(&self) -> bool {
        self.request_processing_locked(&mut self.lock())
    }

    pub(crate) fn request_processing_locked(&self, st: &mut DispatcherState) -> bool {
        if !self.check_access() {
            Self::request_foreground_processing_locked(st, None);
            return true;
        }

        let impl_ = self.local_impl();
        if st.queue.max_priority() <= DispatcherPriority::INPUT {
            let can_run_now = impl_
                .as_ref()
                .and_then(|impl_| impl_.as_pending_input())
                .is_some_and(|pending| pending.can_query_pending_input() && !pending.has_pending_input());
            if can_run_now {
                Self::request_foreground_processing_locked(st, impl_.as_deref());
            } else {
                self.request_background_processing_locked(st);
            }
        } else {
            Self::request_foreground_processing_locked(st, impl_.as_deref());
        }
        true
    }

    /// `impl_` is the platform implementation when called on the dispatcher
    /// thread; other threads go through the thread-safe signal.
    fn request_foreground_processing_locked(st: &mut DispatcherState, impl_: Option<&dyn IDispatcherImpl>) {
        if !st.signaled {
            st.signaled = true;
            Self::say_who_is_called(st);
            match impl_ {
                Some(impl_) => impl_.signal(),
                None => st.signal.signal(),
            }
        }
    }

    pub(crate) fn abort(&self, operation: &Arc<OperationCore>) -> bool {
        let mut st = self.lock();
        if operation.status() != DispatcherOperationStatus::Pending {
            return false;
        }
        st.queue.remove_item(operation);
        operation.set_status(DispatcherOperationStatus::Aborted);
        true
    }

    /// Returns whether or not the priority was set.
    pub(crate) fn set_priority(&self, operation: &Arc<OperationCore>, priority: DispatcherPriority) -> bool {
        let mut notify = false;

        let mut st = self.lock();
        operation.store_priority(priority);
        if operation.is_queued() {
            st.queue.change_item_priority(operation, priority);
            notify = true;

            // Make sure we will wake up to process this operation.
            self.request_processing_locked(&mut st);
        }
        notify
    }

    /// What a language binding reads of the queue without a call and without the lock. A job another thread queues at that moment is seen or not, as with it.
    #[cfg(feature = "language-binding")]
    #[doc(hidden)]
    pub fn queue_words(&self) -> Arc<QueueWords> {
        self.words.clone()
    }

    /// Whether a job with at least the given priority is queued.
    pub fn has_jobs_with_priority(&self, priority: DispatcherPriority) -> bool {
        self.lock().queue.max_priority() >= priority
    }

    /// Gets all pending jobs, in arrival order, without removing them.
    ///
    /// Only use between unit tests!
    #[allow(dead_code)]
    pub(crate) fn get_jobs(&self) -> Vec<Arc<OperationCore>> {
        self.lock().queue.peek_all()
    }

    /// Clears all pending jobs.
    ///
    /// Only use between unit tests!
    #[allow(dead_code)]
    pub(crate) fn clear_jobs(&self) {
        let jobs = self.lock().queue.clear();
        // Released outside of the lock.
        drop(jobs);
    }

    pub(crate) fn has_shutdown_started(&self) -> bool {
        self.has_shutdown_started.load(Ordering::SeqCst)
    }
}

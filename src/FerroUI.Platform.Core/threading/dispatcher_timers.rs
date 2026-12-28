use ferroui_system::collections::SharedSort;
use std::cmp::Reverse;
use std::rc::Rc;

use super::dispatcher::{DispatcherLocal, DispatcherState};
use super::{Dispatcher, DispatcherPriority, DispatcherTimer};

fn next_timer_generation(local: &DispatcherLocal) -> u64 {
    let gen = local.next_timer_gen.get();
    local.next_timer_gen.set(gen.wrapping_add(1).max(1));
    gen
}

fn pop_stale_heap_entries(local: &DispatcherLocal) {
    let timers = local.timers.borrow();
    let mut heap = local.timer_heap.borrow_mut();
    while let Some(&Reverse((_, gen, ptr))) = heap.peek() {
        if timers.get(&ptr).is_some_and(|(cur_gen, _)| *cur_gen == gen) {
            break;
        }
        heap.pop();
    }
}

/// Puts a timer in the heap. Its entry of before stays there until it is the first one, which for a due time that is far away is long: a timer that
/// is started anew with every input would leave one each time. So those of before are taken out when they are more than the timers.
fn push_heap_entry(local: &DispatcherLocal, entry: (i64, u64, usize)) {
    let mut heap = local.timer_heap.borrow_mut();
    heap.push(Reverse(entry));
    let timers = local.timers.borrow();
    if heap.len() > 2 * timers.len() + 64 {
        heap.retain(|Reverse((_, gen, ptr))| timers.get(ptr).is_some_and(|(cur_gen, _)| cur_gen == gen));
    }
}

impl Dispatcher {
    /// The current time of the platform implementation, in milliseconds.
    ///
    /// Dispatcher thread only; a dispatcher that has been reset reports 0.
    pub fn now(&self) -> i64 {
        self.verify_access();
        self.local_impl().map_or(0, |impl_| impl_.now())
    }

    pub(crate) fn update_os_timer(&self) {
        self.update_os_timer_locked(&mut self.lock());
    }

    pub(crate) fn update_os_timer_locked(&self, st: &mut DispatcherState) {
        self.verify_access();
        let next_due_time = match (st.due_time_for_timers, st.due_time_for_background_processing) {
            (Some(timers), Some(background)) => Some(timers.min(background)),
            (timers, background) => timers.or(background),
        };
        if st.os_timer_set_to == next_due_time {
            return;
        }

        st.os_timer_set_to = next_due_time;
        if let Some(impl_) = self.local_impl() {
            impl_.update_timer(next_due_time);
        }
    }

    pub(crate) fn reschedule_timers(&self) {
        if !self.check_access() {
            let dispatcher = self.to_arc();
            self.post(move || dispatcher.reschedule_timers(), DispatcherPriority::SEND);
            return;
        }

        let local = self.try_local();
        let mut st = self.lock();
        if !st.has_shutdown_finished {
            let old_due_time_found = st.due_time_found;
            let old_due_time_in_ticks = st.due_time_in_ms;
            st.due_time_found = false;
            st.due_time_in_ms = 0;

            if let Some(local) = &local {
                pop_stale_heap_entries(local);
                if let Some(&Reverse((due, _, _))) = local.timer_heap.borrow().peek() {
                    st.due_time_found = true;
                    st.due_time_in_ms = due;
                }
            }

            if st.due_time_found {
                if st.due_time_for_timers.is_none()
                    || !old_due_time_found
                    || old_due_time_in_ticks != st.due_time_in_ms
                {
                    self.end_row();
                    st.due_time_for_timers = Some(st.due_time_in_ms);
                    self.update_os_timer_locked(&mut st);
                }
            } else if old_due_time_found {
                st.due_time_for_timers = None;
                self.update_os_timer_locked(&mut st);
            }
        }
    }

    pub(crate) fn add_timer(&self, timer: &Rc<DispatcherTimer>) {
        if let Some(local) = self.try_local() {
            if !self.lock().has_shutdown_finished {
                let ptr = Rc::as_ptr(timer) as usize;
                let gen = next_timer_generation(&local);
                local.timers.borrow_mut().insert(ptr, (gen, timer.clone()));
                push_heap_entry(&local, (timer.due_time_in_ms(), gen, ptr));
            }
        }

        self.reschedule_timers();
    }

    pub(crate) fn update_timer_due_time(&self, timer: &DispatcherTimer) {
        if let Some(local) = self.try_local() {
            if !self.lock().has_shutdown_finished {
                let ptr = (timer as *const DispatcherTimer) as usize;
                let gen = next_timer_generation(&local);
                let is_active = match local.timers.borrow_mut().get_mut(&ptr) {
                    Some((cur_gen, _)) => {
                        *cur_gen = gen;
                        true
                    }
                    None => false,
                };
                if is_active {
                    push_heap_entry(&local, (timer.due_time_in_ms(), gen, ptr));
                }
            }
        }

        self.reschedule_timers();
    }

    pub(crate) fn shift_timers_and_rebuild_heap(local: &DispatcherLocal, shift: i64) {
        let mut heap = local.timer_heap.borrow_mut();
        heap.clear();
        let mut timers = local.timers.borrow_mut();
        for (&ptr, (cur_gen, timer)) in timers.iter_mut() {
            timer.shift_due_time(shift);
            let gen = next_timer_generation(local);
            *cur_gen = gen;
            heap.push(Reverse((timer.due_time_in_ms(), gen, ptr)));
        }
    }

    #[doc(hidden)]
    pub fn remove_timer(&self, timer: &DispatcherTimer) {
        if let Some(local) = self.try_local() {
            if !self.lock().has_shutdown_finished {
                let ptr = (timer as *const DispatcherTimer) as usize;
                let removed = local.timers.borrow_mut().remove(&ptr);
                drop(removed);
            }
        }

        self.reschedule_timers();
    }

    pub(crate) fn on_os_timer(&self) {
        crate::count_activity!(timers);
        let need_to_promote_timers;
        let need_to_process_queue;
        {
            let Some(impl_) = self.local_impl() else {
                return;
            };
            let mut st = self.lock();
            impl_.update_timer(None);
            st.os_timer_set_to = None;
            let now = impl_.now();
            need_to_promote_timers = st.due_time_for_timers.is_some_and(|due| due <= now);
            if need_to_promote_timers {
                st.due_time_for_timers = None;
            }
            need_to_process_queue = st.due_time_for_background_processing.is_some_and(|due| due <= now);
            if need_to_process_queue {
                st.due_time_for_background_processing = None;
            }
        }

        if need_to_promote_timers {
            self.promote_timers();
        }
        if need_to_process_queue {
            self.execute_jobs_core(false);
        }
        self.update_os_timer();
    }

    pub(crate) fn promote_timers(&self) {
        let Some(local) = self.try_local() else {
            return;
        };
        #[cfg(feature = "language-binding")]
        if local.passes_timers.take() {
            return;
        }
        #[cfg(feature = "language-binding")]
        self.take_what_waits_for_timers(&local);
        if local.timers.borrow().is_empty() {
            let st = self.lock();
            if !st.due_time_found {
                return;
            }
        }

        let current_time_in_ticks = self.now();

        let has_due_timers = {
            let st = self.lock();
            !st.has_shutdown_finished
                && st.due_time_found
                && st.due_time_in_ms.wrapping_sub(current_time_in_ticks) <= 0
        };

        if has_due_timers {
            loop {
                let due_timer = {
                    let mut timers = local.timers.borrow_mut();
                    let mut heap = local.timer_heap.borrow_mut();
                    let mut found = None;
                    while let Some(&Reverse((due, gen, ptr))) = heap.peek() {
                        let is_live = timers.get(&ptr).is_some_and(|(cur_gen, _)| *cur_gen == gen);
                        if !is_live {
                            heap.pop();
                            continue;
                        }
                        if due.wrapping_sub(current_time_in_ticks) <= 0 {
                            heap.pop();
                            if let Some((_, timer)) = timers.remove(&ptr) {
                                found = Some(timer);
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                    found
                };

                match due_timer {
                    Some(timer) => timer.promote(),
                    None => break,
                }
            }
        }

        self.reschedule_timers();
    }

    #[allow(dead_code)]
    #[doc(hidden)]
    pub fn snapshot_timers_for_unit_tests() -> Vec<Rc<DispatcherTimer>> {
        Dispatcher::ui_thread()
            .try_local()
            .map(|local| {
                let mut entries: Vec<(u64, Rc<DispatcherTimer>)> = local
                    .timers
                    .borrow()
                    .values()
                    .map(|(gen, t)| (*gen, t.clone()))
                    .collect();
                entries.sort_shared_by_key(|(gen, _)| *gen);
                entries.into_iter().map(|(_, t)| t).collect()
            })
            .unwrap_or_default()
    }
}

/// Test support for the other crates of the workspace: the reference gives
/// its test assemblies access to the internal timer queue.
impl Dispatcher {
    /// The timers currently scheduled on the dispatcher of this thread.
    #[doc(hidden)]
    pub fn timers_for_unit_tests() -> Vec<Rc<DispatcherTimer>> {
        Self::snapshot_timers_for_unit_tests()
    }

    /// Fires a scheduled timer now, whatever its due time.
    #[doc(hidden)]
    pub fn force_fire_timer_for_unit_tests(timer: &Rc<DispatcherTimer>) {
        timer.promote();
        timer.dispatcher().remove_timer(timer);
        timer.dispatcher().run_jobs(None);
    }
}

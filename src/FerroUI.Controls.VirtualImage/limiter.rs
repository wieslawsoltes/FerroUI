//! Priority-aware async concurrency limiter for image fetch and decode stages.
//!
//! Visible viewport requests (`High`) jump ahead of preload-margin (`Normal`) and
//! background prefetch (`Low`) requests. Canceled waiters are removed cleanly and
//! never leak concurrency permits.

use crate::types::{ImageLoadError, ImageLoadPriority};
use ferroui_system::task::oneshot;
use ferroui_system::threading::{CancellationGuard, CancellationToken};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

struct Waiter {
    id: u64,
    sender: Option<oneshot::Sender<Result<(), ImageLoadError>>>,
    canceled: bool,
    _cancel_guard: Option<CancellationGuard>,
}

struct LimiterState {
    available: usize,
    disposed: bool,
    next_id: u64,
    queues: [VecDeque<Rc<RefCell<Waiter>>>; 3],
}

/// Priority-aware async concurrency limiter.
#[derive(Clone)]
pub struct PriorityLimiter {
    state: Rc<RefCell<LimiterState>>,
}

/// RAII permit acquired from a [`PriorityLimiter`]. Dropping the permit immediately
/// wakes the highest-priority non-canceled waiter or returns the permit to the pool.
pub struct PriorityPermit {
    limiter: Option<PriorityLimiter>,
}

impl Drop for PriorityPermit {
    fn drop(&mut self) {
        if let Some(limiter) = self.limiter.take() {
            limiter.release();
        }
    }
}

impl PriorityLimiter {
    /// Creates a new limiter with `max_concurrency.max(1)` concurrent permits.
    pub fn new(max_concurrency: usize) -> Self {
        Self {
            state: Rc::new(RefCell::new(LimiterState {
                available: max_concurrency.max(1),
                disposed: false,
                next_id: 1,
                queues: [VecDeque::new(), VecDeque::new(), VecDeque::new()],
            })),
        }
    }

    /// Number of immediately available permits.
    pub fn available_permits(&self) -> usize {
        self.state.borrow().available
    }

    /// Number of queued waiters across all priorities.
    pub fn waiting_count(&self) -> usize {
        let state = self.state.borrow();
        state.queues.iter().map(VecDeque::len).sum()
    }

    /// Acquires a permit at `priority`, honoring `cancellation_token`.
    pub async fn enter(
        &self,
        priority: ImageLoadPriority,
        cancellation_token: &CancellationToken,
    ) -> Result<PriorityPermit, ImageLoadError> {
        if cancellation_token.is_cancelled() {
            return Err(ImageLoadError::Canceled);
        }

        let rx = {
            let mut state = self.state.borrow_mut();
            if state.disposed {
                return Err(ImageLoadError::Disposed);
            }
            if state.available > 0 {
                state.available -= 1;
                return Ok(PriorityPermit { limiter: Some(self.clone()) });
            }

            let id = state.next_id;
            state.next_id = state.next_id.wrapping_add(1);
            let (tx, rx) = oneshot::channel();
            let waiter = Rc::new(RefCell::new(Waiter {
                id,
                sender: Some(tx),
                canceled: false,
                _cancel_guard: None,
            }));

            let bucket = priority.bucket_index();
            state.queues[bucket].push_back(waiter.clone());

            if cancellation_token.can_be_cancelled() {
                let state_rc = self.state.clone();
                let waiter_weak = Rc::downgrade(&waiter);
                let guard = cancellation_token.register_local(move || {
                    if let Some(waiter_rc) = waiter_weak.upgrade() {
                        let tx_opt = {
                            let mut w = waiter_rc.borrow_mut();
                            if w.canceled || w.sender.is_none() {
                                None
                            } else {
                                w.canceled = true;
                                w.sender.take()
                            }
                        };
                        if let Some(tx) = tx_opt {
                            if let Ok(mut st) = state_rc.try_borrow_mut() {
                                st.queues[bucket].retain(|entry| entry.borrow().id != id);
                            }
                            let _ = tx.send(Err(ImageLoadError::Canceled));
                        }
                    }
                });
                waiter.borrow_mut()._cancel_guard = Some(guard);
            }

            rx
        };

        match rx.await {
            Ok(Ok(())) => {
                if cancellation_token.is_cancelled() {
                    // Return the permit immediately if canceled just as it was granted.
                    self.release();
                    return Err(ImageLoadError::Canceled);
                }
                Ok(PriorityPermit { limiter: Some(self.clone()) })
            }
            Ok(Err(err)) => Err(err),
            Err(_) => Err(ImageLoadError::Canceled),
        }
    }

    fn release(&self) {
        let granted_sender = {
            let mut state = self.state.borrow_mut();
            if state.disposed {
                return;
            }
            let mut next_sender = None;
            for bucket in (0..3).rev() {
                while let Some(waiter) = state.queues[bucket].pop_front() {
                    let mut w = waiter.borrow_mut();
                    if w.canceled {
                        continue;
                    }
                    if let Some(tx) = w.sender.take() {
                        w._cancel_guard = None;
                        next_sender = Some(tx);
                        break;
                    }
                }
                if next_sender.is_some() {
                    break;
                }
            }
            if next_sender.is_none() {
                state.available += 1;
            }
            next_sender
        };

        if let Some(tx) = granted_sender {
            if tx.send(Ok(())).is_err() {
                // Waiter future was dropped before polling: return permit to pool.
                self.release();
            }
        }
    }

    /// Marks the limiter disposed and fails all queued waiters with [`ImageLoadError::Disposed`].
    pub fn dispose(&self) {
        let mut to_fail = Vec::new();
        {
            let mut state = self.state.borrow_mut();
            if state.disposed {
                return;
            }
            state.disposed = true;
            for queue in &mut state.queues {
                while let Some(waiter) = queue.pop_front() {
                    let mut w = waiter.borrow_mut();
                    w.canceled = true;
                    w._cancel_guard = None;
                    if let Some(tx) = w.sender.take() {
                        to_fail.push(tx);
                    }
                }
            }
        }
        for tx in to_fail {
            let _ = tx.send(Err(ImageLoadError::Disposed));
        }
    }
}

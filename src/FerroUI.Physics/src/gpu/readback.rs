//! Reusable asynchronous mapping state shared by the particle and rigid solvers.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// Failure while retrieving a submitted GPU snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum GpuReadbackError {
    /// The device could not be polled, for example after device loss.
    DevicePollingFailed,
    /// A staging buffer could not be mapped or its mapped view was unavailable.
    BufferMappingFailed,
}

impl std::fmt::Display for GpuReadbackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::DevicePollingFailed => "GPU device polling failed during readback",
            Self::BufferMappingFailed => "GPU staging-buffer mapping failed during readback",
        })
    }
}

impl std::error::Error for GpuReadbackError {}

/// Progress of a single requested GPU snapshot. A successful poll copies all
/// records to the caller and consumes the request; later polls return `Idle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuReadbackStatus {
    Idle,
    Pending,
    Ready { count: usize },
    Failed(GpuReadbackError),
}

const FIRST_READY: usize = 1;
const SECOND_READY: usize = 2;
const MAP_FAILED: usize = 4;
const FLAGS: usize = FIRST_READY | SECOND_READY | MAP_FAILED;
const GENERATION_STEP: usize = FLAGS + 1;

/// Completion bits and generation occupy one atomic word so an old callback
/// cannot race cancellation and set a success/failure bit on a newer request.
struct Completion {
    word: Arc<AtomicUsize>,
    generation: usize,
}

impl Completion {
    fn new() -> Self {
        Self {
            word: Arc::new(AtomicUsize::new(0)),
            generation: 0,
        }
    }

    fn advance(&mut self) {
        if let Some(next) = self.generation.checked_add(GENERATION_STEP) {
            self.generation = next;
            self.word.store(next, Ordering::Release);
        } else {
            // Even after counter exhaustion an outstanding callback keeps its
            // old allocation, so it can never target this fresh signal.
            self.word = Arc::new(AtomicUsize::new(0));
            self.generation = 0;
        }
    }

    fn callback(
        &self,
        ready_bit: usize,
    ) -> impl FnOnce(Result<(), wgpu::BufferAsyncError>) + Send + 'static {
        let word = Arc::clone(&self.word);
        let generation = self.generation;
        move |result| {
            let bit = if result.is_ok() {
                ready_bit
            } else {
                MAP_FAILED
            };
            let mut current = word.load(Ordering::Acquire);
            while current & !FLAGS == generation {
                match word.compare_exchange_weak(
                    current,
                    current | bit,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                ) {
                    Ok(_) => break,
                    Err(observed) => current = observed,
                }
            }
        }
    }
}

pub(super) struct ReadbackRequest {
    pub count: usize,
    pub first: (wgpu::Buffer, u64),
    pub second: Option<(wgpu::Buffer, u64)>,
}

pub(super) struct ReadbackState {
    completion: Completion,
    request: Option<ReadbackRequest>,
    poll_error: Option<GpuReadbackError>,
}

impl ReadbackState {
    pub fn new() -> Self {
        Self {
            completion: Completion::new(),
            request: None,
            poll_error: None,
        }
    }

    pub fn is_active(&self) -> bool {
        self.request.is_some()
    }

    pub fn request(&self) -> Option<&ReadbackRequest> {
        self.request.as_ref()
    }

    /// All copies using these buffers must have been submitted before mapping.
    pub fn begin(
        &mut self,
        count: usize,
        first: (wgpu::Buffer, u64),
        second: Option<(wgpu::Buffer, u64)>,
    ) {
        debug_assert!(!self.is_active());
        self.completion.advance();
        self.poll_error = None;
        self.request = Some(ReadbackRequest {
            count,
            first,
            second,
        });
        let request = self.request.as_ref().unwrap();
        if count == 0 {
            self.completion
                .word
                .fetch_or(FIRST_READY | SECOND_READY, Ordering::Release);
            return;
        }
        request
            .first
            .0
            .slice(0..request.first.1)
            .map_async(wgpu::MapMode::Read, self.completion.callback(FIRST_READY));
        if let Some((buffer, bytes)) = &request.second {
            buffer
                .slice(0..*bytes)
                .map_async(wgpu::MapMode::Read, self.completion.callback(SECOND_READY));
        }
    }

    pub fn status(&self) -> GpuReadbackStatus {
        let Some(request) = &self.request else {
            return GpuReadbackStatus::Idle;
        };
        if let Some(error) = self.poll_error {
            return GpuReadbackStatus::Failed(error);
        }
        let flags = self.completion.word.load(Ordering::Acquire) & FLAGS;
        if flags & MAP_FAILED != 0 {
            return GpuReadbackStatus::Failed(GpuReadbackError::BufferMappingFailed);
        }
        let required = FIRST_READY
            | if request.second.is_some() {
                SECOND_READY
            } else {
                0
            };
        if flags & required == required {
            GpuReadbackStatus::Ready {
                count: request.count,
            }
        } else {
            GpuReadbackStatus::Pending
        }
    }

    pub fn poll(&mut self, device: &wgpu::Device, wait: bool) -> GpuReadbackStatus {
        if self.status() == GpuReadbackStatus::Pending {
            let poll_type = if wait {
                wgpu::PollType::wait_indefinitely()
            } else {
                wgpu::PollType::Poll
            };
            if device.poll(poll_type).is_err() {
                self.poll_error = Some(GpuReadbackError::DevicePollingFailed);
            }
        }
        self.status()
    }

    fn take_request(&mut self) -> Option<ReadbackRequest> {
        let request = self.request.take()?;
        // Invalidate callbacks before unmapping, which may trigger them.
        self.completion.advance();
        self.poll_error = None;
        Some(request)
    }

    /// Completes a successful copy after all mapped views have been dropped.
    /// Unlike cancellation, the caller has proved that both buffers are mapped.
    pub fn complete(&mut self) {
        let Some(request) = self.take_request() else {
            return;
        };
        if request.count != 0 {
            request.first.0.unmap();
            if let Some((buffer, _)) = request.second {
                buffer.unmap();
            }
        }
    }

    /// Returns any retired staging handles so their owner can replace matching
    /// current buffers lazily. Older snapshots may use buffers already replaced
    /// by a resident upload, in which case no further allocation is necessary.
    pub fn cancel(&mut self) -> Option<[Option<wgpu::Buffer>; 2]> {
        let request = self.take_request()?;
        if request.count == 0 {
            return Some([None, None]);
        }
        Some([
            release_or_retire(request.first),
            request.second.and_then(release_or_retire),
        ])
    }
}

fn release_or_retire((buffer, bytes): (wgpu::Buffer, u64)) -> Option<wgpu::Buffer> {
    // wgpu exposes no portable map_state query. A completed mapped view proves
    // that unmap is valid; Pending/Idle failures do not. In particular a failed
    // map can leave wrapper bookkeeping set while the native buffer is Idle.
    if let Ok(view) = buffer.slice(0..bytes).get_mapped_range() {
        drop(view);
        buffer.unmap();
        None
    } else {
        // Destroy is valid for both Pending and Idle, and is idempotent. Never
        // reuse this handle: its failed-map bookkeeping may still be present.
        buffer.destroy();
        Some(buffer)
    }
}

impl Drop for ReadbackState {
    fn drop(&mut self) {
        let _ = self.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_mapping_callbacks_cannot_complete_a_later_request() {
        let mut completion = Completion::new();
        completion.advance();
        let stale_success = completion.callback(FIRST_READY);
        let stale_failure = completion.callback(SECOND_READY);
        completion.advance();
        let current = completion.callback(FIRST_READY);
        stale_success(Ok(()));
        stale_failure(Err(wgpu::BufferAsyncError));
        assert_eq!(completion.word.load(Ordering::Acquire) & FLAGS, 0);
        current(Ok(()));
        assert_eq!(completion.word.load(Ordering::Acquire) & FLAGS, FIRST_READY);
    }

    #[test]
    fn generation_exhaustion_does_not_reuse_a_stale_signal() {
        let mut completion = Completion::new();
        completion.generation = usize::MAX & !FLAGS;
        completion
            .word
            .store(completion.generation, Ordering::Release);
        let stale = completion.callback(FIRST_READY);
        completion.advance();
        stale(Ok(()));
        assert_eq!(completion.word.load(Ordering::Acquire), 0);
    }
}

//! The worker threads of image loading: a few threads, started on the first load that needs
//! one, that read files (and decode images, `decoded_image.rs`) off the UI thread. A list that
//! shows a hundred images queues a hundred jobs, not a hundred threads.

use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock, PoisonError};

type Job = Box<dyn FnOnce() + Send>;

/// The most worker threads: image work is bound by memory and the disk as much as by the CPU,
/// and the UI thread and the render thread need their cores.
const MAX_WORKERS: usize = 4;

struct Pool {
    jobs: Mutex<Sender<Job>>,
}

static POOL: OnceLock<Option<Pool>> = OnceLock::new();

fn start_pool() -> Option<Pool> {
    let (sender, receiver) = channel::<Job>();
    let receiver = std::sync::Arc::new(Mutex::new(receiver));
    let count = std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(2)).clamp(1, MAX_WORKERS);
    let mut started = 0;
    for index in 0..count {
        let receiver = receiver.clone();
        let spawned = std::thread::Builder::new().name(format!("ferroui-image-{index}")).spawn(move || loop {
            let job = receiver.lock().unwrap_or_else(PoisonError::into_inner).recv();
            match job {
                // Boundary (#567): a job is the work of one image; its panic ends that work only,
                // and the image fails when the job's sink is dropped unfinished.
                Ok(job) => {
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                }
                Err(_) => return,
            }
        });
        if spawned.is_ok() {
            started += 1;
        }
    }
    (started > 0).then(|| Pool { jobs: Mutex::new(sender) })
}

/// Runs `job` on a worker thread. Gives the job back when no worker can run it: the target has no
/// threads, or none could be started.
pub(crate) fn run(job: impl FnOnce() + Send + 'static) -> Result<(), Job> {
    let job: Job = Box::new(job);
    if cfg!(target_family = "wasm") {
        return Err(job);
    }
    match POOL.get_or_init(start_pool) {
        Some(pool) => pool.jobs.lock().unwrap_or_else(PoisonError::into_inner).send(job).map_err(|error| error.0),
        None => Err(job),
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    #[test]
    fn jobs_run_on_another_thread() {
        let (sender, receiver) = std::sync::mpsc::channel();
        let caller = std::thread::current().id();
        assert!(super::run(move || sender.send(std::thread::current().id()).unwrap()).is_ok());
        let worker = receiver.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
        assert_ne!(worker, caller);
    }
}

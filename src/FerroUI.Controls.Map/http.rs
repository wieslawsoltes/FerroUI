//! A loader of tiles over HTTPS (the feature `http`, on desktop and mobile): a few worker threads
//! that follow a [`TileRequestPolicy`], and the answers delivered on the UI thread.
//!
//! The loader only fetches what the map asks for, newest first, so the tiles of the current view
//! come before those of a view the user has already left; a backlog beyond the policy's limit is
//! dropped. It identifies itself with [`USER_AGENT`]. After a failure to reach the server, or a
//! server that asks it to slow down, it answers at once for a while instead of trying every tile.

use crate::geo::TileId;
use crate::osm::{TileRequestPolicy, USER_AGENT};
use crate::tiles::{ITileLoader, TileResult, TileSource};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::io::{self, Read};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

type Completion = Box<dyn FnOnce(TileResult)>;

ferroui_base::ferro_thread_local! {
    /// The completions of the requests in flight, on the UI thread, by token.
    static WAITING: RefCell<HashMap<u64, Completion>> = RefCell::new(HashMap::new());
}

static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);

/// How long an idle worker waits for a tile before its thread ends.
const IDLE_TIMEOUT: Duration = Duration::from_secs(30);

fn deliver(token: u64, result: TileResult) {
    if let Some(completion) = WAITING.with(|table| table.borrow_mut().remove(&token)) {
        completion(result);
    }
}

struct Job {
    token: u64,
    url: String,
}

#[derive(Default)]
struct PendingJobs {
    jobs: VecDeque<Job>,
    workers: usize,
    idle: usize,
    next_start: Option<Instant>,
    offline_until: Option<Instant>,
    closed: bool,
}

struct Shared {
    queue: Mutex<PendingJobs>,
    ready: Condvar,
    policy: TileRequestPolicy,
    agent: ureq::Agent,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, PendingJobs> {
        self.queue.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Fetches tiles over HTTPS with a few worker threads (see the module).
pub struct HttpTileLoader {
    shared: Arc<Shared>,
}

impl std::fmt::Debug for HttpTileLoader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpTileLoader")
            .field("policy", &self.shared.policy)
            .finish_non_exhaustive()
    }
}

impl Default for HttpTileLoader {
    fn default() -> Self {
        Self::new(TileRequestPolicy::default())
    }
}

impl HttpTileLoader {
    /// A loader that follows `policy`; HTTPS only, with at most three redirects.
    pub fn new(policy: TileRequestPolicy) -> Self {
        let agent = ureq::AgentBuilder::new()
            .user_agent(USER_AGENT)
            .https_only(true)
            .redirects(3)
            .timeout(policy.timeout)
            .build();
        Self {
            shared: Arc::new(Shared {
                queue: Mutex::new(PendingJobs::default()),
                ready: Condvar::new(),
                policy: TileRequestPolicy {
                    max_concurrent: policy.max_concurrent.max(1),
                    max_queued: policy.max_queued.max(1),
                    ..policy
                },
                agent,
            }),
        }
    }

    /// The policy the loader follows.
    pub fn policy(&self) -> TileRequestPolicy {
        self.shared.policy
    }

    /// The tiles waiting for a worker.
    pub fn queued(&self) -> usize {
        self.shared.lock().jobs.len()
    }
}

impl Drop for HttpTileLoader {
    fn drop(&mut self) {
        let dropped: Vec<u64> = {
            let mut queue = self.shared.lock();
            queue.closed = true;
            queue.jobs.drain(..).map(|job| job.token).collect()
        };
        self.shared.ready.notify_all();
        WAITING.with(|table| {
            let mut table = table.borrow_mut();
            for token in dropped {
                table.remove(&token);
            }
        });
    }
}

impl ITileLoader for HttpTileLoader {
    fn load(&self, source: &TileSource, tile: TileId, done: Completion) {
        let token = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
        WAITING.with(|table| table.borrow_mut().insert(token, done));
        let dispatcher = Dispatcher::ui_thread();
        let (dropped, spawn) = {
            let mut queue = self.shared.lock();
            queue.jobs.push_back(Job {
                token,
                url: source.url(tile),
            });
            let mut dropped = Vec::new();
            while queue.jobs.len() > self.shared.policy.max_queued {
                if let Some(job) = queue.jobs.pop_front() {
                    dropped.push(job.token);
                }
            }
            let spawn = queue.idle == 0 && queue.workers < self.shared.policy.max_concurrent;
            if spawn {
                queue.workers += 1;
            }
            (dropped, spawn)
        };
        if spawn {
            let shared = self.shared.clone();
            let worker_dispatcher = dispatcher.clone();
            let spawned = std::thread::Builder::new()
                .name("ferroui-map-tiles".into())
                .spawn(move || work(&shared, &worker_dispatcher));
            if spawned.is_err() {
                let orphaned: Vec<u64> = {
                    let mut queue = self.shared.lock();
                    queue.workers -= 1;
                    if queue.workers == 0 {
                        queue.jobs.drain(..).map(|job| job.token).collect()
                    } else {
                        Vec::new()
                    }
                };
                for token in orphaned {
                    deliver(token, Err(io::Error::other("no thread for the tile loader")));
                }
            }
        } else {
            self.shared.ready.notify_one();
        }
        for token in dropped {
            deliver(token, Err(io::Error::from(io::ErrorKind::Interrupted)));
        }
    }
}

/// The loop of a worker: the newest tile first, at the pace of the policy.
fn work(shared: &Shared, dispatcher: &Arc<Dispatcher>) {
    loop {
        let (job, wait, offline) = {
            let mut queue = shared.lock();
            let job = loop {
                if queue.closed {
                    queue.workers -= 1;
                    return;
                }
                if let Some(job) = queue.jobs.pop_back() {
                    break job;
                }
                queue.idle += 1;
                let (guard, timeout) = shared
                    .ready
                    .wait_timeout(queue, IDLE_TIMEOUT)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                queue = guard;
                queue.idle -= 1;
                if timeout.timed_out() && queue.jobs.is_empty() {
                    queue.workers -= 1;
                    return;
                }
            };
            let now = Instant::now();
            let offline = queue.offline_until.is_some_and(|until| until > now);
            let start = queue.next_start.map_or(now, |next| next.max(now));
            if !offline {
                queue.next_start = Some(start + shared.policy.min_interval);
            }
            (job, start - now, offline)
        };
        let result = if offline {
            Err(io::Error::from(io::ErrorKind::NotConnected))
        } else {
            if !wait.is_zero() {
                std::thread::sleep(wait);
            }
            let (result, back_off) = fetch(&shared.agent, &job.url, shared.policy.max_size);
            if back_off {
                shared.lock().offline_until = Some(Instant::now() + shared.policy.offline_backoff);
            }
            result
        };
        let token = job.token;
        dispatcher.post(move || deliver(token, result), DispatcherPriority::BACKGROUND);
    }
}

/// Fetches one tile; the second value tells whether the loader should hold back (the server is
/// not reachable, or asks for fewer requests).
fn fetch(agent: &ureq::Agent, url: &str, max_size: usize) -> (TileResult, bool) {
    match agent.get(url).call() {
        Ok(response) => {
            let declared = response
                .header("Content-Length")
                .and_then(|length| length.parse::<usize>().ok());
            if declared.is_some_and(|length| length > max_size) {
                return (Err(io::Error::other("the tile is over the size limit")), false);
            }
            let mut bytes = Vec::new();
            let read = response
                .into_reader()
                .take(max_size as u64 + 1)
                .read_to_end(&mut bytes);
            match read {
                Ok(_) if bytes.len() > max_size => {
                    (Err(io::Error::other("the tile is over the size limit")), false)
                }
                Ok(_) => (Ok(bytes), false),
                Err(error) => (Err(error), false),
            }
        }
        Err(ureq::Error::Status(404 | 410, _)) => (Err(io::Error::from(io::ErrorKind::NotFound)), false),
        Err(ureq::Error::Status(code @ (429 | 503), _)) => {
            (Err(io::Error::other(format!("the tile server answered {code}"))), true)
        }
        Err(ureq::Error::Status(code, _)) => {
            (Err(io::Error::other(format!("the tile server answered {code}"))), false)
        }
        Err(error) => (
            Err(io::Error::new(io::ErrorKind::NotConnected, error.to_string())),
            true,
        ),
    }
}

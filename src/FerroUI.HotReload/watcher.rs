//! Event-driven & metadata-gated content watcher.
//!
//! On Linux, watches parent directories via native `inotify` + `poll` + `eventfd`
//! for sub-millisecond save wakeups and instant shutdown, while keeping
//! metadata-gated fallback polling so atomic-save renames, moved directories,
//! and all non-Linux platforms remain 100% reliable.
#[cfg(target_os = "linux")]
use std::collections::BTreeSet;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver},
        Arc,
    },
    thread::{self, JoinHandle},
    time::{Duration, SystemTime},
};

#[derive(Debug)]
pub struct FileChange {
    pub uri: String,
    pub contents: Result<String, String>,
}
/// One stable read of the entire watched set. Includes unchanged documents so a
/// failed/missing dependency can recover without losing edits observed beside it.
#[derive(Debug)]
pub struct FileBatch {
    pub files: Vec<FileChange>,
    pub diagnostics: Vec<String>,
    /// The watcher invalidates this as soon as a different read is observed,
    /// including an unstable/partial save which has not passed debounce yet.
    /// Editor-owned snapshots without a watcher can use `None`.
    pub revision: Option<WatchRevision>,
}
#[derive(Clone, Debug)]
pub struct WatchRevision {
    current: Arc<AtomicU64>,
    observed: u64,
}
impl WatchRevision {
    pub fn is_current(&self) -> bool {
        self.current.load(Ordering::Acquire) == self.observed
    }
}
/// A document directory and its canonical assembly URI prefix (ending in `/`).
#[derive(Clone, Debug)]
pub struct WatchDirectory {
    pub path: PathBuf,
    pub uri_prefix: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    len: u64,
    modified: Option<SystemTime>,
    #[cfg(unix)]
    ino: u64,
    #[cfg(unix)]
    ctime: i64,
    #[cfg(unix)]
    ctime_nsec: i64,
}

impl FileStamp {
    #[cfg(not(target_os = "linux"))]
    fn is_safe_to_trust_without_os_events(&self) -> bool {
        // Guard against coarse filesystem mtime ticks (e.g. 1s/10ms) where a
        // same-length write in the same tick could keep identical metadata.
        self.modified
            .and_then(|mtime| SystemTime::now().duration_since(mtime).ok())
            .is_some_and(|age| age >= Duration::from_secs(2))
    }
}

fn file_stamp(path: &Path) -> Option<FileStamp> {
    let meta = std::fs::metadata(path).ok()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some(FileStamp {
            len: meta.len(),
            modified: meta.modified().ok(),
            ino: meta.ino(),
            ctime: meta.ctime(),
            ctime_nsec: meta.ctime_nsec(),
        })
    }
    #[cfg(not(unix))]
    {
        Some(FileStamp {
            len: meta.len(),
            modified: meta.modified().ok(),
        })
    }
}

#[cfg(target_os = "linux")]
struct NativeWaiter {
    inotify_fd: std::os::fd::OwnedFd,
    wake_fd: Arc<std::os::fd::OwnedFd>,
    watches: BTreeMap<PathBuf, i32>,
}

#[cfg(target_os = "linux")]
struct WakeHandle {
    wake_fd: Arc<std::os::fd::OwnedFd>,
}

#[cfg(target_os = "linux")]
impl WakeHandle {
    fn wake(&self) {
        use std::os::fd::AsRawFd;
        let value: u64 = 1;
        // SAFETY: wake_fd is owned by Arc<OwnedFd> so it stays open and valid
        // for as long as either WakeHandle or NativeWaiter is alive.
        unsafe {
            let _ = libc::write(
                self.wake_fd.as_raw_fd(),
                (&value as *const u64).cast::<libc::c_void>(),
                std::mem::size_of::<u64>(),
            );
        }
    }
}

#[cfg(target_os = "linux")]
impl NativeWaiter {
    fn new() -> Option<(Self, WakeHandle)> {
        use std::os::fd::{FromRawFd, OwnedFd};
        // SAFETY: standard Linux syscalls returning owned FDs or -1 on failure.
        let inotify_raw = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if inotify_raw < 0 {
            return None;
        }
        // SAFETY: `inotify_raw >= 0` is a freshly created, unshared FD.
        let inotify_fd = unsafe { OwnedFd::from_raw_fd(inotify_raw) };
        let wake_raw = unsafe { libc::eventfd(0, libc::EFD_NONBLOCK | libc::EFD_CLOEXEC) };
        if wake_raw < 0 {
            return None;
        }
        // SAFETY: `wake_raw >= 0` is a freshly created, unshared FD.
        let wake_fd = Arc::new(unsafe { OwnedFd::from_raw_fd(wake_raw) });
        let waiter = Self {
            inotify_fd,
            wake_fd: wake_fd.clone(),
            watches: BTreeMap::new(),
        };
        Some((waiter, WakeHandle { wake_fd }))
    }

    fn sync_directories(&mut self, dirs: &BTreeSet<PathBuf>) {
        use std::ffi::CString;
        use std::os::fd::AsRawFd;
        use std::os::unix::ffi::OsStrExt;
        let inotify_raw = self.inotify_fd.as_raw_fd();
        // Remove watches for paths no longer tracked.
        let stale: Vec<PathBuf> = self
            .watches
            .keys()
            .filter(|dir| !dirs.contains(*dir))
            .cloned()
            .collect();
        for dir in stale {
            if let Some(wd) = self.watches.remove(&dir) {
                unsafe {
                    libc::inotify_rm_watch(inotify_raw, wd);
                }
            }
        }
        let mask = libc::IN_CLOSE_WRITE
            | libc::IN_MODIFY
            | libc::IN_MOVED_TO
            | libc::IN_MOVED_FROM
            | libc::IN_CREATE
            | libc::IN_DELETE
            | libc::IN_DELETE_SELF
            | libc::IN_MOVE_SELF
            | libc::IN_ATTRIB;
        for dir in dirs {
            if self.watches.contains_key(dir) {
                continue;
            }
            let Ok(cpath) = CString::new(dir.as_os_str().as_bytes()) else {
                continue;
            };
            let wd = unsafe { libc::inotify_add_watch(inotify_raw, cpath.as_ptr(), mask) };
            if wd >= 0 {
                self.watches.insert(dir.clone(), wd);
            }
        }
    }

    /// Waits up to `timeout` for either an inotify event or a shutdown wakeup.
    /// Returns `true` if one or more filesystem events were drained.
    fn wait(&mut self, timeout: Duration) -> bool {
        use std::os::fd::AsRawFd;
        let deadline = std::time::Instant::now() + timeout;
        let inotify_raw = self.inotify_fd.as_raw_fd();
        let wake_raw = self.wake_fd.as_raw_fd();
        let mut fds = [
            libc::pollfd {
                fd: inotify_raw,
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: wake_raw,
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        let ready = loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            let timeout_ms = i32::try_from(remaining.as_millis()).unwrap_or(i32::MAX);
            fds[0].revents = 0;
            fds[1].revents = 0;
            let rc =
                unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout_ms) };
            if rc < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted
            {
                continue;
            }
            break rc;
        };
        if ready <= 0 {
            return false;
        }
        let err_mask = libc::POLLERR | libc::POLLHUP | libc::POLLNVAL;
        if (fds[0].revents & err_mask) != 0 || (fds[1].revents & err_mask) != 0 {
            thread::park_timeout(timeout.min(Duration::from_millis(10)));
            return false;
        }
        if (fds[1].revents & libc::POLLIN) != 0 {
            let mut val: u64 = 0;
            unsafe {
                let _ = libc::read(
                    wake_raw,
                    (&mut val as *mut u64).cast::<libc::c_void>(),
                    std::mem::size_of::<u64>(),
                );
            }
        }
        let mut saw_fs_event = false;
        if (fds[0].revents & libc::POLLIN) != 0 {
            let mut buf = [0u8; 4096];
            loop {
                let n = unsafe {
                    libc::read(
                        inotify_raw,
                        buf.as_mut_ptr().cast::<libc::c_void>(),
                        buf.len(),
                    )
                };
                if n < 0 {
                    if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                        continue;
                    }
                    break;
                }
                if n == 0 {
                    break;
                }
                saw_fs_event = true;
                let n = n as usize;
                let mut offset: usize = 0;
                let header_size = std::mem::size_of::<libc::inotify_event>();
                while offset.checked_add(header_size).is_some_and(|end| end <= n) {
                    // SAFETY: buf is properly read from inotify; read_unaligned handles alignment.
                    let event = unsafe {
                        std::ptr::read_unaligned(
                            buf.as_ptr().add(offset).cast::<libc::inotify_event>(),
                        )
                    };
                    if (event.mask & libc::IN_Q_OVERFLOW) != 0 {
                        // Queue overflowed; refresh every directory watch on the next cycle.
                        self.watches.clear();
                    } else if (event.mask
                        & (libc::IN_IGNORED | libc::IN_DELETE_SELF | libc::IN_MOVE_SELF))
                        != 0
                    {
                        self.watches.retain(|_, wd| *wd != event.wd);
                    }
                    let Some(next_offset) = offset
                        .checked_add(header_size)
                        .and_then(|o| o.checked_add(event.len as usize))
                    else {
                        break;
                    };
                    offset = next_offset;
                }
            }
        }
        saw_fs_event
    }
}

pub struct FileWatcher {
    stop: Arc<AtomicBool>,
    #[cfg(target_os = "linux")]
    wake: Option<WakeHandle>,
    worker: Option<JoinHandle<()>>,
    pub changes: Receiver<FileBatch>,
}
impl FileWatcher {
    /// Files map canonical document URI to source path. Two identical reads debounce partial saves.
    pub fn new(files: BTreeMap<String, PathBuf>, interval: Duration) -> Self {
        Self::start(files, interval, None, Vec::new())
    }
    /// Start from the exact source snapshot loaded by the caller, avoiding a startup
    /// race when an editor saves before the worker takes its first sample.
    pub fn with_baseline(
        files: BTreeMap<String, PathBuf>,
        interval: Duration,
        baseline: BTreeMap<String, String>,
    ) -> Self {
        Self::start(files, interval, Some(baseline), Vec::new())
    }
    /// Discover XAML and WGSL files recursively as well as watching the original manifest
    /// paths. New documents still require session admission; discovery never
    /// silently establishes a new compiled compatibility baseline.
    pub fn with_directories(
        files: BTreeMap<String, PathBuf>,
        directories: Vec<WatchDirectory>,
        interval: Duration,
        baseline: BTreeMap<String, String>,
    ) -> Self {
        Self::start(files, interval, Some(baseline), directories)
    }
    fn start(
        mut files: BTreeMap<String, PathBuf>,
        interval: Duration,
        baseline: Option<BTreeMap<String, String>>,
        directories: Vec<WatchDirectory>,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = stop.clone();
        let (send, changes) = mpsc::channel();
        #[cfg(target_os = "linux")]
        let (mut native_waiter, wake) = match NativeWaiter::new() {
            Some((waiter, wake)) => (Some(waiter), Some(wake)),
            None => (None, None),
        };
        let worker = thread::spawn(move || {
            let generation = Arc::new(AtomicU64::new(0));
            let mut delivered_generation = 0;
            let read =
                |path: &PathBuf| std::fs::read_to_string(path).map_err(|error| error.to_string());
            let mut stamps: BTreeMap<String, Option<FileStamp>> = BTreeMap::new();
            let mut accepted: BTreeMap<String, Result<String, String>> = match baseline {
                Some(baseline) => baseline
                    .into_iter()
                    .map(|(uri, text)| (uri, Ok(text)))
                    .collect(),
                None => files
                    .iter()
                    .map(|(uri, path)| {
                        let stamp = file_stamp(path);
                        let content = read(path);
                        stamps.insert(uri.clone(), content.is_ok().then_some(stamp).flatten());
                        (uri.clone(), content)
                    })
                    .collect(),
            };
            let mut previous = accepted.clone();
            let mut accepted_diagnostics = Vec::new();
            let mut previous_diagnostics = Vec::new();
            let mut settling = false;
            let base_interval = interval.max(Duration::from_millis(10));
            let settle_interval = base_interval.min(Duration::from_millis(6));

            #[cfg(target_os = "linux")]
            let collect_watch_dirs =
                |files: &BTreeMap<String, PathBuf>, directories: &[WatchDirectory]| {
                    let mut set = BTreeSet::new();
                    for path in files.values() {
                        if let Some(parent) = path.parent() {
                            if parent.as_os_str().is_empty() {
                                set.insert(PathBuf::from("."));
                            } else {
                                set.insert(parent.to_path_buf());
                            }
                        }
                    }
                    for dir in directories {
                        collect_subdirs_for_watch(&dir.path, &mut set);
                    }
                    set
                };

            #[cfg(target_os = "linux")]
            if let Some(waiter) = native_waiter.as_mut() {
                waiter.sync_directories(&collect_watch_dirs(&files, &directories));
            }

            while !worker_stop.load(Ordering::Acquire) {
                let wait_dur = if settling {
                    settle_interval
                } else {
                    base_interval
                };
                #[cfg(target_os = "linux")]
                let (woke_by_event, has_os_events) = match native_waiter.as_mut() {
                    Some(waiter) => (waiter.wait(wait_dur), true),
                    None => {
                        thread::park_timeout(wait_dur);
                        (false, false)
                    }
                };
                #[cfg(not(target_os = "linux"))]
                let (woke_by_event, has_os_events) = {
                    thread::park_timeout(wait_dur);
                    (false, false)
                };
                if worker_stop.load(Ordering::Acquire) {
                    break;
                }
                let mut diagnostics = Vec::new();
                for directory in &directories {
                    if let Err(error) = discover(directory, &mut files) {
                        diagnostics.push(format!("{}: {error}", directory.path.display()));
                    }
                }
                diagnostics.sort();

                #[cfg(target_os = "linux")]
                if let Some(waiter) = native_waiter.as_mut() {
                    if woke_by_event || !diagnostics.is_empty() || !directories.is_empty() {
                        waiter.sync_directories(&collect_watch_dirs(&files, &directories));
                    }
                }

                let mut next: BTreeMap<String, Result<String, String>> = BTreeMap::new();
                for (uri, path) in &files {
                    let current_stamp = file_stamp(path);
                    #[cfg(target_os = "linux")]
                    let stamp_trusted = has_os_events
                        || current_stamp
                            .and_then(|s| s.modified)
                            .and_then(|m| SystemTime::now().duration_since(m).ok())
                            .is_some_and(|age| age >= Duration::from_secs(2));
                    #[cfg(not(target_os = "linux"))]
                    let stamp_trusted = has_os_events
                        || current_stamp
                            .is_some_and(|s| s.is_safe_to_trust_without_os_events());
                    let cached_unchanged = !woke_by_event
                        && stamp_trusted
                        && current_stamp.is_some()
                        && stamps.get(uri).copied().flatten() == current_stamp
                        && previous.get(uri).is_some_and(Result::is_ok);
                    if cached_unchanged {
                        next.insert(uri.clone(), previous[uri].clone());
                    } else {
                        let content = read(path);
                        let saved_stamp = if content.is_ok() {
                            file_stamp(path).filter(|after| Some(*after) == current_stamp)
                        } else {
                            None
                        };
                        stamps.insert(uri.clone(), saved_stamp);
                        next.insert(uri.clone(), content);
                    }
                }

                if next != previous || diagnostics != previous_diagnostics {
                    generation.fetch_add(1, Ordering::AcqRel);
                    settling = true;
                } else {
                    settling = false;
                }
                let observed = generation.load(Ordering::Acquire);
                if next == previous
                    && diagnostics == previous_diagnostics
                    && (next != accepted
                        || diagnostics != accepted_diagnostics
                        || observed != delivered_generation)
                {
                    let batch = FileBatch {
                        files: next
                            .iter()
                            .map(|(uri, contents)| FileChange {
                                uri: uri.clone(),
                                contents: contents.clone(),
                            })
                            .collect(),
                        diagnostics: diagnostics.clone(),
                        revision: Some(WatchRevision {
                            current: generation.clone(),
                            observed,
                        }),
                    };
                    if send.send(batch).is_err() {
                        return;
                    }
                    accepted = next.clone();
                    accepted_diagnostics = diagnostics.clone();
                    delivered_generation = observed;
                }
                previous = next;
                previous_diagnostics = diagnostics;
            }
        });
        Self {
            stop,
            #[cfg(target_os = "linux")]
            wake,
            worker: Some(worker),
            changes,
        }
    }
}

#[cfg(target_os = "linux")]
fn collect_subdirs_for_watch(root: &Path, out: &mut BTreeSet<PathBuf>) {
    let mut stack = vec![root.to_path_buf()];
    while let Some(path) = stack.pop() {
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
            continue;
        }
        if !out.insert(path.clone()) {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&path) else {
            continue;
        };
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|ft| ft.is_dir() && !ft.is_symlink()) {
                stack.push(entry.path());
            }
        }
    }
}

fn discover(
    directory: &WatchDirectory,
    files: &mut BTreeMap<String, PathBuf>,
) -> Result<(), String> {
    let base = crate::document_url(&directory.uri_prefix)
        .filter(|_| directory.uri_prefix.ends_with('/'))
        .ok_or_else(|| "Directory URI must be absolute and end in '/'".to_owned())?;
    let mut pending = vec![directory.path.clone()];
    while let Some(path) = pending.pop() {
        if std::fs::symlink_metadata(&path)
            .map_err(|e| e.to_string())?
            .file_type()
            .is_symlink()
        {
            return Err("Symlink directories require explicit document paths".into());
        }
        for entry in std::fs::read_dir(&path).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            if kind.is_symlink() {
                return Err("Symlink entries require explicit document paths".into());
            }
            if kind.is_dir() {
                pending.push(entry.path());
            } else if entry
                .path()
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("xaml") || e.eq_ignore_ascii_case("wgsl"))
            {
                if !kind.is_file() {
                    return Err("Discovered document must be a regular file".into());
                }
                let path = entry.path();
                let relative = path
                    .strip_prefix(&directory.path)
                    .map_err(|e| e.to_string())?;
                let name = relative
                    .iter()
                    .map(|part| part.to_str().ok_or("Non-UTF-8 document path"))
                    .collect::<Result<Vec<_>, _>>()?
                    .join("/");
                // Escape URI delimiters in physical filenames, preserving directory separators.
                let escaped: String = name
                    .bytes()
                    .map(|byte| {
                        if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
                            (byte as char).to_string()
                        } else {
                            format!("%{byte:02X}")
                        }
                    })
                    .collect();
                // The escaped path is a relative reference: it has no scheme, since a colon
                // is escaped.
                let uri = crate::include_key(&base, &escaped).ok_or("Invalid document path")?;
                if let Some(existing) = files.get(&uri) {
                    if existing != &path && existing.canonicalize().ok() != path.canonicalize().ok()
                    {
                        return Err(format!("Conflicting source paths for {uri}"));
                    }
                } else {
                    files.insert(uri, path);
                }
            }
        }
    }
    Ok(())
}
impl Drop for FileWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        #[cfg(target_os = "linux")]
        if let Some(wake) = &self.wake {
            wake.wake();
        }
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            let _ = worker.join();
        }
    }
}

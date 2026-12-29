use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// A helper class used to manage the current slots for writing data from the render thread
/// and reading it from the UI thread.
/// Used mostly by hit-testing which needs to know the last transform of the visual
///
/// The lock is held for the whole duration of a write: [`begin_write`]
/// returns a scope that owns the lock, and [`ReadbackWriteScope::end_write`]
/// (or dropping the scope) completes the write and releases it. The
/// revisions themselves are atomics and can be read from any thread without
/// taking the lock, as the properties of the C# class can.
///
/// Unlike the C# monitor the lock is not reentrant: calling
/// [`next_read`](Self::next_read), [`begin_write`](Self::begin_write) or
/// [`lock`](Self::lock) on the thread that currently holds a write scope or
/// a lock guard deadlocks.
///
/// [`begin_write`]: Self::begin_write
pub struct ReadbackIndices {
    lock: Mutex<()>,
    /// Which readbacks the latest revisions wrote (not from upstream): what brings an index of
    /// many visuals up to date without reading every visual (desktop-performance.md, 9.49).
    written: Mutex<Written>,

    read_revision: AtomicU64,
    next_write_revision: AtomicU64,
    write_revision: AtomicU64,
    last_completed_write: AtomicU64,
}

impl ReadbackIndices {
    pub fn new() -> Self {
        Self {
            lock: Mutex::new(()),
            written: Mutex::default(),
            read_revision: AtomicU64::new(0),
            next_write_revision: AtomicU64::new(1),
            write_revision: AtomicU64::new(0),
            last_completed_write: AtomicU64::new(0),
        }
    }

    /// Takes the lock that guards the indices (the public `_lock` field of
    /// the C# class), blocking writes and [`next_read`](Self::next_read)
    /// while the guard is alive.
    pub fn lock(&self) -> MutexGuard<'_, ()> {
        self.lock.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn read_revision(&self) -> u64 {
        self.read_revision.load(Ordering::SeqCst)
    }

    pub fn write_revision(&self) -> u64 {
        self.write_revision.load(Ordering::SeqCst)
    }

    pub fn last_completed_write(&self) -> u64 {
        self.last_completed_write.load(Ordering::SeqCst)
    }

    pub fn next_read(&self) {
        let _guard = self.lock();
        self.read_revision.store(self.last_completed_write.load(Ordering::SeqCst), Ordering::SeqCst);
    }

    /// Takes the lock and starts the next write revision. The write lasts
    /// until the returned scope is ended.
    pub fn begin_write(&self) -> ReadbackWriteScope<'_> {
        let guard = self.lock();
        let revision = self.next_write_revision.fetch_add(1, Ordering::SeqCst);
        self.write_revision.store(revision, Ordering::SeqCst);
        ReadbackWriteScope { indices: self, _guard: guard }
    }

    /// Adds the readbacks (their [`VisualReadback::key`]) written in the revisions after `after`
    /// up to `upto`, a revision the reader has, to `keys`: a readback once for each revision that
    /// wrote it. `false` when the revisions after `after` are not all listed any more; `keys` is
    /// then left as it was, and the reader has to read every readback it follows.
    ///
    /// [`VisualReadback::key`]: super::VisualReadback::key
    pub fn written_between(&self, after: u64, upto: u64, keys: &mut Vec<usize>) -> bool {
        let written = self.list();
        if after < written.floor {
            return false;
        }
        let newer = written.entries.iter().rev().take_while(|(revision, _)| *revision > after);
        keys.extend(newer.filter(|(revision, _)| *revision <= upto).map(|(_, key)| *key));
        true
    }

    /// One who read every readback it follows at the read revision, and asks for those written since from now on.
    #[cfg(any(test, feature = "testing"))]
    #[doc(hidden)]
    pub fn reader(&self) -> ReadbackReader {
        self.reader_inner()
    }

    #[cfg(not(any(test, feature = "testing")))]
    pub(crate) fn reader(&self) -> ReadbackReader {
        self.reader_inner()
    }

    fn reader_inner(&self) -> ReadbackReader {
        let reader = Arc::new(AtomicU64::new(self.read_revision()));
        self.list().readers.push(reader.clone());
        ReadbackReader(reader)
    }

    fn list(&self) -> MutexGuard<'_, Written> {
        self.written.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How many entries the list has memory for.
    #[cfg(any(test, feature = "testing"))]
    pub fn room_of_written(&self) -> usize {
        self.list().entries.capacity()
    }
}

impl Default for ReadbackIndices {
    fn default() -> Self {
        Self::new()
    }
}

/// A write in progress, started by [`ReadbackIndices::begin_write`].
///
/// Ending the scope (explicitly with [`end_write`](Self::end_write) or by
/// dropping it) marks the write revision as completed and releases the lock.
#[must_use = "the write ends as soon as the scope is dropped"]
pub struct ReadbackWriteScope<'a> {
    indices: &'a ReadbackIndices,
    _guard: MutexGuard<'a, ()>,
}

impl ReadbackWriteScope<'_> {
    /// Completes the write and releases the lock (C# `EndWrite`).
    pub fn end_write(self) {}

    /// Where the write lists the `count` readbacks it writes, for
    /// [`written_between`](ReadbackIndices::written_between); `None` for a write of more
    /// readbacks than a list is kept for, after which a reader reads every readback it follows.
    pub fn written(&self, count: usize) -> Option<WrittenList<'_>> {
        self.list_in(self.indices.list(), count, WRITTEN_KEPT)
    }

    /// The same for those who read the list ([`ReadbackIndices::reader`]), where `readbacks` readbacks exist. What each of them heard is listed no more, and nothing is
    /// where there is none. One that hears so seldom that more entries are behind it than there are readbacks reads every readback it follows, which is less.
    pub(crate) fn written_for_readers(&self, count: usize, readbacks: usize) -> Option<WrittenList<'_>> {
        let mut written = self.indices.list();
        written.readers.retain(|reader| Arc::strong_count(reader) > 1);
        let heard = written.readers.iter().map(|reader| reader.load(Ordering::Relaxed)).min();
        written.forget(heard.unwrap_or_else(|| self.indices.write_revision()));
        heard?;
        self.list_in(written, count, readbacks.min(WRITTEN_KEPT))
    }

    fn list_in<'a>(&self, mut written: MutexGuard<'a, Written>, count: usize, most: usize) -> Option<WrittenList<'a>> {
        let revision = self.indices.write_revision();
        if count > WRITTEN_IN_A_REVISION {
            written.forget(revision);
            return None;
        }
        // The oldest revisions leave whole: a revision is listed with all it wrote or not at all.
        while written.entries.len() + count > most {
            let Some(&(oldest, _)) = written.entries.front() else { break };
            written.forget(oldest);
        }
        Some(WrittenList { written, revision })
    }
}

/// The most readbacks one revision is listed with: a frame that writes more changed so much that
/// reading every readback is the work the frame asks for anyway.
const WRITTEN_IN_A_REVISION: usize = 1024;
/// The most entries the list keeps (16 bytes each), however many readbacks there are.
const WRITTEN_KEPT: usize = 4096;

/// The readbacks the latest revisions wrote, oldest first.
#[derive(Default)]
struct Written {
    /// The revisions up to this one are not listed (any more).
    floor: u64,
    /// The revision and the key of the readback.
    entries: VecDeque<(u64, usize)>,
    /// The revision each reader heard last.
    readers: Vec<Arc<AtomicU64>>,
}

impl Written {
    /// The revisions up to `revision` are listed no more.
    fn forget(&mut self, revision: u64) {
        self.floor = self.floor.max(revision);
        if self.entries.back().is_none_or(|(latest, _)| *latest <= revision) {
            return self.entries.clear();
        }
        while self.entries.front().is_some_and(|(oldest, _)| *oldest <= revision) {
            self.entries.pop_front();
        }
    }
}

/// One who reads the list of the readbacks that were written, from [`ReadbackIndices::reader`]: what it did not hear yet is listed until it is dropped.
#[cfg(any(test, feature = "testing"))]
#[doc(hidden)]
pub struct ReadbackReader(Arc<AtomicU64>);

#[cfg(not(any(test, feature = "testing")))]
pub(crate) struct ReadbackReader(Arc<AtomicU64>);

impl ReadbackReader {
    /// The revision it heard last.
    pub(crate) fn heard(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }

    /// Has the readbacks written since `revision` listed for it, and no longer those up to it.
    pub(crate) fn has_heard(&self, revision: u64) {
        self.0.store(revision, Ordering::Relaxed);
    }
}

/// The list of the readbacks of one write, from [`ReadbackWriteScope::written`].
pub struct WrittenList<'a> {
    written: MutexGuard<'a, Written>,
    revision: u64,
}

impl WrittenList<'_> {
    /// Lists the readback with the key `key` as written in this revision.
    pub fn push(&mut self, key: usize) {
        self.written.entries.push_back((self.revision, key));
    }
}

impl Drop for ReadbackWriteScope<'_> {
    fn drop(&mut self) {
        // The guard field is released after this body runs.
        self.indices
            .last_completed_write
            .store(self.indices.write_revision.load(Ordering::SeqCst), Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn the_readbacks_of_the_latest_revisions_are_listed() {
        let indices = ReadbackIndices::new();
        let write = |keys: &[usize]| {
            let scope = indices.begin_write();
            let mut list = scope.written(keys.len());
            if let Some(list) = list.as_mut() {
                keys.iter().for_each(|key| list.push(*key));
            }
            drop(list);
        };
        let between = |after: u64, upto: u64| {
            let mut keys = vec![0];
            indices.written_between(after, upto, &mut keys).then_some(keys)
        };
        write(&[10, 11]);
        write(&[12]);
        write(&[10]);
        assert_eq!(Some(vec![0, 10, 12, 11, 10]), between(0, 3));
        assert_eq!(Some(vec![0, 12]), between(1, 2));
        assert_eq!(Some(vec![0]), between(3, 3));

        // A write of more than a list is kept for: the revisions up to it are not listed.
        write(&vec![7; WRITTEN_IN_A_REVISION + 1]);
        assert_eq!(None, between(3, 4));
        assert_eq!(Some(vec![0]), between(4, 4));
        write(&[13]);
        assert_eq!(Some(vec![0, 13]), between(4, 5));

        // The oldest revisions leave whole when the list is full.
        for _ in 0..5 {
            write(&vec![8; WRITTEN_IN_A_REVISION]);
        }
        assert_eq!(None, between(4, 10));
        assert_eq!(None, between(5, 10));
        assert_eq!(Some(WRITTEN_KEPT + 1), between(6, 10).map(|keys| keys.len()));
        assert_eq!(Some(WRITTEN_IN_A_REVISION * 2 + 1), between(8, 10).map(|keys| keys.len()));
        assert_eq!(Some(WRITTEN_IN_A_REVISION + 1), between(8, 9).map(|keys| keys.len()));
    }

    #[test]
    fn the_list_is_no_longer_than_the_readbacks_there_are() {
        let indices = ReadbackIndices::new();
        // It never asks.
        let _reader = indices.reader();
        for _ in 0..1_000 {
            let scope = indices.begin_write();
            let mut list = scope.written_for_readers(3, 20).expect("three readbacks are listed");
            (0..3).for_each(|key| list.push(key));
        }
        assert!(indices.room_of_written() <= 32, "room for {} entries", indices.room_of_written());
        // Six revisions of three: a seventh would make more entries than there are readbacks.
        let listed = |after: u64| {
            let mut keys = Vec::new();
            indices.written_between(after, 1_000, &mut keys).then_some(keys.len())
        };
        assert_eq!((None, Some(18), Some(3)), (listed(993), listed(994), listed(999)));

        // More readbacks than the list is kept for change nothing.
        let scope = indices.begin_write();
        let mut list = scope.written_for_readers(WRITTEN_IN_A_REVISION, 100_000).expect("as many as a revision is listed with");
        (0..WRITTEN_IN_A_REVISION).for_each(|key| list.push(key));
        drop(list);
        drop(scope);
        assert!(indices.written_between(994, 1_001, &mut Vec::new()));
    }

    /// What each reader hears is what was written since it heard last, and nothing is kept that all of them heard, nor for one that is gone.
    #[test]
    fn what_was_written_is_kept_for_those_who_did_not_hear_of_it() {
        let indices = ReadbackIndices::new();
        // `false` where nobody has it listed.
        let write = |keys: std::ops::Range<usize>| {
            let scope = indices.begin_write();
            let mut list = scope.written_for_readers(keys.len(), 10_000);
            keys.for_each(|key| list.iter_mut().for_each(|list| list.push(key)));
            list.is_some()
        };
        let hear = |reader: &ReadbackReader| {
            indices.next_read();
            let mut keys = Vec::new();
            let is_listed = indices.written_between(reader.heard(), indices.read_revision(), &mut keys);
            reader.has_heard(indices.read_revision());
            keys.sort_unstable();
            is_listed.then_some(keys)
        };
        for _ in 0..100 {
            assert!(!write(0..900));
        }
        assert_eq!(0, indices.room_of_written());

        // One that comes later hears of what is written after it came.
        indices.next_read();
        let often = indices.reader();
        let seldom = indices.reader();
        for frame in 0..100 {
            assert!(write(frame..frame + 3));
            assert_eq!(Some(vec![frame, frame + 1, frame + 2]), hear(&often));
            if frame % 5 == 4 {
                assert_eq!(Some(15), hear(&seldom).map(|keys| keys.len()));
            }
        }
        assert!(indices.room_of_written() <= 32, "room for {} entries", indices.room_of_written());

        // One whose write was not listed for want of a reader is told so, and hears from then on.
        drop((often, seldom));
        assert!(!write(0..3));
        let late = indices.reader();
        assert!(write(3..4));
        assert_eq!(None, hear(&late));
        assert!(write(4..5));
        assert_eq!(Some(vec![4]), hear(&late));
    }

    #[test]
    fn is_send_and_sync() {
        assert_send_sync::<ReadbackIndices>();
    }

    #[test]
    fn initial_state() {
        let indices = ReadbackIndices::new();
        assert_eq!(0, indices.read_revision());
        assert_eq!(0, indices.write_revision());
        assert_eq!(0, indices.last_completed_write());
        indices.next_read();
        assert_eq!(0, indices.read_revision());
    }

    #[test]
    fn write_revisions_advance_and_complete_on_end_write() {
        let indices = ReadbackIndices::new();

        let write = indices.begin_write();
        assert_eq!(1, indices.write_revision());
        assert_eq!(0, indices.last_completed_write());
        write.end_write();
        assert_eq!(1, indices.last_completed_write());
        // Readers only see a completed write after `next_read`.
        assert_eq!(0, indices.read_revision());
        indices.next_read();
        assert_eq!(1, indices.read_revision());

        indices.begin_write().end_write();
        indices.begin_write().end_write();
        assert_eq!(3, indices.write_revision());
        assert_eq!(3, indices.last_completed_write());
        assert_eq!(1, indices.read_revision());
        indices.next_read();
        assert_eq!(3, indices.read_revision());
    }

    #[test]
    fn dropping_the_scope_ends_the_write() {
        let indices = ReadbackIndices::new();
        {
            let _write = indices.begin_write();
            assert_eq!(0, indices.last_completed_write());
        }
        assert_eq!(1, indices.last_completed_write());
        // The lock is free again.
        drop(indices.lock());
    }

    #[test]
    fn the_lock_is_held_during_a_write() {
        let indices = ReadbackIndices::new();
        let write = indices.begin_write();
        assert!(indices.lock.try_lock().is_err());
        write.end_write();
        assert!(indices.lock.try_lock().is_ok());
    }

    #[test]
    fn next_read_waits_for_a_write_in_progress() {
        let indices = Arc::new(ReadbackIndices::new());
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (finish_tx, finish_rx) = std::sync::mpsc::channel::<()>();

        let writer = {
            let indices = indices.clone();
            std::thread::spawn(move || {
                let write = indices.begin_write();
                started_tx.send(()).unwrap();
                finish_rx.recv().unwrap();
                write.end_write();
            })
        };

        started_rx.recv().unwrap();
        // The write is in progress: nothing is completed yet.
        assert_eq!(1, indices.write_revision());
        assert_eq!(0, indices.last_completed_write());

        let reader = {
            let indices = indices.clone();
            std::thread::spawn(move || {
                // Blocks until the writer releases the lock.
                indices.next_read();
                indices.read_revision()
            })
        };

        finish_tx.send(()).unwrap();
        writer.join().unwrap();
        assert_eq!(1, reader.join().unwrap());
    }
}

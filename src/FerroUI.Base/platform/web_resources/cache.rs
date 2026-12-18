//! Bounded LRU memory cache with RAII lease tracking and deterministic disposal under
//! [`MemoryTrimLevel`] pressure.

use super::lease::WebResourceLease;
use super::types::{
    ResourceCredentials, ResourceDestination, WebResourceCacheStats, WebResourcePayload,
    WebResourcePolicy,
};
use crate::platform::MemoryTrimLevel;
use rustc_hash::FxHashMap;
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct CacheKey {
    pub(crate) resolved_uri: String,
    pub(crate) destination: ResourceDestination,
    pub(crate) credentials: ResourceCredentials,
}

impl CacheKey {
    pub(crate) fn new(
        resolved_uri: String,
        destination: ResourceDestination,
        credentials: ResourceCredentials,
    ) -> Self {
        Self { resolved_uri, destination, credentials }
    }
}

struct Node {
    key: CacheKey,
    payload: WebResourcePayload,
    bytes: usize,
    last_accessed: Duration,
    active_leases: Rc<Cell<usize>>,
    prev: Option<usize>,
    next: Option<usize>,
}

/// Bounded O(1) LRU cache storing cacheable [`WebResourcePayload`] entries with active lease
/// accounting.
///
/// Hard invariants maintained after every mutation:
/// - `total_bytes <= max_bytes`
/// - `map.len() <= max_entries`
/// - Removing or evicting an entry drops the cache's own [`WebResourcePayload`] immediately; any
///   outstanding [`WebResourceLease`] keeps its own `Arc<[u8]>` alive until the last lease drops.
pub(crate) struct WebResourceCache {
    slots: Vec<Option<Node>>,
    free_slots: Vec<usize>,
    map: FxHashMap<CacheKey, usize>,
    head: Option<usize>, // Most recently used
    tail: Option<usize>, // Least recently used
    total_bytes: usize,
    max_bytes: usize,
    max_entries: usize,
    max_entry_bytes: usize,
    sliding_expiration: Option<Duration>,
    total_active_leases: Rc<Cell<usize>>,
    hits: u64,
    misses: u64,
    evictions: u64,
}

impl WebResourceCache {
    pub(crate) fn new(policy: &WebResourcePolicy) -> Self {
        Self {
            slots: Vec::new(),
            free_slots: Vec::new(),
            map: FxHashMap::default(),
            head: None,
            tail: None,
            total_bytes: 0,
            max_bytes: policy.max_cache_bytes,
            max_entries: policy.max_cache_entries,
            max_entry_bytes: policy.max_cache_entry_bytes,
            sliding_expiration: policy.sliding_expiration,
            total_active_leases: Rc::new(Cell::new(0)),
            hits: 0,
            misses: 0,
            evictions: 0,
        }
    }

    pub(crate) fn apply_policy(&mut self, policy: &WebResourcePolicy, now: Duration) {
        self.max_bytes = policy.max_cache_bytes;
        self.max_entries = policy.max_cache_entries;
        self.max_entry_bytes = policy.max_cache_entry_bytes;
        self.sliding_expiration = policy.sliding_expiration;
        self.purge_expired(now);
        self.evict_to_budget(self.max_bytes, self.max_entries);
    }

    pub(crate) fn get(&mut self, key: &CacheKey, now: Duration) -> Option<WebResourceLease> {
        let Some(&idx) = self.map.get(key) else {
            self.misses += 1;
            return None;
        };
        let expired = self.sliding_expiration.is_some_and(|ttl| {
            let last = self.slots[idx].as_ref().map(|n| n.last_accessed).unwrap_or(now);
            now.saturating_sub(last) >= ttl
        });
        if expired {
            self.remove_slot(idx);
            self.evictions += 1;
            self.misses += 1;
            return None;
        }
        self.move_to_front(idx);
        let node = self.slots[idx].as_mut().expect("valid cache slot");
        node.last_accessed = now;
        let payload = node.payload.clone();
        let entry_leases = Rc::clone(&node.active_leases);
        self.hits += 1;
        Some(self.make_lease(payload, entry_leases))
    }

    /// Inserts `payload` if it is eligible for strong caching under the current budget, returning
    /// a [`WebResourceLease`] over the payload.
    pub(crate) fn insert_and_lease(
        &mut self,
        key: CacheKey,
        payload: WebResourcePayload,
        now: Duration,
    ) -> WebResourceLease {
        let bytes = payload.len();
        if !payload.is_cacheable()
            || self.max_bytes == 0
            || self.max_entries == 0
            || bytes > self.max_entry_bytes
            || bytes > self.max_bytes
        {
            return WebResourceLease::standalone(payload);
        }

        if let Some(&existing) = self.map.get(&key) {
            self.remove_slot(existing);
        }

        let target_bytes = self.max_bytes.saturating_sub(bytes);
        let target_entries = self.max_entries.saturating_sub(1);
        self.evict_to_budget(target_bytes, target_entries);

        let entry_leases = Rc::new(Cell::new(0));
        let lease = self.make_lease(payload.clone(), Rc::clone(&entry_leases));
        let node = Node {
            key: key.clone(),
            payload,
            bytes,
            last_accessed: now,
            active_leases: entry_leases,
            prev: None,
            next: None,
        };
        let idx = if let Some(free) = self.free_slots.pop() {
            self.slots[free] = Some(node);
            free
        } else {
            let idx = self.slots.len();
            self.slots.push(Some(node));
            idx
        };
        self.total_bytes = self.total_bytes.saturating_add(bytes);
        self.map.insert(key, idx);
        self.push_front(idx);
        lease
    }

    pub(crate) fn invalidate_uri(&mut self, uri: &str) {
        let indices: Vec<usize> = self
            .map
            .iter()
            .filter_map(|(k, &idx)| (k.resolved_uri == uri).then_some(idx))
            .collect();
        for idx in indices {
            self.remove_slot(idx);
            self.evictions += 1;
        }
    }

    pub(crate) fn purge_expired(&mut self, now: Duration) {
        let Some(ttl) = self.sliding_expiration else {
            return;
        };
        let mut cursor = self.tail;
        while let Some(idx) = cursor {
            let (prev, expired) = match self.slots[idx].as_ref() {
                Some(node) => (node.prev, now.saturating_sub(node.last_accessed) >= ttl),
                None => break,
            };
            if expired {
                self.remove_slot(idx);
                self.evictions += 1;
            }
            cursor = prev;
        }
    }

    pub(crate) fn trim_memory(&mut self, level: MemoryTrimLevel, now: Duration) {
        match level {
            MemoryTrimLevel::Idle => {
                self.purge_expired(now);
            }
            MemoryTrimLevel::Background => {
                self.purge_expired(now);
                let half_bytes = self.max_bytes / 2;
                let half_entries = (self.max_entries / 2).max(1);
                self.evict_to_budget(half_bytes, half_entries);
            }
            MemoryTrimLevel::Critical => {
                self.clear();
            }
        }
    }

    pub(crate) fn clear(&mut self) {
        let count = self.map.len() as u64;
        self.map.clear();
        self.slots.clear();
        self.free_slots.clear();
        self.head = None;
        self.tail = None;
        self.total_bytes = 0;
        self.evictions = self.evictions.saturating_add(count);
    }

    pub(crate) fn stats(&self, in_flight: usize, coalesced_hits: u64) -> WebResourceCacheStats {
        WebResourceCacheStats {
            entries: self.map.len(),
            bytes: self.total_bytes,
            active_leases: self.total_active_leases.get(),
            in_flight,
            hits: self.hits,
            misses: self.misses,
            evictions: self.evictions,
            coalesced_hits,
        }
    }

    fn make_lease(&self, payload: WebResourcePayload, entry_leases: Rc<Cell<usize>>) -> WebResourceLease {
        let total_acq = Rc::clone(&self.total_active_leases);
        let entry_acq = Rc::clone(&entry_leases);
        let on_acquire: Rc<dyn Fn()> = Rc::new(move || {
            entry_acq.set(entry_acq.get().saturating_add(1));
            total_acq.set(total_acq.get().saturating_add(1));
        });
        let total_rel = Rc::clone(&self.total_active_leases);
        let entry_rel = entry_leases;
        let on_release: Rc<dyn Fn()> = Rc::new(move || {
            entry_rel.set(entry_rel.get().saturating_sub(1));
            total_rel.set(total_rel.get().saturating_sub(1));
        });
        WebResourceLease::tracked(payload, on_acquire, on_release)
    }

    /// Evicts entries from least-recently-used to most-recently-used until both `target_bytes`
    /// and `target_entries` hold. Prefers unleased entries on pass 1, then detaches leased entries
    /// on pass 2 if still over budget (live leases remain valid until dropped).
    fn evict_to_budget(&mut self, target_bytes: usize, target_entries: usize) {
        // Pass 1: evict unleased entries from tail to head.
        let mut cursor = self.tail;
        while (self.total_bytes > target_bytes || self.map.len() > target_entries) && cursor.is_some() {
            let idx = cursor.unwrap();
            let (prev, is_unleased) = match self.slots[idx].as_ref() {
                Some(node) => (node.prev, node.active_leases.get() == 0),
                None => break,
            };
            if is_unleased {
                self.remove_slot(idx);
                self.evictions += 1;
            }
            cursor = prev;
        }
        // Pass 2: if still over budget, detach LRU leased entries from cache map.
        while self.total_bytes > target_bytes || self.map.len() > target_entries {
            let Some(idx) = self.tail else { break };
            self.remove_slot(idx);
            self.evictions += 1;
        }
    }

    fn push_front(&mut self, idx: usize) {
        let old_head = self.head;
        if let Some(node) = self.slots[idx].as_mut() {
            node.prev = None;
            node.next = old_head;
        }
        if let Some(head_idx) = old_head {
            if let Some(head_node) = self.slots[head_idx].as_mut() {
                head_node.prev = Some(idx);
            }
        } else {
            self.tail = Some(idx);
        }
        self.head = Some(idx);
    }

    fn unlink(&mut self, idx: usize) {
        let (prev, next) = match self.slots[idx].as_mut() {
            Some(node) => {
                let pair = (node.prev, node.next);
                node.prev = None;
                node.next = None;
                pair
            }
            None => return,
        };
        match prev {
            Some(p) => {
                if let Some(p_node) = self.slots[p].as_mut() {
                    p_node.next = next;
                }
            }
            None => self.head = next,
        }
        match next {
            Some(n) => {
                if let Some(n_node) = self.slots[n].as_mut() {
                    n_node.prev = prev;
                }
            }
            None => self.tail = prev,
        }
    }

    fn move_to_front(&mut self, idx: usize) {
        if self.head == Some(idx) {
            return;
        }
        self.unlink(idx);
        self.push_front(idx);
    }

    fn remove_slot(&mut self, idx: usize) {
        self.unlink(idx);
        if let Some(node) = self.slots[idx].take() {
            self.map.remove(&node.key);
            self.total_bytes = self.total_bytes.saturating_sub(node.bytes);
            self.free_slots.push(idx);
        }
    }
}

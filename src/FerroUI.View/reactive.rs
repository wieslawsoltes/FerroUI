//! Fine-grained reactivity: signals, memos, effects and the owners that
//! dispose them.
//!
//! A [`Signal`] holds a value. An [`effect`] runs a closure, records the
//! signals and memos it reads, and runs it again when one of them changes; a
//! [`Memo`] is a value computed the same way and read like a signal. This is
//! how a property of a control follows state: the element sets the property
//! from an effect (`text: move || format!(..)`), so a change updates exactly
//! that property, with no tree to compare.
//!
//! Handles are `Copy`: they are indices into a runtime of the thread, so a
//! `move` closure takes a signal without a clone. Every signal, memo and
//! effect belongs to the [`Owner`] that was current when it was made (an
//! effect is the owner of what is made while it runs), and is disposed with
//! it: a mounted element tree has an owner that ends with it, and the owner
//! of an effect disposes what the effect made before it runs again. Using a
//! handle after its owner was disposed panics.
//!
//! Changes propagate when the outermost write ends: a write marks the
//! effects and memos that read the value as dirty, and the dirty effects run
//! (reading a dirty memo computes it again first). [`batch`] defers the runs
//! until the end of a group of writes.

use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::rc::Rc;

/// The identity of a node of the runtime: its slot and the generation of the
/// slot, so that a handle of a disposed node is never taken for the node that
/// reused its slot.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct NodeId {
    index: u32,
    generation: u32,
}

impl NodeId {
    fn as_u64(self) -> u64 {
        (u64::from(self.generation) << 32) | u64::from(self.index)
    }
}

/// Three-state glitch-free reactivity state:
/// - `Clean`: up to date with all sources.
/// - `Check`: at least one upstream memo may have changed; verify sources before recomputing.
/// - `Dirty`: a direct source changed; must recompute/re-run.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[repr(u8)]
enum NodeState {
    Clean = 0,
    Check = 1,
    Dirty = 2,
}

const NODE_ALIVE: u8 = 1 << 0;
/// The subscribers hold entries of nodes that follow the node no more.
const NODE_STALE: u8 = 1 << 1;
/// Some of those nodes may be alive (they stopped reading the node): only a look at what
/// each subscriber follows tells them from the others.
const NODE_STALE_FOLLOWERS: u8 = 1 << 2;
/// The effect waits in the scheduler.
const NODE_QUEUED: u8 = 1 << 3;

enum Kind {
    /// A value that is written from outside.
    Signal,
    /// A computed value: the closure computes it into its cell and says
    /// whether it changed.
    Memo(Rc<dyn Fn() -> bool>),
    /// A closure that runs again when what it read changes.
    Effect(Rc<dyn Fn()>),
    /// Owns what is made while it is current, and nothing else.
    Owner,
}

struct Node {
    generation: u32,
    /// Longest dependency path length from a `Signal` (`0` for signals/owners,
    /// `max(source.topological_depth) + 1` for memos and effects).
    topological_depth: u16,
    /// Clean / Check / Dirty state for glitch-free memo cutoff.
    state: NodeState,
    /// Packed `NODE_ALIVE`, `NODE_STALE`, `NODE_STALE_FOLLOWERS`, and `NODE_QUEUED` bits.
    flags: u8,
    kind: Kind,
    /// `Rc<RefCell<T>>` of a signal, `Rc<RefCell<Option<T>>>` of a memo.
    value: Option<Rc<dyn Any>>,
    /// The memos and effects that read the node. A long list also holds what left it since it
    /// was last swept ([`NODE_STALE`]): see [`Runtime::leave`].
    subscribers: Vec<NodeId>,
    /// The signals and memos the node read when it last ran; while it runs, those it has read
    /// in this run.
    sources: Vec<NodeId>,
    /// While the node runs: what it read in the run before. The first `kept` of them it has read
    /// again (they are in `sources` too); the rest it still follows, until the run ends without
    /// reading them. Empty between runs.
    previous: Vec<NodeId>,
    kept: usize,
    owner: Option<NodeId>,
    owned: Vec<NodeId>,
    cleanups: Vec<Box<dyn FnOnce()>>,
    /// The values provided to what the node owns (see [`provide_context`]).
    contexts: Vec<(TypeId, Rc<dyn Any>)>,
}

impl Node {
    #[inline(always)]
    fn is_alive(&self) -> bool {
        (self.flags & NODE_ALIVE) != 0
    }

    #[inline(always)]
    fn is_stale(&self) -> bool {
        (self.flags & NODE_STALE) != 0
    }

    #[inline(always)]
    fn has_stale_followers(&self) -> bool {
        (self.flags & NODE_STALE_FOLLOWERS) != 0
    }

    #[inline(always)]
    fn is_queued(&self) -> bool {
        (self.flags & NODE_QUEUED) != 0
    }

    #[inline(always)]
    fn set_flag(&mut self, bit: u8, value: bool) {
        if value {
            self.flags |= bit;
        } else {
            self.flags &= !bit;
        }
    }
}

/// The effects of one depth that wait to run, in the order they were told; the room is kept for the next flush.
#[derive(Default)]
struct DepthBucket {
    items: Vec<NodeId>,
    head: usize,
}

/// The effects that wait to run. Those that follow a signal itself run before those that follow a memo of it, and so on: an effect runs once
/// for a change, with all it reads up to date.
#[derive(Default)]
struct ReactiveScheduler {
    dirty_effects_by_depth: Vec<DepthBucket>,
    pending: usize,
    /// No effect of a smaller depth waits.
    min_dirty_depth: usize,
}

impl ReactiveScheduler {
    #[inline]
    fn enqueue(&mut self, id: NodeId, depth: u16) {
        let d = depth as usize;
        if self.dirty_effects_by_depth.len() <= d {
            self.dirty_effects_by_depth.resize_with(d + 1, DepthBucket::default);
        }
        self.dirty_effects_by_depth[d].items.push(id);
        if self.pending == 0 || d < self.min_dirty_depth {
            self.min_dirty_depth = d;
        }
        self.pending += 1;
    }

    #[inline]
    fn pop_next(&mut self) -> Option<NodeId> {
        if self.pending == 0 {
            return None;
        }
        // One waits, so the walk ends at it.
        while let Some(bucket) = self.dirty_effects_by_depth.get_mut(self.min_dirty_depth) {
            if let Some(id) = bucket.items.get(bucket.head).copied() {
                bucket.head += 1;
                if bucket.head == bucket.items.len() {
                    bucket.items.clear();
                    bucket.head = 0;
                }
                self.pending -= 1;
                return Some(id);
            }
            self.min_dirty_depth += 1;
        }
        self.pending = 0;
        None
    }

    #[inline]
    fn is_empty(&self) -> bool {
        self.pending == 0
    }
}

#[derive(Default)]
struct Runtime {
    nodes: RefCell<Vec<Node>>,
    free: RefCell<Vec<u32>>,
    /// The memo or effect that is running: what is read is its source.
    observer: Cell<Option<NodeId>>,
    /// What owns what is made now.
    owner: Cell<Option<NodeId>>,
    scheduler: RefCell<ReactiveScheduler>,
    batch_depth: Cell<u32>,
    /// Depth of active deferred frame batches (`frame_batch` / `enter_frame_batch`).
    frame_batch_depth: Cell<u32>,
    /// Whether a pre-layout render flush has been scheduled with `MediaContext`.
    render_flush_scheduled: Cell<bool>,
    /// Whether the pre-layout hook has been registered with `MediaContext` on this thread.
    pre_layout_hook_registered: Cell<bool>,
    flushing: Cell<bool>,
    /// Counts the propagations of changes: what one write (or batch) runs.
    #[cfg(debug_assertions)]
    propagation: Cell<u64>,
}

ferroui_base::ferro_thread_local! {
    static RUNTIME: Runtime = Runtime::default();
}

fn with_runtime<R>(f: impl FnOnce(&Runtime) -> R) -> R {
    RUNTIME.with(f)
}

impl Runtime {
    fn create(&self, kind: Kind, value: Option<Rc<dyn Any>>) -> NodeId {
        let owner = self.owner.get();
        let node = Node {
            generation: 0,
            topological_depth: 0,
            state: NodeState::Clean,
            flags: NODE_ALIVE,
            kind,
            value,
            subscribers: Vec::new(),
            sources: Vec::new(),
            previous: Vec::new(),
            kept: 0,
            owner,
            owned: Vec::new(),
            cleanups: Vec::new(),
            contexts: Vec::new(),
        };
        let mut nodes = self.nodes.borrow_mut();
        let id = match self.free.borrow_mut().pop() {
            Some(index) => {
                let slot = &mut nodes[index as usize];
                let generation = slot.generation + 1;
                *slot = Node { generation, ..node };
                NodeId { index, generation }
            }
            None => {
                nodes.push(node);
                NodeId { index: (nodes.len() - 1) as u32, generation: 0 }
            }
        };
        if let Some(owner) = owner {
            Self::own(&mut nodes, owner, id);
        }
        id
    }

    /// Adds `id` to what `owner` owns. A long list keeps the nodes that were disposed one by
    /// one (see [`dispose`](Self::dispose)); they are taken out here before the list would grow,
    /// so the list is never longer than twice what is alive in it and what it had room for.
    #[inline]
    fn own(nodes: &mut [Node], owner: NodeId, id: NodeId) {
        let Some(node) = Self::node_mut(nodes, owner) else { return };
        if node.owned.len() == node.owned.capacity() && node.owned.len() > Self::SHORT_LIST {
            Self::sweep_owned(nodes, owner);
            let Some(node) = Self::node_mut(nodes, owner) else { return };
            node.owned.push(id);
            return;
        }
        node.owned.push(id);
    }

    /// Takes the disposed nodes out of what `owner` owns.
    #[cold]
    #[inline(never)]
    fn sweep_owned(nodes: &mut [Node], owner: NodeId) {
        let Some(node) = Self::node_mut(nodes, owner) else { return };
        let mut owned = std::mem::take(&mut node.owned);
        owned.retain(|owned| Self::node_mut(nodes, *owned).is_some());
        if let Some(node) = Self::node_mut(nodes, owner) {
            node.owned = owned;
        }
    }

    /// A list up to this long is searched for the entry that leaves it; a longer one keeps the
    /// entry until it is swept.
    const SHORT_LIST: usize = 16;

    /// `subscriber` follows `source` no more: it stopped reading it (`alive`), or it is being
    /// disposed.
    ///
    /// A list of a few subscribers is searched and the entry taken out. A signal every element of
    /// a screen reads has thousands, and a search for each one that leaves costs the size of the
    /// screen for each element that goes: a screen that is disposed, or a list whose rows leave,
    /// cost the square of its size. The entry of a long list stays where it is and the list is
    /// marked: [`swept`](Self::sweep) before the source notifies, before a subscriber is added to
    /// a full list, and before a subscriber that may have an entry in it follows it again. A
    /// disposed node is told from the others by its generation, a node that stopped reading by
    /// what it follows, so nothing is recorded for an entry.
    #[inline]
    fn leave(nodes: &mut [Node], source: NodeId, subscriber: NodeId, alive: bool) {
        let Some(node) = Self::node_mut(nodes, source) else { return };
        if node.subscribers.len() <= Self::SHORT_LIST {
            node.subscribers.retain(|known| *known != subscriber);
        } else {
            node.set_flag(NODE_STALE, true);
            if alive {
                node.set_flag(NODE_STALE_FOLLOWERS, true);
            }
        }
    }

    /// Takes out of the subscribers of `source` the entries of what left it ([`leave`](Self::leave)),
    /// and every entry of `adding`, a node that is about to be added: an entry it has is one it
    /// left, whatever it follows by now.
    #[cold]
    #[inline(never)]
    fn sweep(nodes: &mut [Node], source: NodeId, adding: Option<NodeId>) {
        let Some(node) = Self::node_mut(nodes, source) else { return };
        let followers = node.has_stale_followers();
        node.set_flag(NODE_STALE | NODE_STALE_FOLLOWERS, false);
        let mut subscribers = std::mem::take(&mut node.subscribers);
        subscribers.retain(|subscriber| {
            let Some(node) = nodes.get(subscriber.index as usize) else { return false };
            if !node.is_alive() || node.generation != subscriber.generation || Some(*subscriber) == adding {
                return false;
            }
            // While a node runs, what it has not read again yet is followed still.
            let unread = node.previous.get(node.kept..);
            !followers || node.sources.contains(&source) || unread.is_some_and(|unread| unread.contains(&source))
        });
        if let Some(node) = Self::node_mut(nodes, source) {
            node.subscribers = subscribers;
        }
    }

    /// Adds `subscriber`, which did not follow `source` until now, to the subscribers of
    /// `source`.
    #[inline]
    fn subscribe(nodes: &mut [Node], source: NodeId, subscriber: NodeId) {
        let Some(node) = Self::node_mut(nodes, source) else { return };
        // An entry of the subscriber itself may be among what left, and a full list is swept
        // before it grows.
        if node.is_stale() && (node.has_stale_followers() || node.subscribers.len() == node.subscribers.capacity()) {
            Self::sweep(nodes, source, Some(subscriber));
            let Some(node) = Self::node_mut(nodes, source) else { return };
            node.subscribers.push(subscriber);
            return;
        }
        node.subscribers.push(subscriber);
    }

    /// [`subscribers_of`](Self::subscribers_of) as a call: a memo whose value is another one.
    #[inline(never)]
    fn subscribers_of_memo(nodes: &mut [Node], id: NodeId) -> Vec<NodeId> {
        Self::subscribers_of(nodes, id)
    }

    /// The subscribers of `id` to notify: without what left it.
    #[inline]
    fn subscribers_of(nodes: &mut [Node], id: NodeId) -> Vec<NodeId> {
        let Some(node) = Self::node_mut(nodes, id) else { return Vec::new() };
        if node.is_stale() {
            Self::sweep(nodes, id, None);
            return Self::node_mut(nodes, id).map(|node| node.subscribers.clone()).unwrap_or_default();
        }
        node.subscribers.clone()
    }

    #[inline]
    fn node_mut(nodes: &mut [Node], id: NodeId) -> Option<&mut Node> {
        #[cfg(test)]
        NODES_LOOKED_FOR.set(NODES_LOOKED_FOR.get() + 1);
        nodes.get_mut(id.index as usize).filter(|node| node.is_alive() && node.generation == id.generation)
    }

    fn is_alive(&self, id: NodeId) -> bool {
        let nodes = self.nodes.borrow();
        nodes.get(id.index as usize).is_some_and(|node| node.is_alive() && node.generation == id.generation)
    }

    fn value(&self, id: NodeId) -> Rc<dyn Any> {
        Self::value_in(&self.nodes.borrow(), id)
    }

    #[inline]
    fn value_in(nodes: &[Node], id: NodeId) -> Rc<dyn Any> {
        match nodes.get(id.index as usize) {
            Some(node) if node.is_alive() && node.generation == id.generation => {
                node.value.clone().expect("the node holds a value")
            }
            _ => panic!("a signal or memo was used after its owner was disposed"),
        }
    }

    /// The value of `id`, and records that the running memo or effect reads it.
    #[inline]
    fn read(&self, id: NodeId) -> Rc<dyn Any> {
        let Some(observer) = self.observer.get() else { return self.value(id) };
        let mut nodes = self.nodes.borrow_mut();
        Self::track(&mut nodes, id, observer);
        Self::value_in(&nodes, id)
    }

    /// Propagates an increased `topological_depth` downward through existing subscribers.
    #[cold]
    #[inline(never)]
    fn propagate_depth(nodes: &mut [Node], start: NodeId) {
        let mut stack = vec![start];
        while let Some(id) = stack.pop() {
            let Some(depth) = Self::node_mut(nodes, id).map(|n| n.topological_depth) else { continue };
            let next_depth = depth.saturating_add(1);
            let subs = Self::subscribers_of(nodes, id);
            for sub in subs {
                if let Some(sub_node) = Self::node_mut(nodes, sub) {
                    if sub_node.topological_depth < next_depth {
                        sub_node.topological_depth = next_depth;
                        if matches!(sub_node.kind, Kind::Memo(_)) {
                            stack.push(sub);
                        }
                    }
                }
            }
        }
    }

    /// Records that the running memo or effect, `observer`, read `source`.
    ///
    /// A node is among the subscribers of exactly what it has as a source (in `sources`, or in
    /// what is left of `previous` while it runs), so whether it follows `source` already is a
    /// question to its own few sources and never to the subscribers of `source`, which for a
    /// signal every element of a screen reads are thousands. A run that reads what the run
    /// before read, in the same order, touches no list of subscribers at all.
    fn track(nodes: &mut [Node], source: NodeId, observer: NodeId) {
        let Some(source_depth) = Self::node_mut(nodes, source).map(|n| n.topological_depth) else {
            return;
        };
        let min_observer_depth = source_depth.saturating_add(1);
        let Some(node) = Self::node_mut(nodes, observer) else { return };
        if node.sources.contains(&source) {
            return;
        }
        let depth_grew = if node.topological_depth < min_observer_depth {
            node.topological_depth = min_observer_depth;
            matches!(node.kind, Kind::Memo(_)) && !node.subscribers.is_empty()
        } else {
            false
        };
        // Read in the run before: the node follows it already. The next of them in the order of
        // that run is the usual case; any other is moved there.
        let followed = match node.previous[node.kept..].iter().position(|previous| *previous == source) {
            Some(offset) => {
                let kept = node.kept;
                node.previous.swap(kept, kept + offset);
                node.kept += 1;
                true
            }
            None => false,
        };
        node.sources.push(source);
        if !followed {
            Self::subscribe(nodes, source, observer);
        }
        if depth_grew {
            Self::propagate_depth(nodes, observer);
        }
    }

    /// The beginning of a run of a node: what it read before becomes what it may read again.
    #[inline]
    fn begin_tracking(node: &mut Node) {
        // What the run before left in `previous` is nothing, unless it did not end (a panic
        // unwound through it): then it is what that run had not read again, which is followed
        // still. The two lists change places, so a run fills the list of two runs ago and no
        // run of an effect that reads what it read before asks for memory.
        let kept = std::mem::take(&mut node.kept);
        std::mem::swap(&mut node.previous, &mut node.sources);
        if !node.sources.is_empty() {
            let Node { previous, sources, .. } = node;
            previous.extend(sources.drain(..).skip(kept));
        }
    }

    /// The end of a run of `id`: what the run did not read again is followed no more.
    fn end_tracking(&self, id: NodeId) {
        let mut nodes = self.nodes.borrow_mut();
        let Some(node) = Self::node_mut(&mut nodes, id) else { return };
        let kept = std::mem::take(&mut node.kept);
        if kept == node.previous.len() {
            // Every source read again: the list is kept for the next run, emptied.
            node.previous.clear();
            return;
        }
        let mut unread = std::mem::take(&mut node.previous);
        for source in unread.drain(kept..) {
            Self::leave(&mut nodes, source, id, true);
        }
        unread.clear();
        if let Some(node) = Self::node_mut(&mut nodes, id) {
            node.previous = unread;
        }
    }

    /// Marks direct subscribers `Dirty`, transitive memo subscribers `Check`, and either flushes
    /// synchronously or defers to `DispatcherPriority::RENDER` when inside a frame batch.
    fn notify(&self, id: NodeId) {
        {
            let mut nodes = self.nodes.borrow_mut();
            let Some(src) = Self::node_mut(&mut nodes, id) else { return };
            if src.is_stale() {
                Self::sweep(&mut nodes, id, None);
            }
            let src_idx = id.index as usize;
            let count = match nodes.get(src_idx) {
                Some(n) if n.is_alive() && n.generation == id.generation => n.subscribers.len(),
                _ => return,
            };
            if count == 0 {
                return;
            }
            let mut scheduler = self.scheduler.borrow_mut();
            let mut pending_memos: Vec<NodeId> = Vec::new();
            for i in 0..count {
                let sub = nodes[src_idx].subscribers[i];
                Self::mark_node_inline(&mut nodes, &mut scheduler, sub, NodeState::Dirty, None, &mut pending_memos);
            }
            while let Some(memo_id) = pending_memos.pop() {
                let Some(memo) = Self::node_mut(&mut nodes, memo_id) else { continue };
                if memo.is_stale() {
                    Self::sweep(&mut nodes, memo_id, None);
                }
                let m_idx = memo_id.index as usize;
                let m_count = match nodes.get(m_idx) {
                    Some(n) if n.is_alive() && n.generation == memo_id.generation => n.subscribers.len(),
                    _ => continue,
                };
                for i in 0..m_count {
                    let sub = nodes[m_idx].subscribers[i];
                    Self::mark_node_inline(
                        &mut nodes,
                        &mut scheduler,
                        sub,
                        NodeState::Check,
                        None,
                        &mut pending_memos,
                    );
                }
            }
        }
        if self.batch_depth.get() > 0 || self.flushing.get() {
            return;
        }
        if self.frame_batch_depth.get() > 0 {
            self.schedule_render_flush();
        } else {
            self.flush();
        }
    }

    #[inline(always)]
    fn mark_node_inline(
        nodes: &mut [Node],
        scheduler: &mut ReactiveScheduler,
        id: NodeId,
        target_state: NodeState,
        skip_node: Option<NodeId>,
        pending_memos: &mut Vec<NodeId>,
    ) {
        if skip_node == Some(id) {
            return;
        }
        let Some(node) = Self::node_mut(nodes, id) else { return };
        let previous_state = node.state;
        if previous_state >= target_state {
            if matches!(node.kind, Kind::Effect(_)) && !node.is_queued() {
                node.set_flag(NODE_QUEUED, true);
                scheduler.enqueue(id, node.topological_depth);
            }
            return;
        }
        node.state = target_state;
        match node.kind {
            Kind::Effect(_) => {
                if !node.is_queued() {
                    node.set_flag(NODE_QUEUED, true);
                    scheduler.enqueue(id, node.topological_depth);
                }
            }
            Kind::Memo(_) => {
                if previous_state == NodeState::Clean && !node.subscribers.is_empty() {
                    pending_memos.push(id);
                }
            }
            _ => {}
        }
    }

    /// Marks `id` with at least `target_state` (`Dirty` for direct signal/changed-memo edges,
    /// `Check` for transitive downstream edges). Effects are deduplicated into depth buckets.
    /// When `skip_node` is `Some(active)` (during lazy memo evaluation inside a running observer),
    /// `active` is not re-dirtied or re-enqueued because it is already reading the fresh value.
    fn mark_state(&self, id: NodeId, target_state: NodeState, skip_node: Option<NodeId>) {
        if skip_node == Some(id) {
            return;
        }
        let mut nodes = self.nodes.borrow_mut();
        let mut scheduler = self.scheduler.borrow_mut();
        let mut pending_memos: Vec<NodeId> = Vec::new();
        Self::mark_node_inline(&mut nodes, &mut scheduler, id, target_state, skip_node, &mut pending_memos);
        while let Some(memo_id) = pending_memos.pop() {
            let Some(memo) = Self::node_mut(&mut nodes, memo_id) else { continue };
            if memo.is_stale() {
                Self::sweep(&mut nodes, memo_id, None);
            }
            let m_idx = memo_id.index as usize;
            let m_count = match nodes.get(m_idx) {
                Some(n) if n.is_alive() && n.generation == memo_id.generation => n.subscribers.len(),
                _ => continue,
            };
            for i in 0..m_count {
                let sub = nodes[m_idx].subscribers[i];
                Self::mark_node_inline(
                    &mut nodes,
                    &mut scheduler,
                    sub,
                    NodeState::Check,
                    skip_node,
                    &mut pending_memos,
                );
            }
        }
    }

    fn schedule_render_flush(&self) {
        if self.scheduler.borrow().is_empty() {
            return;
        }
        if !self.pre_layout_hook_registered.replace(true) {
            ferroui_base::media::MediaContext::register_pre_layout_flush(Rc::new(flush_pending_effects));
        }
        if !self.render_flush_scheduled.replace(true) {
            ferroui_base::media::MediaContext::instance().begin_invoke_on_render(Rc::new(flush_pending_effects));
        }
    }

    /// Ensures a memo or effect source `id` is up to date before a consumer checks/reads it.
    /// When a memo recomputes and its value actually changes, its direct subscribers are promoted
    /// to `Dirty` (excluding any currently executing observer that is already pulling this value).
    fn update_if_necessary(&self, id: NodeId) {
        let state_and_kind = {
            let mut nodes = self.nodes.borrow_mut();
            let Some(node) = Self::node_mut(&mut nodes, id) else { return };
            match node.kind {
                Kind::Memo(_) => Some(node.state),
                _ => None,
            }
        };
        let Some(state) = state_and_kind else { return };
        if state == NodeState::Clean {
            return;
        }
        if state == NodeState::Check {
            let sources = {
                let mut nodes = self.nodes.borrow_mut();
                Self::node_mut(&mut nodes, id).map(|n| n.sources.clone()).unwrap_or_default()
            };
            for source in sources {
                self.update_if_necessary(source);
                let now_dirty = {
                    let mut nodes = self.nodes.borrow_mut();
                    Self::node_mut(&mut nodes, id).is_some_and(|n| n.state == NodeState::Dirty)
                };
                if now_dirty {
                    break;
                }
            }
            let still_check = {
                let mut nodes = self.nodes.borrow_mut();
                match Self::node_mut(&mut nodes, id) {
                    Some(node) if node.state == NodeState::Check => {
                        node.state = NodeState::Clean;
                        true
                    }
                    _ => false,
                }
            };
            if still_check {
                return;
            }
        }
        let is_dirty = {
            let mut nodes = self.nodes.borrow_mut();
            Self::node_mut(&mut nodes, id).is_some_and(|n| n.state == NodeState::Dirty)
        };
        if is_dirty {
            let changed = self.run(id);
            if changed {
                let active_observer = self.observer.get();
                let subscribers = Self::subscribers_of_memo(&mut self.nodes.borrow_mut(), id);
                for subscriber in subscribers {
                    self.mark_state(subscriber, NodeState::Dirty, active_observer);
                }
            }
        }
    }

    /// Drains all queued effects in strictly ascending `topological_depth` order.
    fn flush(&self) {
        if self.batch_depth.get() > 0 || self.flushing.get() {
            return;
        }
        self.render_flush_scheduled.set(false);
        if self.scheduler.borrow().is_empty() {
            return;
        }
        self.flushing.set(true);
        #[cfg(debug_assertions)]
        self.propagation.set(self.propagation.get() + 1);
        loop {
            let next = self.scheduler.borrow_mut().pop_next();
            let Some(id) = next else { break };
            let state = {
                let mut nodes = self.nodes.borrow_mut();
                match Self::node_mut(&mut nodes, id) {
                    Some(node) => {
                        if node.state != NodeState::Check {
                            node.set_flag(NODE_QUEUED, false);
                        }
                        node.state
                    }
                    None => continue,
                }
            };
            match state {
                NodeState::Clean => continue,
                NodeState::Check => {
                    // Keep `NODE_QUEUED` set while checking upstream memos so a memo promoting
                    // this effect to `Dirty` updates its state in place without re-enqueuing it.
                    let sources = {
                        let mut nodes = self.nodes.borrow_mut();
                        Self::node_mut(&mut nodes, id).map(|n| n.sources.clone()).unwrap_or_default()
                    };
                    for source in sources {
                        self.update_if_necessary(source);
                        let promoted = {
                            let mut nodes = self.nodes.borrow_mut();
                            Self::node_mut(&mut nodes, id).is_some_and(|n| n.state == NodeState::Dirty)
                        };
                        if promoted {
                            break;
                        }
                    }
                    let should_run = {
                        let mut nodes = self.nodes.borrow_mut();
                        match Self::node_mut(&mut nodes, id) {
                            Some(node) if node.state == NodeState::Dirty => {
                                node.set_flag(NODE_QUEUED, false);
                                true
                            }
                            Some(node) => {
                                node.set_flag(NODE_QUEUED, false);
                                node.state = NodeState::Clean;
                                false
                            }
                            None => false,
                        }
                    };
                    if should_run {
                        self.run(id);
                    }
                }
                NodeState::Dirty => {
                    self.run(id);
                }
            }
        }
        self.flushing.set(false);
    }

    /// Runs a memo or an effect: what it made and read before is let go, and
    /// it is the observer and the owner while it runs.
    fn run(&self, id: NodeId) -> bool {
        let kind = {
            let mut nodes = self.nodes.borrow_mut();
            let Some(mut node) = Self::node_mut(&mut nodes, id) else { return false };
            if !node.owned.is_empty() || !node.cleanups.is_empty() {
                drop(nodes);
                self.dispose_owned(id);
                nodes = self.nodes.borrow_mut();
                match Self::node_mut(&mut nodes, id) {
                    Some(again) => node = again,
                    None => return false,
                }
            }
            Self::begin_tracking(node);
            node.state = NodeState::Clean;
            match &node.kind {
                Kind::Memo(compute) => Some(Ok(compute.clone())),
                Kind::Effect(run) => Some(Err(run.clone())),
                _ => None,
            }
        };
        let previous = (self.observer.replace(Some(id)), self.owner.replace(Some(id)));
        let changed = match kind {
            Some(Ok(compute)) => compute(),
            Some(Err(run)) => {
                run();
                true
            }
            None => false,
        };
        self.observer.set(previous.0);
        self.owner.set(previous.1);
        self.end_tracking(id);
        changed
    }

    /// Disposes what the node owns and runs its cleanups. Whether there is such a node.
    fn dispose_owned(&self, id: NodeId) -> bool {
        let (owned, cleanups) = {
            let mut nodes = self.nodes.borrow_mut();
            match Self::node_mut(&mut nodes, id) {
                Some(node) => (std::mem::take(&mut node.owned), std::mem::take(&mut node.cleanups)),
                None => return false,
            }
        };
        for cleanup in cleanups.into_iter().rev() {
            cleanup();
        }
        for child in owned.into_iter().rev() {
            self.dispose(child);
        }
        true
    }

    fn dispose(&self, id: NodeId) {
        if !self.dispose_owned(id) {
            return;
        }
        let dropped = {
            // No code of a program runs from here to the end of the borrow.
            let nodes = &mut *self.nodes.borrow_mut();
            // A cleanup may have disposed the node.
            let Some(node) = Self::node_mut(nodes, id) else { return };
            // Who looks for the node from now on finds that it is not alive, and reads no more of it; its place is written as a whole when it is used again.
            node.flags = 0;
            let dropped = (std::mem::replace(&mut node.kind, Kind::Owner), std::mem::take(&mut node.contexts), node.value.take());
            let owner = node.owner.take();
            let subscribers = std::mem::take(&mut node.subscribers);
            // A node disposed while it runs also follows what it has not read again yet.
            let kept = std::mem::take(&mut node.kept);
            let (sources, previous) = (std::mem::take(&mut node.sources), std::mem::take(&mut node.previous));
            for source in sources {
                Self::leave(nodes, source, id, false);
            }
            for source in previous.into_iter().skip(kept) {
                Self::leave(nodes, source, id, false);
            }
            // An owner that lives on forgets the node. An owner of many (a list of rows) keeps
            // the entry, which is of no node once this one is disposed, until the list would
            // grow (`own`): rows that leave one by one do not each cost the number of rows.
            if let Some(owner) = owner.and_then(|owner| Self::node_mut(nodes, owner)) {
                if owner.owned.len() <= Self::SHORT_LIST {
                    owner.owned.retain(|owned| *owned != id);
                }
            }
            for subscriber in subscribers {
                if let Some(subscriber) = Self::node_mut(nodes, subscriber) {
                    subscriber.sources.retain(|source| *source != id);
                    // A subscriber that is running may have the node among what it read before.
                    if let Some(index) = subscriber.previous.iter().position(|source| *source == id) {
                        subscriber.previous.remove(index);
                        if index < subscriber.kept {
                            subscriber.kept -= 1;
                        }
                    }
                }
            }
            dropped
        };
        // The closure, the contexts and the value are dropped outside the borrow: dropping them may run code.
        drop(dropped);
        self.free.borrow_mut().push(id.index);
    }
}

/// How many memos and effects follow `signal` (tests).
#[cfg(test)]
pub(crate) fn subscriber_count<T>(signal: &Signal<T>) -> usize {
    with_runtime(|runtime| {
        let mut nodes = runtime.nodes.borrow_mut();
        Runtime::subscribers_of(&mut nodes, signal.id).len()
    })
}

#[cfg(test)]
ferroui_base::ferro_thread_local! {
    /// How often a node was looked for to be changed.
    pub(crate) static NODES_LOOKED_FOR: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many nodes of the runtime of the thread are alive: its signals, memos, effects and owners
/// (tests).
#[cfg(test)]
pub(crate) fn live_nodes() -> usize {
    with_runtime(|runtime| runtime.nodes.borrow().iter().filter(|node| node.is_alive()).count())
}

/// The size of a node of the runtime, which every signal, memo, effect and owner is (tests).
#[cfg(test)]
pub(crate) fn node_size() -> usize {
    std::mem::size_of::<Node>()
}

/// Returns the topological depth of a memo (tests).
#[cfg(test)]
pub(crate) fn memo_depth<T>(memo: &Memo<T>) -> u16 {
    with_runtime(|runtime| {
        let mut nodes = runtime.nodes.borrow_mut();
        Runtime::node_mut(&mut nodes, memo.id).map_or(0, |n| n.topological_depth)
    })
}

/// How many entries the list of subscribers of `signal` holds, with those of what left it and
/// was not taken out yet (tests).
#[cfg(test)]
pub(crate) fn subscriber_entries<T>(signal: &Signal<T>) -> usize {
    with_runtime(|runtime| {
        let mut nodes = runtime.nodes.borrow_mut();
        Runtime::node_mut(&mut nodes, signal.id).map_or(0, |node| node.subscribers.len())
    })
}

/// How many entries the list of what `owner` owns holds, with those of nodes that were disposed
/// and not taken out yet (tests).
#[cfg(test)]
pub(crate) fn owned_entries(owner: &Owner) -> usize {
    with_runtime(|runtime| {
        let mut nodes = runtime.nodes.borrow_mut();
        Runtime::node_mut(&mut nodes, owner.id).map_or(0, |node| node.owned.len())
    })
}

/// Where the two lists of sources of each memo and effect that follows `signal` are in memory:
/// the list of what it read in its last run, and the list its next run fills (tests).
#[cfg(test)]
pub(crate) fn tracking_lists<T>(signal: &Signal<T>) -> Vec<(usize, usize)> {
    with_runtime(|runtime| {
        let mut nodes = runtime.nodes.borrow_mut();
        let subscribers = Runtime::subscribers_of(&mut nodes, signal.id);
        subscribers
            .into_iter()
            .filter_map(|subscriber| {
                let node = Runtime::node_mut(&mut nodes, subscriber)?;
                Some((node.sources.as_ptr() as usize, node.previous.as_ptr() as usize))
            })
            .collect()
    })
}

/// A value that the reactive closures reading it follow. `Copy`: a `move`
/// closure takes it without a clone.
pub struct Signal<T: 'static> {
    id: NodeId,
    _marker: PhantomData<fn() -> T>,
}

impl<T: 'static> Clone for Signal<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> Copy for Signal<T> {}

impl<T: 'static> PartialEq for Signal<T> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<T: 'static> std::fmt::Debug for Signal<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Signal({:?})", self.id)
    }
}

/// Creates a signal that holds `value`, owned by the current owner.
pub fn signal<T: 'static>(value: T) -> Signal<T> {
    let id = with_runtime(|runtime| runtime.create(Kind::Signal, Some(Rc::new(RefCell::new(value)))));
    Signal { id, _marker: PhantomData }
}

impl<T: 'static> Signal<T> {
    fn cell(&self) -> Rc<RefCell<T>> {
        Self::cell_of(with_runtime(|runtime| runtime.value(self.id)))
    }

    #[inline]
    fn cell_of(value: Rc<dyn Any>) -> Rc<RefCell<T>> {
        value.downcast::<RefCell<T>>().unwrap_or_else(|_| panic!("a signal holds a value of its type"))
    }

    /// Calls `f` with the value, and records the read when a memo or an
    /// effect is running.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        let cell = Self::cell_of(with_runtime(|runtime| runtime.read(self.id)));
        let value = cell.borrow();
        f(&value)
    }

    /// Calls `f` with the value without recording the read.
    pub fn with_untracked<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        let cell = self.cell();
        let value = cell.borrow();
        f(&value)
    }

    /// A copy of the value; the read is recorded.
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.with(T::clone)
    }

    /// A copy of the value; the read is not recorded.
    pub fn get_untracked(&self) -> T
    where
        T: Clone,
    {
        self.with_untracked(T::clone)
    }

    /// Replaces the value, and runs what reads it.
    pub fn set(&self, value: T) {
        *self.cell().borrow_mut() = value;
        with_runtime(|runtime| runtime.notify(self.id));
    }

    /// Replaces the value when it differs from the one held; a value that is
    /// equal changes nothing and runs nothing.
    pub fn set_if_changed(&self, value: T)
    where
        T: PartialEq,
    {
        let changed = {
            let cell = self.cell();
            let mut slot = cell.borrow_mut();
            if *slot != value {
                *slot = value;
                true
            } else {
                false
            }
        };
        if changed {
            with_runtime(|runtime| runtime.notify(self.id));
        }
    }

    /// Changes the value in place, and runs what reads it.
    pub fn update(&self, f: impl FnOnce(&mut T)) {
        f(&mut self.cell().borrow_mut());
        with_runtime(|runtime| runtime.notify(self.id));
    }

    /// Changes the value in place and notifies subscribers only when `f` returns `true`.
    pub fn update_if_changed(&self, f: impl FnOnce(&mut T) -> bool) {
        let changed = f(&mut self.cell().borrow_mut());
        if changed {
            with_runtime(|runtime| runtime.notify(self.id));
        }
    }

    /// Takes the value, leaving the default, and runs what reads it.
    pub fn take(&self) -> T
    where
        T: Default,
    {
        let value = std::mem::take(&mut *self.cell().borrow_mut());
        with_runtime(|runtime| runtime.notify(self.id));
        value
    }

    /// The signal as a two-way value of a property: the property follows the
    /// signal, and a change of the property (the user typed, moved a slider)
    /// is written into the signal.
    pub fn two_way(self) -> TwoWay<T> {
        TwoWay(self)
    }

    /// Whether the owner of the signal is still alive.
    pub fn is_alive(&self) -> bool {
        with_runtime(|runtime| runtime.is_alive(self.id))
    }

    /// The identity of the signal: what values that follow it are compared
    /// by.
    pub(crate) fn source_id(&self) -> u64 {
        self.id.as_u64()
    }
}

/// A signal used as a two-way value of a property (see [`Signal::two_way`]).
pub struct TwoWay<T: 'static>(pub(crate) Signal<T>);

/// A value computed from signals and memos, computed again when one of them
/// changes and read like a signal. `Copy`.
pub struct Memo<T: 'static> {
    id: NodeId,
    _marker: PhantomData<fn() -> T>,
}

impl<T: 'static> Clone for Memo<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> Copy for Memo<T> {}

/// Creates a memo of `compute`, owned by the current owner. It is computed
/// when it is first read; `compute` gets the previous value.
pub fn memo<T: PartialEq + 'static>(compute: impl Fn(Option<&T>) -> T + 'static) -> Memo<T> {
    let cell: Rc<RefCell<Option<T>>> = Rc::new(RefCell::new(None));
    let target = cell.clone();
    let recompute = move || {
        let next = {
            let previous = target.borrow();
            compute(previous.as_ref())
        };
        let changed = target.borrow().as_ref() != Some(&next);
        if changed {
            *target.borrow_mut() = Some(next);
        }
        changed
    };
    let id = with_runtime(|runtime| {
        let id = runtime.create(Kind::Memo(Rc::new(recompute)), Some(cell));
        // Dirty until it is first read.
        let mut nodes = runtime.nodes.borrow_mut();
        if let Some(node) = Runtime::node_mut(&mut nodes, id) {
            node.state = NodeState::Dirty;
        }
        id
    });
    Memo { id, _marker: PhantomData }
}

impl<T: 'static> Memo<T> {
    /// Calls `f` with the value, computing it first when it is dirty; the read
    /// is recorded.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        let cell = with_runtime(|runtime| {
            runtime.update_if_necessary(self.id);
            runtime.read(self.id)
        })
            .downcast::<RefCell<Option<T>>>()
            .unwrap_or_else(|_| panic!("a memo holds a value of its type"));
        let value = cell.borrow();
        f(value.as_ref().expect("a memo that was read is computed"))
    }

    /// A copy of the value; the read is recorded.
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.with(T::clone)
    }

    /// A copy of the value; the read is not recorded.
    pub fn get_untracked(&self) -> T
    where
        T: Clone,
    {
        untrack(|| self.get())
    }

    /// The identity of the memo: what values that follow it are compared by.
    pub(crate) fn source_id(&self) -> u64 {
        self.id.as_u64()
    }
}

/// Runs `f` now and again whenever a signal or memo it read changes, until
/// its owner is disposed. What `f` makes while it runs is owned by the effect
/// and disposed before it runs again.
pub fn effect(f: impl Fn() + 'static) {
    with_runtime(|runtime| {
        let id = runtime.create(Kind::Effect(Rc::new(f)), None);
        runtime.run(id);
    });
}

/// Runs `f` once the current owner (or the running effect) is disposed or
/// runs again.
pub fn on_cleanup(f: impl FnOnce() + 'static) {
    with_runtime(|runtime| {
        let Some(owner) = runtime.owner.get() else { return };
        let mut nodes = runtime.nodes.borrow_mut();
        if let Some(node) = Runtime::node_mut(&mut nodes, owner) {
            node.cleanups.push(Box::new(f));
        }
    });
}

/// The number of the propagation of changes in progress (or the last one):
/// what the diagnostics count the runs of a component in.
#[cfg(debug_assertions)]
pub(crate) fn propagation() -> u64 {
    with_runtime(|runtime| runtime.propagation.get())
}

/// The state of the runtime around a run that may panic: the observer, the
/// owner, the depth of batches and whether changes are propagating. A panic
/// that unwinds through `Owner::with`, `untrack`, `batch` or a nested run
/// leaves them as they were inside; an error boundary puts them back.
pub(crate) struct Scope {
    observer: Option<NodeId>,
    owner: Option<NodeId>,
    batch_depth: u32,
    frame_batch_depth: u32,
    flushing: bool,
}

impl Scope {
    /// The state of the runtime now.
    pub(crate) fn save() -> Self {
        with_runtime(|runtime| Scope {
            observer: runtime.observer.get(),
            owner: runtime.owner.get(),
            batch_depth: runtime.batch_depth.get(),
            frame_batch_depth: runtime.frame_batch_depth.get(),
            flushing: runtime.flushing.get(),
        })
    }

    /// Puts the runtime back into the saved state.
    pub(crate) fn restore(self) {
        with_runtime(|runtime| {
            runtime.observer.set(self.observer);
            runtime.owner.set(self.owner);
            runtime.batch_depth.set(self.batch_depth);
            runtime.frame_batch_depth.set(self.frame_batch_depth);
            runtime.flushing.set(self.flushing);
        });
    }
}

/// Runs `f` without recording what it reads.
pub fn untrack<R>(f: impl FnOnce() -> R) -> R {
    let previous = with_runtime(|runtime| runtime.observer.replace(None));
    let result = f();
    with_runtime(|runtime| runtime.observer.set(previous));
    result
}

/// Runs `f`, and runs what its writes changed once, when it returns.
pub fn batch<R>(f: impl FnOnce() -> R) -> R {
    with_runtime(|runtime| runtime.batch_depth.set(runtime.batch_depth.get() + 1));
    let result = f();
    with_runtime(|runtime| {
        runtime.batch_depth.set(runtime.batch_depth.get() - 1);
        if runtime.batch_depth.get() == 0 {
            if runtime.frame_batch_depth.get() > 0 {
                runtime.schedule_render_flush();
            } else {
                runtime.flush();
            }
        }
    });
    result
}

/// Drains all deferred reactive effects in ascending topological depth order.
///
/// Called automatically by `MediaContext` at `DispatcherPriority::RENDER` immediately before
/// `LayoutManager::execute_layout_pass` whenever writes occurred inside a [`frame_batch`] or
/// [`ReactiveFrameBatchGuard`].
pub fn flush_pending_effects() {
    let _ = RUNTIME.try_with(|runtime| runtime.flush());
}

/// RAII guard that defers reactive effect execution across multiple signal writes until the
/// next `DispatcherPriority::RENDER` pre-layout flush (or an explicit [`flush_pending_effects`]).
pub struct ReactiveFrameBatchGuard {
    _not_send: PhantomData<*const ()>,
}

/// Enters a deferred frame-batching scope: signal writes accumulate deduplicated dirty effects
/// by topological depth and coalesce into a single pre-layout flush at `DispatcherPriority::RENDER`.
pub fn enter_frame_batch() -> ReactiveFrameBatchGuard {
    with_runtime(|runtime| runtime.frame_batch_depth.set(runtime.frame_batch_depth.get() + 1));
    ReactiveFrameBatchGuard { _not_send: PhantomData }
}

impl Drop for ReactiveFrameBatchGuard {
    fn drop(&mut self) {
        let _ = RUNTIME.try_with(|runtime| {
            let depth = runtime.frame_batch_depth.get().saturating_sub(1);
            runtime.frame_batch_depth.set(depth);
            if depth == 0 && runtime.batch_depth.get() == 0 && !runtime.scheduler.borrow().is_empty() {
                runtime.schedule_render_flush();
            }
        });
    }
}

/// Runs `f` with deferred frame batching enabled: all signal updates inside `f` coalesce into
/// a single top-down topological flush at `DispatcherPriority::RENDER` before layout.
pub fn frame_batch<R>(f: impl FnOnce() -> R) -> R {
    let _guard = enter_frame_batch();
    f()
}

/// What owns signals, memos and effects: they are disposed with it. A
/// mounted element tree has one; each item of a dynamic list has its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Owner {
    id: NodeId,
}

impl Owner {
    /// A new owner, owned by the current one (if any): disposed with it.
    pub fn new() -> Self {
        Owner { id: with_runtime(|runtime| runtime.create(Kind::Owner, None)) }
    }

    /// A new owner that no other owner disposes: the root of a tree.
    pub fn new_root() -> Self {
        let previous = with_runtime(|runtime| runtime.owner.replace(None));
        let owner = Self::new();
        with_runtime(|runtime| runtime.owner.set(previous));
        owner
    }

    /// The owner of what is made now, if any.
    pub fn current() -> Option<Self> {
        with_runtime(|runtime| runtime.owner.get()).map(|id| Owner { id })
    }

    /// Runs `f` with this owner current (and no observer: `f` itself is not
    /// reactive).
    pub fn with<R>(&self, f: impl FnOnce() -> R) -> R {
        let previous = with_runtime(|runtime| (runtime.owner.replace(Some(self.id)), runtime.observer.replace(None)));
        let result = f();
        with_runtime(|runtime| {
            runtime.owner.set(previous.0);
            runtime.observer.set(previous.1);
        });
        result
    }

    /// Disposes the owner and everything it owns; cleanups run.
    pub fn dispose(self) {
        with_runtime(|runtime| runtime.dispose(self.id));
    }

    /// Disposes the owner, unless the thread is being torn down and its runtime is gone: for
    /// what holds an owner and is dropped.
    pub(crate) fn try_dispose(self) {
        let _ = RUNTIME.try_with(|runtime| runtime.dispose(self.id));
    }

    /// Whether the owner was not disposed.
    pub fn is_alive(&self) -> bool {
        with_runtime(|runtime| runtime.is_alive(self.id))
    }
}

impl Owner {
    /// Provides `value` to what this owner owns, at any depth: [`use_context`]
    /// finds it from an owner below. A value of the same type provided again
    /// replaces it.
    pub fn provide_context<T: Clone + 'static>(&self, value: T) {
        with_runtime(|runtime| {
            let mut nodes = runtime.nodes.borrow_mut();
            if let Some(node) = Runtime::node_mut(&mut nodes, self.id) {
                let type_id = TypeId::of::<T>();
                node.contexts.retain(|(id, _)| *id != type_id);
                node.contexts.push((type_id, Rc::new(value)));
            }
        });
    }

    /// The value of type `T` provided to this owner or to the nearest owner
    /// above it.
    pub fn context<T: Clone + 'static>(&self) -> Option<T> {
        let type_id = TypeId::of::<T>();
        let value = with_runtime(|runtime| {
            let nodes = runtime.nodes.borrow();
            let mut current = Some(self.id);
            while let Some(id) = current {
                let node = nodes
                    .get(id.index as usize)
                    .filter(|node| node.is_alive() && node.generation == id.generation)?;
                if let Some((_, value)) = node.contexts.iter().find(|(id, _)| *id == type_id) {
                    return Some(value.clone());
                }
                current = node.owner;
            }
            None
        })?;
        value.downcast_ref::<T>().cloned()
    }
}

/// Provides `value` to what the current owner owns (see
/// [`Owner::provide_context`]). In the render of a component that runs again
/// it is provided to the component, so that its children find it. Without an
/// owner it does nothing.
pub fn provide_context<T: Clone + 'static>(value: T) {
    if let Some(owner) = crate::hooks::render_owner().or_else(Owner::current) {
        owner.provide_context(value);
    }
}

/// The value of type `T` provided by [`provide_context`] to the current
/// owner or an owner above it.
pub fn use_context<T: Clone + 'static>() -> Option<T> {
    Owner::current().and_then(|owner| owner.context::<T>())
}

impl Default for Owner {
    fn default() -> Self {
        Self::new()
    }
}

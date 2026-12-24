use std::cell::Cell;
use smallvec::SmallVec;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

/// A list of event handlers that tolerates being modified while it is being
/// invoked: invocation works on a snapshot, and the snapshot is only copied
/// when the list actually changes.
///
/// A list is one pointer wide. An object with a dozen events, almost all of
/// which nobody subscribes to, pays that for each of them and nothing else
/// (desktop-performance.md, section 9.40).
///
/// The tokens of every list come from one counter of the process: within a
/// list, and across lists, a later subscription has a greater token, and a
/// token is never given out twice. The typed and the untyped form of one
/// event, which run their handlers in subscription order as the single
/// event of the original, need nothing more than that.
pub struct HandlerList<F: ?Sized> {
    /// `None` until the first handler is added: most lists of an object never get one, and an
    /// empty list then costs no allocation.
    ///
    /// A `Cell`: the handlers are taken out for the length of one operation of the list and
    /// put back, and no code of a handler runs in between (see [`HandlerList::with`]).
    handlers: Cell<Option<Rc<HandlerState<F>>>>,
}

/// Lists up to this length stay dense (`Compact`), where linear removal is cheaper than maintaining
/// tombstones. Larger lists (shared brushes, `Application` resource events) switch to `Sparse` on
/// removal so FIFO unsubscription stays O(K log K) instead of O(K²).
const SPARSE_THRESHOLD: usize = 32;

/// The handlers of a list: most lists hold one or two, which are stored inline.
type CompactHandlers<F> = SmallVec<[(u64, Rc<F>); 2]>;

enum HandlerState<F: ?Sized> {
    /// Dense sorted list of live `(token, handler)` pairs.
    Compact(CompactHandlers<F>),
    /// Sorted list with tombstones (`None`) for O(log K) removal without shifting elements.
    Sparse { entries: Vec<(u64, Option<Rc<F>>)>, live: usize },
}

/// The handlers of a [`HandlerList`] at the time of [`HandlerList::snapshot`]: later
/// modifications of the list do not affect it. Always backed by [`HandlerState::Compact`].
pub struct HandlerSnapshot<F: ?Sized>(Option<Rc<HandlerState<F>>>);

impl<F: ?Sized> Clone for HandlerSnapshot<F> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<F: ?Sized> std::ops::Deref for HandlerSnapshot<F> {
    type Target = [(u64, Rc<F>)];

    #[inline]
    fn deref(&self) -> &[(u64, Rc<F>)] {
        match self.0.as_deref() {
            Some(HandlerState::Compact(handlers)) => handlers,
            _ => &[],
        }
    }
}

/// The counter the tokens of every list come from.
static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);

impl<F: ?Sized> Default for HandlerList<F> {
    fn default() -> Self {
        Self::new()
    }
}

impl<F: ?Sized> HandlerList<F> {
    pub const fn new() -> Self {
        Self { handlers: Cell::new(None) }
    }

    /// Runs `operation` with the handlers, which are out of the list
    /// meanwhile. `operation` runs no code of a handler and drops no
    /// handler: either could come back to this list and find it empty.
    #[inline]
    fn with<R>(&self, operation: impl FnOnce(&mut Option<Rc<HandlerState<F>>>) -> R) -> R {
        let mut handlers = self.handlers.take();
        let result = operation(&mut handlers);
        self.handlers.set(handlers);
        result
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.with(|handlers| match handlers.as_deref() {
            None => 0,
            Some(HandlerState::Compact(entries)) => entries.len(),
            Some(HandlerState::Sparse { live, .. }) => *live,
        })
    }

    /// Adds a handler and returns a token that removes it again.
    pub fn add(&self, handler: Rc<F>) -> u64 {
        let id = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
        self.with(|handlers| {
            let state = handlers.get_or_insert_with(|| Rc::new(HandlerState::Compact(SmallVec::new())));
            match Rc::make_mut_or_clone(state) {
                HandlerState::Compact(entries) => entries.push((id, handler)),
                HandlerState::Sparse { entries, live } => {
                    entries.push((id, Some(handler)));
                    *live += 1;
                }
            }
        });
        id
    }

    /// Removes the handler registered under `token`.
    pub fn remove(&self, token: u64) -> bool {
        let removed: Option<Rc<F>> = self.with(|handlers| {
            let state_rc = handlers.as_mut()?;
            match &**state_rc {
                HandlerState::Compact(entries) => {
                    // Tokens only grow and a handler is added at the end: the list is in their order.
                    let index = entries.binary_search_by_key(&token, |(id, _)| *id).ok()?;
                    if entries.len() <= SPARSE_THRESHOLD {
                        let HandlerState::Compact(entries) = Rc::make_mut_or_clone(state_rc) else { unreachable!() };
                        let (_, handler) = entries.remove(index);
                        if entries.is_empty() {
                            *handlers = None;
                        }
                        Some(handler)
                    } else {
                        let live = entries.len() - 1;
                        let mut sparse = Vec::with_capacity(entries.len());
                        let mut taken = None;
                        for (i, (id, f)) in entries.iter().enumerate() {
                            if i == index {
                                taken = Some(f.clone());
                                sparse.push((*id, None));
                            } else {
                                sparse.push((*id, Some(f.clone())));
                            }
                        }
                        *state_rc = Rc::new(HandlerState::Sparse { entries: sparse, live });
                        taken
                    }
                }
                HandlerState::Sparse { entries, .. } => {
                    let index = entries.binary_search_by_key(&token, |(id, _)| *id).ok()?;
                    entries[index].1.as_ref()?;
                    let HandlerState::Sparse { entries, live } = Rc::make_mut_or_clone(state_rc) else { unreachable!() };
                    let taken = entries[index].1.take();
                    *live -= 1;
                    if *live == 0 {
                        *handlers = None;
                    } else if *live * 2 <= entries.len() {
                        if *live <= SPARSE_THRESHOLD {
                            let compact: CompactHandlers<F> =
                                entries.drain(..).filter_map(|(id, h)| h.map(|f| (id, f))).collect();
                            *state_rc = Rc::new(HandlerState::Compact(compact));
                        } else {
                            entries.retain(|(_, h)| h.is_some());
                        }
                    }
                    taken
                }
            }
        });
        // The handler is released with the list whole again: what it owns
        // may unsubscribe from this list as it goes.
        removed.is_some()
    }

    /// Returns the current handlers; later modifications do not affect it.
    #[inline]
    pub fn snapshot(&self) -> HandlerSnapshot<F> {
        HandlerSnapshot(self.with(|handlers| {
            let state_rc = handlers.as_mut()?;
            if matches!(&**state_rc, HandlerState::Sparse { .. }) {
                let compact: CompactHandlers<F> = match &**state_rc {
                    HandlerState::Sparse { entries, live } => {
                        let mut out = CompactHandlers::with_capacity(*live);
                        for (id, h) in entries {
                            if let Some(f) = h {
                                out.push((*id, f.clone()));
                            }
                        }
                        out
                    }
                    HandlerState::Compact(_) => unreachable!(),
                };
                if compact.is_empty() {
                    *handlers = None;
                    return None;
                }
                *state_rc = Rc::new(HandlerState::Compact(compact));
            }
            Some(state_rc.clone())
        }))
    }
}

trait MakeMutOrClone<T> {
    fn make_mut_or_clone(this: &mut Self) -> &mut T;
}

impl<F: ?Sized> MakeMutOrClone<HandlerState<F>> for Rc<HandlerState<F>> {
    fn make_mut_or_clone(this: &mut Self) -> &mut HandlerState<F> {
        if Rc::get_mut(this).is_none() {
            let copy = match &**this {
                HandlerState::Compact(entries) => {
                    HandlerState::Compact(entries.iter().map(|(id, f)| (*id, f.clone())).collect())
                }
                HandlerState::Sparse { entries, live } => HandlerState::Sparse {
                    entries: entries.iter().map(|(id, f)| (*id, f.clone())).collect(),
                    live: *live,
                },
            };
            *this = Rc::new(copy);
        }
        Rc::get_mut(this).expect("uniquely owned after copy")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(list: &HandlerList<dyn Fn()>) -> Vec<u64> {
        list.snapshot().iter().map(|(token, _)| *token).collect()
    }

    /// A handler is found by its token wherever it is in the list, and the handlers left keep their order: the
    /// list is searched as one in the order of its tokens.
    #[test]
    fn a_handler_is_removed_by_its_token_wherever_it_is_in_the_list() {
        let list: HandlerList<dyn Fn()> = HandlerList::new();
        let other: HandlerList<dyn Fn()> = HandlerList::new();
        let mut added = Vec::new();
        for index in 0..9 {
            added.push(list.add(Rc::new(|| {})));
            // The tokens of a list need not follow each other: other lists take from the same counter.
            if index % 2 == 0 {
                other.add(Rc::new(|| {}));
            }
        }
        assert_eq!(tokens(&list), added);
        assert!(added.windows(2).all(|pair| pair[0] < pair[1]));

        // The first, the last, one between them, and one of a list that shares its storage with a snapshot.
        for index in [0, 8, 4] {
            assert!(list.remove(added[index]));
        }
        let snapshot = list.snapshot();
        assert!(list.remove(added[5]));
        assert_eq!(snapshot.len(), 6);
        let left: Vec<u64> = [1, 2, 3, 6, 7].iter().map(|index| added[*index]).collect();
        assert_eq!(tokens(&list), left);

        // A token that was removed, one of another list and one never given out remove nothing.
        assert!(!list.remove(added[4]));
        assert!(!list.remove(tokens(&other)[0]));
        assert!(!list.remove(0));
        assert!(!list.remove(u64::MAX));
        assert_eq!(tokens(&list), left);

        // A handler added after removals is the last one.
        let last = list.add(Rc::new(|| {}));
        assert_eq!(tokens(&list).last(), Some(&last));
        for token in left {
            assert!(list.remove(token));
        }
        assert!(list.remove(last));
        assert!(list.is_empty());
        assert!(!list.remove(last));
    }

    #[test]
    fn sparse_fifo_removal_preserves_order_and_compacts() {
        assert_eq!(std::mem::size_of::<HandlerList<dyn Fn()>>(), std::mem::size_of::<usize>());

        let list: HandlerList<dyn Fn()> = HandlerList::new();
        let mut added = Vec::with_capacity(2_000);
        for _ in 0..2_000 {
            added.push(list.add(Rc::new(|| {})));
        }
        assert_eq!(tokens(&list), added);

        // Remove the first half in FIFO order (the theme-switch shared-brush churn pattern),
        // exercising Sparse tombstoning and automatic compaction.
        for &token in &added[..1_000] {
            assert!(list.remove(token));
            assert!(!list.remove(token));
        }
        assert_eq!(tokens(&list), added[1_000..]);

        // Snapshot taken before further removals stays isolated.
        let snap = list.snapshot();
        assert_eq!(snap.len(), 1_000);

        for &token in &added[1_000..1_990] {
            assert!(list.remove(token));
        }
        assert_eq!(snap.len(), 1_000);
        assert_eq!(tokens(&list), added[1_990..]);

        let extra = list.add(Rc::new(|| {}));
        let mut expected = added[1_990..].to_vec();
        expected.push(extra);
        assert_eq!(tokens(&list), expected);

        for token in expected {
            assert!(list.remove(token));
        }
        assert!(list.is_empty());
    }
}

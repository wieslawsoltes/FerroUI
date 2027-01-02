use std::cell::Cell;

/// Describes a change to the resources visible to a resource host.
///
/// Each notification carries a new sequence number, which lets a host that is
/// reached through more than one path ignore a notification it has already
/// handled.
///
/// A notification is made after the change it describes: a resource looked up
/// after [`create`](Self::create) made the arguments of a change sees that
/// change. A dynamic resource remembers the
/// [`last_sequence_number`](Self::last_sequence_number) when it looks its
/// resource up and does not look it up again for a notification that is not
/// [newer](Self::is_newer_than).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ResourcesChangedEventArgs {
    pub sequence_number: i32,
}

const IMPLICIT_THEME_RING_LEN: usize = 32;

crate::ferro_thread_local! {
    static LAST_SEQUENCE_NUMBER: Cell<i32> = const { Cell::new(0) };
    static IMPLICIT_THEME_RING: Cell<[i32; IMPLICIT_THEME_RING_LEN]> =
        const { Cell::new([0; IMPLICIT_THEME_RING_LEN]) };
    static IMPLICIT_THEME_RING_HEAD: Cell<usize> = const { Cell::new(0) };
}

impl ResourcesChangedEventArgs {
    pub fn new(sequence_number: i32) -> Self {
        Self { sequence_number }
    }

    /// Creates event arguments with the next sequence number.
    #[inline]
    pub fn create() -> Self {
        // One access of the thread-local: this runs for every child added to a parent.
        let next = LAST_SEQUENCE_NUMBER.with(|last| {
            let mut next = last.get().wrapping_add(1);
            if next == 0 {
                next = 1;
            }
            last.set(next);
            next
        });
        Self { sequence_number: next }
    }

    /// Creates event arguments that also instruct attached elements to re-evaluate
    /// their implicit `ControlTheme` lookup (used when a `ControlTheme` resource is
    /// inserted, replaced, removed, or hot-reloaded without detaching controls).
    #[doc(hidden)]
    #[inline]
    pub fn create_with_implicit_themes() -> Self {
        let args = Self::create();
        let mut ring = IMPLICIT_THEME_RING.get();
        let head = IMPLICIT_THEME_RING_HEAD.get();
        ring[head] = args.sequence_number;
        IMPLICIT_THEME_RING.set(ring);
        IMPLICIT_THEME_RING_HEAD.set((head + 1) % IMPLICIT_THEME_RING_LEN);
        args
    }

    /// Whether this notification includes a `ControlTheme` resource mutation requiring
    /// live attached controls to re-evaluate their implicit theme.
    #[doc(hidden)]
    #[inline]
    pub fn includes_implicit_themes(self) -> bool {
        if self.sequence_number == 0 {
            return false;
        }
        IMPLICIT_THEME_RING.get().contains(&self.sequence_number)
    }

    /// The sequence number of the last arguments [`create`](Self::create)
    /// made on this thread; 0 before the first.
    pub fn last_sequence_number() -> i32 {
        LAST_SEQUENCE_NUMBER.get()
    }

    /// Whether these arguments describe a change made after the moment at
    /// which `sequence_number` was the
    /// [`last_sequence_number`](Self::last_sequence_number). Arguments that
    /// [`create`](Self::create) did not number (the default, sequence number
    /// 0) are newer than any moment.
    pub fn is_newer_than(&self, sequence_number: i32) -> bool {
        self.sequence_number == 0 || self.sequence_number.wrapping_sub(sequence_number) > 0
    }
}

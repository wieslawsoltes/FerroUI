//! What runs on a clock, as the rows of one table for each clock: the clock ticks the table once, and the table
//! its rows, in the order they came.
//!
//! An addition to the reference, which gives each transition a clock of its own on the clock of its element. The
//! time of a row starts at zero with the first tick after it came, as that of a clock of its own would.

use crate::animation::{IClock, SignedDuration};
use crate::reactive::{IObserver, Subscription};
use crate::utilities::HandlerList;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// What runs on a clock.
pub(crate) trait ClockRow {
    /// A tick of the clock, which is one for this row where its place says so ([`RowPlace::elapsed`]).
    fn tick(&self, tick: &Tick);
}

/// A tick of a clock for one row.
pub(crate) struct Tick {
    pub(crate) time: SignedDuration,
    /// The number of the row when the tick began.
    number: u64,
    /// The clock had this time before: those that ticked then have nothing to do.
    is_for_new_ones: bool,
}

/// The place of a row in the table of its clock. The table holds a row strongly: it goes on until it leaves or
/// the clock goes, whoever else has it.
#[derive(Default)]
pub(crate) struct RowPlace {
    rows: RefCell<Weak<ClockRows>>,
    /// Its number in the table, 0 while it runs in none. It has another one with every beginning.
    number: Cell<u64>,
    /// The time of the clock at the first tick after it began.
    first_tick: Cell<Option<SignedDuration>>,
    rests: Cell<bool>,
}

impl RowPlace {
    /// What the beginning that runs now is known by, 0 while there is none.
    #[inline]
    pub(crate) fn number(&self) -> u64 {
        self.number.get()
    }

    /// How long after its first tick `tick` is: `None` where that is none for the row, which ended in it, began again, or had one with this time.
    #[inline]
    pub(crate) fn elapsed(&self, tick: &Tick) -> Option<SignedDuration> {
        if self.number.get() != tick.number {
            return None;
        }
        match self.first_tick.get() {
            Some(_) if tick.is_for_new_ones => None,
            Some(first) => Some(tick.time - first),
            None => {
                self.first_tick.set(Some(tick.time));
                Some(SignedDuration::ZERO)
            }
        }
    }

    /// Whether `tick` is one for the row. For one with a time of its own, which asks this and not [`elapsed`](Self::elapsed).
    #[inline]
    pub(crate) fn is_ticked_by(&self, tick: &Tick) -> bool {
        self.number.get() == tick.number && !(self.first_tick.replace(Some(tick.time)).is_some() && tick.is_for_new_ones)
    }

    /// Has `row`, whose place this is, begin on `clock`, behind all that run there. One that runs begins again.
    pub(crate) fn begin(&self, row: Rc<dyn ClockRow>, clock: &Rc<dyn IClock>) {
        let rows = ClockRows::of(clock);
        self.first_tick.set(None);
        let (before, rested) = (self.number.replace(rows.rows.add(row)), self.rests.replace(false));
        let left = self.rows.replace(Rc::downgrade(&rows));
        if before != 0 {
            ClockRows::remove(&left, before, rested);
        }
        ClockRows::row_came(&rows, clock);
    }

    /// Ends the row. Nothing happens to one that does not run.
    pub(crate) fn leave(&self) {
        let (number, rested) = (self.number.replace(0), self.rests.replace(false));
        if number != 0 {
            ClockRows::remove(&self.rows.borrow(), number, rested);
        }
    }

    /// The row needs no ticks until it goes on. It gets those there are, and a clock with nothing but such rows is asked for none.
    pub(crate) fn rest(&self) {
        let rows = self.rows.borrow().upgrade();
        if let Some(rows) = rows.filter(|_| self.number.get() != 0 && !self.rests.replace(true)) {
            rows.count_rest(1);
        }
    }

    /// The end of [`rest`](Self::rest): the time up to which the clock had no ticks because of it (`IClock::subscriber_goes_on`).
    pub(crate) fn goes_on(&self) -> Option<SignedDuration> {
        if !self.rests.replace(false) {
            return None;
        }
        let rows = self.rows.borrow().upgrade();
        rows?.count_rest(-1)
    }
}

/// The rows on one clock: one subscription to the clock for all of them.
///
/// The clock has the table, with the observer it has of it, and nobody else does: a clock that never ticks again takes what runs on it along when it goes.
struct ClockRows {
    clock: Weak<dyn IClock>,
    rows: HandlerList<dyn ClockRow>,
    subscription: RefCell<Option<Subscription>>,
    last_tick: Cell<Option<SignedDuration>>,
    /// Rows came since the last tick, and the clock knows it.
    has_new_rows: Cell<bool>,
    /// The last row went: the subscription ends with the tick it went in, or with the next one where that was between two.
    is_ending: Cell<bool>,
    /// How many of the rows rest, and whether the clock knows that all do.
    resting: Cell<usize>,
    rests: Cell<bool>,
}

crate::ferro_thread_local! {
    /// The table of each clock that has one, by the address of the clock. No other clock gets that as long as the table is there, which holds the
    /// memory of its own ([`ClockRows::clock`]).
    static TABLES: RefCell<Vec<(*const (), Weak<ClockRows>)>> = const { RefCell::new(Vec::new()) };
}

/// It hears the ticks alone: what runs on a clock that ends, or fails, stands still.
struct RowsObserver(Rc<ClockRows>);

impl IObserver<SignedDuration> for RowsObserver {
    fn on_next(&self, value: SignedDuration) {
        self.0.tick(value);
    }
}

impl ClockRows {
    /// The table of `clock`, made for the first row.
    fn of(clock: &Rc<dyn IClock>) -> Rc<ClockRows> {
        let address = Rc::as_ptr(clock).cast::<()>();
        let known = TABLES.with(|tables| tables.borrow().iter().find(|(of, _)| *of == address).and_then(|(_, rows)| rows.upgrade()));
        if let Some(rows) = known {
            rows.is_ending.set(false);
            return rows;
        }
        let rows = Rc::new(ClockRows {
            clock: Rc::downgrade(clock),
            rows: HandlerList::default(),
            subscription: RefCell::new(None),
            last_tick: Cell::new(None),
            has_new_rows: Cell::new(false),
            is_ending: Cell::new(false),
            resting: Cell::new(0),
            rests: Cell::new(false),
        });
        TABLES.with(|tables| tables.borrow_mut().push((address, Rc::downgrade(&rows))));
        rows
    }

    /// A row came: the table is new to the clock, which may tick what is new before its next tick for all. So the clock of the media context does for
    /// what begins in the layout of a frame. Once for all that come between two ticks.
    fn row_came(this: &Rc<Self>, clock: &Rc<dyn IClock>) {
        this.count_rest(0);
        if this.has_new_rows.replace(true) {
            return;
        }
        let subscription = Subscription::new(clock.subscribe(Rc::new(RowsObserver(this.clone()))));
        let before = this.subscription.borrow_mut().replace(subscription);
        drop(before);
    }

    /// A tick of the clock: each row that was there when it began goes on, in the order they came.
    fn tick(&self, time: SignedDuration) {
        // What comes from here on is new again.
        self.has_new_rows.set(false);
        let is_for_new_ones = self.last_tick.replace(Some(time)) == Some(time);
        for (number, row) in self.rows.snapshot().iter() {
            row.tick(&Tick { time, number: *number, is_for_new_ones });
        }
        if self.is_ending.get() && self.rows.is_empty() {
            self.leave_clock();
        }
    }

    fn leave_clock(&self) {
        let subscription = self.subscription.borrow_mut().take();
        self.is_no_table_any_more();
        drop(subscription);
    }

    /// The next row of the clock makes another table.
    fn is_no_table_any_more(&self) {
        // Where the thread ends the list may have gone first.
        let _ = TABLES.try_with(|tables| tables.borrow_mut().retain(|(_, rows)| !std::ptr::eq(rows.as_ptr(), self)));
    }

    /// So many rows more rest. The clock is told when that makes all rest, or no longer all: what it says to that. A part of who comes and who goes, not a
    /// call: it is asked with each of them, and seldom changes anything.
    #[inline]
    fn count_rest(&self, more: isize) -> Option<SignedDuration> {
        let resting = self.resting.get().saturating_add_signed(more);
        self.resting.set(resting);
        let rests = resting > 0 && resting == self.rows.len();
        if self.rests.replace(rests) == rests {
            return None;
        }
        self.tell_the_clock(rests)
    }

    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn tell_the_clock(&self, rests: bool) -> Option<SignedDuration> {
        let clock = self.clock.upgrade()?;
        if rests {
            clock.subscriber_rests();
            return None;
        }
        clock.subscriber_goes_on()
    }

    fn remove(rows: &Weak<ClockRows>, number: u64, rested: bool) {
        let Some(rows) = rows.upgrade() else { return };
        rows.rows.remove(number);
        if rows.rows.is_empty() {
            if rows.rests.get() {
                // No tick comes in which it could end.
                rows.leave_clock();
            } else {
                rows.is_ending.set(true);
            }
        }
        // Those that are left may be the ones that rest.
        rows.count_rest(-isize::from(rested));
    }
}

impl Drop for ClockRows {
    fn drop(&mut self) {
        self.is_no_table_any_more();
    }
}

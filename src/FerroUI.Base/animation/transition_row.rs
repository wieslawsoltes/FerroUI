//! A running transition: a row of the table of its clock, which writes the value of its property itself.
//!
//! An addition to the reference, where a transition that starts is an observable of its progress, one of its
//! values and a binding, all made for this start. The object has one row for each of its transitions here, from the
//! first change of the property on, and a start gives it other values. In the property store it is an entry of the
//! property with the priority of animations, which has a value while it runs.

use crate::animation::clock_rows::{ClockRow, RowPlace, Tick};
use crate::animation::easings::Easing;
use crate::animation::transition_instance::Course;
use crate::animation::{IClock, SignedDuration, TransitionInstance};
use crate::data::{BindingError, BindingPriority, BindingValueType};
use crate::ferro_property::value_equals;
use crate::property_store::IValueEntry;
use crate::reactive::IDisposable;
use crate::{BoxedValue, FerroObject, FerroProperty, FerroPropertyChangedEventArgs, StyledProperty, StyledValue, WeakRef};
use std::any::Any;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};

/// How a transition goes from one value to another: the two it interpolates, which may be others than those of the
/// property, and the value between them.
#[doc(hidden)]
pub struct TransitionSteps<T> {
    pub from: T,
    pub to: T,
    pub between: fn(f64, &T, &T) -> T,
    /// The easing of the transition counts. Not for a value that is taken at once, when the delay has passed.
    pub is_eased: bool,
}

/// What finds the steps from one value to another, after a delay.
#[doc(hidden)]
pub type StepsOf<T> = fn(delay: SignedDuration, from: T, to: T) -> TransitionSteps<T>;

impl<T: Clone> TransitionSteps<T> {
    /// The steps of a calculation: a function, as an animator has one beside its state (`interpolate_core`). An
    /// animator that is made for a step has its key frames made and dropped with it, which a program that unwinds
    /// pays in every frame.
    pub fn by(from: T, to: T, between: fn(f64, &T, &T) -> T) -> Self {
        Self { from, to, between, is_eased: true }
    }

    /// The other value from the middle on.
    pub fn half_way(from: T, to: T) -> Self {
        Self::by(from, to, |progress, from, to| if progress >= 0.5 { to.clone() } else { from.clone() })
    }

    /// The other value as soon as the delay has passed. The progress stays 0 up to there and is above 0 (1 for no
    /// duration) from then on, which an easing that returns 0 past the start would hide.
    pub fn after(delay: SignedDuration, from: T, to: T) -> Self {
        let between: fn(f64, &T, &T) -> T = if delay == SignedDuration::ZERO {
            |_, _, to| to.clone()
        } else {
            |progress, from, to| if progress > 0.0 { to.clone() } else { from.clone() }
        };
        Self { from, to, between, is_eased: false }
    }
}

/// The time and the easing of a transition that starts.
#[doc(hidden)]
#[derive(Clone)]
pub struct TransitionTime {
    pub delay: SignedDuration,
    pub duration: SignedDuration,
    pub easing: Easing,
}

/// The values of a row: the part of it that is compiled for each type of values (docs/binary-size.md, section 4.40).
trait RowValues {
    /// Keeps the base value the property had before `change`, or the one it has.
    fn keep_base(&self, owner: &FerroObject, change: Option<&FerroPropertyChangedEventArgs<'_>>);

    /// Whether the base value of the property is another one than the one kept, which is that from here on: a run goes there
    /// from the value the property shows, and from the base value it had where it shows the new one.
    fn take_base(&self, owner: &FerroObject) -> bool;

    /// Finds the steps from the one to the other; whether the easing counts.
    fn begin(&self, delay: SignedDuration) -> bool;

    /// Goes to the eased `progress`; whether the row has another value there, `None` where the run is over.
    fn step(&self, owner: &FerroObject, progress: f64) -> Option<bool>;

    fn copy(&self, out: &mut dyn Any) -> bool;
    fn boxed(&self) -> Option<BoxedValue>;

    /// The run is over.
    fn forget(&self);
}

struct ValuesOf<T: StyledValue> {
    property: &'static StyledProperty<T>,
    steps_of: StepsOf<T>,
    base: RefCell<Option<T>>,
    from: Cell<Option<T>>,
    steps: Cell<Option<TransitionSteps<T>>>,
    /// How often the steps were others, or went.
    changes: Cell<u64>,
    value: RefCell<Option<T>>,
}

impl<T: StyledValue> ValuesOf<T> {
    fn set_steps(&self, steps: Option<TransitionSteps<T>>) {
        self.changes.set(self.changes.get() + 1);
        drop(self.steps.replace(steps));
    }

    fn base_of(&self, owner: &FerroObject) -> T {
        owner.get_base_value(self.property).unwrap_or_else(|| owner.get_value(self.property))
    }
}

impl<T: StyledValue> RowValues for ValuesOf<T> {
    fn keep_base(&self, owner: &FerroObject, change: Option<&FerroPropertyChangedEventArgs<'_>>) {
        let base = match change {
            // A base value that changes under an animation is told without the old one: had the animation given the property another
            // value, that change would have come first.
            Some(change) => change.get_old_value::<T>().unwrap_or_else(|| owner.get_value(self.property)),
            None => self.base_of(owner),
        };
        self.base.replace(Some(base));
    }

    fn take_base(&self, owner: &FerroObject) -> bool {
        let base = self.base_of(owner);
        if self.base.borrow().as_ref().is_some_and(|before| value_equals(before, &base)) {
            return false;
        }
        let shown = owner.get_value(self.property);
        let shows_base = value_equals(&shown, &base);
        let before = self.base.replace(Some(base));
        self.from.set(if shows_base { before } else { Some(shown) });
        true
    }

    fn begin(&self, delay: SignedDuration) -> bool {
        let (Some(from), Some(to)) = (self.from.take(), self.base.borrow().clone()) else { return true };
        let steps = (self.steps_of)(delay, from, to);
        let is_eased = steps.is_eased;
        self.set_steps(Some(steps));
        is_eased
    }

    fn step(&self, owner: &FerroObject, progress: f64) -> Option<bool> {
        // Out of its place meanwhile: a value may come from code of an application, which may end the run or start another one.
        let changes = self.changes.get();
        let steps = self.steps.take()?;
        let mut value = (steps.between)(progress, &steps.from, &steps.to);
        if self.changes.get() != changes {
            return None;
        }
        self.steps.set(Some(steps));
        // As a binding has it: a value the property refuses is its default value.
        if !self.property.is_valid(&value) {
            value = self.property.get_default_value_for(owner);
        }
        if self.value.borrow().as_ref().is_some_and(|before| value_equals(before, &value)) {
            return Some(false);
        }
        // What the value releases as it goes may read the property.
        let before = self.value.replace(Some(value));
        drop(before);
        Some(true)
    }

    fn copy(&self, out: &mut dyn Any) -> bool {
        match (out.downcast_mut::<Option<T::Storage>>(), &*self.value.borrow()) {
            (Some(out), Some(value)) => {
                *out = Some(value.clone().into_storage());
                true
            }
            _ => false,
        }
    }

    fn boxed(&self) -> Option<BoxedValue> {
        self.value.borrow().as_ref().map(|value| Rc::new(value.clone()) as BoxedValue)
    }

    fn forget(&self) {
        self.set_steps(None);
        let value = self.value.take();
        drop(value);
    }
}

/// See the module.
#[doc(hidden)]
pub struct TransitionRow {
    this: Weak<TransitionRow>,
    place: RowPlace,
    property: &'static FerroProperty,
    values: Box<dyn RowValues>,
    has_value: Cell<bool>,
    /// The object, whose store has the row from the first run on.
    owner: OnceCell<WeakRef<FerroObject>>,
    /// For one run: it leaves the store with that.
    is_single: bool,
    /// The run has begun in the store, which was told its first value and not yet its end.
    has_begun: Cell<bool>,
    /// The property has its value from here. A run nobody shows any more leaves the clock, and begins again when somebody looks at it
    /// ([`IValueEntry::unsubscribe`]).
    is_shown: Cell<bool>,
    clock: RefCell<Option<Rc<dyn IClock>>>,
    course: Cell<Course>,
    /// None for steps that are not eased.
    easing: RefCell<Option<Easing>>,
    /// The progress of this run, for who asked for it.
    instance: RefCell<Option<Rc<TransitionInstance>>>,
}

impl TransitionRow {
    /// The row of a transition of `property`, which knows no values yet.
    pub fn new<T: StyledValue>(property: &'static StyledProperty<T>, steps: StepsOf<T>) -> Rc<Self> {
        Self::with_base(property, steps, None, None)
    }

    /// The row of one run, from one value to another.
    pub(crate) fn between<T: StyledValue>(property: &'static StyledProperty<T>, steps: StepsOf<T>, from: T, to: T) -> Rc<Self> {
        Self::with_base(property, steps, Some(from), Some(to))
    }

    fn with_base<T: StyledValue>(property: &'static StyledProperty<T>, steps_of: StepsOf<T>, from: Option<T>, to: Option<T>) -> Rc<Self> {
        let is_single = to.is_some();
        let values = ValuesOf { property, steps_of, base: RefCell::new(to), from: Cell::new(from), steps: Cell::new(None), changes: Cell::new(0), value: RefCell::new(None) };
        Self::with_values(property.as_property(), Box::new(values), is_single)
    }

    fn with_values(property: &'static FerroProperty, values: Box<dyn RowValues>, is_single: bool) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            place: RowPlace::default(),
            property,
            values,
            has_value: Cell::new(false),
            owner: OnceCell::new(),
            is_single,
            has_begun: Cell::new(false),
            is_shown: Cell::new(false),
            clock: RefCell::new(None),
            course: Cell::new(Course::new(SignedDuration::ZERO, SignedDuration::ZERO)),
            easing: RefCell::new(None),
            instance: RefCell::new(None),
        })
    }

    pub(crate) fn animates(&self, property: &FerroProperty) -> bool {
        self.property == property
    }

    /// Keeps the base value the property of `owner` had before `change`, or the one it has.
    pub(crate) fn keep_base(&self, owner: &FerroObject, change: Option<&FerroPropertyChangedEventArgs<'_>>) {
        self.values.keep_base(owner, change);
    }

    /// Whether the property of `owner` has another base value than the one kept, to which a run goes then ([`start`](Self::start)).
    pub(crate) fn takes_base(&self, owner: &FerroObject) -> bool {
        self.values.take_base(owner)
    }

    /// Starts the run to the base value taken last, on a clock. One that runs goes on from the value it shows: its place in the store stays, so nobody is
    /// told of a value in between.
    pub(crate) fn start(&self, owner: &FerroObject, clock: Rc<dyn IClock>, time: TransitionTime) {
        // Another animation of the property has hidden one that is not shown: the one that starts last is.
        let goes_on = self.is_shown.get() && self.place.number() != 0;
        if !goes_on {
            self.end();
        }
        self.course.set(Course::new(time.delay, time.duration));
        let easing = self.values.begin(time.delay).then_some(time.easing);
        let before = (self.easing.replace(easing), self.clock.replace(Some(clock)), self.instance.take());
        drop(before);
        self.owner.get_or_init(|| owner.to_weak());
        self.begin(owner, true);
    }

    /// The first step, on the clock.
    fn begin(&self, owner: &FerroObject, publishes: bool) {
        let (Some(this), Some(clock)) = (self.this.upgrade(), self.clock.borrow().clone()) else { return };
        self.is_shown.set(true);
        self.place.begin(this, &clock);
        self.step(owner, 0.0, publishes);
    }

    /// Goes to `progress`, before the curve. A part of the tick and of the beginning, not a call: each row does it in each tick.
    #[inline(always)]
    fn step(&self, owner: &FerroObject, progress: f64, publishes: bool) {
        let number = self.place.number();
        let easing = self.easing.borrow().clone();
        let progress = easing.map_or(progress, |easing| easing.ease(progress));
        // The curve may be code of an application, which ended the run or began another one.
        if self.place.number() != number {
            return;
        }
        let Some(is_another) = self.values.step(owner, progress) else { return };
        self.has_value.set(true);
        if !is_another || !publishes {
            return;
        }
        let Some(this) = self.this.upgrade() else { return };
        let entry: Rc<dyn IValueEntry> = this;
        // The first value of a run begins it, also where the curve began another one in the first step of this.
        if self.has_begun.replace(true) {
            owner.values().on_binding_value_changed(owner, &entry, BindingPriority::Animation);
        } else {
            owner.values().transition_begins(owner, &entry);
        }
    }

    /// Ends the run: the property has its base value again. Nothing happens to a row that does not run.
    pub(crate) fn end(&self) {
        if self.is_single {
            return self.leave();
        }
        if !self.stop() {
            return;
        }
        // The change may start it again.
        if let (Some(owner), Some(this)) = (self.owner(), self.this.upgrade()) {
            let entry: Rc<dyn IValueEntry> = this;
            owner.values().transition_ends(&owner, &entry);
        }
    }

    /// Ends the run, and the store has the row no more.
    pub(crate) fn leave(&self) {
        self.stop();
        if let (Some(owner), Some(this)) = (self.owner(), self.this.upgrade()) {
            let entry: Rc<dyn IValueEntry> = this;
            owner.values().remove_transition(&owner, &entry);
        }
    }

    /// The row has no value from here on. Whether the store knows of the run.
    fn stop(&self) -> bool {
        self.is_shown.set(false);
        self.place.leave();
        self.has_value.set(false);
        let has_begun = self.has_begun.replace(false);
        self.values.forget();
        has_begun
    }

    /// Who holds the progress of a run disposes of it: the value stays where it is.
    pub(crate) fn stand_still(&self, instance: &TransitionInstance) {
        let is_of_this_run = self.instance.borrow().as_deref().is_some_and(|known| std::ptr::eq(known, instance));
        if is_of_this_run {
            self.place.leave();
        }
    }

    /// The progress of the last run, `None` before the first.
    pub(crate) fn instance(&self) -> Option<Rc<TransitionInstance>> {
        let clock = self.clock.borrow().clone()?;
        let of_run = || TransitionInstance::of_row(self.this.clone(), clock, self.course.get());
        Some(self.instance.borrow_mut().get_or_insert_with(of_run).clone())
    }

    fn owner(&self) -> Option<crate::Ref<FerroObject>> {
        self.owner.get()?.upgrade()
    }

    /// A run that was hidden begins again when the store looks at it, as a binding does.
    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn begin_again(&self) {
        if let Some(owner) = self.owner().filter(|_| self.has_begun.get()) {
            self.begin(&owner, false);
        }
    }
}

impl ClockRow for TransitionRow {
    fn tick(&self, tick: &Tick) {
        let Some(elapsed) = self.place.elapsed(tick) else { return };
        // The object went without its transitions having been disabled.
        let Some(owner) = self.owner() else { return self.place.leave() };
        let (progress, is_over) = self.course.get().progress_at(elapsed);
        let number = self.place.number();
        self.step(&owner, progress, true);
        // The change may have ended the run, or begun another one.
        if is_over && self.place.number() == number {
            self.end();
        }
    }
}

impl IValueEntry for TransitionRow {
    fn property(&self) -> &'static FerroProperty {
        self.property
    }

    #[inline]
    fn has_value(&self) -> bool {
        if !self.is_shown.get() {
            self.begin_again();
        }
        self.has_value.get()
    }

    fn try_get_value(&self, out: &mut dyn Any) -> bool {
        self.has_value() && self.values.copy(out)
    }

    fn get_value_boxed(&self) -> Option<BoxedValue> {
        self.has_value().then(|| self.values.boxed()).flatten()
    }

    fn get_data_validation_state(&self) -> Option<(BindingValueType, Option<BindingError>)> {
        let is_validated = self.property.routes().route_enable_data_validation(&*self.owner()?) == Some(true);
        is_validated.then_some((BindingValueType::VALUE, None))
    }

    fn unsubscribe(&self) {
        self.is_shown.set(false);
        self.place.leave();
    }
}

impl IDisposable for TransitionRow {
    fn dispose(&self) {
        self.leave();
    }
}

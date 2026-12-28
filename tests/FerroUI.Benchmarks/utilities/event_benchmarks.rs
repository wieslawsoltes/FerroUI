//! What an event and a subject cost: telling those who listen, of whom there are none, one or a few, and one that comes and goes. Every model object, input
//! event and binding goes through one of the two.

use std::cell::Cell;
use std::hint::black_box;
use std::rc::Rc;

use ferroui_base::data::model::Event;
use ferroui_base::reactive::{IObservable, IObserver, LightweightSubject};

use crate::harness::Registry;

/// The changes that one invocation tells of, or the listeners that come and go in it.
const TIMES: u32 = 256;

/// Counts what it hears.
struct Hears(Cell<u32>);

impl IObserver<u32> for Hears {
    fn on_next(&self, value: u32) {
        self.0.set(self.0.get().wrapping_add(value));
    }
}

pub struct EventRaise {
    event: Event<u32>,
    listener: Rc<Hears>,
}

impl EventRaise {
    fn new(listeners: u32) -> Self {
        let raise = Self { event: Event::new(), listener: Rc::new(Hears(Cell::new(0))) };
        (0..listeners).for_each(|_| {
            raise.come();
        });
        raise
    }

    fn come(&self) -> u64 {
        let listener = self.listener.clone();
        self.event.add(Rc::new(move |value: &u32| listener.on_next(*value)))
    }

    /// How often a listener heard.
    pub fn raise(&self) -> u32 {
        self.listener.0.set(0);
        (0..TIMES).for_each(|_| black_box(&self.event).raise(&1));
        self.listener.0.get()
    }

    /// How many listeners there are after the others left.
    pub fn come_and_go(&self) -> usize {
        for _ in 0..TIMES {
            let token = self.come();
            black_box(&self.event).remove(token);
        }
        self.event.handler_count()
    }
}

pub struct SubjectTell {
    subject: LightweightSubject<u32>,
    listener: Rc<Hears>,
}

impl SubjectTell {
    fn new(listeners: u32) -> Self {
        let tell = Self { subject: LightweightSubject::new(), listener: Rc::new(Hears(Cell::new(0))) };
        (0..listeners).for_each(|_| {
            tell.subject.subscribe(tell.listener.clone());
        });
        tell
    }

    /// How often a listener heard.
    pub fn tell(&self) -> u32 {
        self.listener.0.set(0);
        (0..TIMES).for_each(|_| black_box(&self.subject).on_next(1));
        self.listener.0.get()
    }

    /// Whether anybody is left after the others went.
    pub fn come_and_go(&self) -> bool {
        (0..TIMES).for_each(|_| black_box(&self.subject).subscribe(self.listener.clone()).dispose());
        self.subject.has_observers()
    }
}

/// How many listen while one is told of a change, or while another one comes and goes.
const LISTENERS: [u32; 4] = [0, 1, 2, 10];

pub fn register(registry: &mut Registry) {
    let mut class = registry.class("utilities", "EventRaise");
    for listeners in LISTENERS {
        let parameters = format!("Listeners={listeners}");
        class
            .benchmark("raise", parameters.clone(), move || EventRaise::new(listeners), |b| b.raise())
            .operations_per_invoke(TIMES);
        class
            .benchmark("come_and_go", parameters, move || EventRaise::new(listeners), |b| b.come_and_go())
            .operations_per_invoke(TIMES);
    }

    let mut class = registry.class("utilities", "SubjectTell");
    for listeners in LISTENERS {
        let parameters = format!("Listeners={listeners}");
        class
            .benchmark("tell", parameters.clone(), move || SubjectTell::new(listeners), |b| b.tell())
            .operations_per_invoke(TIMES);
        class
            .benchmark("come_and_go", parameters, move || SubjectTell::new(listeners), |b| b.come_and_go())
            .operations_per_invoke(TIMES);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoke() {
        crate::harness::smoke_class(super::register, "EventRaise");
        crate::harness::smoke_class(super::register, "SubjectTell");
    }

    #[test]
    fn each_listener_hears_each_time() {
        for listeners in LISTENERS {
            let (event, subject) = (EventRaise::new(listeners), SubjectTell::new(listeners));
            assert_eq!((event.raise(), subject.tell()), (TIMES * listeners, TIMES * listeners));
            assert_eq!((event.come_and_go(), subject.come_and_go()), (listeners as usize, listeners > 0));
            assert_eq!((event.raise(), subject.tell()), (TIMES * listeners, TIMES * listeners));
        }
    }
}

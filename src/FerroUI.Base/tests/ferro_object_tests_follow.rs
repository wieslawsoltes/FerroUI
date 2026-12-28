//! Properties that follow those of another object (`FerroObject::follow_unset`) against a binding of each: on random
//! histories both give the same values, and tell the same changes in the same order.

use super::*;
use crate::data::BindingPriority;
use crate::property_store::FollowRow;
use crate::reactive::{CompositeDisposable, IDisposable, IObservable, IObserver, Observable, ObservableExt};
use crate::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

test_class!(Followed: FerroObject);

impl Followed {
    ferro_property!(pub fn first_property() -> StyledProperty<f64> {
        FerroProperty::register::<Followed, _>("First", 0.0)
    });

    ferro_property!(pub fn second_property() -> StyledProperty<f64> {
        FerroProperty::register::<Followed, _>("Second", 1.0)
    });

    ferro_property!(pub fn text_property() -> StyledProperty<String> {
        FerroProperty::register::<Followed, _>("Text", s("none"))
    });
}

test_class!(Follower: FerroObject);

impl Follower {
    ferro_property!(pub fn sum_property() -> StyledProperty<f64> {
        FerroProperty::register::<Follower, _>("Sum", 0.0)
    });

    ferro_property!(pub fn small_property() -> StyledProperty<f64> {
        FerroProperty::register_with::<Follower, _>("Small", StyledPropertyOptions::new(1.0).validate(|value| *value < 6.0))
    });

    ferro_property!(pub fn other_property() -> StyledProperty<f64> {
        FerroProperty::register::<Follower, _>("Other", 2.0)
    });

    ferro_property!(pub fn label_property() -> StyledProperty<String> {
        FerroProperty::register::<Follower, _>("Label", s("label"))
    });

    ferro_property!(pub fn title_property() -> StyledProperty<String> {
        FerroProperty::register::<Follower, _>("Title", s("title"))
    });
}

const TEMPLATE: BindingPriority = BindingPriority::Template;

fn shown(value: &dyn std::any::Any) -> String {
    value.downcast_ref::<f64>().map_or_else(|| value.downcast_ref::<String>().expect("a number or a text").clone(), f64::to_string)
}

/// A target with what it is told, and what has it follow the source while that is so.
struct Case {
    source: Ref<Followed>,
    target: Ref<Follower>,
    told: Rc<RefCell<Vec<String>>>,
    is_following: bool,
    following: Vec<Rc<dyn IDisposable>>,
    set: Vec<Option<Rc<dyn IDisposable>>>,
}

impl Case {
    fn new(answers: bool) -> Self {
        let (source, target) = (Followed::new(), Follower::new());
        let told: Rc<RefCell<Vec<String>>> = Rc::default();
        let log = told.clone();
        let (weak_source, weak_target) = (source.downgrade(), target.downgrade());
        target
            .property_changed(move |e| {
                let (old, new) = (e.old_value().map(shown), shown(e.new_value()));
                let line = format!("{} {old:?} {new} {:?} {}", e.property().name(), e.priority(), e.is_effective_value_change());
                log.borrow_mut().push(line);
                // A handler that changes the source while a value of it is told, and one that sets another property.
                if answers && e.property().id() == Follower::sum_property().id() {
                    let (Some(source), Some(target)) = (weak_source.upgrade(), weak_target.upgrade()) else { return };
                    if source.get_value(Followed::second_property()) > 3.0 {
                        source.set_value(Followed::second_property(), 2.0);
                    } else if target.get_value(Follower::sum_property()) == 4.0 {
                        target.set_value(Follower::title_property(), s("set by a handler"));
                    }
                }
            })
            .detach();
        Self { source, target, told, is_following: false, following: Vec::new(), set: Vec::new() }
    }

    fn follow(&mut self, as_rows: bool) {
        self.is_following = true;
        let (source, target) = (&self.source, &self.target);
        if as_rows {
            let rows = [
                FollowRow {
                    property: Follower::sum_property().as_property(),
                    source: Followed::first_property().as_property(),
                    read: Some(|_, source| Rc::new(source.get_value(Followed::first_property()) + 1.0)),
                },
                FollowRow { property: Follower::small_property().as_property(), source: Followed::second_property().as_property(), read: None },
                FollowRow { property: Follower::label_property().as_property(), source: Followed::text_property().as_property(), read: None },
                FollowRow { property: Follower::title_property().as_property(), source: Followed::text_property().as_property(), read: None },
            ];
            self.following.push(target.follow_unset(source, TEMPLATE, &rows));
            return;
        }
        if !target.is_set(Follower::sum_property().as_property()) {
            let first = source.get_observable_with(Followed::first_property(), |value| value + 1.0);
            self.following.push(target.bind_typed(Follower::sum_property(), first, TEMPLATE));
        }
        if !target.is_set(Follower::small_property().as_property()) {
            let second = source.get_observable(Followed::second_property());
            self.following.push(target.bind_typed(Follower::small_property(), second, TEMPLATE));
        }
        for property in [Follower::label_property(), Follower::title_property()] {
            if !target.is_set(property.as_property()) {
                self.following.push(target.bind_typed(property, source.get_observable(Followed::text_property()), TEMPLATE));
            }
        }
    }

    fn step(&mut self, step: (u64, u64), as_rows: bool) {
        let (what, value) = step;
        let number = value as f64;
        let priority = [TEMPLATE, BindingPriority::Style, BindingPriority::StyleTrigger, BindingPriority::Animation][value as usize % 4];
        match what {
            0..=2 => self.source.set_value(Followed::first_property(), number),
            3 | 4 => self.source.set_value(Followed::second_property(), number),
            5 | 6 => self.source.set_value(Followed::text_property(), format!("text {value}")),
            7 => self.target.set_value(Follower::sum_property(), number * 10.0),
            8 => self.target.set_value(Follower::label_property(), s("local")),
            9 => self.target.clear_value(Follower::sum_property()),
            10 => self.target.clear_value(Follower::label_property()),
            11 => self.target.set_current_value(Follower::sum_property(), -number),
            12 => {
                let set = self.target.set_value_with_priority(Follower::small_property(), 0.5, priority);
                self.set.push(set);
            }
            13 => {
                let set = self.target.set_value_with_priority(Follower::title_property(), format!("at {priority:?}"), priority);
                self.set.push(set);
            }
            14 => {
                if let Some(set) = self.set.pop().flatten() {
                    set.dispose();
                }
            }
            15 if !self.is_following => self.follow(as_rows),
            15 if value > 5 => {
                self.is_following = false;
                std::mem::take(&mut self.following).iter().for_each(|following| following.dispose());
            }
            _ => {}
        }
    }

    fn values(&self) -> String {
        let target = &self.target;
        format!(
            "= {} {} {} {}",
            target.get_value(Follower::sum_property()),
            target.get_value(Follower::small_property()),
            target.get_value(Follower::label_property()),
            target.get_value(Follower::title_property())
        )
    }
}

fn run(seed: u64, as_rows: bool) -> Vec<String> {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut next = |of: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 16) % of
    };
    let mut case = Case::new(seed % 2 == 0);
    if seed % 3 != 0 {
        case.follow(as_rows);
    }
    let mut lines = Vec::new();
    for _ in 0..60 {
        let step = (next(16), next(8));
        case.step(step, as_rows);
        lines.push(format!("{step:?}"));
        lines.append(&mut case.told.borrow_mut());
        lines.push(case.values());
    }
    lines
}

#[test]
fn rows_and_bindings_give_and_tell_the_same() {
    for seed in 1..=400 {
        let (bindings, rows) = (run(seed, false), run(seed, true));
        if let Some(at) = (0..bindings.len().max(rows.len())).find(|at| bindings.get(*at) != rows.get(*at)) {
            let around = |lines: &[String]| lines[at.saturating_sub(6)..(at + 3).min(lines.len())].join("\n");
            panic!("seed {seed}, line {at}\nbindings:\n{}\nrows:\n{}", around(&bindings), around(&rows));
        }
    }
}

#[test]
fn a_source_has_no_handler_left_after_the_rows() {
    let (source, target) = (Followed::new(), Follower::new());
    let row = FollowRow { property: Follower::label_property().as_property(), source: Followed::text_property().as_property(), read: None };
    let following = target.follow_unset(&source, TEMPLATE, &[row, row]);
    assert_eq!("none", target.get_value(Follower::label_property()));

    following.dispose();
    assert_eq!("label", target.get_value(Follower::label_property()));
    source.set_value(Followed::text_property(), s("later"));
    assert_eq!("label", target.get_value(Follower::label_property()));

    let following = target.follow_unset(&source, TEMPLATE, &[row]);
    assert_eq!("later", target.get_value(Follower::label_property()));
    drop(source);
    following.dispose();
    assert_eq!("label", target.get_value(Follower::label_property()));
}

#[test]
fn a_row_does_not_hold_the_target_or_the_source() {
    let (source, target) = (Followed::new(), Follower::new());
    let row = FollowRow { property: Follower::label_property().as_property(), source: Followed::text_property().as_property(), read: None };
    let _following = target.follow_unset(&source, TEMPLATE, &[row]);
    let (weak_source, weak_target) = (source.downgrade(), target.downgrade());
    drop(target);
    assert!(weak_target.upgrade().is_none());
    source.set_value(Followed::text_property(), s("heard by nobody"));
    drop(source);
    assert!(weak_source.upgrade().is_none());
}

/// The sum of the latest values of two observables, once both have one.
fn sum_of_latest(first: Rc<dyn IObservable<f64>>, second: Rc<dyn IObservable<f64>>) -> Rc<dyn IObservable<f64>> {
    Observable::create(move |observer: Rc<dyn IObserver<f64>>| {
        let latest: Rc<Cell<(Option<f64>, Option<f64>)>> = Rc::default();
        let known = latest.clone();
        let tell = move || {
            if let (Some(first), Some(second)) = known.get() {
                observer.on_next(first + second);
            }
        };
        let (known, tell_first) = (latest.clone(), tell.clone());
        let first = first.subscribe_fn(move |value| {
            known.set((Some(value), known.get().1));
            tell_first();
        });
        let second = second.subscribe_fn(move |value| {
            latest.set((latest.get().0, Some(value)));
            tell();
        });
        let both: Rc<dyn IDisposable> = Rc::new(CompositeDisposable::from_disposables([first, second]));
        both
    })
}

/// A property that follows two others of its own object, against a binding to the latest values of the observables of both.
#[test]
fn an_object_follows_itself_as_a_binding_has_it() {
    let run = |seed: u64, as_entry: bool| {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = |of: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 16) % of
        };
        let target = Follower::new();
        let told: Rc<RefCell<Vec<String>>> = Rc::default();
        let log = told.clone();
        target
            .property_changed(move |e| {
                let line = format!("{} {:?} {} {:?}", e.property().name(), e.old_value().map(shown), shown(e.new_value()), e.priority());
                log.borrow_mut().push(line);
            })
            .detach();
        let mut following: Option<Rc<dyn IDisposable>> = None;
        let mut set: Vec<Rc<dyn IDisposable>> = Vec::new();
        for _ in 0..60 {
            let (what, value) = (next(10), next(6));
            let number = value as f64;
            let priority = [TEMPLATE, BindingPriority::Style, BindingPriority::StyleTrigger, BindingPriority::Animation][value as usize % 4];
            match what {
                0 | 1 => target.set_value(Follower::small_property(), number),
                2 | 3 => target.set_value(Follower::other_property(), number),
                4 => target.set_value(Follower::sum_property(), -number),
                5 => target.clear_value(Follower::sum_property()),
                6 => set.extend(target.set_value_with_priority(Follower::sum_property(), number * 100.0, priority)),
                7 => set.pop().iter().for_each(|set| set.dispose()),
                8 if following.is_none() => {
                    let (small, other, style) = (Follower::small_property(), Follower::other_property(), BindingPriority::Style);
                    following = Some(if as_entry {
                        target.follow_own(Follower::sum_property().as_property(), &[small.as_property(), other.as_property()], style, |_, object| {
                            Rc::new(object.get_value(Follower::small_property()) + object.get_value(Follower::other_property()))
                        })
                    } else {
                        let object: &FerroObject = &target;
                        target.bind_typed(Follower::sum_property(), sum_of_latest(object.get_observable(small), object.get_observable(other)), style)
                    });
                }
                9 if value > 3 => following.take().iter().for_each(|following| following.dispose()),
                _ => {}
            }
            told.borrow_mut().push(format!("{what} {value} = {}", target.get_value(Follower::sum_property())));
        }
        told.take()
    };
    for seed in 1..=400 {
        assert_eq!(run(seed, false), run(seed, true), "seed {seed}");
    }
}

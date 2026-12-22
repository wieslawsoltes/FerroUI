//! One place for several subscriptions against a place for each: on random histories the list has the same subscriptions, with the same tokens, in the
//! same order.

use super::*;
use crate::property_store::ShapeItem;
use crate::tests::test_class;

test_class!(Source: FerroObject);

impl Source {
    crate::ferro_property!(pub fn a_property() -> StyledProperty<f64> {
        FerroProperty::register::<Source, _>("A", 0.0)
    });

    crate::ferro_property!(pub fn b_property() -> StyledProperty<f64> {
        FerroProperty::register::<Source, _>("B", 0.0)
    });

    crate::ferro_property!(pub fn c_property() -> StyledProperty<f64> {
        FerroProperty::register::<Source, _>("C", 0.0)
    });
}

struct Nobody;

impl PropertyListener for Nobody {
    fn told(&self, _: &FerroPropertyChangedEventArgs<'_>) {}
}

fn subscriptions(listeners: &PropertyChangedListeners) -> Vec<(u64, u32)> {
    let mut all = Vec::new();
    listeners.with(|state| {
        for (first, hearer) in state.iter().flat_map(|state| &state.entries) {
            let mut token = *first;
            hearer.for_each_property(|id| {
                all.push((token, id));
                token += 1;
            });
        }
    });
    all
}

#[test]
fn a_place_for_many_is_as_many_subscriptions() {
    let properties = [Source::a_property(), Source::b_property(), Source::c_property()].map(StyledProperty::as_property);
    let object = Source::new();
    for seed in 1..60_u64 {
        let mut state = seed * 0x9E37_79B9;
        let mut below = move |end: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 16) as usize % end
        };
        let listeners = PropertyChangedListeners::new();
        let nobody: Rc<dyn PropertyListener> = Rc::new(Nobody);
        let handler: Rc<PropertyChangedHandler> = Rc::new(|_| {});
        let mut known: Vec<(u64, u32)> = Vec::new();
        // The places for several: the first token, how many there are, and whether each has its own place by now.
        let mut groups: Vec<(u64, u32, bool)> = Vec::new();
        for _ in 0..80 {
            match below(7) {
                0 | 1 => {
                    let id = if below(5) == 0 { WILDCARD_PROPERTY_ID } else { properties[below(3)].id() };
                    known.push((listeners.add(Hearer::One(id, handler.clone()), 1), id));
                }
                2 => {
                    let id = properties[below(3)].id();
                    known.push((listeners.add(Hearer::Listener(id, Rc::downgrade(&nobody)), 1), id));
                }
                3 => {
                    let mut shape = TemplateShape::of(&object);
                    let count = below(5);
                    let mut sources = Vec::new();
                    for at in 0..count {
                        let property = properties[below(3)];
                        let source = (below(3) != 0).then(|| properties[below(3)]);
                        sources.extend(source.map(FerroProperty::id));
                        let item = ShapeItem { id: property.id(), at: at as u32, property, source };
                        shape = shape.after(at, item).0.unwrap_or(shape);
                    }
                    let followers = shape.followers(count);
                    assert_eq!(followers as usize, sources.len());
                    if followers > 0 {
                        let first = listeners.add(Hearer::Templated(count as u32, object.to_weak(), shape), followers);
                        known.extend(sources.iter().zip(first..).map(|(id, token)| (token, *id)));
                        groups.push((first, followers, false));
                    }
                }
                4 if !groups.is_empty() => {
                    let (first, count, _) = groups.swap_remove(below(groups.len()));
                    listeners.remove_all(first, count);
                    known.retain(|(token, _)| !(first..first + u64::from(count)).contains(token));
                }
                5 if !groups.is_empty() => {
                    let at = below(groups.len());
                    let (first, count, is_split) = &mut groups[at];
                    if !std::mem::replace(is_split, true) {
                        listeners.split(*first);
                    }
                    let token = *first + below(*count as usize) as u64;
                    if let Some((_, id)) = known.iter().find(|(own, _)| *own == token) {
                        listeners.replace(token, Hearer::Listener(*id, Rc::downgrade(&nobody)));
                    }
                }
                _ if !known.is_empty() => {
                    let (token, _) = known[below(known.len())];
                    // One of a place for several leaves with all of them.
                    if !groups.iter().any(|(first, count, _)| (*first..*first + u64::from(*count)).contains(&token)) {
                        assert!(listeners.remove(token));
                        assert!(!listeners.remove(token));
                        known.retain(|(own, _)| *own != token);
                    }
                }
                _ => {}
            }
            assert_eq!(subscriptions(&listeners), known);
            assert_eq!(listeners.len(), known.len());
            for property in properties {
                let hears = known.iter().any(|(_, id)| *id == property.id() || *id == WILDCARD_PROPERTY_ID);
                assert_eq!(listeners.hears_property(property.id()), hears);
                assert_eq!(listeners.snapshot_for(property.id()).is_some(), hears);
            }
        }
    }
}

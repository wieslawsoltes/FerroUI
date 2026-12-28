//! Lists that elements have together against a list of each element: on random histories an element finds in the first items of the shared one what it
//! would find in its own.

use super::*;
use crate::tests::test_class;
use crate::*;

test_class!(Part: FerroObject);
test_class!(OtherPart: FerroObject);

impl Part {
    ferro_property!(pub fn a_property() -> StyledProperty<f64> {
        FerroProperty::register::<Part, _>("A", 0.0)
    });

    ferro_property!(pub fn b_property() -> StyledProperty<f64> {
        FerroProperty::register::<Part, _>("B", 0.0)
    });

    ferro_property!(pub fn c_property() -> StyledProperty<f64> {
        FerroProperty::register::<Part, _>("C", 0.0)
    });

    ferro_property!(pub fn d_property() -> StyledProperty<f64> {
        FerroProperty::register::<Part, _>("D", 0.0)
    });
}

fn property(index: usize) -> &'static FerroProperty {
    [Part::a_property(), Part::b_property(), Part::c_property(), Part::d_property()][index].as_property()
}

struct Numbers(u64);

impl Numbers {
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % end
    }
}

fn item(index: usize, at: usize, source: Option<usize>) -> ShapeItem {
    ShapeItem::new(property(index), at as u32, source.map(property))
}

/// An element: the list it goes along and how much of it is its own, and what its own list would be.
struct Element {
    shape: Rc<TemplateShape>,
    own: Vec<ShapeItem>,
}

impl Element {
    fn check(&self) {
        let count = self.own.len();
        assert!((0..count).all(|at| self.shape.item(at) == self.own[at]));
        assert_eq!(self.shape.sources(count), self.own.iter().map(|item| item.source.map(FerroProperty::id)).collect::<Vec<_>>());
        for id in (0..4).map(|index| property(index).id()) {
            assert_eq!(self.shape.place_of(count, id), self.own.iter().position(|item| item.id == id));
            assert_eq!(self.shape.times_followed(count, id), self.own.iter().filter(|item| item.follows(id)).count());
            for from in 0..=count {
                let next = (from..count).find(|at| self.own[*at].follows(id));
                assert_eq!(self.shape.next_that_follows(from, count, id), next);
            }
        }
        assert_eq!(self.shape.followers(count) as usize, self.own.iter().filter(|item| item.source.is_some()).count());
        let mut seen = 0;
        self.shape.for_each(count, |_| seen += 1);
        assert_eq!(seen, count);
        assert!(self.shape.longest() >= count);
    }
}

#[test]
fn an_element_finds_what_a_list_of_its_own_has() {
    let first = Part::new();
    for seed in 1..60 {
        let mut random = Numbers(seed * 0x9E37_79B9);
        let mut elements: Vec<Element> = Vec::new();
        for _ in 0..60 {
            if elements.is_empty() || random.below(5) == 0 {
                elements.push(Element { shape: TemplateShape::of(&first), own: Vec::new() });
            }
            let at = random.below(elements.len());
            let element = &mut elements[at];
            // Mostly what the ones before had, sometimes another property, another source or another place.
            let index = if random.below(4) == 0 { random.below(4) } else { element.own.len() % 4 };
            let source = (random.below(6) != 0).then_some(index).filter(|index| index % 2 == 0);
            let new = item(index, element.own.len() + random.below(8) / 7, source);
            let count = element.own.len();
            let had_the_same = element.shape.longest() > count && element.shape.item(count) == new;
            let (other, is_known) = element.shape.after(count, new);
            assert!(is_known || !had_the_same);
            if let Some(other) = other {
                assert!(!Rc::ptr_eq(&other, &element.shape));
                element.shape = other;
            }
            element.own.push(new);
            // Nobody else sees that it went on.
            elements.iter().for_each(Element::check);
        }
    }
}

#[test]
fn elements_with_the_same_items_have_one_list() {
    let object = OtherPart::new();
    let made = |indices: &[usize]| {
        let mut shape = TemplateShape::of(&object);
        let mut known = Vec::new();
        for (at, index) in indices.iter().enumerate() {
            let (other, is_known) = shape.after(at, item(*index, at, None));
            known.push(is_known);
            shape = other.unwrap_or(shape);
        }
        (shape, known)
    };
    let (first, known) = made(&[0, 1, 2]);
    assert_eq!(known, [false; 3]);
    let (second, known) = made(&[0, 1, 2]);
    assert!(Rc::ptr_eq(&first, &second) && known == [true; 3]);
    let (branch, known) = made(&[0, 3, 2]);
    assert!(!Rc::ptr_eq(&first, &branch) && known == [true, false, false]);
    let (again, known) = made(&[0, 3, 2]);
    assert!(Rc::ptr_eq(&branch, &again) && known == [true; 3]);
    assert!(!Rc::ptr_eq(&first, &TemplateShape::of(&Part::new())));
}

/// What a template gives an element stays when the last local value goes, a property the template gives as well or another one.
#[test]
fn what_a_template_gives_stays_when_the_last_local_value_goes() {
    let part = Part::new();
    part.set_template_value(Part::a_property(), 1.0);
    part.set_template_value(Part::b_property(), 2.0);
    let now = || [Part::a_property(), Part::b_property(), Part::c_property()].map(|property| part.get_value(property));
    for _ in 0..2 {
        for (property, covered) in [(Part::c_property(), [1.0, 2.0, 9.0]), (Part::a_property(), [9.0, 2.0, 0.0])] {
            part.set_value(property, 9.0);
            assert_eq!(now(), covered);
            part.clear_value(property);
            assert_eq!(now(), [1.0, 2.0, 0.0]);
        }
    }
}

/// Borrowing a concrete `T` from an `Rc<dyn AnyValue>` matches standard `as_any().downcast_ref::<T>()` across alignments.
#[test]
fn rc_concrete_ref_matches_downcast_across_alignments() {
    #[repr(align(32))]
    #[derive(Clone, Copy, PartialEq, Debug)]
    struct Align32(u64, u64, u64, u64);

    let f: crate::BoxedValue = Rc::new(42.5_f64);
    let t: crate::BoxedValue = Rc::new(crate::Thickness::new(1.0, 2.0, 3.0, 4.0));
    let a: crate::BoxedValue = Rc::new(Align32(1, 2, 3, 4));
    unsafe {
        let rf = super::super::value_store::rc_concrete_ref::<f64, dyn crate::AnyValue>(&f);
        assert!(std::ptr::eq(rf, (*f).as_any().downcast_ref::<f64>().unwrap()));
        assert_eq!(*rf, 42.5);
        let rt = super::super::value_store::rc_concrete_ref::<crate::Thickness, dyn crate::AnyValue>(&t);
        assert!(std::ptr::eq(rt, (*t).as_any().downcast_ref::<crate::Thickness>().unwrap()));
        assert_eq!(*rt, crate::Thickness::new(1.0, 2.0, 3.0, 4.0));
        let ra = super::super::value_store::rc_concrete_ref::<Align32, dyn crate::AnyValue>(&a);
        assert!(std::ptr::eq(ra, (*a).as_any().downcast_ref::<Align32>().unwrap()));
        assert_eq!(*ra, Align32(1, 2, 3, 4));
    }
}

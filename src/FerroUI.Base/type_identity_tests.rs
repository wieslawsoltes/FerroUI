//! The identities of the classes (#612): type checks compare them, and they give the answers the
//! comparison of the `TypeInfo`s gave.

use crate::media::{Brush, GradientBrush, LinearGradientBrush, SolidColorBrush};
use crate::animation::Animatable;
use crate::input::InputElement;
use crate::interactivity::Interactive;
use crate::layout::Layoutable;
use crate::{FerroObject, ObjectType, StaticType, StyledElement, TypeIdentity, TypeInfo, Visual};

/// The classes of the checks, each with its identity and its `TypeInfo`.
fn classes() -> Vec<(&'static TypeIdentity, &'static TypeInfo)> {
    vec![
        (FerroObject::IDENTITY, FerroObject::TYPE),
        (Animatable::IDENTITY, <Animatable as StaticType>::TYPE),
        (StyledElement::IDENTITY, <StyledElement as StaticType>::TYPE),
        (Visual::IDENTITY, <Visual as StaticType>::TYPE),
        (Layoutable::IDENTITY, <Layoutable as StaticType>::TYPE),
        (Brush::IDENTITY, <Brush as StaticType>::TYPE),
        (GradientBrush::IDENTITY, <GradientBrush as StaticType>::TYPE),
        (SolidColorBrush::IDENTITY, <SolidColorBrush as StaticType>::TYPE),
        (LinearGradientBrush::IDENTITY, <LinearGradientBrush as StaticType>::TYPE),
    ]
}

#[test]
fn every_class_has_its_own_identity_and_its_type_points_to_it() {
    let classes = classes();
    for (identity, type_) in &classes {
        let own = type_.identity().expect("a class has an identity");
        assert!(std::ptr::eq(own, *identity), "{}", type_.name());
        assert_eq!(identity.name(), type_.name());
    }
    for (i, (a, _)) in classes.iter().enumerate() {
        for (b, _) in &classes[i + 1..] {
            assert!(!std::ptr::eq(*a, *b), "{} and {} share an identity", a.name(), b.name());
        }
    }
}

#[test]
fn the_identity_check_gives_the_answers_of_the_type_check() {
    let classes = classes();
    for (_, derived) in &classes {
        for (identity, base) in &classes {
            assert_eq!(
                derived.derives_from(identity),
                base.is_assignable_from(derived),
                "{} derives from {}",
                derived.name(),
                base.name()
            );
        }
    }
}

/// The bits of the classes that have one (`type_kinds`) say what the walk over the bases says, and no two classes have the same.
#[test]
fn a_check_by_kind_gives_the_answers_of_the_type_check() {
    fn check<T: ObjectType>(type_: &'static TypeInfo) {
        let is_it = <T as StaticType>::TYPE.is_assignable_from(type_);
        assert_eq!(type_.is::<T>(), is_it, "{} is a {}", type_.name(), T::IDENTITY.name());
    }
    let kinds = [FerroObject::KIND, StyledElement::KIND, Visual::KIND, Layoutable::KIND, Interactive::KIND, InputElement::KIND];
    assert!(kinds.iter().all(|kind| kind.count_ones() == 1), "each of them has a bit");
    assert_eq!(kinds.iter().fold(0, |all, kind| all | kind).count_ones() as usize, kinds.len(), "of its own");
    assert_eq!((Animatable::KIND, Brush::KIND), (0, 0), "a class that takes none has none, also below one that has");
    for (_, type_) in classes().into_iter().chain([(Interactive::IDENTITY, <Interactive as StaticType>::TYPE), (InputElement::IDENTITY, <InputElement as StaticType>::TYPE)]) {
        check::<FerroObject>(type_);
        check::<Animatable>(type_);
        check::<StyledElement>(type_);
        check::<Visual>(type_);
        check::<Layoutable>(type_);
        check::<Interactive>(type_);
        check::<InputElement>(type_);
        check::<Brush>(type_);
    }
}

#[test]
fn a_type_that_is_not_a_class_has_no_identity_and_derives_from_none() {
    static NOT_A_CLASS: TypeInfo = TypeInfo::new("NotAClass", None);
    assert!(NOT_A_CLASS.identity().is_none());
    assert!(!NOT_A_CLASS.derives_from(FerroObject::IDENTITY));
}

#[test]
fn an_object_is_cast_by_the_identities_of_its_classes() {
    let brush = SolidColorBrush::new();
    let object = brush.clone().upcast::<FerroObject>();
    assert!(object.is::<SolidColorBrush>());
    assert!(object.is::<Brush>());
    assert!(object.is::<Animatable>());
    assert!(object.is::<FerroObject>());
    assert!(!object.is::<GradientBrush>());
    assert!(!object.is::<Visual>());
    assert!(object.clone().cast::<Brush>().is_some());
    assert!(object.clone().cast::<LinearGradientBrush>().is_none());
    let root: &FerroObject = &object;
    assert!(root.downcast_ref::<SolidColorBrush>().is_some());
    assert!(root.downcast_ref::<StyledElement>().is_none());
}

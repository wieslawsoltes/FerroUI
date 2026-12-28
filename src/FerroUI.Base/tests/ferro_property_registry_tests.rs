//! Port of the upstream property registry tests.

use super::*;
use crate::*;
use std::collections::HashMap;

test_class!(Class1: FerroObject);

impl Class1 {
    ferro_property!(pub fn foo_property() -> StyledProperty<String> {
        FerroProperty::register::<Class1, _>("Foo", String::new())
    });

    ferro_property!(pub fn baz_property() -> StyledProperty<String> {
        FerroProperty::register::<Class1, _>("Baz", String::new())
    });

    ferro_property!(pub fn qux_property() -> StyledProperty<i32> {
        FerroProperty::register::<Class1, _>("Qux", 0)
    });
}

test_class!(Class2: Class1);

impl Class2 {
    ferro_property!(pub fn bar_property() -> StyledProperty<String> {
        FerroProperty::register::<Class2, _>("Bar", String::new())
    });

    ferro_property!(pub fn flob_property() -> StyledProperty<f64> {
        FerroProperty::register::<Class2, _>("Flob", 0.0)
    });

    ferro_property!(pub fn fred_property() -> StyledProperty<Option<f64>> {
        FerroProperty::register::<Class2, _>("Fred", None)
    });
}

test_class!(Class3: Class1);

impl Class3 {
    ferro_property!(pub fn attached_property() -> AttachedProperty<String> {
        AttachedOwner::attached_property().add_owner::<Class3>()
    });
}

test_class!(AttachedOwner: Class1);

impl AttachedOwner {
    ferro_property!(pub fn attached_property() -> AttachedProperty<String> {
        FerroProperty::register_attached::<AttachedOwner, Class1, _>("Attached", String::new())
    });
}

test_class!(AttachedOwner2: AttachedOwner);
test_class!(Class4: FerroObject);

/// Ensures properties are registered: the equivalent of the static field
/// initialisers of the test classes, in declaration order.
fn setup() {
    let _ = (Class1::foo_property(), Class1::baz_property(), Class1::qux_property());
    let _ = (Class2::bar_property(), Class2::flob_property(), Class2::fred_property());
    let _ = AttachedOwner::attached_property();
    let _ = Class3::attached_property();
}

fn names(properties: &[&'static FerroProperty]) -> Vec<&'static str> {
    properties.iter().map(|p| p.name()).collect()
}

#[test]
fn registered_properties_count_reflects_newly_added_attached_property() {
    setup();
    let registry = FerroPropertyRegistry::default();
    let metadata = StyledPropertyMetadata::new(Some(0));
    let property =
        AttachedProperty::<i32>::create("test", FerroObject::TYPE, FerroObject::TYPE, metadata, true, None, None);
    property.set_inherited_value_changed(Some(crate::property_store::EffectiveValue::<i32>::notify_inherited_value_changed));
    registry.register(FerroObject::TYPE, property);
    registry.register_attached(Class4::TYPE, property);
    property.add_owner::<Class4>();

    assert_eq!(1, registry.properties().len());
}

#[test]
fn get_registered_returns_registered_properties() {
    setup();
    let registered = FerroPropertyRegistry::instance().get_registered(Class1::TYPE);

    assert_eq!(vec!["Foo", "Baz", "Qux"], names(&registered));
}

#[test]
fn get_registered_returns_registered_properties_for_base_types() {
    setup();
    let registered = FerroPropertyRegistry::instance().get_registered(Class2::TYPE);

    assert_eq!(vec!["Bar", "Flob", "Fred", "Foo", "Baz", "Qux"], names(&registered));
}

#[test]
fn get_registered_attached_returns_registered_properties() {
    setup();
    let registered = FerroPropertyRegistry::instance().get_registered_attached(Class1::TYPE);

    assert!(names(&registered).contains(&"Attached"));
}

#[test]
fn get_registered_attached_returns_registered_properties_for_base_types() {
    setup();
    let registered = FerroPropertyRegistry::instance().get_registered_attached(Class2::TYPE);

    assert!(names(&registered).contains(&"Attached"));
}

#[test]
fn find_registered_finds_property() {
    setup();
    let result = FerroPropertyRegistry::instance().find_registered(Class1::TYPE, "Foo");

    assert_eq!(Some(Class1::foo_property().as_property()), result);
}

#[test]
fn find_registered_doesnt_find_nonregistered_property() {
    setup();
    let result = FerroPropertyRegistry::instance().find_registered(Class1::TYPE, "Bar");

    assert!(result.is_none());
}

#[test]
fn find_registered_finds_unqualified_attached_property_on_registering_type() {
    setup();
    let result = FerroPropertyRegistry::instance().find_registered(AttachedOwner::TYPE, "Attached");

    assert!(std::ptr::eq(AttachedOwner::attached_property().as_property(), result.expect("found")));
}

#[test]
fn find_registered_finds_add_ownered_attached_property() {
    setup();
    let result = FerroPropertyRegistry::instance().find_registered(Class3::TYPE, "Attached");

    assert!(std::ptr::eq(AttachedOwner::attached_property().as_property(), result.expect("found")));
}

#[test]
fn find_registered_doesnt_find_non_add_ownered_attached_property() {
    setup();
    let result = FerroPropertyRegistry::instance().find_registered(Class2::TYPE, "Attached");

    assert!(result.is_none());
}

test_class!(UnregisterBase: FerroObject);

impl UnregisterBase {
    ferro_property!(pub fn foo_property() -> StyledProperty<String> {
        FerroProperty::register::<UnregisterBase, _>("Foo", String::from("foodefault"))
    });
}

test_class!(UnregisterDerived: UnregisterBase);
test_class!(UnregisterDerived2: UnregisterBase);

/// Not from upstream, which has no test of `UnregisterByModule`: the
/// metadata a type overrides is gone once the type is unregistered.
#[test]
fn unregister_by_module_removes_metadata_of_types() {
    let property = UnregisterBase::foo_property();
    property.override_default_value_for(UnregisterDerived::TYPE, String::from("foooverride"));

    assert_eq!("foooverride", property.get_default_value(UnregisterDerived::TYPE));
    assert_eq!("foodefault", property.get_default_value(UnregisterBase::TYPE));

    assert!(FerroPropertyRegistry::instance().unregister_by_module([UnregisterDerived::TYPE]));

    assert_eq!("foodefault", property.get_default_value(UnregisterDerived::TYPE));
    assert_eq!("foodefault", property.get_default_value(UnregisterBase::TYPE));
}

/// Not from upstream: `FerroProperty::unregister` removes the metadata of a
/// type through the untyped property.
#[test]
fn unregister_removes_metadata_of_type() {
    let property = UnregisterBase::foo_property();
    property.override_default_value_for(UnregisterDerived2::TYPE, String::from("foooverride"));
    assert_eq!("foooverride", property.get_default_value(UnregisterDerived2::TYPE));

    property.as_property().unregister(UnregisterDerived2::TYPE);

    assert_eq!("foodefault", property.get_default_value(UnregisterDerived2::TYPE));
}

// The direct property a class answers for a property identity with is kept
// by the registry for each (class, identity) it was asked about. These are
// not ported: they hold the kept answer to what the walk of the class chain
// finds, before and after a registration.

test_class!(DirectBase: FerroObject);

impl DirectBase {
    ferro_property!(pub fn value_property() -> DirectProperty<DirectBase, i32> {
        FerroProperty::register_direct::<DirectBase, _>("Value", |_| 1, None, 0)
    });
}

test_class!(DirectMiddle: DirectBase);
test_class!(DirectLeaf: DirectMiddle);
test_class!(DirectLateMiddle: DirectBase);
test_class!(DirectLateLeaf: DirectLateMiddle);
test_class!(DirectStranger: FerroObject);

#[test]
fn direct_property_of_a_base_class_is_found_for_an_object_of_a_derived_class() {
    let property = DirectBase::value_property();
    let registry = FerroPropertyRegistry::instance();
    let leaf = DirectLeaf::new();

    // Asked twice: the second answer is the kept one.
    for _ in 0..2 {
        let found = registry.find_registered_direct(&leaf, property).expect("the property of the base class");
        assert!(std::ptr::eq(found, &**property));
        assert_eq!(1, leaf.get_direct_value(property));
    }
}

#[test]
fn direct_property_added_to_a_nearer_class_replaces_the_answer_kept_for_a_derived_class() {
    let property = DirectBase::value_property();
    let leaf = DirectLateLeaf::new();
    let other_leaf = DirectLeaf::new();
    assert_eq!(1, leaf.get_direct_value(property));
    assert_eq!(1, other_leaf.get_direct_value(property));

    let added = property.add_owner::<DirectLateMiddle>(|_| 2, None, None);

    assert_eq!(2, leaf.get_direct_value(property));
    assert_eq!(2, leaf.get_direct_value(added));
    let found = FerroPropertyRegistry::instance().find_registered_direct(&leaf, property).expect("the added property");
    assert!(std::ptr::eq(found, &**added));
    // A class beside the one the property was added to answers as before.
    assert_eq!(1, other_leaf.get_direct_value(property));
    assert_eq!(1, DirectBase::new().get_direct_value(property));
}

#[test]
fn direct_property_is_not_found_for_a_class_outside_its_owners_until_it_is_added() {
    let property = DirectBase::value_property();
    let registry = FerroPropertyRegistry::instance();
    let stranger = DirectStranger::new();

    for _ in 0..2 {
        assert!(registry.find_registered_direct(&stranger, property).is_none());
    }

    let added = property.add_owner::<DirectStranger>(|_| 3, None, None);

    let found = registry.find_registered_direct(&stranger, property).expect("the added property");
    assert!(std::ptr::eq(found, &**added));
    assert_eq!(3, stranger.get_direct_value(property));
}

/// A type lists its properties in the order they were made in, also one that it takes over later from another type, and each once.
#[test]
fn the_properties_of_a_type_are_listed_in_the_order_they_were_made_in() {
    let registry = FerroPropertyRegistry::instance();
    let ours = |property: &FerroProperty| property.name().starts_with("Ordered");
    let ids = |list: Vec<&'static FerroProperty>| list.into_iter().filter(|p| ours(p)).map(FerroProperty::id).collect::<Vec<_>>();

    let first = FerroProperty::register::<Class2, _>("OrderedFirst", 0.0);
    let own: Vec<_> = (0..3).map(|n| FerroProperty::register::<Class3, _>(&format!("OrderedOwn{n}"), n)).collect();
    let last = FerroProperty::register::<Class2, _>("OrderedLast", 0.0);
    let mut expected: Vec<_> = own.iter().map(|property| property.id()).collect();
    assert_eq!(ids(registry.get_declared(Class3::TYPE)), expected);
    for property in [last, first, last] {
        registry.register(Class3::TYPE, property);
    }
    expected.insert(0, first.id());
    expected.push(last.id());
    assert_eq!(ids(registry.get_declared(Class3::TYPE)), expected);
    assert_eq!(ids(registry.get_registered(Class3::TYPE).to_vec()), expected);

    // A number leads to its property, and one that no property has to none.
    for property in [first.as_property(), own[1].as_property(), last.as_property()] {
        let found = registry.find_registered_by_id(property.id()).expect("a registered property");
        assert!(std::ptr::eq(found, property));
    }
    assert!(registry.find_registered_by_id(u32::MAX).is_none());
}

/// The direct properties of a type come with those of its base types behind them, and the one with a number that a nearer type registered first.
#[test]
fn the_direct_properties_of_a_type_come_with_those_of_its_base_types() {
    let registry = FerroPropertyRegistry::instance();
    let property = DirectBase::value_property();
    let of_leaf = registry.get_registered_direct(DirectLeaf::TYPE);
    assert_eq!(of_leaf.iter().map(|p| p.id()).collect::<Vec<_>>(), [property.id()]);
    let nearer = property.add_owner::<DirectLeaf>(|_| 4, None, None);
    let of_leaf = registry.get_registered_direct(DirectLeaf::TYPE);
    assert!(of_leaf.len() == 2 && std::ptr::eq(of_leaf[0], nearer.as_property()) && std::ptr::eq(of_leaf[1], property.as_property()));
}

/// The registry as maps from a number to a property, one for each type: what every answer of the lists is compared with.
#[derive(Default)]
struct Maps {
    all: HashMap<u32, &'static FerroProperty>,
    registered: HashMap<*const TypeInfo, HashMap<u32, &'static FerroProperty>>,
    attached: HashMap<*const TypeInfo, HashMap<u32, &'static FerroProperty>>,
    direct: HashMap<*const TypeInfo, HashMap<u32, &'static FerroProperty>>,
}

impl Maps {
    fn register(&mut self, type_: &'static TypeInfo, property: &'static FerroProperty) {
        self.registered.entry(type_).or_default().entry(property.id()).or_insert(property);
        if property.is_direct() {
            self.direct.entry(type_).or_default().entry(property.id()).or_insert(property);
        }
        self.all.entry(property.id()).or_insert(property);
    }

    fn register_attached(&mut self, type_: &'static TypeInfo, property: &'static FerroProperty) {
        self.attached.entry(type_).or_default().entry(property.id()).or_insert(property);
        self.all.entry(property.id()).or_insert(property);
    }

    fn list(
        map: &HashMap<*const TypeInfo, HashMap<u32, &'static FerroProperty>>,
        type_: &'static TypeInfo,
        walks_bases: bool,
    ) -> Vec<&'static FerroProperty> {
        let mut out = Vec::new();
        for type_ in std::iter::successors(Some(type_), |type_| type_.base_type().filter(|_| walks_bases)) {
            let mut own: Vec<_> = map.get(&std::ptr::from_ref(type_)).into_iter().flat_map(|own| own.values().copied()).collect();
            own.sort_by_key(|property| property.id());
            out.extend(own);
        }
        out
    }
}

/// Whatever is registered in whatever order, before or after somebody asked, each answer is that of maps from the number to the property.
#[test]
fn the_registry_answers_as_maps_by_number_do() {
    // Bases and types below them, so that each comes before and after the other.
    let types = [
        Class1::TYPE,
        Class2::TYPE,
        Class3::TYPE,
        AttachedOwner::TYPE,
        AttachedOwner2::TYPE,
        DirectBase::TYPE,
        DirectMiddle::TYPE,
        DirectLeaf::TYPE,
        FerroObject::TYPE,
    ];
    let inherits = |n: i32| StyledPropertyOptions::new(n).inherits(n % 3 == 0);
    let direct = FerroProperty::register_direct::<DirectBase, i32>("RandomDirect", |_| 1, None, 0);
    let mut pool: Vec<&'static FerroProperty> = Vec::new();
    for n in 0..12 {
        pool.push(FerroProperty::register_with::<Class1, i32>(&format!("Random{n}"), inherits(n)).as_property());
        pool.push(FerroProperty::register_attached::<AttachedOwner, Class1, _>(&format!("RandomAttached{n}"), n).as_property());
        pool.push(FerroProperty::register_direct::<DirectBase, i32>(&format!("RandomDirect{n}"), |_| 1, None, 0).as_property());
    }
    // Two properties with one number.
    pool.push(direct.as_property());
    pool.push(direct.add_owner::<DirectLeaf>(|_| 2, None, None).as_property());

    let same = |ours: &[&'static FerroProperty], maps: &[&'static FerroProperty], what: &str| {
        let addresses = |list: &[&'static FerroProperty]| list.iter().map(|p| std::ptr::from_ref(*p)).collect::<Vec<_>>();
        assert_eq!(addresses(ours), addresses(maps), "{what}");
    };
    let mut random = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = |below: usize| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random >> 32) as usize % below
    };
    for history in 0..60 {
        let (registry, mut maps) = (FerroPropertyRegistry::default(), Maps::default());
        for step in 0..80 {
            let (type_, property) = (types[next(types.len())], pool[next(pool.len())]);
            let what = format!("history {history}, step {step}, {type_}");
            if next(3) > 0 {
                if property.is_attached() && next(2) == 0 {
                    registry.register_attached_core(type_, property);
                    maps.register_attached(type_, property);
                } else {
                    registry.register_core(type_, property);
                    maps.register(type_, property);
                }
            }
            let registered = Maps::list(&maps.registered, type_, true);
            let attached = Maps::list(&maps.attached, type_, true);
            match next(6) {
                0 => same(&registry.get_registered(type_), &registered, &what),
                1 => same(&registry.get_registered_attached(type_), &attached, &what),
                2 => same(&registry.get_registered_direct(type_), &Maps::list(&maps.direct, type_, true), &what),
                3 => same(&registry.get_declared(type_), &Maps::list(&maps.registered, type_, false), &what),
                4 => {
                    let mut seen = Vec::new();
                    let both = registered.iter().chain(&attached).copied().filter(|p| p.inherits());
                    let inherited: Vec<_> = both.filter(|p| !seen.contains(&p.id()) && { seen.push(p.id()); true }).collect();
                    same(&registry.get_registered_inherited(type_), &inherited, &what);
                }
                _ => {
                    let id = property.id();
                    same(registry.find_registered_by_id(id).as_slice(), maps.all.get(&id).copied().as_slice(), &what);
                    let nearest = Maps::list(&maps.direct, type_, true).into_iter().find(|p| p.id() == id);
                    same(registry.direct_of(type_, id).as_slice(), nearest.as_slice(), &what);
                    let is_there = registered.iter().chain(&attached).any(|p| p.id() == id);
                    assert_eq!(registry.is_registered(type_, property), is_there, "{what}");
                }
            }
        }
        let mut all: Vec<_> = maps.all.values().copied().collect();
        all.sort_by_key(|property| property.id());
        same(&registry.properties(), &all, "all of them");
    }
}

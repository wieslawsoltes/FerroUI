//! Tests for resource dictionaries, resource lookup on styled elements and
//! name scopes.
//!
//! Ported from the resource tests of the reference implementation.

use super::*;
use crate::layout::{Layoutable, LayoutableImpl};
use crate::reactive::{Disposable, IDisposable, ObservableExt};
use crate::styling::test_support::*;
use crate::styling::{ControlTheme, Setter, Style, Styles, ThemeVariant};
use crate::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

fn key(name: &str) -> ResourceKey {
    name.into()
}

fn string(value: Option<ResourceValue>) -> Option<String> {
    let value = value??;
    (*value).downcast_ref::<String>().cloned()
}

#[derive(Default)]
struct TestHost {
    notifications: Cell<u32>,
}

impl IResourceNode for TestHost {
    fn has_resources(&self) -> bool {
        false
    }

    fn try_get_resource(&self, _key: &ResourceKey, _theme: Option<&ThemeVariant>) -> Option<ResourceValue> {
        None
    }
}

impl IResourceHost for TestHost {
    fn resources_changed(&self, _handler: Rc<dyn Fn(&ResourcesChangedEventArgs)>) -> Rc<dyn IDisposable> {
        Disposable::empty()
    }

    fn notify_hosted_resources_changed(&self, _e: ResourcesChangedEventArgs) {
        self.notifications.set(self.notifications.get() + 1);
    }
}

fn test_host() -> (Rc<TestHost>, ResourceHostRef) {
    let host = Rc::new(TestHost::default());
    (host.clone(), ResourceHostRef::from(host))
}

// --- ResourceDictionary ------------------------------------------------------

#[test]
fn dictionary_provider_exposes_same_mutable_dictionary_and_non_dictionary_does_not() {
    let target = ResourceDictionary::new();
    let provider: Rc<dyn IResourceProvider> = target.clone().into();
    let dictionary = provider.resource_dictionary().unwrap();
    let again = provider.resource_dictionary().unwrap();
    let expected: Rc<dyn IResourceDictionary> = target.clone().into();
    assert!(*dictionary == *expected);
    assert!(*dictionary == *again);
    dictionary.set(key("entry"), Some(Rc::new("first".to_string())));
    assert_eq!(string(target.try_get_value(&key("entry"))).as_deref(), Some("first"));
    target.set("entry", Some(Rc::new("second".to_string())));
    assert_eq!(string(dictionary.try_get_value(&key("entry"))).as_deref(), Some("second"));
    let style: Ref<crate::styling::StyleBase> = Style::new().upcast();
    let style: Rc<dyn IResourceProvider> = style.into();
    assert!(style.resource_dictionary().is_none());
}

#[test]
fn can_add_null_value() {
    let target = ResourceDictionary::new();
    target.add("null", None);
    assert_eq!(target.count(), 1);
    assert!(matches!(target.try_get_resource(&key("null"), None), Some(None)));
}

#[test]
#[should_panic(expected = "An item with the same key has already been added. Key: foo")]
fn cannot_add_duplicate_key() {
    let target = ResourceDictionary::new();
    target.add_value("foo", 1);
    target.add_value("foo", 2);
}

#[test]
fn try_get_resource_should_find_resource() {
    let target = ResourceDictionary::new();
    target.add_value("foo", "bar".to_string());

    assert_eq!(string(target.try_get_resource(&key("foo"), None)).as_deref(), Some("bar"));
    assert!(target.try_get_resource(&key("missing"), None).is_none());
    assert!(target.has_resources());
    assert!(target.contains_key(&key("foo")));
}

#[test]
fn resources_can_be_keyed_by_type_and_object() {
    let target = ResourceDictionary::new();
    target.add_value(Class1::TYPE, 1);
    target.add_value(ResourceKey::object(42u8), 2);

    assert!(target.try_get_resource(&ResourceKey::Type(Class1::TYPE), None).is_some());
    assert!(target.try_get_resource(&ResourceKey::Type(Class2::TYPE), None).is_none());
    assert!(target.try_get_resource(&ResourceKey::object(42u8), None).is_some());
    assert!(target.try_get_resource(&ResourceKey::object(42u16), None).is_none());
}

fn int(value: Option<ResourceValue>) -> Option<i32> {
    let value = value??;
    (*value).downcast_ref::<i32>().copied()
}

/// The table of a dictionary places its keys with the hasher of resource
/// keys: every key of every kind is found by an equal key made anew, a key
/// of another kind with the same content is another key, and removing some
/// keys leaves the others where they are found.
#[test]
fn resources_with_many_keys_of_every_kind_are_found_by_an_equal_key() {
    let target = ResourceDictionary::new();
    for i in 0..500 {
        target.add_value(format!("resource-key-{i}"), i);
    }
    target.add_value(Class1::TYPE, 1000);
    target.add_value(Class2::TYPE, 1001);
    target.add_value(Class3::TYPE, 1002);
    for i in 0..100u32 {
        target.add_value(ResourceKey::object(i), 2000 + i as i32);
    }
    assert_eq!(target.count(), 603);
    assert_eq!(target.keys().len(), 603);

    for i in 0..500 {
        assert_eq!(int(target.try_get_resource(&key(&format!("resource-key-{i}")), None)), Some(i));
    }
    assert_eq!(int(target.try_get_resource(&ResourceKey::Type(Class1::TYPE), None)), Some(1000));
    assert_eq!(int(target.try_get_resource(&ResourceKey::Type(Class2::TYPE), None)), Some(1001));
    assert_eq!(int(target.try_get_resource(&ResourceKey::Type(Class3::TYPE), None)), Some(1002));
    for i in 0..100u32 {
        assert_eq!(int(target.try_get_resource(&ResourceKey::object(i), None)), Some(2000 + i as i32));
    }

    // Keys that are not in the dictionary: an unknown name, a type without
    // an entry, and keys of another kind with the content of a present key.
    assert!(target.try_get_resource(&key("resource-key-500"), None).is_none());
    assert!(target.try_get_resource(&key("resource-key-"), None).is_none());
    assert!(target.try_get_resource(&ResourceKey::Type(TestRoot::TYPE), None).is_none());
    assert!(target.try_get_resource(&ResourceKey::object("resource-key-1".to_string()), None).is_none());
    assert!(target.try_get_resource(&ResourceKey::object(1u64), None).is_none());
    assert!(target.try_get_resource(&ResourceKey::object(100u32), None).is_none());

    for i in (0..500).step_by(2) {
        assert!(target.remove(&key(&format!("resource-key-{i}"))));
    }
    assert!(target.remove(&ResourceKey::Type(Class2::TYPE)));
    assert_eq!(target.count(), 352);
    for i in 0..500 {
        let expected = if i % 2 == 0 { None } else { Some(i) };
        assert_eq!(int(target.try_get_resource(&key(&format!("resource-key-{i}")), None)), expected);
    }
    assert_eq!(int(target.try_get_resource(&ResourceKey::Type(Class1::TYPE), None)), Some(1000));
    assert!(target.try_get_resource(&ResourceKey::Type(Class2::TYPE), None).is_none());
    assert_eq!(int(target.try_get_resource(&ResourceKey::Type(Class3::TYPE), None)), Some(1002));
}

/// Equal keys hash equally with the hasher of resource keys, whichever
/// allocation holds their text, and the hash of a text depends on all of it
/// (its first and its last byte, the bytes past a whole word, a zero byte at
/// its end).
#[test]
fn resource_key_hasher_hashes_equal_keys_equally_and_all_of_a_text() {
    use super::resource_key::ResourceKeyBuildHasher;
    use std::collections::HashSet;
    use std::hash::BuildHasher;

    let build = ResourceKeyBuildHasher::default();
    let hash = |key: &ResourceKey| build.hash_one(key);

    assert_eq!(hash(&key("SystemAccentColor")), hash(&ResourceKey::from("SystemAccentColor".to_string())));
    assert_eq!(hash(&ResourceKey::Type(Class1::TYPE)), hash(&ResourceKey::Type(Class1::TYPE)));
    assert_eq!(hash(&ResourceKey::object(7u32)), hash(&ResourceKey::object(7u32)));

    let texts = [
        "",
        "a",
        "b",
        "ab",
        "ba",
        "abcdefgh",
        "abcdefgi",
        "abcdefgha",
        "abcdefghb",
        "abcdefgh\0",
        "abcdefgh\0\0",
        "a\0",
        "abcdefghabcdefgh",
        "abcdefghabcdefgi",
        "bbcdefghabcdefgh",
    ];
    let hashes: HashSet<u64> = texts.iter().map(|text| hash(&key(text))).collect();
    assert_eq!(hashes.len(), texts.len());

    assert_ne!(hash(&ResourceKey::Type(Class1::TYPE)), hash(&ResourceKey::Type(Class2::TYPE)));
    assert_ne!(hash(&key("a")), hash(&ResourceKey::object("a".to_string())));
}

#[test]
fn try_get_resource_should_find_resource_from_merged_dictionary() {
    let target = ResourceDictionary::new();
    let merged = ResourceDictionary::new();
    merged.add_value("foo", "bar".to_string());
    target.add_merged_dictionary(&merged);

    assert_eq!(string(target.try_get_resource(&key("foo"), None)).as_deref(), Some("bar"));
    assert!(target.has_resources());
}

#[test]
fn try_get_resource_should_find_resource_from_itself_before_merged_dictionary() {
    let target = ResourceDictionary::new();
    target.add_value("foo", "bar".to_string());
    let merged = ResourceDictionary::new();
    merged.add_value("foo", "baz".to_string());
    target.add_merged_dictionary(&merged);

    assert_eq!(string(target.try_get_resource(&key("foo"), None)).as_deref(), Some("bar"));
}

#[test]
fn try_get_resource_should_find_resource_from_later_merged_dictionary() {
    let target = ResourceDictionary::new();
    let first = ResourceDictionary::new();
    first.add_value("foo", "bar".to_string());
    let second = ResourceDictionary::new();
    second.add_value("foo", "baz".to_string());
    target.add_merged_dictionary(&first);
    target.add_merged_dictionary(&second);

    assert_eq!(string(target.try_get_resource(&key("foo"), None)).as_deref(), Some("baz"));
}

#[test]
fn notify_hosted_resources_changed_should_be_called_on_add_owner() {
    let (host, host_ref) = test_host();
    let target = ResourceDictionary::new();
    target.add_value("foo", "bar".to_string());

    target.add_owner(&host_ref);

    assert_eq!(host.notifications.get(), 1);
    assert!(target.owner() == Some(host_ref));
}

#[test]
fn notify_hosted_resources_changed_should_be_called_on_remove_owner() {
    let (host, host_ref) = test_host();
    let target = ResourceDictionary::new();
    target.add_value("foo", "bar".to_string());
    target.add_owner(&host_ref);
    host.notifications.set(0);

    target.remove_owner(&host_ref);

    assert_eq!(host.notifications.get(), 1);
    assert!(target.owner().is_none());
}

#[test]
fn notify_hosted_resources_changed_should_be_called_on_resource_add() {
    let (host, host_ref) = test_host();
    let target = ResourceDictionary::with_owner(host_ref);

    target.add_value("foo", "bar".to_string());

    assert_eq!(host.notifications.get(), 1);
}

#[test]
fn notify_hosted_resources_changed_should_be_called_on_merged_dictionary_add() {
    let (host, host_ref) = test_host();
    let target = ResourceDictionary::with_owner(host_ref);
    let merged = ResourceDictionary::new();
    merged.add_value("foo", "bar".to_string());

    target.add_merged_dictionary(&merged);

    assert_eq!(host.notifications.get(), 1);
}

#[test]
fn notify_hosted_resources_changed_should_not_be_called_on_empty_merged_dictionary_add() {
    let (host, host_ref) = test_host();
    let target = ResourceDictionary::with_owner(host_ref);

    target.add_merged_dictionary(ResourceDictionary::new());

    assert_eq!(host.notifications.get(), 0);
}

#[test]
fn notify_hosted_resources_changed_should_be_called_on_merged_dictionary_remove() {
    let (host, host_ref) = test_host();
    let target = ResourceDictionary::with_owner(host_ref);
    let merged = ResourceDictionary::new();
    merged.add_value("foo", "bar".to_string());
    target.add_merged_dictionary(&merged);
    host.notifications.set(0);

    assert!(target.remove_merged_dictionary(&(&merged).into()));

    assert_eq!(host.notifications.get(), 1);
    assert!(merged.owner().is_none());
}

#[test]
fn notify_hosted_resources_changed_should_be_called_on_merged_dictionary_resource_add() {
    let (host, host_ref) = test_host();
    let target = ResourceDictionary::with_owner(host_ref);
    let merged = ResourceDictionary::new();
    target.add_merged_dictionary(&merged);
    host.notifications.set(0);

    merged.add_value("foo", "bar".to_string());

    assert_eq!(host.notifications.get(), 1);
}

#[test]
fn sets_added_merged_dictionary_owner() {
    let (_host, host_ref) = test_host();
    let target = ResourceDictionary::with_owner(host_ref.clone());
    let merged = ResourceDictionary::new();

    target.add_merged_dictionary(&merged);

    assert!(merged.owner() == Some(host_ref));
}

#[test]
fn add_owner_sets_merged_dictionary_owner() {
    let (_host, host_ref) = test_host();
    let target = ResourceDictionary::new();
    let merged = ResourceDictionary::new();
    target.add_merged_dictionary(&merged);

    target.add_owner(&host_ref);

    assert!(merged.owner() == Some(host_ref));
}

#[test]
fn remove_owner_clears_merged_dictionary_owner() {
    let (_host, host_ref) = test_host();
    let target = ResourceDictionary::with_owner(host_ref.clone());
    let merged = ResourceDictionary::new();
    target.add_merged_dictionary(&merged);

    target.remove_owner(&host_ref);

    assert!(merged.owner().is_none());
}

#[test]
fn deferred_resource_is_built_once_on_demand() {
    let target = ResourceDictionary::new();
    let built = Rc::new(Cell::new(0));
    let b = built.clone();
    target.add_deferred_fn("foo", move |service_provider| {
        assert!(service_provider.is_none());
        b.set(b.get() + 1);
        Some(Rc::new("bar".to_string()))
    });
    assert!(target.contains_deferred_key(&key("foo")));
    assert_eq!(built.get(), 0);

    assert_eq!(string(target.try_get_resource(&key("foo"), None)).as_deref(), Some("bar"));
    assert_eq!(string(target.try_get_resource(&key("foo"), None)).as_deref(), Some("bar"));

    assert_eq!(built.get(), 1);
    assert!(!target.contains_deferred_key(&key("foo")));
}

/// Adds a resource whose value is what `ask` gives, as text. Gives the number of its builds, of which there are at most 20:
/// a look-up that goes around would go on until the stack is full.
fn add_that_asks(target: &ResourceDictionary, name: &str, ask: impl Fn() -> Option<String> + 'static) -> Rc<Cell<u32>> {
    let builds = Rc::new(Cell::new(0));
    let count = builds.clone();
    target.add_deferred_fn(name, move |_| {
        count.set(count.get() + 1);
        assert!(count.get() < 20, "the look-up goes around");
        Some(Rc::new(ask().unwrap_or("nothing".into())))
    });
    builds
}

/// What a resource of `target` is, from another resource.
fn asks(target: &Ref<ResourceDictionary>, name: &'static str) -> impl Fn() -> Option<String> + 'static {
    let target = target.downgrade();
    move || string(target.upgrade()?.try_get_value(&key(name)))
}

/// A resource that found another one first does not find itself either: the end of the other build is not its own.
#[test]
fn a_resource_that_found_another_one_does_not_find_itself() {
    let target = ResourceDictionary::new();
    let other = add_that_asks(&target, "other", || Some("other".into()));
    let (first, then) = (asks(&target, "other"), asks(&target, "itself"));
    let builds = add_that_asks(&target, "itself", move || Some(format!("{}, {}", first()?, then().unwrap_or("nothing".into()))));
    for _ in 0..2 {
        assert_eq!(string(target.try_get_value(&key("itself"))).as_deref(), Some("other, nothing"));
    }
    assert_eq!((other.get(), builds.get()), (1, 1));
}

/// The same where the other build failed or panicked, and the resource that did is built at the next request.
#[test]
fn a_build_that_fails_ends_only_itself() {
    struct Fails(Cell<u32>);
    impl IDeferredContent for Fails {
        fn build(&self, provider: Option<&Rc<dyn crate::metadata::IServiceProvider>>) -> Option<BoxedValue> {
            self.try_build(provider).ok().flatten()
        }

        fn try_build(&self, _: Option<&Rc<dyn crate::metadata::IServiceProvider>>) -> Result<Option<BoxedValue>, DeferredContentFailed> {
            self.0.set(self.0.get() + 1);
            match self.0.get() {
                1 => Err(DeferredContentFailed),
                2 => std::panic::resume_unwind(Box::new("a panic of the build")),
                _ => Ok(Some(Rc::new("made".to_string()))),
            }
        }
    }

    let target = ResourceDictionary::new();
    target.add_deferred("other", Rc::new(Fails(Cell::new(0))));
    let (first, then) = (asks(&target, "other"), asks(&target, "itself"));
    let builds = add_that_asks(&target, "itself", move || {
        let ask = || std::panic::catch_unwind(std::panic::AssertUnwindSafe(&first)).unwrap_or(Some("panicked".into()));
        let found = [ask(), then(), ask(), then(), ask(), then()];
        Some(found.map(|found| found.unwrap_or("nothing".into())).join(", "))
    });
    assert_eq!(string(target.try_get_value(&key("itself"))).as_deref(), Some("nothing, nothing, panicked, nothing, made, nothing"));
    assert_eq!(builds.get(), 1);
}

/// A resource that names one of another dictionary, which names it.
#[test]
fn resources_of_two_dictionaries_that_name_each_other_do_not_find_each_other() {
    let (first, second) = (ResourceDictionary::new(), ResourceDictionary::new());
    let one = add_that_asks(&first, "one", asks(&second, "two"));
    let two = add_that_asks(&second, "two", asks(&first, "one"));
    // One of the same name in the other dictionary is another one.
    let same = add_that_asks(&second, "one", asks(&first, "one"));
    assert_eq!(string(second.try_get_value(&key("one"))).as_deref(), Some("nothing"));
    assert_eq!((one.get(), two.get(), same.get()), (1, 1, 1));
}

/// Two resources in each of two dictionaries, in one ring: each names one of the other dictionary, so between the two questions
/// for the first one its dictionary has built another one.
#[test]
fn a_ring_through_two_dictionaries_ends_where_it_began() {
    let (first, second) = (ResourceDictionary::new(), ResourceDictionary::new());
    let ring = [
        (&first, "one", &second, "one"),
        (&second, "one", &first, "two"),
        (&first, "two", &second, "two"),
        (&second, "two", &first, "one"),
    ]
    .map(|(of, name, other, names)| add_that_asks(of, name, asks(other, names)));
    assert_eq!(string(first.try_get_value(&key("one"))).as_deref(), Some("nothing"));
    assert_eq!(ring.map(|builds| builds.get()), [1, 1, 1, 1]);
}

/// Resources of one dictionary that name each other are not there for each other, as one that names itself is not.
#[test]
fn resources_that_name_each_other_do_not_find_each_other() {
    let target = ResourceDictionary::new();
    let ring = [("one", "two"), ("two", "three"), ("three", "one")].map(|(name, names)| add_that_asks(&target, name, asks(&target, names)));
    assert_eq!(string(target.try_get_value(&key("two"))).as_deref(), Some("nothing"));
    assert_eq!(ring.map(|builds| builds.get()), [1, 1, 1]);
}

#[test]
fn not_shared_deferred_resource_is_built_on_every_request() {
    struct Content(Rc<Cell<u32>>);
    impl IDeferredContent for Content {
        fn build(&self, _service_provider: Option<&Rc<dyn crate::metadata::IServiceProvider>>) -> Option<BoxedValue> {
            self.0.set(self.0.get() + 1);
            Some(Rc::new(self.0.get()))
        }
    }

    let target = ResourceDictionary::new();
    let built = Rc::new(Cell::new(0));
    target.add_not_shared_deferred("foo", Rc::new(Content(built.clone())));

    target.try_get_resource(&key("foo"), None);
    target.try_get_resource(&key("foo"), None);

    assert_eq!(built.get(), 2);
}

#[test]
fn theme_dictionaries_are_searched_for_the_theme_variant() {
    let target = ResourceDictionary::new();
    let light = ResourceDictionary::new();
    light.add_value("foo", "light".to_string());
    let dark = ResourceDictionary::new();
    dark.add_value("foo", "dark".to_string());
    let default = ResourceDictionary::new();
    default.add_value("foo", "default".to_string());
    default.add_value("only-default", "x".to_string());
    target.add_theme_dictionary(ThemeVariant::light(), &light);
    target.add_theme_dictionary(ThemeVariant::dark(), &dark);

    assert_eq!(string(target.try_get_resource(&key("foo"), Some(&ThemeVariant::dark()))).as_deref(), Some("dark"));
    assert_eq!(string(target.try_get_resource(&key("foo"), Some(&ThemeVariant::light()))).as_deref(), Some("light"));
    assert!(target.try_get_resource(&key("foo"), None).is_none());

    target.add_theme_dictionary(ThemeVariant::default(), &default);
    assert_eq!(string(target.try_get_resource(&key("foo"), None)).as_deref(), Some("default"));
    assert_eq!(
        string(target.try_get_resource(&key("only-default"), Some(&ThemeVariant::dark()))).as_deref(),
        Some("x")
    );

    // A custom variant falls back to the variant it inherits.
    let custom = ThemeVariant::new("Custom", Some(ThemeVariant::dark()));
    assert_eq!(string(target.try_get_resource(&key("foo"), Some(&custom))).as_deref(), Some("dark"));

    assert!(target.remove_theme_dictionary(&ThemeVariant::dark()));
    assert_eq!(string(target.try_get_resource(&key("foo"), Some(&custom))).as_deref(), Some("default"));
}

#[test]
fn theme_dictionaries_get_the_owner_of_the_dictionary() {
    let (_host, host_ref) = test_host();
    let target = ResourceDictionary::with_owner(host_ref.clone());
    let dark = ResourceDictionary::new();
    target.add_theme_dictionary(ThemeVariant::dark(), &dark);
    assert!(dark.owner() == Some(host_ref.clone()));

    target.remove_theme_dictionary(&ThemeVariant::dark());
    assert!(dark.owner().is_none());
}

#[test]
fn remove_clear_and_set_raise_notifications() {
    let (host, host_ref) = test_host();
    let target = ResourceDictionary::with_owner(host_ref);
    target.set("foo", Some(Rc::new(1)));
    target.set("foo", Some(Rc::new(2)));
    assert_eq!(target.count(), 1);
    assert!(target.remove(&key("foo")));
    assert!(!target.remove(&key("foo")));
    target.set_items([(key("a"), None), (key("b"), None)]);
    target.clear();
    target.clear();
    assert_eq!(host.notifications.get(), 5);
    assert!(!target.has_resources());
}

// --- StyledElement resources ---------------------------------------------------

#[test]
fn find_resource_should_find_control_resource() {
    let target = Class1::new();
    target.resources().add_value("foo", "foo-value".to_string());

    assert_eq!(string(Some(target.find_resource(&key("foo")))).as_deref(), Some("foo-value"));
}

#[test]
fn find_resource_returns_unset_value_when_not_found() {
    let target = Class1::new();
    let value = target.find_resource(&key("foo")).unwrap();
    assert!((*value).is::<UnsetValueType>());
}

#[test]
fn find_resource_should_find_control_resource_in_parent() {
    let target = Class1::new();
    let parent = Class3::new();
    parent.resources().add_value("foo", "foo-value".to_string());
    set_child(&parent, &target);

    assert_eq!(string(Some(target.find_resource(&key("foo")))).as_deref(), Some("foo-value"));
}

/// A lookup asks every host on the way up, whether or not the host had
/// resources before: a resource added later to a host between the element
/// and the root, or to the styles of the element, is found from then on, and
/// the resource of the root again once the nearer ones are removed.
#[test]
fn find_resource_finds_a_resource_added_later_to_a_host_on_the_way_up() {
    let root = TestRoot::new();
    root.resources().add_value("foo", "root".to_string());
    let parent = Class3::new();
    let target = Class1::new();
    set_child(&root, &parent);
    set_child(&parent, &target);
    assert_eq!(string(Some(target.find_resource(&key("foo")))).as_deref(), Some("root"));

    parent.resources().add_value("foo", "parent".to_string());
    assert_eq!(string(Some(target.find_resource(&key("foo")))).as_deref(), Some("parent"));

    target.styles().resources().add_value("foo", "styles".to_string());
    assert_eq!(string(Some(target.find_resource(&key("foo")))).as_deref(), Some("styles"));

    assert!(target.styles().resources().remove(&key("foo")));
    assert_eq!(string(Some(target.find_resource(&key("foo")))).as_deref(), Some("parent"));

    assert!(parent.resources().remove(&key("foo")));
    assert_eq!(string(Some(target.find_resource(&key("foo")))).as_deref(), Some("root"));
}

/// The lookup follows the styling parent of where the element is now: an
/// element moved to another parent finds the resources visible from there.
#[test]
fn find_resource_follows_the_element_to_another_parent() {
    let first = Class3::new();
    first.resources().add_value("foo", "first".to_string());
    let second = Class3::new();
    second.resources().add_value("foo", "second".to_string());
    let target = Class1::new();

    set_child(&first, &target);
    assert_eq!(string(Some(target.find_resource(&key("foo")))).as_deref(), Some("first"));

    remove_child(&first, &target);
    let value = target.find_resource(&key("foo")).unwrap();
    assert!((*value).is::<UnsetValueType>());

    set_child(&second, &target);
    assert_eq!(string(Some(target.find_resource(&key("foo")))).as_deref(), Some("second"));
}

#[test]
fn find_resource_should_find_style_resource() {
    let target = Class1::new();
    let parent = Class3::new();
    let style = Style::new();
    style.resources().add_value("foo", "foo-value".to_string());
    parent.styles().add(&style);
    set_child(&parent, &target);

    assert_eq!(string(Some(target.find_resource(&key("foo")))).as_deref(), Some("foo-value"));
}

#[test]
fn find_resource_should_find_styles_resource() {
    let target = Class1::new();
    let parent = Class3::new();
    let styles = Styles::new();
    styles.resources().add_value("foo", "foo-value".to_string());
    parent.styles().add(&styles);
    set_child(&parent, &target);

    assert_eq!(string(Some(target.find_resource(&key("foo")))).as_deref(), Some("foo-value"));
    assert!(parent.has_resources());
}

#[test]
fn adding_resource_should_raise_resources_changed_on_logical_children() {
    let child = Class1::new();
    let target = Class3::new();
    set_child(&target, &child);

    let raised_on_target = Rc::new(Cell::new(false));
    let raised_on_child = Rc::new(Cell::new(false));
    let (t, c) = (raised_on_target.clone(), raised_on_child.clone());
    target.resources_changed(move |_| t.set(true)).detach();
    child.resources_changed(move |_| c.set(true)).detach();

    target.resources().add_value("foo", "bar".to_string());

    assert!(raised_on_target.get());
    assert!(raised_on_child.get());
}

#[repr(C)]
struct PassesOn {
    base: Layoutable,
    told: Cell<u32>,
    other: Ref<Class1>,
}

ferro_class!(PassesOn: Layoutable);
ferro_impl_classes!(PassesOn: FerroObjectImpl, VisualImpl, LayoutableImpl);

#[crate::ferro_override]
impl StyledElementImpl for PassesOn {
    fn notify_child_resources_changed(this: &Self, e: ResourcesChangedEventArgs) {
        this.told.set(this.told.get() + 1);
        this.other.notify_resources_changed(e, true);
        Self::parent_notify_child_resources_changed(this, e);
    }
}

/// Elements nobody hears at or below are passed by. A class that passes the change on itself may tell somebody who is in no tree of the element, so
/// it is told each time, wherever it is.
#[test]
fn a_class_that_passes_changed_resources_on_is_told_though_nobody_below_it_hears() {
    let target = Class3::new();
    let between = Class3::new();
    let other = Class1::new();
    let raised = Rc::new(Cell::new(0));
    let r = raised.clone();
    other.resources_changed(move |_| r.set(r.get() + 1)).detach();
    let passes_on = instantiate(PassesOn { base: Layoutable::construct(), told: Cell::new(0), other });
    assert!(!passes_on.tells_only_children_of_resources() && between.tells_only_children_of_resources());

    set_child(&between, &passes_on);
    target.resources().add_value("foo", "before".to_string());
    assert_eq!((0, 0), (passes_on.told.get(), raised.get()));

    set_child(&target, &between);
    target.resources().add_value("bar", "after".to_string());
    assert_eq!((1, 1), (passes_on.told.get(), raised.get()));
    passes_on.resources().add_value("own", "own".to_string());
    assert_eq!((2, 2), (passes_on.told.get(), raised.get()));
}

#[test]
fn adding_resource_to_styles_should_raise_resources_changed() {
    let target = Class1::new();
    let raised = Rc::new(Cell::new(false));
    let r = raised.clone();
    target.resources_changed(move |_| r.set(true)).detach();

    target.styles().resources().add_value("foo", "bar".to_string());

    assert!(raised.get());
}

#[test]
fn adding_resource_to_nested_style_should_raise_resources_changed() {
    let target = Class1::new();
    let style = Style::new();
    target.styles().add(&style);
    let raised = Rc::new(Cell::new(false));
    let r = raised.clone();
    target.resources_changed(move |_| r.set(true)).detach();

    style.resources().add_value("foo", "bar".to_string());

    assert!(raised.get());
}

#[test]
fn setting_resources_moves_the_owner() {
    let target = Class1::new();
    let old = target.resources();
    let new = ResourceDictionary::new();
    new.add_value("foo", "bar".to_string());
    let raised = Rc::new(Cell::new(0));
    let r = raised.clone();
    target.resources_changed(move |_| r.set(r.get() + 1)).detach();

    target.set_resources(new.clone());

    assert!(old.owner().is_none());
    assert!(new.owner().and_then(|o| o.as_element().cloned()).is_some_and(|e| e == target));
    assert_eq!(raised.get(), 1);
}

#[test]
fn resources_changed_is_raised_when_attached_to_and_detached_from_logical_tree() {
    let root = TestRoot::new();
    let target = Class1::new();
    let raised = Rc::new(Cell::new(0));
    let r = raised.clone();
    target.resources_changed(move |_| r.set(r.get() + 1)).detach();

    set_child(&root, &target);
    assert_eq!(raised.get(), 1);

    remove_child(&root, &target);
    assert_eq!(raised.get(), 2);
}

/// Not upstream: an element with nobody at it or below it who hears is not told, and passes nothing on.
#[test]
fn all_who_hear_changed_resources_are_told_after_any_history() {
    const COUNT: usize = 24;
    for seed in 1..=60_u64 {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut next = move |below: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % below as u64) as usize
        };
        let all: Vec<Ref<StyledElement>> = (0..COUNT).map(|at| if at == 0 { TestRoot::new().upcast() } else { Class3::new().upcast() }).collect();
        let mut parents = [None; COUNT];
        let told = Rc::new(RefCell::new(Vec::new()));
        let mut hearers = Vec::new();
        for step in 0..300 {
            match next(6) {
                0 | 1 => {
                    let child = 1 + next(COUNT - 1);
                    if let Some(parent) = parents[child].take() {
                        let parent: &Ref<StyledElement> = &all[parent];
                        parent.logical_children().remove(&all[child]);
                    } else {
                        let parent = next(child);
                        all[parent].logical_children().add(all[child].clone());
                        parents[child] = Some(parent);
                    }
                }
                2 => {
                    let (at, told) = (next(COUNT), told.clone());
                    hearers.push((at, all[at].resources_changed(move |_| told.borrow_mut().push(at))));
                }
                3 if !hearers.is_empty() => drop(hearers.swap_remove(next(hearers.len()))),
                _ => {
                    let host = next(COUNT);
                    told.borrow_mut().clear();
                    all[host].resources().add_value(format!("{step}"), step);
                    let is_below = |at: usize| std::iter::successors(Some(at), |at| parents[*at]).any(|at| at == host);
                    let mut expected: Vec<usize> = hearers.iter().map(|(at, _)| *at).filter(|at| is_below(*at)).collect();
                    expected.sort_unstable();
                    let mut told = told.borrow().clone();
                    told.sort_unstable();
                    assert_eq!(told, expected, "seed {seed}, step {step}");
                }
            }
        }
    }
}

/// Not upstream: two elements at one place (`shared_lookups::Place`) for one theme variant find the same resources, also where one of them was asked before
/// something above them moved.
#[cfg(feature = "language-binding")]
#[test]
fn elements_at_one_place_find_the_same() {
    const COUNT: usize = 20;
    let mut from_before = 0;
    for seed in 1..=40_u64 {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut next = move |below: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % below as u64) as usize
        };
        let make = |at: usize| -> Ref<StyledElement> { if at == 0 { TestRoot::new().upcast() } else { Class3::new().upcast() } };
        let mut all: Vec<Ref<StyledElement>> = (0..COUNT).map(make).collect();
        let mut parents = [None; COUNT];
        // What was found at the places since the last change of resources.
        let (mut version, mut known): (_, Vec<(shared_lookups::Place, usize, [Option<usize>; 2])>) = (shared_lookups::version(), Vec::new());
        for step in 0..400 {
            match next(8) {
                0 | 1 => {
                    let child = 1 + next(COUNT - 1);
                    if let Some(parent) = parents[child].take() {
                        let parent: &Ref<StyledElement> = &all[parent];
                        parent.logical_children().remove(&all[child]);
                    } else {
                        let parent = next(child);
                        all[parent].logical_children().add(all[child].clone());
                        parents[child] = Some(parent);
                    }
                }
                2 => {
                    // Another element, which may lie where this one was.
                    let at = 1 + next(COUNT - 1);
                    if parents[at].is_none() && !parents.contains(&Some(at)) {
                        all[at] = make(at);
                    }
                }
                kind @ (3 | 4) => {
                    let (resources, key) = (all[next(COUNT)].resources(), key(["a", "b"][next(2)]));
                    if !resources.remove(&key) || kind == 3 {
                        resources.add_value(key, step);
                    }
                }
                _ => {}
            }
            let find = |at: usize| ["a", "b"].map(|name| all[at].try_find_resource(&key(name), None).flatten().and_then(|value| value.downcast_ref::<usize>().copied()));
            if shared_lookups::version() != version {
                version = shared_lookups::version();
                known.clear();
            }
            for at in (0..COUNT).map(|at| (at + step) % COUNT) {
                let (place, found) = (shared_lookups::Place::of(&all[at]), find(at));
                assert!(place.is_of(&all[at]));
                match known.iter().find(|(known, ..)| known.is_of(&all[at])) {
                    Some((_, before, known)) => {
                        assert_eq!(found, *known, "seed {seed}, step {step}, element {at}");
                        from_before += usize::from(*before != step);
                    }
                    None => known.push((place, step, found)),
                }
            }
        }
    }
    assert!(from_before > 10_000, "known from a step before: {from_before}");
}

/// Not upstream, which keeps no answers. A resource that is defined again from the one above it is not there while it is built, so the one above is found
/// then. That is the answer of this moment alone: each later question finds the resource that was built.
#[test]
fn an_answer_from_while_a_resource_is_built_is_not_kept() {
    let (parent, target) = (Class3::new(), Class1::new());
    set_child(&parent, &target);
    for key in [key("foo"), ResourceKey::Type(Class1::TYPE), ResourceKey::object(7)] {
        parent.resources().add_value(key.clone(), "above".to_string());
        let (element, name, builds) = (target.downgrade(), key.clone(), Rc::new(Cell::new(0)));
        let count = builds.clone();
        target.resources().add_deferred_fn(key.clone(), move |_| {
            count.set(count.get() + 1);
            let above = string(Some(element.upgrade()?.find_resource(&name)))?;
            Some(Rc::new(above + ", again"))
        });
        // The first question builds it, the second one is the first whose answer is kept, the others ask with the key that is known by then.
        for question in 1..=4 {
            #[cfg(feature = "language-binding")]
            let before = resource_answers_version();
            assert_eq!(string(Some(target.find_resource(&key))).as_deref(), Some("above, again"), "{key}, question {question}");
            // A host language keeps an answer where the number is the same after the question.
            #[cfg(feature = "language-binding")]
            assert_eq!(resource_answers_version() == before, question > 1, "{key}, question {question}");
        }
        assert_eq!(string(Some(parent.find_resource(&key))).as_deref(), Some("above"));
        assert_eq!(builds.get(), 1);
    }
}

/// The same for a colour that is a brush for who asks.
#[test]
fn a_brush_of_a_resource_that_is_defined_again_is_the_one_of_that_resource() {
    use crate::data::core::ValueType;
    use crate::media::immutable::ImmutableSolidColorBrush;
    use crate::media::{Color, Colors, IBrush};

    fn brush(value: Option<BoxedValue>) -> Option<BoxedValue> {
        let color = value.as_ref().and_then(|value| value.downcast_ref::<Color>().copied());
        color.map_or(value, |color| Some(Rc::new(Rc::new(ImmutableSolidColorBrush::new(color)) as Rc<dyn IBrush>)))
    }
    let color = |element: &StyledElement, key: &ResourceKey| {
        let found = element.try_get_cached_resource_for_target(key, None, ValueType::of::<Rc<dyn IBrush>>(), brush);
        found.and_then(|(value, _)| value?.downcast_ref::<Rc<dyn IBrush>>()?.as_solid_color_brush().map(|brush| brush.color()))
    };
    let (parent, target, key) = (Class3::new(), Class1::new(), key("accent"));
    set_child(&parent, &target);
    parent.resources().add_value(key.clone(), Colors::RED);
    let element = target.downgrade();
    target.resources().add_deferred_fn("accent", move |_| {
        let above = element.upgrade()?.find_resource(&"accent".into())?;
        assert_eq!(above.downcast_ref::<Color>(), Some(&Colors::RED));
        Some(Rc::new(Colors::BLUE))
    });
    for _ in 0..3 {
        assert_eq!((color(&target, &key), color(&parent, &key)), (Some(Colors::BLUE), Some(Colors::RED)));
    }
}

/// A control theme that is based on the one with its key above it is that of each element below it.
#[test]
fn a_control_theme_based_on_the_one_above_is_that_of_every_element() {
    let (root, parent) = (TestRoot::new(), Class3::new());
    set_child(&root, &parent);
    let above = ControlTheme::with_setters(Class1::TYPE, [Setter::new(Class1::double_property(), 7.0)]);
    root.resources().add(Class1::TYPE, Some(boxed(above)));
    let element = parent.downgrade();
    parent.resources().add_deferred_fn(Class1::TYPE, move |_| {
        let above = element.upgrade()?.find_resource(&Class1::TYPE.into())?;
        let again = ControlTheme::with_setters(Class1::TYPE, [Setter::new(Class1::foo_property(), "again".to_string())]);
        again.set_based_on(above.downcast_ref::<Ref<ControlTheme>>().cloned());
        Some(boxed(again))
    });
    for element in [Class1::new(), Class1::new(), Class1::new()] {
        set_child(&parent, &element);
        assert_eq!((element.foo().as_str(), element.double()), ("again", 7.0));
    }
}

/// A resource whose build failed is built again at the next question, and what it is then is the answer.
#[test]
fn an_answer_from_a_build_that_failed_is_not_kept() {
    struct FailsOnce(Rc<Cell<u32>>);
    impl IDeferredContent for FailsOnce {
        fn build(&self, _: Option<&Rc<dyn crate::metadata::IServiceProvider>>) -> Option<BoxedValue> {
            unreachable!("a dictionary asks whether the build failed")
        }

        fn try_build(&self, _: Option<&Rc<dyn crate::metadata::IServiceProvider>>) -> Result<Option<BoxedValue>, DeferredContentFailed> {
            self.0.set(self.0.get() + 1);
            if self.0.get() == 1 { Err(DeferredContentFailed) } else { Ok(Some(Rc::new("made".to_string()))) }
        }
    }

    let (parent, target, key) = (Class3::new(), Class1::new(), key("foo"));
    set_child(&parent, &target);
    parent.resources().add_value("foo", "above".to_string());
    let builds = Rc::new(Cell::new(0));
    target.resources().add_deferred("foo", Rc::new(FailsOnce(builds.clone())));
    // Not there, so the one above is found, as upstream.
    assert_eq!(string(Some(target.find_resource(&key))).as_deref(), Some("above"));
    for _ in 0..3 {
        assert_eq!(string(Some(target.find_resource(&key))).as_deref(), Some("made"));
    }
    assert_eq!(builds.get(), 2);
}

#[test]
fn resource_observable_tracks_resource_changes() {
    let root = TestRoot::new();
    let target = Class1::new();
    set_child(&root, &target);

    let values = Rc::new(RefCell::new(Vec::<String>::new()));
    let v = values.clone();
    let observable = ResourceHostRef::from(&target).resource_observable("foo", None);
    let subscription = observable.subscribe_fn(move |value| {
        let value = value.expect("a value or the unset marker");
        match (*value).downcast_ref::<String>() {
            Some(s) => v.borrow_mut().push(s.clone()),
            None => v.borrow_mut().push("(unset)".to_string()),
        }
    });

    root.resources().add_value("foo", "root".to_string());
    target.resources().add_value("foo", "target".to_string());
    assert_eq!(*values.borrow(), vec!["(unset)", "root", "target"]);

    subscription.dispose();
    target.resources().remove(&key("foo"));
    assert_eq!(values.borrow().len(), 3);
}

#[test]
fn resource_observable_uses_the_theme_variant_of_the_host() {
    let target = TestRoot::new();
    let light = ResourceDictionary::new();
    light.add_value("foo", "light".to_string());
    let dark = ResourceDictionary::new();
    dark.add_value("foo", "dark".to_string());
    target.resources().add_theme_dictionary(ThemeVariant::light(), &light);
    target.resources().add_theme_dictionary(ThemeVariant::dark(), &dark);
    target.set_value(ThemeVariant::requested_theme_variant_property(), Some(ThemeVariant::light()));

    let values = Rc::new(RefCell::new(Vec::<String>::new()));
    let v = values.clone();
    ResourceHostRef::from(&target).resource_observable("foo", None).subscribe_fn(move |value| {
        v.borrow_mut().push(string(Some(value)).unwrap_or_default());
    });

    target.set_value(ThemeVariant::requested_theme_variant_property(), Some(ThemeVariant::dark()));

    assert_eq!(*values.borrow(), vec!["light", "dark"]);
}

#[test]
fn floating_resource_observable_tracks_the_owner_of_the_provider() {
    let dictionary = ResourceDictionary::new();
    let values = Rc::new(RefCell::new(Vec::<String>::new()));
    let v = values.clone();
    get_floating_resource_observable((&dictionary).into(), "foo", None, None).subscribe_fn(move |value| {
        v.borrow_mut().push(string(Some(value)).unwrap_or_else(|| "(unset)".to_string()));
    });
    assert!(values.borrow().is_empty());

    let target = Class1::new();
    target.resources().add_value("foo", "bar".to_string());
    target.resources().add_merged_dictionary(&dictionary);

    assert_eq!(*values.borrow(), vec!["bar"]);
}

// --- name scopes ---------------------------------------------------------------

#[test]
fn name_scope_registers_and_finds_elements() {
    let scope = NameScope::new();
    let element = Class1::new();
    scope.register("foo", element.clone().upcast());
    // Registering the same element again is allowed.
    scope.register("foo", element.clone().upcast());

    assert_eq!(scope.find("foo").unwrap(), element);
    assert!(scope.find("bar").is_none());

    let scope: &dyn INameScope = &scope;
    assert_eq!(scope.find_as::<Class1>("foo").unwrap(), element);
    assert_eq!(scope.get_as::<Class1>("foo"), element);
}

#[test]
#[should_panic(expected = "Control with the name 'foo' already registered.")]
fn name_scope_rejects_duplicate_names() {
    let scope = NameScope::new();
    scope.register("foo", Class1::new().upcast());
    scope.register("foo", Class1::new().upcast());
}

#[test]
#[should_panic(expected = "NameScope is completed, no further registrations are allowed")]
fn completed_name_scope_rejects_registrations() {
    let scope = NameScope::new();
    scope.complete();
    scope.register("foo", Class1::new().upcast());
}

#[test]
#[should_panic(expected = "Expected control 'foo' to be 'Class3' but it was 'Class1'.")]
fn name_scope_find_as_checks_the_class() {
    let scope = NameScope::new();
    scope.register("foo", Class1::new().upcast());
    let scope: &dyn INameScope = &scope;
    scope.find_as::<Class3>("foo");
}

#[test]
fn find_async_completes_when_the_element_is_registered_or_the_scope_completes() {
    let scope = NameScope::new();
    let found = scope.find_async("foo");
    let missing = scope.find_async("bar");
    assert!(!found.is_completed());

    let completed = Rc::new(Cell::new(0));
    let c = completed.clone();
    found.on_completed(move || c.set(c.get() + 1));

    let element = Class1::new();
    scope.register("foo", element.clone().upcast());
    assert!(found.is_completed());
    assert_eq!(found.get_result().unwrap(), element);
    assert_eq!(completed.get(), 1);

    assert!(!missing.is_completed());
    scope.complete();
    assert!(missing.is_completed());
    assert!(missing.get_result().is_none());
    assert!(scope.find_async("baz").get_result().is_none());
}

#[test]
fn child_name_scope_falls_back_to_parent_scope_when_complete() {
    let parent = NameScopeRef::new(NameScope::new());
    let in_parent = Class1::new();
    parent.register("parent", in_parent.clone().upcast());
    let child = ChildNameScope::new(parent.clone());
    let in_child = Class1::new();
    child.register("child", in_child.clone().upcast());

    assert_eq!(child.find("child").unwrap(), in_child);
    // The parent scope is only consulted once the child scope is complete.
    assert!(child.find("parent").is_none());
    let pending = child.find_async("parent");
    assert!(!pending.is_completed());

    child.complete();
    assert_eq!(child.find("parent").unwrap(), in_parent);
    assert_eq!(pending.get_result().unwrap(), in_parent);
    assert!(!child.is_completed());
    parent.complete();
    assert!(child.is_completed());
    assert!(child.find_async("missing").get_result().is_none());
}

#[test]
fn name_scope_attached_property_and_lookup_through_ancestors() {
    let root = TestRoot::new();
    let child = Class1::new();
    set_child(&root, &child);
    assert!(NameScopeExtensions::find_name_scope(&child).is_none());

    let scope = NameScopeRef::new(NameScope::new());
    scope.register("child", child.clone().upcast());
    NameScope::set_name_scope(&root, Some(scope.clone()));

    assert!(NameScope::get_name_scope(&root) == Some(scope.clone()));
    assert!(NameScopeExtensions::find_name_scope(&child) == Some(scope));
    assert_eq!(NameScopeExtensions::find::<Class1>(&root, "child").unwrap(), child);
    assert_eq!(NameScopeExtensions::get::<Class1>(&root, "child"), child);
    assert!(NameScopeExtensions::find::<Class1>(&child, "child").is_none());
}

#[test]
fn name_scope_locator_tracks_late_registration() {
    let scope = NameScopeRef::new(NameScope::new());
    let results = Rc::new(RefCell::new(Vec::new()));
    let r = results.clone();
    NameScopeLocator::track(&scope, "foo").subscribe_fn(move |element| r.borrow_mut().push(element.is_some()));
    assert!(results.borrow().is_empty());

    scope.register("foo", Class1::new().upcast());
    assert_eq!(*results.borrow(), vec![true]);

    let r = results.clone();
    NameScopeLocator::track(&scope, "foo").subscribe_fn(move |element| r.borrow_mut().push(element.is_some()));
    assert_eq!(*results.borrow(), vec![true, true]);
}

#[test]
fn a_notification_is_newer_than_the_moments_before_it_was_made() {
    let before = ResourcesChangedEventArgs::last_sequence_number();
    let e = ResourcesChangedEventArgs::create();
    assert_eq!(ResourcesChangedEventArgs::last_sequence_number(), e.sequence_number);
    assert!(e.is_newer_than(before));
    assert!(!e.is_newer_than(e.sequence_number));
    assert!(!e.is_newer_than(ResourcesChangedEventArgs::create().sequence_number));

    // The numbers wrap: the first number after the largest is newer.
    assert!(ResourcesChangedEventArgs::new(i32::MIN).is_newer_than(i32::MAX));
    // Arguments that `create` did not number are newer than any moment.
    assert!(ResourcesChangedEventArgs::default().is_newer_than(e.sequence_number));
}

#[test]
fn resource_dictionary_variance_is_per_key_and_does_not_materialize_inactive_variants() {
    let root = ResourceDictionary::new();
    let light = ResourceDictionary::new();
    let dark = ResourceDictionary::new();
    let merged = ResourceDictionary::new();

    // Deferred item in Dark variant must NOT be materialized while querying in Light mode.
    let dark_builds = Rc::new(Cell::new(0));
    let builds = dark_builds.clone();
    dark.add_deferred_fn("ThemeBrush", move |_| {
        builds.set(builds.get() + 1);
        Some(Rc::new("dark-brush".to_string()) as BoxedValue)
    });
    light.add("ThemeBrush", Some(Rc::new("light-brush".to_string()) as BoxedValue));

    // A key that only exists in Dark variant (deferred) shadows merged when switching to Dark.
    let dark_only_builds = Rc::new(Cell::new(0));
    let builds2 = dark_only_builds.clone();
    dark.add_deferred_fn("DarkOverride", move |_| {
        builds2.set(builds2.get() + 1);
        Some(Rc::new("dark-override".to_string()) as BoxedValue)
    });
    merged.add("DarkOverride", Some(Rc::new("fallback".to_string()) as BoxedValue));
    merged.add("StaticMetric", Some(Rc::new(12_i32) as BoxedValue));

    root.add_theme_dictionary(ThemeVariant::light(), light);
    root.add_theme_dictionary(ThemeVariant::dark(), dark);
    root.merged_dictionaries().add(merged.into());

    // Flat merged key not present in any theme dictionary is theme-invariant.
    let (val, inv) = root
        .try_get_resource_with_variance(&ResourceKey::from("StaticMetric"), Some(&ThemeVariant::light()))
        .expect("StaticMetric found");
    assert_eq!(val.as_deref().and_then(|v| v.downcast_ref::<i32>()).copied(), Some(12));
    assert!(inv, "StaticMetric must be theme-invariant even when sibling ThemeDictionaries exist");
    assert!(!root.may_vary_by_theme(&ResourceKey::from("StaticMetric")));

    // Theme-varying key returns inv == false without building Dark variant.
    let (_, inv_brush) = root
        .try_get_resource_with_variance(&ResourceKey::from("ThemeBrush"), Some(&ThemeVariant::light()))
        .expect("ThemeBrush found");
    assert!(!inv_brush);
    assert!(root.may_vary_by_theme(&ResourceKey::from("ThemeBrush")));
    assert_eq!(dark_builds.get(), 0, "Dark deferred ThemeBrush must not materialize in Light mode");

    // Key falling through to merged in Light, but overridden in Dark, returns inv == false
    // without materializing the Dark deferred entry.
    let (_, inv_override) = root
        .try_get_resource_with_variance(&ResourceKey::from("DarkOverride"), Some(&ThemeVariant::light()))
        .expect("DarkOverride fallback found");
    assert!(!inv_override, "DarkOverride varies in Dark and must not be marked invariant");
    assert!(root.may_vary_by_theme(&ResourceKey::from("DarkOverride")));
    assert_eq!(dark_only_builds.get(), 0, "Dark deferred DarkOverride must not materialize in Light mode");
}

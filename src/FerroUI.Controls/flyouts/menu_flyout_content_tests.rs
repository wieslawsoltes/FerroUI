//! The items a document leaves for the first reader of a menu flyout (`crate::templates::ContentOnDemand`): what
//! reads them, what does not, and that a reader finds the menu it would find had they been added at once. Not a
//! port: the reference adds the items when the menu is declared.

use super::{FlyoutBase, MenuFlyout};
use crate::items_source::ItemsChangedEventArgs;
use crate::platform::{IPopupImpl, ITopLevelImpl, IWindowImpl};
use crate::templates::{ContentOnDemand, ContentOwner, IContentOnDemand};
use crate::testing::{MockWindowingPlatform, TestServices, UnitTestApplication, UnitTestApplicationScope};
use crate::{Border, Control, ItemsSource, MenuItem, Window};
use ferroui_base::collections::NotifyCollectionChangedAction;
use ferroui_base::controls::{DeferredContentFailed, IDeferredContent};
use ferroui_base::data::ReflectionBinding;
use ferroui_base::metadata::IServiceProvider;
use ferroui_base::styling::{Selectors, Setter, Style};
use ferroui_base::{BoxedValue, Ref, Visual};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The content of a menu: a menu item for each header, added like the compiler of markup adds them.
struct Items {
    headers: &'static [&'static str],
    /// How often the content was built.
    built: Cell<usize>,
    /// The build that fails, by its number, after it added the first item.
    fails: Cell<Option<usize>>,
    /// What the build does after each item.
    after_item: RefCell<Option<Rc<dyn Fn(&MenuFlyout)>>>,
}

impl Items {
    fn new(headers: &'static [&'static str]) -> Rc<Self> {
        Rc::new(Self { headers, built: Cell::new(0), fails: Cell::new(None), after_item: RefCell::new(None) })
    }

    /// A menu flyout that has these items when somebody reads them.
    fn flyout(self: &Rc<Self>) -> Ref<MenuFlyout> {
        let flyout = MenuFlyout::new();
        ContentOnDemand::leave(&*flyout, self.clone());
        flyout
    }
}

impl IDeferredContent for Items {
    fn build(&self, service_provider: Option<&Rc<dyn IServiceProvider>>) -> Option<BoxedValue> {
        self.try_build(service_provider).ok().flatten()
    }

    fn try_build(&self, service_provider: Option<&Rc<dyn IServiceProvider>>) -> Result<Option<BoxedValue>, DeferredContentFailed> {
        let owner = service_provider.and_then(|services| services.get_service_of::<ContentOwner>()).expect("the owner");
        let flyout = owner.0.cast::<MenuFlyout>().expect("a menu flyout");
        self.built.set(self.built.get() + 1);
        for header in self.headers {
            flyout.items().add(item(header));
            let after_item = self.after_item.borrow().clone();
            if let Some(after_item) = after_item {
                after_item(&flyout);
            }
            if self.fails.get() == Some(self.built.get()) {
                return Err(DeferredContentFailed);
            }
        }
        Ok(None)
    }
}

/// A menu item as an item of a menu.
fn item(header: &str) -> Option<BoxedValue> {
    let item = MenuItem::new();
    item.set_header(Some(Rc::new(header.to_string()) as BoxedValue));
    Some(Control::boxed(item))
}

fn headers(flyout: &MenuFlyout) -> Vec<String> {
    let header = |item: Option<BoxedValue>| {
        let item = item.as_ref().and_then(|item| item.downcast_ref::<Ref<Control>>()).and_then(|item| item.cast::<MenuItem>());
        item.and_then(|item| item.header()).and_then(|header| header.downcast_ref::<String>().cloned())
    };
    flyout.items().iter().map(|item| header(item).unwrap_or_default()).collect()
}

fn application() -> UnitTestApplicationScope {
    UnitTestApplication::start(TestServices::styled_window().with_windowing_platform(MockWindowingPlatform::with_window_impl(|| {
        let window = MockWindowingPlatform::create_window_mock();
        let weak = Rc::downgrade(&window);
        window.setup_create_popup(move |_| {
            let parent: Rc<dyn ITopLevelImpl> = weak.upgrade()?;
            Some(MockWindowingPlatform::create_popup_mock(parent) as Rc<dyn IPopupImpl>)
        });
        window as Rc<dyn IWindowImpl>
    })))
}

#[test]
fn the_first_reader_adds_the_items_and_the_next_finds_the_same() {
    let content = Items::new(&["Cut", "Copy"]);
    let flyout = content.flyout();
    assert_eq!(content.built.get(), 0);
    assert!(flyout.content_on_demand().is_waiting());
    assert_eq!(flyout.items().count(), 2);
    assert!(!flyout.content_on_demand().is_waiting());
    let first = flyout.items().get_at(0).expect("an item");
    assert!(Rc::ptr_eq(&first, &flyout.items().get_at(0).expect("an item")));
    assert_eq!(headers(&flyout), ["Cut", "Copy"]);
    assert_eq!(content.built.get(), 1);
}

#[test]
fn each_way_to_the_items_adds_them() {
    let ways: [(&str, fn(&MenuFlyout), &[&str]); 7] = [
        ("counting", |flyout| assert_eq!(flyout.items().count(), 2), &["Cut", "Copy"]),
        ("enumerating", |flyout| assert_eq!(flyout.items().iter().count(), 2), &["Cut", "Copy"]),
        ("one of them", |flyout| assert!(flyout.items().get_at(1).is_some()), &["Cut", "Copy"]),
        ("the view", |flyout| assert_eq!(flyout.items().view().to_vec().len(), 2), &["Cut", "Copy"]),
        ("taking one away", |flyout| flyout.items().remove_at(0), &["Copy"]),
        ("taking all away", |flyout| flyout.items().clear(), &[]),
        ("putting one in front", |flyout| flyout.items().insert(0, item("Undo")), &["Undo", "Cut", "Copy"]),
    ];
    for (way, read, expected) in ways {
        let content = Items::new(&["Cut", "Copy"]);
        let flyout = content.flyout();
        read(&flyout);
        assert_eq!(content.built.get(), 1, "{way}");
        assert_eq!(headers(&flyout), expected, "{way}");
    }
}

#[test]
fn markup_and_the_inspector_read_the_items_of_the_document() {
    crate::register_types();
    let content = Items::new(&["Cut", "Copy"]);
    let flyout = content.flyout();
    let markup = MenuFlyout::TYPE.markup().expect("the metadata of the class");
    let get = markup.find_property("Items").and_then(|items| items.get).expect("a getter");
    let items = get(&[Some(Rc::new(flyout.clone()) as BoxedValue)]).expect("the items").expect("a value");
    assert_eq!(items.downcast_ref::<crate::ItemCollection>().expect("the collection").count(), 2);
    assert_eq!(content.built.get(), 1);
}

#[test]
fn a_binding_that_asks_for_the_items_adds_them() {
    crate::register_types();
    let _app = application();
    let content = Items::new(&["Cut", "Copy"]);
    let target = Border::new();
    target.set_context_flyout(&content.flyout());
    target.set_data_context(Some(Rc::new(content.flyout()) as BoxedValue));
    assert_eq!(content.built.get(), 0);
    let expression = target.bind_binding(Control::tag_property(), &ReflectionBinding::new("Items"));
    let items = target.tag().expect("the items");
    assert_eq!(items.downcast_ref::<crate::ItemCollection>().expect("the collection").count(), 2);
    assert_eq!(content.built.get(), 1, "the items of the data context, not those of the menu nobody asked for");
    expression.dispose();
}

#[test]
fn an_element_that_carries_the_menu_does_not_add_the_items_and_opening_it_does() {
    let _app = application();
    let content = Items::new(&["Cut", "Copy"]);
    let flyout = content.flyout();
    let target = Border::new();
    let window = Window::new();
    let context_flyout: Option<Ref<FlyoutBase>> = Some(flyout.clone().upcast());
    window.styles().add(Style::with_setters(
        Selectors::of_type::<Border>().name("target"),
        [Setter::new(Control::context_flyout_property(), context_flyout)],
    ));
    // A style that reaches the items when they are shown.
    window.styles().add(Style::with_setters(
        Selectors::of_type::<MenuItem>(),
        [Setter::new(Visual::opacity_property(), 0.5)],
    ));
    target.set_name(Some("target".to_string()));
    window.set_content(Some(Control::boxed(target.clone())));
    window.show();
    assert_eq!(target.context_flyout(), Some(flyout.clone().upcast()));
    target.set_context_flyout(None);
    target.set_context_flyout(&flyout);
    assert_eq!(content.built.get(), 0, "nobody has read the items");

    flyout.show_at(&target);
    assert!(flyout.is_open());
    assert_eq!(content.built.get(), 1);
    assert_eq!(headers(&flyout), ["Cut", "Copy"]);
    let item = flyout.items().get_at(0).expect("an item");
    let item = item.downcast_ref::<Ref<Control>>().expect("a control").clone();
    assert_eq!(item.opacity(), 0.5, "the style of the window reaches an item");
    flyout.hide();
    flyout.show_at(&target);
    assert_eq!(content.built.get(), 1);
}

#[test]
fn who_listens_hears_what_comes_after_the_items_of_the_document() {
    let content = Items::new(&["Cut", "Copy"]);
    let flyout = content.flyout();
    // The same menu with its items added at once.
    let at_once = Items::new(&["Cut", "Copy"]).flyout();
    let _ = at_once.items();

    let listen = |flyout: &MenuFlyout| {
        let heard = Rc::new(RefCell::new(Vec::<(NotifyCollectionChangedAction, i32, i32)>::new()));
        let to = heard.clone();
        flyout.items().add_collection_changed(Rc::new(move |change: &ItemsChangedEventArgs<'_>| {
            to.borrow_mut().push((change.action, change.new_starting_index, change.old_starting_index));
        }));
        flyout.items().add(item("Paste"));
        flyout.items().insert(0, item("Undo"));
        flyout.items().remove_at(1);
        let heard = heard.borrow().clone();
        (heard, headers(flyout))
    };
    let (heard, items) = listen(&flyout);
    assert_eq!((heard.clone(), items.clone()), listen(&at_once));
    assert_eq!(items, ["Undo", "Copy", "Paste"]);
    assert_eq!(heard.len(), 3);
    assert_eq!(content.built.get(), 1);
}

#[test]
fn who_reads_the_items_while_they_are_added_finds_those_so_far() {
    let content = Items::new(&["Cut", "Copy", "Paste"]);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let to = seen.clone();
    *content.after_item.borrow_mut() = Some(Rc::new(move |flyout| to.borrow_mut().push(flyout.items().count())));
    let flyout = content.flyout();
    assert_eq!(flyout.items().count(), 3);
    assert_eq!(*seen.borrow(), [1, 2, 3]);
    assert_eq!(content.built.get(), 1);
}

#[test]
fn a_build_that_fails_leaves_nothing_and_the_next_reader_builds_again() {
    let content = Items::new(&["Cut", "Copy"]);
    content.fails.set(Some(1));
    let flyout = content.flyout();
    assert_eq!(flyout.items().count(), 0, "the item of the build that failed was withdrawn");
    assert_eq!(content.built.get(), 1);
    assert!(flyout.content_on_demand().is_waiting());
    assert_eq!(headers(&flyout), ["Cut", "Copy"]);
    assert_eq!(content.built.get(), 2);
}

#[test]
fn two_documents_that_add_items_keep_their_order() {
    let (first, second) = (Items::new(&["Cut"]), Items::new(&["Copy"]));
    let flyout = first.flyout();
    ContentOnDemand::leave(&*flyout, second.clone());
    assert_eq!(first.built.get(), 1, "the content of the first is not kept beside that of the second");
    assert_eq!(second.built.get(), 0);
    assert_eq!(headers(&flyout), ["Cut", "Copy"]);
}

#[test]
fn an_items_source_finds_the_menu_with_its_items() {
    let content = Items::new(&["Cut"]);
    let flyout = content.flyout();
    // What a menu with items does with a source, it does whether the items were read before or not.
    let result = |flyout: &MenuFlyout| {
        let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            flyout.set_items_source(Some(ItemsSource::from_strs(["a", "b"])));
        }))
        .is_err();
        (failed, flyout.items().count())
    };
    let at_once = Items::new(&["Cut"]).flyout();
    let _ = at_once.items();
    assert_eq!(result(&flyout), result(&at_once));
    assert_eq!(content.built.get(), 1);
}

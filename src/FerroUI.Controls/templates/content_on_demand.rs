//! Content that markup leaves for the first reader of a property.

use ferroui_base::controls::IDeferredContent;
use ferroui_base::metadata::IServiceProvider;
use ferroui_base::{FerroObject, ObjectType, Ref, Upcast};
use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::rc::Rc;

/// An object with a collection property whose items markup adds when somebody first reads the property.
///
/// A resource or the value of a setter often is an object with content that few programs ever look at: the
/// menu a text box opens on request. The class says of such a property that its content can wait, with the
/// attribute `ContentOnDemand` in the declaration of the property, and holds a [`ContentOnDemand`], which
/// everything that reads the property asks first:
///
/// ```ignore
/// ferro_class_info!(Menu {
///     new: Menu::new,
///     markup: {
///         content: Items,
///         properties: [
///             Items: ItemCollection { get: Menu::items } [ContentOnDemand],
///         ],
///     },
/// });
///
/// impl IContentOnDemand for Menu {
///     fn content_on_demand(&self) -> &ContentOnDemand {
///         &self.content
///     }
///
///     fn withdraw_content(&self) {
///         self.items.clear();
///     }
/// }
///
/// impl Menu {
///     pub fn items(&self) -> ItemCollection {
///         ContentOnDemand::add_to(self);
///         self.items.clone()
///     }
/// }
/// ```
///
/// The compiler of markup writes the elements a document adds to the property of such an object, when the object
/// is part of a resource, a template or the value of a setter, as a function of their own that runs at the first
/// read (docs/xaml-themes.md, 2.7).
pub trait IContentOnDemand {
    /// The content of the object that waits for a reader.
    fn content_on_demand(&self) -> &ContentOnDemand;

    /// Takes back what a build of the content that failed has added.
    fn withdraw_content(&self);
}

/// What markup has yet to add to a property of an object ([`IContentOnDemand`]).
#[derive(Default)]
pub struct ContentOnDemand {
    waiting: RefCell<Option<Rc<dyn IDeferredContent>>>,
}

/// The object whose content is built: the service the build finds it with.
#[derive(Clone)]
pub struct ContentOwner(pub Ref<FerroObject>);

impl IServiceProvider for ContentOwner {
    fn get_service(&self, service_type: TypeId) -> Option<Rc<dyn Any>> {
        (service_type == TypeId::of::<ContentOwner>()).then(|| Rc::new(self.clone()) as Rc<dyn Any>)
    }
}

impl ContentOnDemand {
    pub const fn new() -> Self {
        Self { waiting: RefCell::new(None) }
    }

    /// Whether content waits for the first reader.
    pub fn is_waiting(&self) -> bool {
        self.waiting.borrow().is_some()
    }

    /// Leaves `content` for the first reader of `owner`. Building it adds the items to the [`ContentOwner`] it
    /// finds among its services. Content that waits already is added first, so the items keep the order of the
    /// documents.
    pub fn leave<T: IContentOnDemand + ObjectType>(owner: &T, content: Rc<dyn IDeferredContent>) {
        Self::add_to(owner);
        *owner.content_on_demand().waiting.borrow_mut() = Some(content);
    }

    /// Adds the content of `owner` that waits: what everything that reads the property calls first.
    ///
    /// Whoever reads the property while the content is added sees what is there so far, as while a document is
    /// loaded. If the content cannot be built, its error is reported as the error of a deferred resource is, what
    /// was added is withdrawn, and the next reader builds it again.
    #[inline]
    pub fn add_to<T: IContentOnDemand + ObjectType>(owner: &T) {
        if owner.content_on_demand().is_waiting() {
            Self::add_waiting(owner, Upcast::<FerroObject>::upcast(owner));
        }
    }

    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn add_waiting(owner: &dyn IContentOnDemand, object: &FerroObject) {
        let Some(content) = owner.content_on_demand().waiting.borrow_mut().take() else { return };
        let mut attempt = Attempt { owner, content: Some(content.clone()) };
        let services: Rc<dyn IServiceProvider> = Rc::new(ContentOwner(object.to_ref()));
        if content.try_build(Some(&services)).is_ok() {
            attempt.content = None;
        }
    }
}

/// A build that has not succeeded yet: dropped with its content, also by a panic, it puts the content back.
struct Attempt<'a> {
    owner: &'a dyn IContentOnDemand,
    content: Option<Rc<dyn IDeferredContent>>,
}

impl Drop for Attempt<'_> {
    fn drop(&mut self) {
        if let Some(content) = self.content.take() {
            self.owner.withdraw_content();
            *self.owner.content_on_demand().waiting.borrow_mut() = Some(content);
        }
    }
}

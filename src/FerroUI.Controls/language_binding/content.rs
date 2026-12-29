//! What a content presenter leaves to the binding of another language (docs/c-abi.md): the feature `language-binding`.
//!
//! The content, and what a template builds for it, are objects of that language. FerroUI finds the template, sets the data context and
//! keeps the child. A template of the binding is asked whether it matches while a presenter looks for one, and it knows then what the
//! presenter has ([`take_search`]): so it can build in the same call.

use crate::presenters::ContentPresenter;
use crate::templates::IDataTemplate;
use crate::Control;
use ferroui_base::{BoxedValue, FerroObject, Ref};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The data context a presenter gets with its content.
#[derive(Clone, Copy)]
pub enum DataOf<'a> {
    /// None of its own: it inherits one.
    Nothing,
    /// Its content.
    Content(Option<&'a BoxedValue>),
    /// The one it was given beside the content, as a tab control gives it that of the tab.
    Given,
}

/// The functions of a binding a content presenter calls.
#[derive(Clone, Copy)]
pub struct ContentHooks {
    /// The presenter gets its data context. `made` is what came with the child ([`give_made`]).
    pub data_context: fn(&ContentPresenter, made: Option<&BoxedValue>, data: DataOf<'_>),
    /// The presenter has another child, or none: what came with it, which lives as long as that is its child.
    pub child: fn(&ContentPresenter, made: Option<BoxedValue>),
    /// A presenter is in the template of a host: whether the host shows its content there, `None` where the class of FerroUI says it.
    pub register: fn(host: &FerroObject, presenter: &ContentPresenter) -> Option<bool>,
}

/// What a presenter that looks for the template of its content has.
pub struct Search {
    /// The presenter.
    pub presenter: Ref<ContentPresenter>,
    /// The template it had before, and the child of that, which the same template may use again.
    pub before: Option<(Rc<dyn IDataTemplate>, Ref<Control>)>,
}

ferroui_base::ferro_thread_local! {
    static HOOKS: Cell<Option<&'static ContentHooks>> = const { Cell::new(None) };
    static SEARCH: RefCell<Option<Search>> = const { RefCell::new(None) };
    static MADE: RefCell<Option<BoxedValue>> = const { RefCell::new(None) };
}

/// Sets the functions of the binding of this thread.
pub fn set_hooks(hooks: &'static ContentHooks) {
    HOOKS.with(|slot| slot.set(Some(hooks)));
}

/// Takes what the presenter that asks a template now has. A template that does not match gives it back for the next one
/// ([`give_search`]); what a template of the binding runs meanwhile finds none.
pub fn take_search() -> Option<Search> {
    SEARCH.with(|slot| slot.borrow_mut().take())
}

/// Gives back what [`take_search`] took.
pub fn give_search(search: Search) {
    SEARCH.with(|slot| *slot.borrow_mut() = Some(search));
}

/// Notes what came with the child a template built for the presenter that asked it.
pub fn give_made(made: BoxedValue) {
    MADE.with(|slot| *slot.borrow_mut() = Some(made));
}

pub(crate) fn take_made() -> Option<BoxedValue> {
    MADE.with(|slot| slot.borrow_mut().take())
}

/// Looks for a template for a presenter.
pub(crate) fn search<R>(search: impl FnOnce() -> Search, find: impl FnOnce() -> R) -> R {
    if HOOKS.with(Cell::get).is_none() {
        return find();
    }
    struct Above(Option<Search>);
    impl Drop for Above {
        fn drop(&mut self) {
            SEARCH.with(|slot| *slot.borrow_mut() = self.0.take());
        }
    }
    let search = search();
    let _above = Above(SEARCH.with(|slot| slot.borrow_mut().replace(search)));
    find()
}

pub(crate) fn data_context(presenter: &ContentPresenter, made: Option<&BoxedValue>, data: DataOf<'_>) {
    if let Some(hooks) = HOOKS.with(Cell::get) {
        (hooks.data_context)(presenter, made, data);
    }
}

pub(crate) fn child(presenter: &ContentPresenter, made: Option<BoxedValue>) {
    if let Some(hooks) = HOOKS.with(Cell::get) {
        (hooks.child)(presenter, made);
    }
}

pub(crate) fn register(host: &FerroObject, presenter: &ContentPresenter) -> Option<bool> {
    HOOKS.with(Cell::get).and_then(|hooks| (hooks.register)(host, presenter))
}

//! What a binding of another language hears of the selections of its controls (docs/c-abi.md): the feature `language-binding`. What a content
//! presenter leaves to it is in [`content`].
//!
//! The items of a binding are its own, and FerroUI knows them by their places. So a binding is told a change of a selection in one call, by
//! the ranges of the indexes that joined it and left it: neither a list of items nor the arguments of an event are made for it. The selection
//! itself is read where the model has it ([`selected`]).
//!
//! A binding keeps the list of the selected items an application asks for, the value of the selected item, and what is selected
//! when the items are others ([`InternalSelectionModel::leave_items`](crate::selection::InternalSelectionModel)).

pub mod content;

use crate::primitives::SelectingItemsControl;
use crate::selection::{ISelectionModel, IndexRange, InternalSelectionModel};
use crate::{Control, ItemsSource, TextBlock, TreeView};
use ferroui_base::language_binding::is_own;
use ferroui_base::{BoxedValue, FerroObject, StyledElement};
use std::cell::Cell;
use std::rc::Rc;

/// What happens to the selection of a control that has the model of FerroUI.
#[derive(Clone, Copy)]
pub enum SelectionChange<'a> {
    /// Items joined it, and others left it.
    Changed {
        /// The indexes of those that joined.
        joined: &'a [IndexRange],
        /// The indexes of those that left, without the ones in `gone`.
        left: &'a [IndexRange],
        /// The items that left the source with the same change.
        gone: Option<&'a [Option<BoxedValue>]>,
        /// Whether the indexes of `left` are those of the items the control has now.
        is_known: bool,
        /// Whether the selected index and the selected item may have changed with it, which is not told in another way.
        has_properties: bool,
    },
    /// A property of the model has another value: the selected index and the selected item where no [`Changed`](Self::Changed)
    /// follows, the source, and all of them for a model that is watched ([`watch`]).
    Property(&'a str),
    /// The indexes from `start` on are others by `delta`, for a model that is watched.
    Indexes {
        /// The first of them.
        start: i32,
        /// How much is added to each.
        delta: i32,
    },
    /// All items are others: the binding selects those again that it still finds.
    Reset,
    /// Nothing is selected any more.
    Lost,
}

/// The name of the class of a control. The type of a class of the binding has all of it, and a reader of a screen is told the name without the
/// namespace, the classes around it and the types a generic one is for.
pub(crate) fn class_name(control: &Control) -> &'static str {
    let name = control.get_type().name();
    if !is_own(control) {
        return name;
    }
    let name = name.split('[').next().unwrap_or(name);
    name.rsplit(['.', '+']).next().unwrap_or(name)
}

/// The first text the content of a control of the binding shows, itself or one below it in the logical tree: the name of an element that has none
/// of its own. None for content that is no element.
pub(crate) fn first_text(control: &Control, content: &BoxedValue) -> Option<String> {
    let content = is_own(control).then(|| Control::from_boxed(content))??;
    let shown = |element: &StyledElement| element.downcast_ref::<TextBlock>()?.text().filter(|text| !text.trim().is_empty());
    content.get_self_and_logical_descendants().find_map(|element| shown(&element))
}

/// The functions of a binding FerroUI calls.
#[derive(Clone, Copy)]
pub struct Hooks {
    /// Whether the binding has an object for a control.
    pub is_own: fn(&FerroObject) -> bool,
    /// Something happened to the selection of a control of the binding.
    pub selection: fn(&SelectingItemsControl, SelectionChange<'_>),
    /// Items left the selection of a tree of the binding, and others joined it.
    pub tree_selection: fn(&TreeView, &[Option<BoxedValue>], &[Option<BoxedValue>]),
}

ferroui_base::ferro_thread_local! {
    static HOOKS: Cell<Option<&'static Hooks>> = const { Cell::new(None) };
}

/// Sets the functions of the binding of this thread.
pub fn set_hooks(hooks: &'static Hooks) {
    HOOKS.with(|slot| slot.set(Some(hooks)));
}

/// The functions of the binding, where it has an object for a control.
#[inline]
pub(crate) fn hooks_of(control: &FerroObject) -> Option<&'static Hooks> {
    HOOKS.with(Cell::get).filter(|hooks| (hooks.is_own)(control))
}

/// Begins an update of a control: what is selected waits for its end.
pub fn begin_update(control: &SelectingItemsControl) {
    control.begin_updating();
}

/// Ends the updates of a control. What is to be selected is for the binding to say, after [`take_source`].
pub fn end_update(control: &SelectingItemsControl) {
    control.forget_update();
}

/// Has the selection of a control be one of the items the control has now.
pub fn take_source(control: &SelectingItemsControl) {
    let model = own_model(control);
    if let Some(source) = control.items_view().try_get_initialized_source() {
        model.set_source(Some(source));
    }
}

/// Selects one item of a control, or none for -1, and returns the index that is selected then. With `is_untold` the binding hears of it only what a
/// change of the items does meanwhile: it makes the change, and keeps what it has of the selection itself.
pub fn select(control: &SelectingItemsControl, index: i32, is_untold: bool) -> i32 {
    control.change_untold(is_untold, || {
        let model = own_model(control);
        model.set_selected_index(index);
        model.selected_index()
    })
}

/// Runs another change of the binding, which it is told of, also where it makes this one below [`select`].
pub fn told<R>(control: &SelectingItemsControl, change: impl FnOnce() -> R) -> R {
    control.change_untold(false, change)
}

/// Selects the first item of a control where one is always selected and none is.
pub fn select_first(control: &SelectingItemsControl) {
    control.select_first_if_always_selected();
}

/// The model of a control, which is made where there is none.
pub fn own_model(control: &SelectingItemsControl) -> Rc<dyn ISelectionModel> {
    let model = control.selection();
    if let Some(own) = model.as_internal_selection_model() {
        own.leave_items();
    }
    model
}

/// The model a control has.
pub fn model_of(control: &SelectingItemsControl) -> Option<Rc<dyn ISelectionModel>> {
    control.known_selection()
}

/// The indexes a model has selected.
pub enum Selected {
    /// The one index of a model that selects one, or -1.
    One(i32),
    /// The ranges of the others.
    Many(Rc<Vec<IndexRange>>),
}

/// What is selected in the model of a control: the ranges are those the model has, until it changes.
pub fn selected(model: &InternalSelectionModel) -> Selected {
    if model.single_select() {
        Selected::One(model.selected_index())
    } else {
        Selected::Many(model.node().ranges())
    }
}

/// The items a model selects as soon as it has a source: they are among those of the source.
pub fn select_with_source(model: &InternalSelectionModel, items: ItemsSource) {
    model.set_init_selected_items(items);
}

/// Holds back what a model selects from here on, or commits it: for a source and a selection that come together.
pub fn hold(model: &InternalSelectionModel, is_held: bool) {
    if is_held {
        model.base_on_source_collection_change_started();
    } else {
        model.base_on_source_collection_change_finished();
    }
}

/// Has the binding be told every property of a model, and the indexes that are others.
pub fn watch(model: &InternalSelectionModel, is_watched: bool) {
    model.watch(is_watched);
}

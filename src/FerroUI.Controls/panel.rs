use crate::{Border, Control, ControlImpl, Controls};
use ferroui_base::collections::{FerroList, NotifyCollectionChangedAction, NotifyCollectionChangedEventArgs};
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::logical_tree::{ChildIndexChangedEventArgs, IChildIndexProvider};
use ferroui_base::media::{DrawingContext, IBrush};
use ferroui_base::reactive::{Disposable, IDisposable};
use ferroui_base::utilities::HandlerList;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_property, FerroObjectImpl, FerroObjectImplExt,
    FerroProperty, ObjectType, Rect, Ref, StyledElement, StyledElementImpl, StyledProperty, Upcast, Visual, VisualImpl, VisualImplExt,
    WeakRef,
};
use std::cell::{Cell, OnceCell};
use std::rc::Rc;

type ChildIndexChangedHandlers = HandlerList<dyn Fn(&ChildIndexChangedEventArgs)>;

/// Base class for controls that can contain multiple children.
///
/// Controls can be added to a panel by adding them to its `children`
/// collection. All children are layed out to fill the panel.
#[repr(C)]
pub struct Panel {
    base: Control,
    children: Controls,
    is_items_host: Cell<bool>,
    child_index_changed: OnceCell<Rc<ChildIndexChangedHandlers>>,
    child_index_provider: OnceCell<Rc<PanelChildIndexProvider>>,
}

ferroui_base::ferro_cells!(Panel { is_items_host });

impl Panel {
    #[doc(hidden)]
    pub const __KIND: u16 = ferroui_base::type_kinds::PANEL;
}

ferro_class! {
    Panel: Control, virtuals PanelImpl: ControlImpl {
        /// Called when the `children` collection changes.
        fn children_changed(this, e: &NotifyCollectionChangedEventArgs<'_, Ref<Control>>);
        /// Invalidates the measure of the panel after its children changed.
        fn invalidate_measure_on_children_changed(this);
    }
}
ferroui_base::ferro_class_info!(Panel { new: Panel::new });

ferro_impl_classes!(Panel: LayoutableImpl, InteractiveImpl, InputElementImpl, ControlImpl);

#[ferroui_base::ferro_override]
impl VisualImpl for Panel {
    /// Renders the visual to a drawing context.
    #[optimize(speed)]
    fn render(this: &Self, context: &mut DrawingContext) {
        if let Some(background) = this.background() {
            let render_size = this.bounds().size();
            context.fill_rectangle(&background, Rect::from_size(render_size), 0.0);
        }

        Self::parent_render(this, context);
    }

    /// A panel draws its background, as large as it is, and nothing else: without one a new
    /// size is not a new drawing (desktop-performance.md, section 9.89).
    fn resize_changes_drawing(this: &Self, _old: ferroui_base::Size, _new: ferroui_base::Size) -> bool {
        // Asked for every new size: the brush is looked at where it is, not taken.
        this.with_value(Self::background_property(), Option::is_some)
    }
}

ferroui_base::ferro_overrides! { impl FerroObjectImpl for Panel {
    fn constructed(this: &Self) {
        Self::parent_constructed(this);

        let weak = this.to_ref().downgrade();
        this.children.add_collection_changed(Rc::new(
            move |e: &NotifyCollectionChangedEventArgs<'_, Ref<Control>>| {
                if let Some(this) = weak.upgrade() {
                    this.children_changed(e);

                    // The count of the collection changes after the
                    // collection changed notification has been raised.
                    if matches!(
                        e.action,
                        NotifyCollectionChangedAction::Add
                            | NotifyCollectionChangedAction::Remove
                            | NotifyCollectionChangedAction::Reset
                    ) {
                        this.raise_child_index_changed(&ChildIndexChangedEventArgs::total_count_changed());
                    }
                }
            },
        ));
    }
} }

/// Removes the children a panel lost from a list that mirrors its children (the logical or the
/// visual ones): at the index the children had them, when the list has them there, and wherever
/// they are when it does not (a list a derived panel keeps other elements in). The reference
/// removes them wherever they are, which walks the whole list for every removal: a panel that
/// loses its children one at a time paid for every child it had left, in both lists
/// (desktop-performance.md, section 9.80). The list reports the same change either way.
fn remove_mirrored<T: Clone + PartialEq + 'static>(
    list: &FerroList<T>,
    index: i32,
    children: &[Ref<Control>],
    cast: impl Fn(&Ref<Control>) -> T,
) {
    let at_the_index = usize::try_from(index).ok().filter(|index| {
        index + children.len() <= list.count()
            && children.iter().enumerate().all(|(offset, child)| list.get(index + offset) == cast(child))
    });
    match at_the_index {
        Some(index) => list.remove_range(index, children.len()),
        None => list.remove_all(children.iter().map(cast)),
    }
}

/// The children a panel lost, removed from its logical and its visual children. Out of line: the
/// handler of the changes of the children is on the path of every child added, and stays the
/// code it was.
#[inline(never)]
fn remove_from_mirrors(this: &Panel, index: i32, children: &[Ref<Control>]) {
    if !this.is_items_host() {
        remove_mirrored(this.logical_children(), index, children, |c| c.clone().upcast::<StyledElement>());
    }
    remove_mirrored(this.visual_children(), index, children, |c| c.clone().upcast::<Visual>());
}

ferroui_base::ferro_overrides! { impl StyledElementImpl for Panel {
    fn child_index_provider(this: &Self) -> Option<Rc<dyn IChildIndexProvider>> {
        let provider = this
            .child_index_provider
            .get_or_init(|| Rc::new(PanelChildIndexProvider { owner: this.to_ref().downgrade() }))
            .clone();
        Some(provider)
    }
} }

#[ferroui_base::ferro_override]
impl PanelImpl for Panel {
    fn children_changed(this: &Self, e: &NotifyCollectionChangedEventArgs<'_, Ref<Control>>) {
        match e.action {
            NotifyCollectionChangedAction::Add => {
                let index = e.new_starting_index as usize;
                // One child, as markup and most code add them: `insert_range` makes a list of
                // what it is given, which was two allocations for every child added
                // (desktop-performance.md, section 9.75).
                if let [child] = e.new_items {
                    if !this.is_items_host() {
                        this.logical_children().insert(index, child.clone().upcast::<StyledElement>());
                    }
                    this.visual_children().insert(index, child.clone().upcast::<Visual>());
                } else {
                    if !this.is_items_host() {
                        this.logical_children()
                            .insert_range(index, e.new_items.iter().map(|c| c.clone().upcast::<StyledElement>()));
                    }
                    this.visual_children()
                        .insert_range(index, e.new_items.iter().map(|c| c.clone().upcast::<Visual>()));
                }
            }
            NotifyCollectionChangedAction::Move => {
                if !this.is_items_host() {
                    this.logical_children().move_range(
                        e.old_starting_index as usize,
                        e.old_items.len(),
                        e.new_starting_index as usize,
                    );
                }
                this.visual_children().move_range(
                    e.old_starting_index as usize,
                    e.old_items.len(),
                    e.new_starting_index as usize,
                );
            }
            NotifyCollectionChangedAction::Remove => remove_from_mirrors(this, e.old_starting_index, e.old_items),
            NotifyCollectionChangedAction::Replace => {
                for i in 0..e.old_items.len() {
                    let index = i + e.old_starting_index as usize;
                    let child = e.new_items[i].clone();
                    if !this.is_items_host() {
                        this.logical_children().set(index, child.clone().upcast());
                    }
                    this.visual_children().set(index, child.upcast());
                }
            }
            NotifyCollectionChangedAction::Reset => ferroui_base::refuse!(Argument, return, "Specified method is not supported."),
        }

        this.raise_child_index_changed(&ChildIndexChangedEventArgs::child_indexes_reset());
        this.invalidate_measure_on_children_changed();
    }

    fn invalidate_measure_on_children_changed(this: &Self) {
        this.invalidate_measure();
    }
}

ferroui_base::ferro_properties! { impl Panel {
    ferro_property!(
        /// Defines the `Background` property.
        pub fn background_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            Border::background_property().add_owner::<Panel>()
        }
    );
} }

impl Panel {
    fn static_constructor() {
        Visual::affects_render::<Panel>(&[Self::background_property().as_property()]);
    }

    ferroui_base::ferro_construct!(Panel {
        base: Control::construct(),
        children: Controls::new(),
        is_items_host: Cell::new(false),
        child_index_changed: OnceCell::new(),
        child_index_provider: OnceCell::new(),
    });

    #[optimize(speed)]
    pub fn new() -> Ref<Self> {
        ferroui_base::instantiate!(Self::construct())
    }

    /// Reorders the panel's children in place according to permutation `order`
    /// (`new[i] = old[order[i]]`) without detaching or re-attaching them to the logical or visual
    /// trees. Preserves child styles, inherited values, text layouts, and composition drawings.
    ///
    /// Panics if `order` is not a permutation of `0..self.children().count()`.
    pub fn reorder_children(&self, order: &[usize]) {
        let len = self.children.count();
        if !self.children.reorder_without_notify(order) {
            return;
        }
        let logical_matches = !self.is_items_host() && self.logical_children().count() == len;
        let visual_matches = self.visual_children().count() == len;
        if logical_matches {
            self.logical_children().reorder_by_indices(order);
        }
        if visual_matches {
            self.visual_children().reorder_by_indices(order);
        } else {
            // Fallback when a derived panel holds extra visual children alongside `children`.
            let snapshot = self.children.snapshot();
            self.visual_children().remove_all(snapshot.iter().map(|c| c.clone().upcast::<Visual>()));
            self.visual_children().add_range(snapshot.iter().map(|c| c.clone().upcast::<Visual>()));
        }
        self.raise_child_index_changed(&ChildIndexChangedEventArgs::child_indexes_reset());
        self.invalidate_measure_on_children_changed();
    }

    /// The children of the panel.
    pub fn children(&self) -> Controls {
        self.children.clone()
    }

    /// A brush with which to paint the background.
    pub fn background(&self) -> Option<Rc<dyn IBrush>> {
        self.get_value(Self::background_property())
    }

    pub fn set_background(&self, value: Option<Rc<dyn IBrush>>) {
        self.set_value(Self::background_property(), value)
    }

    /// Whether this panel hosts the items created by an items presenter.
    pub fn is_items_host(&self) -> bool {
        self.is_items_host.get()
    }

    /// Marks the panel as the host of the items created by an items
    /// presenter: its children are then not its logical children.
    pub fn set_is_items_host(&self, value: bool) {
        self.is_items_host.set(value)
    }

    /// Marks a property on a child as affecting the parent panel's
    /// arrangement: after a change to any of the properties on a control,
    /// `invalidate_arrange` is called on its visual parent if that is a
    /// `TPanel`.
    pub fn affects_parent_arrange<TPanel: ObjectType + Upcast<Panel>>(properties: &[&'static FerroProperty]) {
        for property in properties {
            property.changed().subscribe(|e| {
                let control = e.sender().downcast_ref::<Control>();
                let parent = control.and_then(|c| c.visual_parent());
                if let Some(panel) = parent.as_ref().and_then(|p| p.downcast_ref::<TPanel>()) {
                    let panel: &Panel = panel.upcast();
                    panel.invalidate_arrange();
                }
            }).detach();
        }
    }

    /// Marks a property on a child as affecting the parent panel's
    /// measurement: after a change to any of the properties on a control,
    /// `invalidate_measure` is called on its visual parent if that is a
    /// `TPanel`.
    pub fn affects_parent_measure<TPanel: ObjectType + Upcast<Panel>>(properties: &[&'static FerroProperty]) {
        for property in properties {
            property.changed().subscribe(|e| {
                let control = e.sender().downcast_ref::<Control>();
                let parent = control.and_then(|c| c.visual_parent());
                if let Some(panel) = parent.as_ref().and_then(|p| p.downcast_ref::<TPanel>()) {
                    let panel: &Panel = panel.upcast();
                    panel.invalidate_measure();
                }
            }).detach();
        }
    }

    fn raise_child_index_changed(&self, e: &ChildIndexChangedEventArgs) {
        if let Some(handlers) = self.child_index_changed.get().filter(|h| !h.is_empty()) {
            for (_, handler) in handlers.snapshot().iter() {
                handler(e);
            }
        }
    }
}

/// The child index provider of a panel.
struct PanelChildIndexProvider {
    owner: WeakRef<Panel>,
}

impl IChildIndexProvider for PanelChildIndexProvider {
    fn get_child_index(&self, child: &StyledElement) -> i32 {
        let Some(owner) = self.owner.upgrade() else { return -1 };
        match child.downcast_ref::<Control>() {
            Some(control) => owner.children.index_of(&control.to_ref()).map_or(-1, |index| index as i32),
            None => -1,
        }
    }

    fn try_get_total_count(&self) -> Option<i32> {
        let owner = self.owner.upgrade()?;
        Some(owner.children.count() as i32)
    }

    fn child_index_changed(&self, handler: Rc<dyn Fn(&ChildIndexChangedEventArgs)>) -> Rc<dyn IDisposable> {
        let Some(owner) = self.owner.upgrade() else { return Disposable::empty() };
        let handlers = owner.child_index_changed.get_or_init(|| Rc::new(HandlerList::new()));
        let token = handlers.add(handler);
        let handlers = Rc::downgrade(handlers);
        Disposable::create(move || {
            if let Some(handlers) = handlers.upgrade() {
                handlers.remove(token);
            }
        })
    }
}

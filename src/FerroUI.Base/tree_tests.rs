//! Integration tests for the logical tree, the visual tree and layout.

use crate::layout::{
    HorizontalAlignment, ILayoutManager, ILayoutRoot, LayoutManager, Layoutable, LayoutableImpl, VerticalAlignment,
};
use crate::media::{FlowDirection, MediaContext};
use crate::input::{FocusManager, IInputRoot, InputElement, InputElementImpl};
use crate::interactivity::InteractiveImpl;
use crate::rendering::{IHitTester, IPresentationSource, IRenderer, ManagedHitTester};
use crate::*;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};

/// An input element that is a logical root and reports a fixed content size.
#[repr(C)]
pub struct TestRoot {
    base: InputElement,
}

ferro_class!(TestRoot: InputElement);
ferro_impl_classes!(TestRoot: FerroObjectImpl, VisualImpl, LayoutableImpl, InteractiveImpl, InputElementImpl);

#[crate::ferro_override]
impl StyledElementImpl for TestRoot {
    fn is_logical_root(_this: &Self) -> bool {
        true
    }
}

impl TestRoot {
    pub fn new() -> Ref<Self> {
        instantiate(Self { base: InputElement::construct() })
    }
}

/// A leaf that wants a fixed size.
#[repr(C)]
pub struct Leaf {
    base: Layoutable,
    wanted: Cell<Size>,
    measured_with: Cell<Option<Size>>,
    arranged_with: Cell<Option<Size>>,
}

ferro_class!(Leaf: Layoutable);
ferro_impl_classes!(Leaf: FerroObjectImpl, StyledElementImpl, VisualImpl);

#[crate::ferro_override]
impl LayoutableImpl for Leaf {
    fn measure_override(this: &Self, available_size: Size) -> Size {
        this.measured_with.set(Some(available_size));
        this.wanted.get()
    }

    fn arrange_override(this: &Self, final_size: Size) -> Size {
        this.arranged_with.set(Some(final_size));
        final_size
    }
}

impl Leaf {
    pub fn new(width: f64, height: f64) -> Ref<Self> {
        instantiate(Self {
            base: Layoutable::construct(),
            wanted: Cell::new(Size::new(width, height)),
            measured_with: Cell::new(None),
            arranged_with: Cell::new(None),
        })
    }
}

#[derive(Default)]
struct TestRenderer {
    dirty: Cell<u32>,
    /// The addresses of those it would draw, as long as they are in a tree.
    to_draw: RefCell<Vec<usize>>,
    /// As the renderer of FerroUI says of itself.
    waits: Cell<bool>,
    /// Is told what the renderer hears at once.
    hears: RefCell<Option<Rc<dyn Fn(&Visual, bool)>>>,
}

impl TestRenderer {
    fn mark(&self, visual: &Visual, is_for_layout: bool) {
        self.dirty.set(self.dirty.get() + 1);
        let hears = self.hears.borrow().clone();
        if let Some(hears) = hears {
            hears(visual, is_for_layout);
        }
        let (address, mut to_draw) = (std::ptr::from_ref(visual).addr(), self.to_draw.borrow_mut());
        to_draw.retain(|one| *one != address);
        if visual.is_attached_to_visual_tree() {
            to_draw.push(address);
        }
    }
}

impl IRenderer for TestRenderer {
    fn diagnostics(&self) -> Rc<crate::rendering::RendererDiagnostics> {
        crate::rendering::RendererDiagnostics::new()
    }
    fn scene_invalidated(
        &self,
        _handler: Rc<dyn Fn(&crate::rendering::SceneInvalidatedEventArgs)>,
    ) -> Rc<dyn crate::reactive::IDisposable> {
        crate::reactive::Disposable::empty()
    }
    fn try_get_render_interface_feature(&self, _feature_type: std::any::TypeId) -> crate::rendering::composition::LocalFuture<Option<crate::rendering::composition::RenderInterfaceFeature>> {
        Box::pin(std::future::ready(None))
    }
    fn add_dirty(&self, visual: &Visual) {
        self.mark(visual, false);
    }
    fn add_dirty_for_layout(&self, visual: &Visual) {
        self.mark(visual, true);
    }
    fn waits_for_layout(&self) -> bool {
        self.waits.get()
    }
    fn recalculate_children(&self, _visual: &Visual) {}
    fn resized(&self, _size: Size) {}
    fn paint(&self, _rect: Rect) {}
    fn start(&self) {}
    fn stop(&self) {}
    fn dispose(&self) {}
}

pub(crate) struct TestSource {
    this: Weak<TestSource>,
    root: Ref<TestRoot>,
    renderer: Rc<TestRenderer>,
    layout_manager: OnceCell<Rc<LayoutManager>>,
    scaling: f64,
}

impl TestSource {
    pub(crate) fn new(root: Ref<TestRoot>, scaling: f64) -> Rc<Self> {
        let source = Rc::new_cyclic(|this: &Weak<TestSource>| TestSource {
            this: this.clone(),
            root,
            renderer: Rc::new(TestRenderer::default()),
            layout_manager: OnceCell::new(),
            scaling,
        });
        let as_layout_root: Rc<dyn ILayoutRoot> = source.clone();
        source.layout_manager.get_or_init(|| LayoutManager::new(Rc::downgrade(&as_layout_root)));
        source
    }

    pub(crate) fn manager(&self) -> Rc<LayoutManager> {
        self.layout_manager.get().unwrap().clone()
    }
}

impl IPresentationSource for TestSource {
    fn root_visual(&self) -> Option<Ref<Visual>> {
        Some(self.root.clone().upcast())
    }
    fn render_scaling(&self) -> f64 {
        self.scaling
    }
    fn renderer(&self) -> Rc<dyn IRenderer> {
        self.renderer.clone()
    }
    fn layout_root(&self) -> Rc<dyn ILayoutRoot> {
        self.this.upgrade().unwrap()
    }
    fn layout_and_renderer(&self) -> Option<(&LayoutManager, &dyn IRenderer)> {
        Some((&**self.layout_manager.get()?, &*self.renderer))
    }
    fn hit_tester(&self) -> Rc<dyn IHitTester> {
        Rc::new(ManagedHitTester::new())
    }
    fn input_root(&self) -> Rc<dyn IInputRoot> {
        self.this.upgrade().unwrap()
    }
    fn client_size(&self) -> Size {
        Size::new(800.0, 600.0)
    }
}

impl IInputRoot for TestSource {
    fn focus_manager(&self) -> Option<Rc<FocusManager>> {
        None
    }
    fn pointer_over_element(&self) -> Option<Ref<InputElement>> {
        None
    }
    fn set_pointer_over_element(&self, _value: Option<Ref<InputElement>>) {}
    fn cursor_element(&self) -> Option<Ref<InputElement>> {
        None
    }
    fn set_cursor_element(&self, _value: Option<Ref<InputElement>>) {}
    fn root_element(&self) -> Ref<InputElement> {
        self.root.clone().upcast()
    }
    fn focus_root(&self) -> Ref<InputElement> {
        self.root.clone().upcast()
    }
    fn pointer_over_invalidated(&self) {}
}

impl ILayoutRoot for TestSource {
    fn layout_scaling(&self) -> f64 {
        self.scaling
    }
    fn layout_manager(&self) -> Rc<dyn ILayoutManager> {
        self.manager()
    }
    fn root_visual(&self) -> Ref<Layoutable> {
        self.root.clone().upcast()
    }
}

fn add_child(parent: &Layoutable, child: &Ref<Leaf>) {
    parent.logical_children().add(child.clone().upcast());
    parent.visual_children().add(child.clone().upcast());
}

#[test]
fn logical_tree_attachment_follows_parent() {
    let root = TestRoot::new();
    let child = Leaf::new(10.0, 10.0);
    let attached = Rc::new(Cell::new(0));
    let detached = Rc::new(Cell::new(0));
    let (a, d) = (attached.clone(), detached.clone());
    child.attached_to_logical_tree(move |_| a.set(a.get() + 1)).detach();
    child.detached_from_logical_tree(move |_| d.set(d.get() + 1)).detach();

    assert!(root.is_attached_to_logical_tree());
    assert!(!child.is_attached_to_logical_tree());

    root.logical_children().add(child.clone().upcast());
    assert!(child.is_attached_to_logical_tree());
    assert_eq!(child.parent().unwrap(), root);
    assert_eq!(child.inheritance_parent().unwrap(), root);
    assert_eq!(attached.get(), 1);

    root.logical_children().remove(&child.clone().upcast());
    assert!(!child.is_attached_to_logical_tree());
    assert!(child.parent().is_none());
    assert_eq!(detached.get(), 1);
}

#[test]
fn data_context_is_inherited_through_logical_tree() {
    let root = TestRoot::new();
    let child = Leaf::new(10.0, 10.0);
    root.logical_children().add(child.clone().upcast());
    let changed = Rc::new(Cell::new(0));
    let c = changed.clone();
    child.data_context_changed(move || c.set(c.get() + 1)).detach();

    let context: BoxedValue = Rc::new("context".to_string());
    root.set_data_context(Some(context.clone()));
    assert_eq!(child.data_context(), Some(context));
    assert_eq!(changed.get(), 1);
}

#[test]
fn visual_tree_attachment_and_effective_visibility() {
    // The layout manager verifies that it is called on the UI thread.
    let _dispatcher = crate::threading::Dispatcher::unit_test_scope();
    let root = TestRoot::new();
    let child = Leaf::new(10.0, 10.0);
    add_child(&root, &child);
    assert!(!child.is_attached_to_visual_tree());
    assert_eq!(child.visual_parent().unwrap(), root);

    let source = TestSource::new(root.clone(), 1.0);
    root.set_presentation_source_for_root_visual(Some(source.clone()));
    assert!(root.is_attached_to_visual_tree());
    assert!(child.is_attached_to_visual_tree());
    assert_eq!(child.visual_root().unwrap(), root);

    root.set_is_visible(false);
    assert!(!child.is_effectively_visible());
    root.set_is_visible(true);
    assert!(child.is_effectively_visible());

    root.visual_children().remove(&child.clone().upcast());
    assert!(!child.is_attached_to_visual_tree());
    assert!(child.visual_parent().is_none());

    root.set_presentation_source_for_root_visual(None);
    assert!(!root.is_attached_to_visual_tree());
}

#[test]
fn only_an_element_with_a_handler_keeps_the_events_few_elements_have_one_for() {
    fn bump(counts: &Rc<Cell<[u32; 6]>>, index: usize) {
        let mut all = counts.get();
        all[index] += 1;
        counts.set(all);
    }
    // Into the trees, a data context, hidden and shown, and out of the trees.
    fn life(root: &Ref<TestRoot>, leaves: &[&Ref<Leaf>]) {
        for leaf in leaves {
            add_child(root, leaf);
        }
        let source = TestSource::new(root.clone(), 1.0);
        root.set_presentation_source_for_root_visual(Some(source));
        let context: BoxedValue = Rc::new("context".to_string());
        root.set_data_context(Some(context));
        root.set_is_visible(false);
        root.set_is_visible(true);
        root.set_presentation_source_for_root_visual(None);
        for leaf in leaves {
            root.visual_children().remove(&(*leaf).clone().upcast());
            root.logical_children().remove(&(*leaf).clone().upcast());
        }
        root.set_data_context(None);
    }

    let _dispatcher = crate::threading::Dispatcher::unit_test_scope();
    let root = TestRoot::new();
    let heard = Leaf::new(10.0, 10.0);
    let quiet = Leaf::new(10.0, 10.0);
    assert!(!heard.has_rare_events() && !heard.has_rare_visual_events());

    let counts = Rc::new(Cell::new([0u32; 6]));
    let c = counts.clone();
    let attached_logical = heard.attached_to_logical_tree(move |_| bump(&c, 0));
    assert!(heard.has_rare_events() && !heard.has_rare_visual_events());
    let c = counts.clone();
    let detached_logical = heard.detached_from_logical_tree(move |_| bump(&c, 1));
    let c = counts.clone();
    let data_context = heard.data_context_changed(move || bump(&c, 2));
    let c = counts.clone();
    let attached_visual = heard.attached_to_visual_tree(move |_| bump(&c, 3));
    assert!(heard.has_rare_visual_events());
    let c = counts.clone();
    let detached_visual = heard.detached_from_visual_tree(move |_| bump(&c, 4));
    let c = counts.clone();
    let visible = heard.is_effectively_visible_changed(move || bump(&c, 5));

    // The same life for both: the one with handlers hears all of it, the other one makes nothing.
    life(&root, &[&heard, &quiet]);
    let after = counts.get();
    assert_eq!([1, 1, 1, 1], [after[0], after[1], after[3], after[4]]);
    assert!(after[2] >= 1 && after[5] >= 2, "{after:?}");
    assert!(!quiet.has_rare_events() && !quiet.has_rare_visual_events());

    // A handler that was taken away hears nothing.
    drop((attached_logical, detached_logical, data_context));
    drop((attached_visual, detached_visual, visible));
    life(&root, &[&heard, &quiet]);
    assert_eq!(after, counts.get());
}

/// Who looks at a value an element inherits, or asks where it is from, leaves it in the slot of the one that has it, however far that one is above, and
/// however many look at it one inside the other: the next write of it finds it there.
#[test]
fn a_look_at_an_inherited_value_leaves_it_in_its_slot() {
    let _dispatcher = crate::threading::Dispatcher::unit_test_scope();
    let root = TestRoot::new();
    let flow = crate::Visual::flow_direction_property();
    let data = StyledElement::data_context_property();
    let mut above: Ref<StyledElement> = root.clone().upcast();
    let mut all = Vec::new();
    for level in 0..12 {
        let child = Leaf::new(1.0, 1.0);
        above.logical_children().add(child.clone().upcast());
        if level % 5 == 4 {
            // One that has a value of another inherited property, and is asked as a holder.
            child.set_flow_direction(FlowDirection::LeftToRight);
        }
        above = child.clone().upcast();
        all.push(child);
    }
    root.set_data_context(Some(Rc::new(7)));
    root.set_flow_direction(FlowDirection::RightToLeft);
    let seen = |child: &Ref<Leaf>| child.with_value(data, |value| *value.as_ref().unwrap().downcast_ref::<i32>().unwrap());
    let is_in_slot = || root.values().has_inline_slot(data.as_property()) && root.values().has_inline_slot(flow.as_property());
    for value in [8, 9] {
        root.set_data_context(Some(Rc::new(value)));
        assert!(all.iter().all(|child| seen(child) == value && child.values().get_priority(data.as_property()) == crate::data::BindingPriority::Inherited));
        assert_eq!(all[0].with_value(flow, |value| *value), FlowDirection::RightToLeft);
        assert!(is_in_slot());
    }
    fn look(all: &[Ref<Leaf>], property: &'static crate::StyledProperty<FlowDirection>, depth: usize) -> usize {
        if depth == 0 { 0 } else { all[depth % 4].with_value(property, |value| usize::from(*value == FlowDirection::RightToLeft) + look(all, property, depth - 1)) }
    }
    assert_eq!(look(&all, flow, 40), 40);
    root.set_flow_direction(FlowDirection::LeftToRight);
    assert!(is_in_slot() && all[0].with_value(flow, |value| *value) == FlowDirection::LeftToRight);
    all[0].clear_value(flow);
    root.clear_value(data);
    assert!(all.iter().all(|child| child.with_value(data, Option::is_none)));
}

/// An element inherits another data context without being told where nobody does anything with it: a class that overrides `on_data_context_changed` is always told, unless
/// it says itself when it has something to do.
#[test]
fn an_element_is_told_another_data_context_where_it_has_something_to_do() {
    #[repr(C)]
    struct Always {
        base: Layoutable,
        told: Cell<u32>,
    }
    ferro_class!(Always: Layoutable);
    ferro_impl_classes!(Always: FerroObjectImpl, VisualImpl, LayoutableImpl);
    #[crate::ferro_override]
    impl StyledElementImpl for Always {
        fn on_data_context_changed(this: &Self) {
            Self::parent_on_data_context_changed(this);
            this.told.set(this.told.get() + 1);
        }
    }
    #[repr(C)]
    struct Sometimes {
        base: Layoutable,
        wants: Cell<bool>,
        told: Cell<u32>,
    }
    ferro_class!(Sometimes: Layoutable);
    ferro_impl_classes!(Sometimes: FerroObjectImpl, VisualImpl, LayoutableImpl);
    #[crate::ferro_override]
    impl StyledElementImpl for Sometimes {
        fn hears_data_context(this: &Self) -> bool {
            this.wants.get() || Self::parent_hears_data_context(this)
        }

        fn on_data_context_changed(this: &Self) {
            Self::parent_on_data_context_changed(this);
            this.told.set(this.told.get() + 1);
        }
    }

    let _dispatcher = crate::threading::Dispatcher::unit_test_scope();
    let root = TestRoot::new();
    let quiet = Leaf::new(1.0, 1.0);
    let always = instantiate(Always { base: Layoutable::construct(), told: Cell::new(0) });
    let sometimes = instantiate(Sometimes { base: Layoutable::construct(), wants: Cell::new(false), told: Cell::new(0) });
    let below = Leaf::new(1.0, 1.0);
    let all: [Ref<Layoutable>; 3] = [quiet.clone().upcast(), always.clone().upcast(), sometimes.clone().upcast()];
    for child in &all {
        root.logical_children().add(child.clone().upcast());
    }
    quiet.logical_children().add(below.clone().upcast());
    let property = StyledElement::data_context_property().as_property();
    let hears = || all.each_ref().map(|child| child.hears_inherited(property));
    let give = |value: i32| root.set_data_context(Some(Rc::new(value)));
    give(1);
    assert_eq!((hears(), always.told.get(), sometimes.told.get()), ([false, true, false], 1, 0));

    // It says otherwise from then on, and somebody listens to one below the first.
    sometimes.wants.set(true);
    let heard = Rc::new(Cell::new(0));
    let count = heard.clone();
    let listening = below.data_context_changed(move || count.set(count.get() + 1));
    give(2);
    assert_eq!((hears(), always.told.get(), sometimes.told.get(), heard.get()), ([false, true, true], 2, 1, 1));

    // One that has nothing to do itself is told for who listens to it, and no more when that ends.
    sometimes.wants.set(false);
    let count = heard.clone();
    let other = sometimes.data_context_changed(move || count.set(count.get() + 10));
    drop(listening);
    give(3);
    assert_eq!((hears(), always.told.get(), sometimes.told.get(), heard.get()), ([false, true, true], 3, 2, 11));
    drop(other);
    give(4);
    assert_eq!((hears(), always.told.get(), sometimes.told.get(), heard.get()), ([false, true, false], 4, 2, 11));
    // The same goes for a data context of its own.
    sometimes.set_data_context(Some(Rc::new(5)));
    assert_eq!(sometimes.told.get(), 2);
    sometimes.wants.set(true);
    sometimes.set_data_context(Some(Rc::new(6)));
    assert_eq!(sometimes.told.get(), 3);
}

#[test]
#[should_panic(expected = "already has a visual parent")]
fn adding_visual_with_parent_panics() {
    let a = TestRoot::new();
    let b = TestRoot::new();
    let child = Leaf::new(1.0, 1.0);
    a.visual_children().add(child.clone().upcast());
    b.visual_children().add(child.upcast());
}

#[test]
fn layout_pass_measures_and_arranges_tree() {
    // The layout manager verifies that it is called on the UI thread.
    let _dispatcher = crate::threading::Dispatcher::unit_test_scope();
    let root = TestRoot::new();
    root.set_width(200.0);
    root.set_height(100.0);
    let child = Leaf::new(50.0, 20.0);
    child.set_margin(Thickness::uniform(5.0));
    child.set_horizontal_alignment(HorizontalAlignment::Left);
    child.set_vertical_alignment(VerticalAlignment::Bottom);
    add_child(&root, &child);

    let source = TestSource::new(root.clone(), 1.0);
    root.set_presentation_source_for_root_visual(Some(source.clone()));
    source.manager().execute_initial_layout_pass();

    assert_eq!(root.desired_size(), Size::new(200.0, 100.0));
    assert_eq!(root.bounds(), Rect::new(0.0, 0.0, 200.0, 100.0));
    assert_eq!(child.measured_with.get(), Some(Size::new(190.0, 90.0)));
    assert_eq!(child.desired_size(), Size::new(60.0, 30.0));
    assert_eq!(child.bounds(), Rect::new(5.0, 75.0, 50.0, 20.0));
    assert!(child.is_measure_valid() && child.is_arrange_valid());
}

#[test]
fn invalidating_measure_queues_layout_pass_on_render() {
    let _scope = crate::threading::Dispatcher::unit_test_scope();
    let root = TestRoot::new();
    let child = Leaf::new(50.0, 20.0);
    child.set_horizontal_alignment(HorizontalAlignment::Left);
    child.set_vertical_alignment(VerticalAlignment::Top);
    add_child(&root, &child);
    let source = TestSource::new(root.clone(), 1.0);
    root.set_presentation_source_for_root_visual(Some(source.clone()));
    source.manager().execute_initial_layout_pass();
    assert_eq!(child.bounds(), Rect::new(0.0, 0.0, 50.0, 20.0));
    assert_eq!(root.bounds().size(), Size::new(50.0, 20.0));

    let updated = Rc::new(Cell::new(0));
    let u = updated.clone();
    child.layout_updated(move || u.set(u.get() + 1)).detach();

    child.set_width(80.0);
    assert!(!child.is_measure_valid());
    assert!(MediaContext::instance().is_render_scheduled());
    // Nothing happens until the frame runs.
    assert_eq!(child.bounds().width, 50.0);

    crate::threading::Dispatcher::ui_thread().run_jobs(None);
    assert!(!MediaContext::instance().is_render_scheduled());
    assert_eq!(child.bounds(), Rect::new(0.0, 0.0, 80.0, 20.0));
    assert_eq!(root.bounds().size(), Size::new(80.0, 20.0));
    assert_eq!(updated.get(), 1);
    assert!(source.renderer.dirty.get() > 0);
}

/// The root of a tree inherits from `places`, one after the other, as a pop-up does from who opens it: what is added below it afterwards has the styles there.
fn styles_below_a_root_at(places: &[Option<bool>]) -> Vec<f64> {
    let _dispatcher = crate::threading::Dispatcher::unit_test_scope();
    let [styled, other, inner] = std::array::from_fn(|_| TestRoot::new());
    let style = styling::Style::with_setters(styling::Selectors::of_type::<Leaf>(), [styling::Setter::new(Layoutable::min_width_property(), 5.0)]);
    styled.styles().add(style);
    let below = Leaf::new(1.0, 1.0);
    inner.logical_children().add(below.clone().upcast());
    let at = |is_styled: &Option<bool>| {
        let place = is_styled.map(|is_styled| if is_styled { &styled } else { &other }.clone().upcast::<FerroObject>());
        inner.set_inheritance_parent(place);
        let leaf = Leaf::new(1.0, 1.0);
        below.logical_children().add(leaf.clone().upcast());
        leaf.apply_styling();
        leaf.min_width()
    };
    places.iter().map(at).collect()
}

#[test]
fn below_a_root_that_goes_to_another_place_the_styles_are_those_of_that_place() {
    assert_eq!(styles_below_a_root_at(&[Some(true), Some(false), Some(true), None]), [5.0, 0.0, 5.0, 0.0]);
}

#[test]
fn below_a_root_that_was_in_no_place_the_styles_are_those_of_its_first_place() {
    assert_eq!(styles_below_a_root_at(&[None, Some(true)]), [0.0, 5.0]);
}

/// The place of a root leaves its tree and has its first style afterwards: what comes below the root then has it, where an element below the root had
/// asked for its styles while the place was in the tree.
#[test]
fn below_a_root_whose_place_left_its_tree_the_styles_are_those_that_place_has_since() {
    let _dispatcher = crate::threading::Dispatcher::unit_test_scope();
    // Whether something is below the place itself, for which it was asked too, and whether the place leaves with its parent.
    let min_widths = [(true, false), (true, true), (false, false), (false, true)].map(|(has_child, with_parent)| {
        let (root, inner) = (TestRoot::new(), TestRoot::new());
        let [top, place, beside, below, first, last] = std::array::from_fn(|_| Leaf::new(1.0, 1.0));
        root.logical_children().add(top.clone().upcast());
        top.logical_children().add(place.clone().upcast());
        if has_child {
            place.logical_children().add(beside.clone().upcast());
        }
        inner.set_inheritance_parent(place.clone().upcast::<FerroObject>());
        inner.logical_children().add(below.clone().upcast());
        below.logical_children().add(first.clone().upcast());
        if with_parent {
            root.logical_children().remove(&top.clone().upcast());
        } else {
            top.logical_children().remove(&place.clone().upcast());
        }
        let setter = styling::Setter::new(Layoutable::min_width_property(), 5.0);
        place.styles().add(styling::Style::with_setters(styling::Selectors::of_type::<Leaf>(), [setter]));
        below.logical_children().add(last.clone().upcast());
        last.apply_styling();
        last.min_width()
    });
    assert_eq!(min_widths, [5.0; 4]);
}

/// The place of a root leaves the styles above it: what comes below the root then does not have them.
#[test]
fn below_a_root_whose_place_left_its_tree_the_styles_of_that_tree_are_gone() {
    let _dispatcher = crate::threading::Dispatcher::unit_test_scope();
    let min_widths = [true, false].map(|has_child| {
        let (root, inner) = (TestRoot::new(), TestRoot::new());
        let setter = styling::Setter::new(Layoutable::min_width_property(), 5.0);
        root.styles().add(styling::Style::with_setters(styling::Selectors::of_type::<Leaf>(), [setter]));
        let [place, beside, below, first, last] = std::array::from_fn(|_| Leaf::new(1.0, 1.0));
        root.logical_children().add(place.clone().upcast());
        if has_child {
            place.logical_children().add(beside.clone().upcast());
        }
        inner.set_inheritance_parent(place.clone().upcast::<FerroObject>());
        inner.logical_children().add(below.clone().upcast());
        let below_it = |leaf: &Ref<Leaf>| {
            below.logical_children().add(leaf.clone().upcast());
            leaf.apply_styling();
            leaf.min_width()
        };
        let before = below_it(&first);
        root.logical_children().remove(&place.clone().upcast());
        [before, below_it(&last)]
    });
    assert_eq!(min_widths, [[5.0, 0.0]; 2]);
}

/// An element leaves its tree with its logical parent while it inherits from another one that stays, as the content of a page does that a control shows, and has
/// its first style afterwards: what is below an element that inherits from it and stays has that style.
#[test]
fn what_stays_below_an_element_that_left_has_the_styles_which_that_one_has_since() {
    let _dispatcher = crate::threading::Dispatcher::unit_test_scope();
    // The element that leaves is the root of another tree in the second case.
    let contents: [Ref<Layoutable>; 2] = [Leaf::new(1.0, 1.0).upcast(), TestRoot::new().upcast()];
    let min_widths = contents.map(|content| {
        let root = TestRoot::new();
        let [shows, page, stays, first, last] = std::array::from_fn(|_| Leaf::new(1.0, 1.0));
        [&shows, &page, &stays].into_iter().for_each(|leaf| root.logical_children().add(leaf.clone().upcast()));
        page.logical_children().add(content.clone().upcast());
        content.set_inheritance_parent(shows.upcast::<FerroObject>());
        stays.set_inheritance_parent(content.clone().upcast::<FerroObject>());
        let min_width_below = |leaf: Ref<Leaf>| {
            stays.logical_children().add(leaf.clone().upcast());
            leaf.apply_styling();
            leaf.min_width()
        };
        let before = min_width_below(first);
        root.logical_children().remove(&page.upcast());
        let setter = styling::Setter::new(Layoutable::min_width_property(), 5.0);
        content.styles().add(styling::Style::with_setters(styling::Selectors::of_type::<Leaf>(), [setter]));
        [before, min_width_below(last)]
    });
    assert_eq!(min_widths, [[0.0, 5.0]; 2]);
}

/// The root of a tree has its first place when nothing is below it any more.
#[test]
fn below_a_root_that_was_empty_the_styles_are_those_of_its_first_place() {
    let _dispatcher = crate::threading::Dispatcher::unit_test_scope();
    let (styled, inner) = (TestRoot::new(), TestRoot::new());
    let setter = styling::Setter::new(Layoutable::min_width_property(), 5.0);
    styled.styles().add(styling::Style::with_setters(styling::Selectors::of_type::<Leaf>(), [setter]));
    let [first, last] = std::array::from_fn(|_| Leaf::new(1.0, 1.0));
    inner.logical_children().add(first.clone().upcast());
    inner.logical_children().remove(&first.upcast());
    inner.set_inheritance_parent(styled.clone().upcast::<FerroObject>());
    inner.logical_children().add(last.clone().upcast());
    last.apply_styling();
    assert_eq!(last.min_width(), 5.0);
}

#[test]
fn children_are_in_the_order_of_their_z_index_and_then_of_their_places() {
    let values = [3, 0, -1, i32::MAX, 0, 3, i32::MIN, -1, 1, 0, i32::MIN, 2];
    let visuals = values.map(|value| {
        let visual = Leaf::new(1.0, 1.0);
        visual.set_z_index(value);
        visual.upcast::<Visual>()
    });
    let mut expected: Vec<_> = (0..values.len()).collect();
    expected.sort_by_key(|place| values[*place]);
    let places: Vec<_> = crate::visual::places_by_z_index(&visuals).iter().map(|key| *key as u32 as usize).collect();
    assert_eq!(places, expected);
}

#[test]
fn layout_rounding_snaps_to_device_pixels() {
    // The layout manager verifies that it is called on the UI thread.
    let _dispatcher = crate::threading::Dispatcher::unit_test_scope();
    let root = TestRoot::new();
    let child = Leaf::new(10.3, 10.3);
    child.set_horizontal_alignment(HorizontalAlignment::Left);
    child.set_vertical_alignment(VerticalAlignment::Top);
    add_child(&root, &child);
    let source = TestSource::new(root.clone(), 2.0);
    root.set_presentation_source_for_root_visual(Some(source.clone()));
    source.manager().execute_initial_layout_pass();
    assert_eq!(child.bounds().size(), Size::new(10.5, 10.5));
}

#[test]
fn hidden_control_has_no_desired_size() {
    let _scope = crate::threading::Dispatcher::unit_test_scope();
    let root = TestRoot::new();
    let child = Leaf::new(50.0, 20.0);
    add_child(&root, &child);
    let source = TestSource::new(root.clone(), 1.0);
    root.set_presentation_source_for_root_visual(Some(source.clone()));
    source.manager().execute_initial_layout_pass();
    assert_eq!(root.desired_size(), Size::new(50.0, 20.0));

    child.set_is_visible(false);
    MediaContext::instance().render();
    assert_eq!(child.desired_size(), Size::default());
    assert_eq!(root.desired_size(), Size::default());
}

/// The seeds of a random test: as many as usual, or `FERROUI_TEST_SEEDS` times as many where there is time for them.
pub(crate) fn seeds(usual: u64) -> std::ops::RangeInclusive<u64> {
    1..=usual * std::env::var("FERROUI_TEST_SEEDS").map_or(1, |times| times.parse::<u64>().expect("FERROUI_TEST_SEEDS is a number"))
}

/// Trees that elements come to and leave by chance, with handlers that do the same meanwhile. A subtree that leaves is looked at as a whole: each
/// history runs once so and once with each element for itself, and has to tell the same.
///
/// With the language binding no element keeps the scope of the styles above it: what is compared of it is left out there.
mod leaving_tests {
    use super::{seeds, TestRoot, TestSource};
    use crate::layout::{ILayoutManager, Layoutable, LayoutableImpl, LayoutableImplExt};
    use crate::reactive::Subscription;
    use crate::styling::{Selectors, Setter, Style};
    use crate::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    /// Hears `First`, and `Third` as long as it is asked for by `Node::hears_third`.
    #[repr(C)]
    pub struct Node {
        base: Layoutable,
        hears_third: Cell<bool>,
    }

    ferro_class!(Node: Layoutable);
    ferro_impl_classes!(Node: StyledElementImpl, VisualImpl);

    crate::ferro_overrides! { impl FerroObjectImpl for Node {
        inherited_reactions: InheritedReactions::to(|property| match property.name() {
            "First" => InheritedReaction::Always,
            "Third" => InheritedReaction::While(|object, _| {
                object.downcast_ref::<Node>().is_some_and(|node| node.hears_third.get())
            }),
            _ => InheritedReaction::Never,
        });

        fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
            Self::parent_on_property_changed(this, change);
            let name = change.property().name();
            if name == "First" || name == "Third" && this.hears_third.get() {
                tell(this, name, Some(change));
            }
        }
    } }

    #[crate::ferro_override]
    impl LayoutableImpl for Node {
        fn measure_override(this: &Self, available_size: Size) -> Size {
            tell(this, &format!("measure {}", available_size.width), None);
            let size = Self::parent_measure_override(this, available_size);
            Size::new(size.width + 1.0, size.height + 2.0)
        }

        fn arrange_override(this: &Self, final_size: Size) -> Size {
            tell(this, &format!("arrange {}", final_size.width), None);
            Self::parent_arrange_override(this, final_size)
        }
    }

    impl Node {
        ferro_property!(pub fn first_property() -> StyledProperty<f64> {
            FerroProperty::register_with::<Node, _>("First", StyledPropertyOptions::new(0.0).inherits(true))
        });
        ferro_property!(pub fn second_property() -> StyledProperty<f64> {
            FerroProperty::register_with::<Node, _>("Second", StyledPropertyOptions::new(0.0).inherits(true))
        });
        ferro_property!(pub fn third_property() -> StyledProperty<f64> {
            FerroProperty::register_with::<Node, _>("Third", StyledPropertyOptions::new(0.0).inherits(true))
        });

        fn new(hears_third: bool) -> Ref<Self> {
            instantiate(Self { base: Layoutable::construct(), hears_third: Cell::new(hears_third) })
        }
    }

    fn object<T: ObjectType + Upcast<FerroObject>>(element: &Ref<T>) -> &FerroObject {
        element.upcast_ref::<FerroObject>()
    }

    fn values() -> [&'static StyledProperty<f64>; 3] {
        [Node::first_property(), Node::second_property(), Node::third_property()]
    }

    crate::ferro_thread_local! {
        static HISTORY: RefCell<Option<Rc<History>>> = const { RefCell::new(None) };
        /// What was wrong in a history, whichever way it is run and whether or not it comes to its end.
        static WRONG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    /// An element says what it was told, and does something then, by chance.
    fn tell(element: &FerroObject, what: &str, change: Option<&FerroPropertyChangedEventArgs<'_>>) {
        let Some(history) = HISTORY.with(|history| history.borrow().clone()) else { return };
        let at = history.place_of(element);
        let change = change.map(|change| {
            let change = change.to_owned_args();
            format!(" {:?} -> {:?}, reads {:?}", change.old_value(), change.new_value(), values().map(|value| element.get_value(value)))
        });
        history.note(format!("{at}: {what}{}", change.unwrap_or_default()));
        history.look_at_scopes(&format!("{at} heard {what}"));
        history.act();
    }

    /// What a history does besides logical moves: a test of one part leaves out what the others are about.
    #[derive(Clone, Copy)]
    struct Kinds {
        layout: bool,
        /// The renderer is one of a program: it writes down what it hears.
        own_renderer: bool,
    }

    struct History {
        kinds: Kinds,
        /// Two roots, one more that is in the tree of another one, and the elements.
        all: Vec<Ref<Layoutable>>,
        sources: Vec<Rc<TestSource>>,
        chance: Cell<u64>,
        /// How much the handlers may do still.
        left: Cell<u32>,
        told: RefCell<Vec<Subscription>>,
        log: RefCell<Vec<String>>,
    }

    impl History {
        fn below(&self, count: usize) -> usize {
            let next = self.chance.get().wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
            self.chance.set(next);
            (next >> 40) as usize % count
        }

        fn note(&self, entry: String) {
            self.log.borrow_mut().push(entry);
        }

        fn place_of(&self, element: &FerroObject) -> usize {
            self.all.iter().position(|one| std::ptr::eq::<FerroObject>(object(one), element)).unwrap_or(99)
        }

        fn any(&self) -> &Ref<Layoutable> {
            &self.all[self.below(self.all.len())]
        }

        fn node(&self) -> &Ref<Layoutable> {
            &self.all[3 + self.below(self.all.len() - 3)]
        }

        /// Whether `other` is the element, or above it in one of the trees.
        fn is_above(&self, other: &Ref<Layoutable>, element: &FerroObject) -> bool {
            if self.place_of(element) == self.place_of(other) {
                return true;
            }
            let element = element.downcast_ref::<Visual>().expect("all are visuals");
            element.parent().is_some_and(|parent| self.is_above(other, &parent))
                || element.visual_parent().is_some_and(|parent| self.is_above(other, &parent))
                || element.inheritance_parent().is_some_and(|parent| self.is_above(other, &parent))
        }

        fn join(&self, element: &Ref<Layoutable>, parent: &Ref<Layoutable>) {
            if self.is_above(element, parent) {
                return;
            }
            let ways = self.below(8);
            if element.parent().is_none() && ways == 2 {
                // As what a template made: it is in no list of the parent.
                element.set_parent(parent.clone().upcast::<StyledElement>());
            } else if element.parent().is_none() && ways != 0 {
                parent.logical_children().add(element.clone().upcast());
            }
            if element.visual_parent().is_none() && ways != 1 && !self.is_above(element, parent) {
                parent.visual_children().add(element.clone().upcast());
            }
        }

        fn leave(&self, element: &Ref<Layoutable>) {
            let ways = self.below(8);
            let logical = || {
                if element.parent().is_some_and(|parent| !parent.logical_children().remove(&element.clone().upcast())) {
                    element.set_parent(None::<Ref<StyledElement>>);
                }
            };
            if ways < 5 {
                logical();
            }
            if ways > 0 {
                if let Some(parent) = element.visual_parent() {
                    parent.visual_children().remove(&element.clone().upcast());
                }
            }
            if ways >= 6 {
                logical();
            }
        }

        fn style(&self) -> Ref<Style> {
            let of = match self.below(3) {
                0 => Selectors::of_type::<Node>(),
                1 => Selectors::of_type::<Node>().class("a"),
                _ => Selectors::of_type::<Node>().class("a").descendant().of_type::<Node>(),
            };
            let value = self.below(50) as f64;
            let setter = match self.below(4) {
                0 => Setter::new(Node::first_property(), value),
                1 => Setter::new(Node::second_property(), value),
                2 => Setter::new(Layoutable::min_width_property(), value),
                _ => Setter::new(Visual::opacity_property(), value / 50.0),
            };
            Style::with_setters(of, [setter])
        }

        /// In a handler: does something, by chance.
        fn act(&self) {
            if self.left.get() > 0 && self.below(3) == 0 {
                self.left.set(self.left.get() - 1);
                self.change();
            }
        }

        fn change(&self) {
            match self.below(if self.kinds.layout { 25 } else { 22 }) {
                0..5 => {
                    let element = self.node();
                    self.note(format!("{} leaves", self.place_of(element)));
                    self.leave(element);
                }
                5..10 => {
                    let (element, parent) = (self.node(), self.any());
                    self.note(format!("{} joins {}", self.place_of(element), self.place_of(parent)));
                    self.join(element, parent);
                }
                // As what is in a control inherits from the presenter, and not from the control.
                10 | 11 => {
                    let (element, parent) = (&self.all[2 + self.below(self.all.len() - 2)], self.node());
                    let is_root = std::ptr::eq(element, &self.all[2]);
                    if (is_root || element.parent().is_some()) && !self.is_above(element, parent) {
                        self.note(format!("{} inherits from {}", self.place_of(element), self.place_of(parent)));
                        element.set_inheritance_parent(parent.clone().upcast::<FerroObject>());
                    }
                }
                12 | 13 => {
                    let element = self.any();
                    element.set_value(values()[self.below(3)], self.below(9) as f64);
                }
                14 => {
                    let element = self.any();
                    element.clear_value(values()[self.below(3)]);
                }
                15 => self.any().styles().add(self.style()),
                16 => {
                    let element = self.any();
                    if element.is_styles_initialized() && element.styles().count() > 0 {
                        element.styles().remove_at(self.below(element.styles().count()));
                    }
                }
                17 => {
                    let element = self.any();
                    if !element.classes().remove("a") {
                        element.classes().add("a");
                    }
                }
                18 if self.kinds.layout => self.any().invalidate_measure(),
                19 if self.kinds.layout => self.any().set_width([f64::NAN, 20.0, 40.0][self.below(3)]),
                20 if self.kinds.layout => self.any().set_is_visible(self.below(3) > 0),
                21 => self.lay_out(&self.sources[self.below(2)]),
                // One that is in no tree may be measured by its owner.
                22 => self.node().measure(Size::new(30.0, 30.0)),
                23 if self.kinds.layout => self.any().invalidate_arrange(),
                _ => self.ask(self.any()),
            }
        }

        /// What the elements keep of the styles above them is so at any time, and they would hear when it is not.
        fn look_at_scopes(&self, _after: &str) {
            #[cfg(not(feature = "language-binding"))]
            if let Some(at) = self.all.iter().position(|element| !element.keeps_no_wrong_scope()) {
                WRONG.with(|wrong| wrong.borrow_mut().push(format!("{at} keeps other styles than those above it, or does not hear of them, after {_after}")));
            }
        }

        /// Has a pass, and says what is to be drawn after it.
        fn lay_out(&self, source: &TestSource) {
            self.note(format!("a pass for {}", source.manager().to_measure_count()));
            source.manager().execute_layout_pass();
            let to_draw = source.renderer.to_draw.take();
            let mut to_draw: Vec<_> =
                (0..self.all.len()).filter(|at| to_draw.contains(&std::ptr::from_ref::<Visual>(self.all[*at].upcast_ref()).addr())).collect();
            to_draw.sort();
            self.note(format!("to draw: {to_draw:?}"));
            self.all.iter().for_each(|element| self.note(self.state(element)));
        }

        /// The styles above an element are asked for.
        fn ask(&self, element: &Ref<Layoutable>) {
            let at = self.place_of(element);
            #[cfg(not(feature = "language-binding"))]
            {
                let hosts = element.hosts_of_scope();
                if let Err(error) = &hosts {
                    WRONG.with(|wrong| wrong.borrow_mut().push(format!("{at} answers with {error}")));
                }
                self.note(format!("{at}: the styles of {hosts:?}"));
            }
            let is_applied = element.apply_styling();
            self.note(format!("{at}: applied {is_applied}, {}", self.state(element)));
        }

        fn state(&self, element: &Ref<Layoutable>) -> String {
            let mut state = format!("{:?} {} {}", values().map(|value| element.get_value(value)), element.min_width(), element.opacity());
            if self.kinds.layout {
                state += &format!(
                    " {} {} {:?} {:?}",
                    element.is_measure_valid(), element.is_arrange_valid(), element.desired_size(), element.bounds()
                );
            }
            state
        }

        fn new(seed: u64, kinds: Kinds) -> Rc<Self> {
            let roots = [TestRoot::new(), TestRoot::new(), TestRoot::new()];
            let sources = roots[..2].iter().map(|root| TestSource::new(root.clone(), 1.0)).collect();
            let mut all: Vec<Ref<Layoutable>> = roots.iter().map(|root| root.clone().upcast()).collect();
            all.extend((0..12).map(|at| if at % 4 == 3 { Layoutable::new() } else { Node::new(at % 3 == 0).upcast() }));
            let this = Rc::new(Self {
                kinds,
                all,
                sources,
                chance: Cell::new(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
                left: Cell::new(0),
                told: RefCell::default(),
                log: RefCell::default(),
            });
            for (root, source) in roots.iter().zip(&this.sources) {
                root.set_presentation_source_for_root_visual(Some(source.clone()));
                source.renderer.waits.set(!kinds.own_renderer);
            }
            HISTORY.with(|history| *history.borrow_mut() = Some(this.clone()));
            for source in this.sources.iter().filter(|_| kinds.own_renderer) {
                *source.renderer.hears.borrow_mut() = Some(Rc::new(|visual: &Visual, is_for_layout| {
                    let Some(history) = HISTORY.with(|history| history.borrow().clone()) else { return };
                    history.note(format!("the renderer hears of {} {is_for_layout}", history.place_of(visual)));
                }));
            }
            for element in &this.all {
                let mut told = this.told.borrow_mut();
                if this.below(3) == 0 {
                    let id = values()[this.below(3)].as_property().id();
                    told.push(element.property_changed_for(id, |change| tell(change.sender(), "hears", Some(change))));
                }
                if this.below(3) == 0 {
                    let one = element.downgrade();
                    let one = move || one.upgrade().expect("held by the history");
                    let (other, third, last) = (one.clone(), one.clone(), one.clone());
                    told.push(element.attached_to_logical_tree(move |_| tell(&one(), "attached", None)));
                    told.push(element.detached_from_logical_tree(move |_| tell(&other(), "detached", None)));
                    told.push(element.attached_to_visual_tree(move |_| tell(&third(), "attached to the visual tree", None)));
                    told.push(element.detached_from_visual_tree(move |_| tell(&last(), "detached from the visual tree", None)));
                }
                if this.below(4) == 0 {
                    let one = element.downgrade();
                    told.push(element.data_context_changed(move || {
                        tell(&one.upgrade().expect("held by the history"), "another data context", None)
                    }));
                }
            }
            this
        }

        fn run(seed: u64, kinds: Kinds) -> Vec<String> {
            let this = Self::new(seed, kinds);
            for at in [0, 1] {
                this.all[at].set_data_context(Some(Rc::new(at as i32)));
                values().iter().for_each(|value| this.all[at].set_value(*value, 10.0 + this.below(3) as f64));
            }
            for element in &this.all[3..] {
                this.join(element, this.any());
            }
            for step in 0..40 {
                this.note(format!("step {step}"));
                this.left.set(6);
                this.change();
                this.look_at_scopes(&format!("step {step}"));
                if kinds.layout && this.below(4) == 0 {
                    this.sources.iter().for_each(|source| this.lay_out(source));
                }
                if step % 8 == 7 {
                    this.left.set(0);
                    this.all.iter().for_each(|element| this.ask(element));
                }
            }
            HISTORY.with(|history| history.borrow_mut().take());
            this.told.take();
            this.log.take()
        }
    }

    /// Runs a history on a thread of its own, where nothing of another one is known. `None` where it fails, as one does that a handler has move an
    /// element which is just being moved; an error where the elements keep styles that are not those above them.
    fn run(seed: u64, kinds: Kinds, begin: fn()) -> Result<Option<Vec<String>>, String> {
        let run = move || {
            let _dispatcher = crate::threading::Dispatcher::unit_test_scope();
            begin();
            let log = std::panic::catch_unwind(|| History::run(seed, kinds)).ok();
            if log.is_none() {
                // Its elements may be in the middle of anything: they are not dropped.
                HISTORY.with(|history| std::mem::forget(history.take()));
            }
            (log, WRONG.take())
        };
        // Handlers in handlers in a deep tree need more than a thread has where nothing is optimized.
        let thread = std::thread::Builder::new().name(format!("history {seed}")).stack_size(64 << 20);
        let Ok((log, wrong)) = thread.spawn(run).expect("a thread").join() else { return Ok(None) };
        wrong.first().map_or(Ok(log), |wrong| Err(format!("seed {seed}: {wrong}")))
    }

    /// Whether the history could be compared, and tells the same both ways.
    fn compare(seed: u64, kinds: Kinds, each_for_itself: fn()) -> Result<bool, String> {
        let Some(judge) = run(seed, kinds, each_for_itself)? else { return Ok(false) };
        let ours = run(seed, kinds, || {})?.ok_or_else(|| format!("seed {seed} fails"))?;
        let Some(at) = (0..judge.len().max(ours.len())).find(|at| ours.get(*at) != judge.get(*at)) else { return Ok(true) };
        let before = judge[..judge.len().min(at)].iter().rev().take(12).rev().map(String::as_str).collect::<Vec<_>>().join("\n");
        Err(format!("seed {seed} differs after\n{before}\neach for itself {:?}\ntogether        {:?}", judge.get(at), ours.get(at)))
    }

    #[track_caller]
    fn tells_the_same(kinds: Kinds, each_for_itself: fn()) {
        let (mut compared, mut wrong) = (0, Vec::new());
        for seed in seeds(300) {
            match compare(seed, kinds, each_for_itself) {
                Ok(is_compared) => compared += u32::from(is_compared),
                Err(difference) => wrong.push(difference),
            }
        }
        println!("{compared} of the histories {:?} could be compared", seeds(300));
        assert!(wrong.is_empty(), "{} are wrong, the first of them:\n{}", wrong.len(), wrong[..wrong.len().min(12)].join("\n"));
        assert!(compared > 200, "only {compared} histories could be compared");
    }

    #[cfg(not(feature = "language-binding"))]
    fn forget_scopes_at_once() {
        crate::styled_element::FORGETS_AT_ONCE.set(true);
    }

    #[cfg(not(feature = "language-binding"))]
    #[test]
    fn who_asks_for_the_styles_above_while_a_subtree_leaves_is_told_the_same() {
        tells_the_same(Kinds { layout: false, own_renderer: false }, forget_scopes_at_once);
    }

    /// The number of hosts of styles at an element, where its scope answers for them.
    #[cfg(not(feature = "language-binding"))]
    fn hosts(element: &StyledElement) -> Option<usize> {
        element.hosts_of_scope().expect("those there are")
    }

    fn ask_apart() {
        crate::styled_element::QUEUED_APART.set(true);
    }

    /// The calls of Measure and Arrange in their order, what the elements say of it between two passes, and what is drawn.
    #[test]
    fn what_leaves_is_measured_and_arranged_as_if_each_had_asked_for_itself() {
        tells_the_same(Kinds { layout: true, own_renderer: false }, ask_apart);
    }

    /// A renderer of a program hears of the same elements in the same order, each at once.
    #[test]
    fn a_renderer_of_a_program_hears_of_each_that_leaves_at_once() {
        tells_the_same(Kinds { layout: true, own_renderer: true }, ask_apart);
    }

    /// The first element of a subtree goes to the layout manager and the renderer. The renderer hears of the others when the next pass begins, of those that
    /// are in the tree still, and an element that left is held by the queue until then, by nothing else. A renderer that does not wait hears of each.
    #[test]
    fn a_subtree_that_leaves_asks_for_the_layout_manager_once() {
        let _dispatcher = crate::threading::Dispatcher::unit_test_scope();
        let root = TestRoot::new();
        let source = TestSource::new(root.clone(), 1.0);
        root.set_presentation_source_for_root_visual(Some(source.clone()));
        let (manager, renderer) = (source.manager(), source.renderer.clone());
        renderer.waits.set(true);
        manager.execute_initial_layout_pass();
        let add = |parent: &Layoutable| {
            let child = Layoutable::new();
            parent.logical_children().add(child.clone().upcast());
            parent.visual_children().add(child.clone().upcast());
            child
        };
        let top = add(&root);
        for _ in 0..4 {
            let branch = add(&top);
            (0..4).for_each(|_| drop(add(&branch)));
        }
        root.invalidate_measure();
        // The renderer waits, and each asks for itself all the same.
        for (stays, waits, apart) in [(true, false, false), (true, true, true), (true, true, false), (false, true, false)] {
            manager.execute_layout_pass();
            assert!(top.is_measure_valid() && manager.to_measure_count() == 0);
            renderer.waits.set(waits);
            crate::styled_element::QUEUED_APART.set(apart);
            renderer.to_draw.take();
            crate::layout::WENT_ALONE.set(0);
            root.logical_children().remove(&top.clone().upcast());
            let alone = if waits && !apart { 1 } else { 21 };
            assert_eq!((crate::layout::WENT_ALONE.get(), manager.to_measure_count()), (alone, 21));
            assert_eq!(renderer.to_draw.borrow().len(), alone as usize);
            assert!(!top.is_measure_valid() && !top.is_arrange_valid());
            if stays {
                manager.execute_layout_pass();
                assert_eq!(renderer.to_draw.take().len(), 21);
                assert!(top.is_measure_valid() && top.is_arrange_valid());
                root.logical_children().add(top.clone().upcast());
            }
        }
        root.visual_children().remove(&top.clone().upcast());
        assert_eq!(renderer.to_draw.borrow().iter().filter(|one| **one != std::ptr::from_ref::<Visual>(root.upcast_ref()).addr()).count(), 0);
        let left = top.downgrade();
        drop(top);
        assert!(left.upgrade().is_some());
        manager.execute_layout_pass();
        assert!(left.upgrade().is_none());
        root.set_presentation_source_for_root_visual(None);
    }

    /// A tree of 21 elements below `panel`, all of which have asked for the styles above them.
    #[cfg(not(feature = "language-binding"))]
    fn tree_below(panel: &Ref<Node>) {
        for _ in 0..4 {
            let branch = Node::new(false);
            (0..4).for_each(|_| branch.logical_children().add(Node::new(false).upcast()));
            panel.logical_children().add(branch.upcast());
        }
    }

    /// The elements were walked over once for that alone, before each was detached and forgot it as well.
    #[cfg(not(feature = "language-binding"))]
    #[test]
    fn nobody_walks_over_a_subtree_that_leaves_to_have_its_scopes_forgotten() {
        let _dispatcher = crate::threading::Dispatcher::unit_test_scope();
        let (root, panel) = (TestRoot::new(), Node::new(false));
        root.styles().add(Style::with_setters(Selectors::of_type::<Node>(), [Setter::new(Layoutable::min_width_property(), 5.0)]));
        tree_below(&panel);
        for asks in [false, true] {
            root.logical_children().add(panel.clone().upcast());
            assert_eq!(hosts(&panel), Some(1));
            let last = panel.logical_children().snapshot()[3].clone();
            let answers = Rc::new(RefCell::new(Vec::new()));
            let _told = asks.then(|| {
                let answers = answers.clone();
                panel.detached_from_logical_tree(move |_| answers.borrow_mut().push(hosts(&last)))
            });
            crate::styled_element::SCOPE_WALKS.set(0);
            root.logical_children().remove(&panel.clone().upcast());
            // Who asks meanwhile hears what is so then: the element is in a tree still, below one that is not.
            assert_eq!((crate::styled_element::SCOPE_WALKS.get(), answers.take()), (0, if asks { vec![None] } else { vec![] }));
        }
        // The walk of before is counted where it is made.
        root.logical_children().add(panel.clone().upcast());
        assert!(hosts(&panel).is_some());
        crate::styled_element::SCOPE_WALKS.set(0);
        crate::styled_element::FORGETS_AT_ONCE.set(true);
        root.logical_children().remove(&panel.upcast());
        crate::styled_element::FORGETS_AT_ONCE.set(false);
        assert!(crate::styled_element::SCOPE_WALKS.get() > 0);
    }

    /// A handler takes an element, which is detached already, out of the subtree that leaves, or has the root of another tree inherit from elsewhere: those
    /// below it answer with what is above them then.
    #[cfg(not(feature = "language-binding"))]
    #[test]
    fn what_is_taken_out_of_a_subtree_while_it_leaves_does_not_keep_its_styles() {
        let _dispatcher = crate::threading::Dispatcher::unit_test_scope();
        for moves_root in [false, true] {
            let [top, middle, last, below, deep] = std::array::from_fn(|_| Node::new(false));
            let [root, other, inner] = std::array::from_fn(|_| TestRoot::new());
            root.styles().add(Style::with_setters(Selectors::of_type::<Node>(), [Setter::new(Layoutable::min_width_property(), 5.0)]));
            for (parent, child) in [(&top, &middle), (&middle, &last), (&below, &deep)] {
                parent.logical_children().add(child.clone().upcast());
            }
            root.logical_children().add(top.clone().upcast());
            inner.set_inheritance_parent(last.clone().upcast::<FerroObject>());
            inner.logical_children().add(below.clone().upcast());
            assert_eq!([&last, &below].map(|element| hosts(element)), [Some(1); 2]);
            let answers = Rc::new(RefCell::new(Vec::new()));
            let told = answers.clone();
            let (one, last_one, below_one, top_one) = (middle.clone(), last.clone(), below.clone(), top.clone());
            let _told = middle.detached_from_logical_tree(move |_| {
                if moves_root {
                    inner.set_inheritance_parent(other.clone().upcast::<FerroObject>());
                } else {
                    top_one.logical_children().remove(&one.clone().upcast());
                }
                told.borrow_mut().extend([hosts(&last_one), hosts(&below_one)]);
            });
            root.logical_children().remove(&top.clone().upcast());
            // The last is in a tree still when it is asked, below one that is not.
            let expected = if moves_root { [None, Some(0)] } else { [None; 2] };
            assert_eq!(answers.take(), expected);
            assert_eq!([&last, &below].map(|element| hosts(element)), expected);
        }
    }

    /// What is in a control stays in the tree when the presenter leaves alone, and does not keep the styles that were above the presenter.
    #[cfg(not(feature = "language-binding"))]
    #[test]
    fn what_inherits_from_a_subtree_that_left_does_not_keep_its_styles() {
        let _dispatcher = crate::threading::Dispatcher::unit_test_scope();
        let [control, outer, presenter, content, below] = std::array::from_fn(|_| Node::new(false));
        let root = TestRoot::new();
        outer.styles().add(Style::with_setters(Selectors::of_type::<Node>(), [Setter::new(Layoutable::min_width_property(), 5.0)]));
        outer.logical_children().add(presenter.clone().upcast());
        control.logical_children().add(outer.clone().upcast());
        root.logical_children().add(control.clone().upcast());
        control.logical_children().add(content.clone().upcast());
        content.logical_children().add(below.clone().upcast());
        content.set_inheritance_parent(presenter.clone().upcast::<FerroObject>());
        let hosts = || [&content, &below].map(|element| hosts(element));
        assert_eq!(hosts(), [Some(1); 2]);
        control.logical_children().remove(&outer.clone().upcast());
        assert_eq!(hosts(), [None; 2], "the presenter is in no tree");
        // It goes to another place before anybody asks.
        content.set_inheritance_parent(control.clone().upcast::<FerroObject>());
        control.logical_children().add(outer.clone().upcast());
        content.set_inheritance_parent(presenter.clone().upcast::<FerroObject>());
        assert_eq!(hosts(), [Some(1); 2]);
        control.logical_children().remove(&outer.upcast());
        content.set_inheritance_parent(control.upcast::<FerroObject>());
        assert_eq!(hosts(), [Some(0); 2]);
    }

    /// What is in a control inherits from its presenter, which is detached first: until the control has it detached as well nobody knows that it leaves too.
    /// It is kept for that long, not until all of the page has left.
    #[cfg(not(feature = "language-binding"))]
    #[test]
    fn a_page_that_leaves_keeps_what_is_in_one_control_at_a_time() {
        let _dispatcher = crate::threading::Dispatcher::unit_test_scope();
        let (root, page) = (TestRoot::new(), Node::new(false));
        root.styles().add(Style::with_setters(Selectors::of_type::<Node>(), [Setter::new(Layoutable::min_width_property(), 5.0)]));
        root.logical_children().add(page.clone().upcast());
        let contents: Vec<_> = (0..20)
            .map(|_| {
                let [control, presenter, content, below] = std::array::from_fn(|_| Node::new(false));
                page.logical_children().add(control.clone().upcast());
                [&presenter, &content].into_iter().for_each(|child| control.logical_children().add(child.clone().upcast()));
                content.logical_children().add(below.upcast());
                content.set_inheritance_parent(presenter.upcast::<FerroObject>());
                content
            })
            .collect();
        assert!(contents.iter().all(|content| hosts(content) == Some(1)));
        crate::styled_element::MOST_STAYING.set(0);
        root.logical_children().remove(&page.clone().upcast());
        assert_eq!(crate::styled_element::MOST_STAYING.get(), 1);
        assert!(contents.iter().all(|content| hosts(content).is_none() && content.keeps_no_wrong_scope()));
    }

    /// A handler takes an element that is just leaving away once more, before it is detached, and may change what styles the elements have. What stays and
    /// inherits from it does not keep the styles that were above it.
    #[cfg(not(feature = "language-binding"))]
    #[test]
    fn what_inherits_from_an_element_that_leaves_twice_at_once_does_not_keep_its_styles() {
        use crate::styling::ControlTheme;
        let _dispatcher = crate::threading::Dispatcher::unit_test_scope();
        let min_width = |value: f64| [Setter::new(Layoutable::min_width_property(), value)];
        let changes: [fn(&Node); 3] = [|_| {}, |node| { node.classes().add("a"); }, |node| node.set_theme(Some(ControlTheme::for_type::<Node>()))];
        for change in changes {
            let root = TestRoot::new();
            root.styles().add(Style::with_setters(Selectors::of_type::<Node>(), min_width(5.0)));
            root.styles().add(Style::with_setters(Selectors::of_type::<Node>().class("a"), min_width(7.0)));
            root.set_value(Node::first_property(), 1.0);
            let [leaves, stays, below] = std::array::from_fn(|_| Node::new(false));
            [&leaves, &stays].into_iter().for_each(|node| root.logical_children().add(node.clone().upcast()));
            stays.set_inheritance_parent(leaves.clone().upcast::<FerroObject>());
            stays.logical_children().add(below.clone().upcast());
            assert_eq!([&stays, &below].map(|element| hosts(element)), [Some(1); 2]);
            let (again, others) = (leaves.downgrade(), [stays.clone(), below.clone()]);
            let _told = leaves.property_changed_for(Node::first_property().as_property().id(), move |_| {
                let again = again.upgrade().expect("held by the test");
                [&again, &others[0], &others[1]].into_iter().for_each(|node| change(node));
                again.set_parent(None::<Ref<StyledElement>>);
            });
            root.logical_children().remove(&leaves.clone().upcast());
            assert_eq!([&stays, &below].map(|element| hosts(element)), [None; 2], "it is in no tree");
            assert!([&stays, &below].iter().all(|element| element.keeps_no_wrong_scope()));
        }
    }
}

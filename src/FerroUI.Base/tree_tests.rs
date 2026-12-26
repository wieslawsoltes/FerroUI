//! Integration tests for the logical tree, the visual tree and layout.

use crate::layout::{
    HorizontalAlignment, ILayoutManager, ILayoutRoot, LayoutManager, Layoutable, LayoutableImpl, VerticalAlignment,
};
use crate::media::MediaContext;
use crate::input::{FocusManager, IInputRoot, InputElement, InputElementImpl};
use crate::interactivity::InteractiveImpl;
use crate::rendering::{IHitTester, IPresentationSource, IRenderer, ManagedHitTester};
use crate::*;
use std::cell::{Cell, OnceCell};
use std::rc::{Rc, Weak};

/// An input element that is a logical root and reports a fixed content size.
#[repr(C)]
pub struct TestRoot {
    base: InputElement,
}

ferro_class!(TestRoot: InputElement);
ferro_impl_classes!(TestRoot: FerroObjectImpl, VisualImpl, LayoutableImpl, InteractiveImpl, InputElementImpl);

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
    fn add_dirty(&self, _visual: &Visual) {
        self.dirty.set(self.dirty.get() + 1);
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

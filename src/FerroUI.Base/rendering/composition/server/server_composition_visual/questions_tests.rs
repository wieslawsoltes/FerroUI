//! Tests of the questions about a visual that clone nothing, and of what the walk of the tree holds of the visuals it comes to
//! (desktop-performance.md, 9.r8-frame-14).

use super::walker::{walk, IServerTreeVisitor};
use super::ServerCompositionVisual;
use crate::media::immutable::ImmutableSolidColorBrush;
use crate::media::{Colors, ImmutableBlurEffect};
use crate::rendering::composition::server::painting_visual;
use crate::rendering::composition::server::render_scope::with_painting_visual;
use crate::rendering::composition::test_compositor::TestCompositor;
use crate::rendering::composition::CompositionBitmapCache;
use crate::rendering::testing::MockGeometryImpl;
use crate::rendering::ThreadProxyRenderTimer;
use crate::{Rect, Thickness, Vector};
use std::rc::Rc;
use std::sync::Arc;

/// Each optional property of `visual`: what the question says of it, and whether its read finds a value.
fn answers(visual: &ServerCompositionVisual) -> [(&'static str, bool, bool); 10] {
    [
        ("root", visual.has_root(), visual.root().is_some()),
        ("parent", visual.has_parent(), visual.parent().is_some()),
        ("adorned visual", visual.has_adorned_visual(), visual.adorned_visual().is_some()),
        ("parent for transform", visual.has_parent_for_transform(), visual.parent_for_transform().is_some()),
        ("clip", visual.has_clip(), visual.clip().is_some()),
        ("composition clip", visual.has_composition_clip(), visual.composition_clip().is_some()),
        ("opacity mask", visual.has_opacity_mask(), visual.opacity_mask_brush().is_some()),
        ("effect", visual.has_effect(), visual.effect().is_some()),
        ("backdrop effect", visual.has_backdrop_effect(), visual.backdrop_effect().is_some()),
        ("cache", visual.has_cache(), visual.cache().is_some()),
    ]
}

#[test]
fn a_question_says_what_the_read_of_the_property_finds() {
    let tc = TestCompositor::new();
    let root = tc.compositor.create_container_visual();
    let other = tc.compositor.create_container_visual();
    let visual = tc.compositor.create_container_visual();
    root.children().add(other.clone());
    root.children().add(visual.clone());
    tc.run_jobs();

    let server_root = tc.server::<ServerCompositionVisual>(root.server());
    let server = tc.server::<ServerCompositionVisual>(visual.server());
    for (name, asked, read) in answers(&server) {
        assert_eq!((asked, read), (name == "parent", name == "parent"), "{name}");
    }
    assert_eq!(server.effect_padding(), None);
    assert!(!server.visual_props().has_rare_properties(), "a question makes no room for what is not set");
    assert!(!visual.visual_props().has_effect() && !visual.visual_props().has_root());

    // The parent is read where it is, and is there afterwards.
    assert_eq!(server.with_parent(|parent| std::ptr::eq(parent, &*server_root)), Some(true));
    assert!(server.parent().is_some_and(|parent| Rc::ptr_eq(&parent, &server_root)));
    assert_eq!(server.with_root(|root| root.id()), None);

    visual.set_adorned_visual(Some(other.clone()));
    visual.set_parent_for_transform(Some(other.clone()));
    visual.set_clip(Some(MockGeometryImpl::new(Rect::new(0.0, 0.0, 20.0, 10.0))));
    let clip = tc.compositor.create_inset_clip_with_insets(1.0, 1.0, 1.0, 1.0);
    visual.set_composition_clip(Some((*clip).clone()));
    visual.set_opacity_mask(Some(Rc::new(ImmutableSolidColorBrush::new(Colors::WHITE))));
    visual.set_effect(Some(Arc::new(ImmutableBlurEffect::new(4.0))));
    visual.set_backdrop_effect(Some(Arc::new(ImmutableBlurEffect::new(4.0))));
    visual.set_cache_mode(Some(CompositionBitmapCache::new(&tc.compositor)));
    tc.run_jobs();
    for (name, asked, read) in answers(&server) {
        assert_eq!((asked, read), (name != "root", name != "root"), "{name}");
    }
    assert!(server.effect_padding().is_some_and(|padding| padding != Thickness::default()));
    assert!(visual.visual_props().has_effect() && !visual.visual_props().has_root());

    visual.set_adorned_visual(None);
    visual.set_parent_for_transform(None);
    visual.set_clip(None);
    visual.set_composition_clip(None);
    visual.set_opacity_mask(None);
    visual.set_effect(None);
    visual.set_backdrop_effect(None);
    visual.set_cache_mode(None);
    tc.run_jobs();
    for (name, asked, read) in answers(&server) {
        assert_eq!((asked, read), (name == "parent", name == "parent"), "{name}");
    }
}

/// Notes how many handles of each visual there are while the walk is at it.
#[derive(Default)]
struct Handles(Vec<(*const ServerCompositionVisual, usize)>);

impl IServerTreeVisitor for Handles {
    fn pre_subgraph(&mut self, visual: &Rc<ServerCompositionVisual>) -> bool {
        self.0.push((Rc::as_ptr(visual), Rc::strong_count(visual)));
        true
    }

    fn post_subgraph(&mut self, visual: &Rc<ServerCompositionVisual>, container: Option<&Rc<ServerCompositionVisual>>) {
        assert_eq!(container.map(Rc::as_ptr), visual.parent().as_ref().map(Rc::as_ptr), "the container is the parent");
    }
}

#[test]
fn the_walk_of_the_tree_clones_no_handle_of_a_visual_to_look_at_it() {
    let tc = TestCompositor::new();
    let visuals: Vec<_> = (0..6).map(|_| tc.compositor.create_container_visual()).collect();
    // 0 holds 1, 2 and 5, and 2 holds 3 and 4.
    for (parent, child) in [(0, 1), (0, 2), (2, 3), (2, 4), (0, 5)] {
        visuals[parent].set_size(Vector::new(50.0, 50.0));
        visuals[parent].children().add(visuals[child].clone());
    }
    tc.run_jobs();

    let servers: Vec<_> = visuals.iter().map(|visual| tc.server::<ServerCompositionVisual>(visual.server())).collect();
    let before: Vec<_> = servers.iter().map(|visual| (Rc::as_ptr(visual), Rc::strong_count(visual))).collect();
    let compositor = servers[0].compositor().expect("the compositor is alive");
    let mut handles = Handles::default();
    walk(&mut handles, &servers[0], compositor.pools());
    assert_eq!(handles.0, before);
}

/// On the stack the render thread has: the visuals above are told one after another, not one inside the other.
#[test]
fn a_change_is_told_to_each_of_ten_thousand_visuals_above_it() {
    let told = || {
        let tc = TestCompositor::new();
        let visuals: Vec<_> = (0..10_000).map(|_| tc.compositor.create_container_visual()).collect();
        for pair in visuals.windows(2) {
            pair[0].children().add(pair[1].clone());
        }
        tc.run_jobs();

        let servers: Vec<_> =
            visuals.iter().map(|visual| tc.server::<ServerCompositionVisual>(visual.server())).collect();
        let forget = |visuals: &[Rc<ServerCompositionVisual>]| {
            for visual in visuals {
                visual.needs_bounding_box_update.set(false);
                visual.is_dirty_for_render_in_subgraph.set(false);
            }
        };
        let knows = |visual: &Rc<ServerCompositionVisual>| {
            visual.needs_bounding_box_update.get() && visual.is_dirty_for_render_in_subgraph.get()
        };
        let (deepest, above) = servers.split_last().expect("there are visuals");
        let handles: Vec<_> = servers.iter().map(Rc::strong_count).collect();
        forget(above);
        deepest.propagate_flags(true, true, false);
        assert!(above.iter().all(knows));
        assert!(servers.iter().map(Rc::strong_count).eq(handles), "no handle stays");

        // It ends at the first one that knows.
        let (top, rest) = above.split_at(5_000);
        forget(top);
        deepest.propagate_flags(true, true, false);
        assert!(!top.iter().any(knows) && rest.iter().all(knows));

        // Taken apart from below: a chain that goes at once is dropped one visual inside the other.
        drop(servers);
        for visual in visuals.iter().rev() {
            visual.children().clear();
        }
        tc.run_jobs();
    };
    let thread = std::thread::Builder::new().stack_size(ThreadProxyRenderTimer::DEFAULT_MAX_STACK_SIZE);
    thread.spawn(told).expect("a thread").join().expect("each visual above is told");
}

#[test]
fn the_visual_that_is_drawn_is_known_without_a_handle_of_it() {
    let tc = TestCompositor::new();
    let visuals = [tc.compositor.create_container_visual(), tc.compositor.create_container_visual()];
    tc.run_jobs();
    let [outer, inner] = visuals.each_ref().map(|visual| tc.server::<ServerCompositionVisual>(visual.server()));
    let painting = || painting_visual().map(|visual| Rc::as_ptr(&visual));

    let handles = Rc::strong_count(&outer);
    assert_eq!(painting(), None);
    with_painting_visual(&outer, || {
        assert_eq!(Rc::strong_count(&outer), handles);
        assert_eq!(painting(), Some(Rc::as_ptr(&outer)));
        with_painting_visual(&inner, || assert_eq!(painting(), Some(Rc::as_ptr(&inner))));
        assert_eq!(painting(), Some(Rc::as_ptr(&outer)));
        // One that ends with a panic is over, too.
        let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| with_painting_visual(&inner, || panic!("in the drawing"))));
        assert!(ended.is_err());
        assert_eq!(painting(), Some(Rc::as_ptr(&outer)));
    });
    assert_eq!(painting(), None);
}

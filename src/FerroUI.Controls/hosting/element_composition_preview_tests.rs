//! Tests of this port for `ElementCompositionPreview`, in a window rendered by the test
//! compositor.

use super::ElementCompositionPreview;
use crate::compositor_hit_testing_tests::CompositorTestServices;
use crate::{Border, Canvas, Control, ScrollViewer};
use ferroui_base::input::InputElement;
use ferroui_base::media::Brushes;
use ferroui_base::numerics::Vector3;
use ferroui_base::rendering::composition::animations::ICompositionAnimationBase;
use ferroui_base::rendering::composition::server::ServerCompositionVisual;
use ferroui_base::rendering::composition::{
    CompositionGetValueStatus, CompositionVisual, Compositor, ICompositionObjectAnimations,
};
use ferroui_base::{Ref, Size, Vector, Visual};
use std::rc::Rc;
use std::time::{Duration, Instant};

fn scene() -> (CompositorTestServices, Ref<Canvas>) {
    let services = CompositorTestServices::new(Size::new(400.0, 300.0));
    let canvas = Canvas::new();
    services.set_content(&canvas.clone().upcast::<Control>());
    services.run_jobs();
    (services, canvas)
}

fn border() -> Ref<Border> {
    let border = Border::new();
    border.set_width(50.0);
    border.set_height(40.0);
    border.set_background(Some(Brushes::blue()));
    Canvas::set_left(&border, 10.0);
    Canvas::set_top(&border, 20.0);
    border
}

fn element_visual(visual: &Visual) -> Rc<CompositionVisual> {
    ElementCompositionPreview::get_element_visual(visual).expect("the element has a composition visual")
}

fn compositor_of(visual: &Visual) -> Rc<Compositor> {
    element_visual(visual).compositor().clone()
}

fn server(visual: &Rc<CompositionVisual>) -> Rc<ServerCompositionVisual> {
    visual.compositor().server().get::<ServerCompositionVisual>(visual.server()).expect("the server visual exists")
}

/// An animation of `Opacity` from 0 to 1 over `duration`.
fn fade(compositor: &Rc<Compositor>, from: f32, to: f32, duration: Duration) -> Rc<dyn ICompositionAnimationBase> {
    let animation = compositor.create_scalar_key_frame_animation();
    animation.insert_key_frame(0.0, from);
    animation.insert_key_frame(1.0, to);
    animation.set_duration(duration);
    animation.set_target(Some("Opacity".to_owned()));
    animation
}

fn run_until(services: &CompositorTestServices, done: impl Fn() -> bool) {
    let started = Instant::now();
    while !done() && started.elapsed() < Duration::from_secs(2) {
        services.run_jobs();
    }
}

#[test]
fn the_show_animation_runs_when_the_element_is_added() {
    let (services, canvas) = scene();
    let probe = border();
    canvas.children().add(probe.clone());
    services.run_jobs();
    let compositor = compositor_of(&probe);
    canvas.children().remove(&probe);
    services.run_jobs();

    let element = border();
    // An animation that holds the opacity at a quarter shows that it started.
    let hold = compositor.create_expression_animation_with("0.25");
    hold.set_target(Some("Opacity".to_owned()));
    ElementCompositionPreview::set_implicit_show_animation(&element, Some(hold));
    canvas.children().add(element.clone());
    services.run_jobs();
    services.run_jobs();
    let visual = element_visual(&element);
    assert_eq!(server(&visual).opacity(), 0.25);
}

#[test]
fn the_hide_animation_keeps_the_element_visible_until_it_completes() {
    let (services, canvas) = scene();
    let element = border();
    canvas.children().add(element.clone());
    services.run_jobs();
    let compositor = compositor_of(&element);
    ElementCompositionPreview::set_implicit_hide_animation(
        &element,
        Some(fade(&compositor, 1.0, 0.0, Duration::from_millis(100))),
    );

    element.set_is_visible(false);
    services.run_jobs();
    let visual = element_visual(&element);
    assert!(visual.visible(), "the element is shown while it hides");
    assert!(element.is_shown_by_composition());

    run_until(&services, || !element.is_shown_by_composition());
    services.run_jobs();
    assert!(!element.is_shown_by_composition());
    assert!(!visual.visible());
}

/// What is in an element leaves with it: it is drawn until the animation completes, takes no
/// input meanwhile, and is there again when the element is shown.
#[test]
fn the_hide_animation_keeps_what_is_in_the_element() {
    let (services, canvas) = scene();
    let element = border();
    let (shown, hidden) = (border(), border());
    let inside = Canvas::new();
    inside.children().add(shown.clone());
    inside.children().add(hidden.clone());
    hidden.set_is_visible(false);
    element.set_child(Some(inside.clone().upcast::<Control>()));
    canvas.children().add(element.clone());
    services.run_jobs();
    let compositor = compositor_of(&element);
    let (shown_visual, hidden_visual) = (element_visual(&shown), element_visual(&hidden));
    services.run_jobs();
    assert!(shown_visual.visible() && !hidden_visual.visible());
    let at = ferroui_base::Point::new(25.0, 45.0);
    assert!(services.top_level().input_hit_test(at).is_some_and(|hit| hit == shown.clone().upcast::<InputElement>()));
    let fade = fade(&compositor, 1.0, 0.0, Duration::from_millis(100));
    ElementCompositionPreview::set_implicit_hide_animation(&element, Some(fade));

    element.set_is_visible(false);
    services.run_jobs();
    assert!(!shown.is_effectively_visible());
    assert!(element_visual(&element).visible() && shown_visual.visible(), "the content is shown while it hides");
    assert!(shown_visual.draw_list_owner().is_some(), "the content keeps what it drew");
    assert!(!hidden_visual.visible(), "what was hidden in it stays hidden");
    assert!(services.top_level().input_hit_test(at).is_none_or(|hit| hit != shown.clone().upcast::<InputElement>()), "what leaves takes no input");

    // What changes meanwhile is drawn.
    shown.set_background(Some(Brushes::red()));
    services.run_jobs();
    assert!(shown_visual.visible() && shown_visual.draw_list_owner().is_some());

    run_until(&services, || !element.is_shown_by_composition());
    services.run_jobs();
    assert!(!element_visual(&element).visible() && !shown_visual.visible());

    element.set_is_visible(true);
    services.run_jobs();
    assert!(shown_visual.visible() && shown_visual.draw_list_owner().is_some() && !hidden_visual.visible());
}

#[test]
fn the_hide_animation_of_a_removed_element_plays_on_its_image() {
    let (services, canvas) = scene();
    let element = border();
    canvas.children().add(element.clone());
    services.run_jobs();
    let compositor = compositor_of(&element);
    let canvas_visual = element_visual(&canvas);
    ElementCompositionPreview::set_implicit_hide_animation(
        &element,
        Some(fade(&compositor, 1.0, 0.0, Duration::from_millis(100))),
    );

    canvas.children().remove(&element);
    services.run_jobs();
    // The image of the element stays in the canvas while the animation runs.
    assert_eq!(canvas_visual.children().count(), 1);
    let image = canvas_visual.children().get(0);
    assert_eq!(image.size(), Vector::new(50.0, 40.0));

    run_until(&services, || canvas_visual.children().count() == 0);
    assert_eq!(canvas_visual.children().count(), 0);
}

#[test]
fn the_manipulation_property_set_follows_the_offset_of_the_scroll_viewer() {
    let (services, canvas) = scene();
    let scroll_viewer = ScrollViewer::new();
    canvas.children().add(scroll_viewer.clone());
    services.run_jobs();
    // The window has no theme: the extent and viewport a template would give.
    scroll_viewer.set_extent(Size::new(100.0, 1000.0));
    scroll_viewer.set_viewport(Size::new(100.0, 100.0));

    let set = ElementCompositionPreview::get_scroll_viewer_manipulation_property_set(&scroll_viewer)
        .expect("a compositor renders the window");
    assert_eq!(set.try_get_vector3("Translation"), (CompositionGetValueStatus::Succeeded, Vector3::new(0.0, 0.0, 0.0)));
    scroll_viewer.set_offset(Vector::new(0.0, 120.0));
    services.run_jobs();
    assert_eq!(set.try_get_vector3("Translation"), (CompositionGetValueStatus::Succeeded, Vector3::new(0.0, -120.0, 0.0)));
    assert_eq!(set.try_get_vector3("Scale"), (CompositionGetValueStatus::Succeeded, Vector3::new(1.0, 1.0, 1.0)));

    // The same set for the same scroll viewer.
    let again = ElementCompositionPreview::get_scroll_viewer_manipulation_property_set(&scroll_viewer).unwrap();
    assert!(Rc::ptr_eq(&set, &again));
}

/// A 100 x 100 scroll viewer with the test template, scrolling both ways over a 200 x 300
/// border, in the canvas.
fn zoomable_scroll_viewer(services: &CompositorTestServices, canvas: &Ref<Canvas>) -> Ref<ScrollViewer> {
    let scroll_viewer = ScrollViewer::new();
    scroll_viewer.set_template(Some(crate::templates::FuncControlTemplate::for_type::<ScrollViewer>(
        crate::scroll_viewer_tests::create_template,
    )));
    scroll_viewer.set_horizontal_scroll_bar_visibility(crate::primitives::ScrollBarVisibility::Hidden);
    scroll_viewer.set_vertical_scroll_bar_visibility(crate::primitives::ScrollBarVisibility::Hidden);
    scroll_viewer.set_width(100.0);
    scroll_viewer.set_height(100.0);
    let content = Border::new();
    content.set_width(200.0);
    content.set_height(300.0);
    content.set_background(Some(Brushes::blue()));
    scroll_viewer.set_content(Some(Control::boxed(&content)));
    canvas.children().add(scroll_viewer.clone());
    services.run_jobs();
    scroll_viewer
}

#[test]
fn the_manipulation_property_set_follows_the_zoom_of_the_scroll_viewer() {
    let (services, canvas) = scene();
    let scroll_viewer = zoomable_scroll_viewer(&services, &canvas);
    let set = ElementCompositionPreview::get_scroll_viewer_manipulation_property_set(&scroll_viewer)
        .expect("a compositor renders the window");
    assert_eq!(set.try_get_vector3("Scale"), (CompositionGetValueStatus::Succeeded, Vector3::new(1.0, 1.0, 1.0)));

    assert!(scroll_viewer.change_view(Some(30.0), Some(40.0), Some(2.0)));
    services.run_jobs();
    assert_eq!(2.0, scroll_viewer.zoom_factor());
    assert_eq!(set.try_get_vector3("Scale"), (CompositionGetValueStatus::Succeeded, Vector3::new(2.0, 2.0, 1.0)));
    assert_eq!(
        set.try_get_vector3("Translation"),
        (CompositionGetValueStatus::Succeeded, Vector3::new(-30.0, -40.0, 0.0))
    );
    assert_eq!(set.try_get_vector3("Pan"), (CompositionGetValueStatus::Succeeded, Vector3::new(-30.0, -40.0, 0.0)));
    assert_eq!(
        set.try_get_vector3("CenterPoint"),
        (CompositionGetValueStatus::Succeeded, Vector3::new(0.0, 0.0, 0.0))
    );
    // The scale, then the translation: a point of the content at (20, 25) is drawn at
    // (2 * 20 - 30, 2 * 25 - 40).
    let (status, matrix) = set.try_get_matrix4x4("Matrix");
    assert_eq!(CompositionGetValueStatus::Succeeded, status);
    let point = ferroui_base::numerics::Vector3::transform(Vector3::new(20.0, 25.0, 0.0), matrix);
    assert_eq!(Vector3::new(10.0, 10.0, 0.0), point);
}

#[test]
fn expressions_that_read_the_manipulation_property_set_animate_with_it() {
    let (services, canvas) = scene();
    let scroll_viewer = zoomable_scroll_viewer(&services, &canvas);
    let set = ElementCompositionPreview::get_scroll_viewer_manipulation_property_set(&scroll_viewer)
        .expect("a compositor renders the window");
    let compositor = compositor_of(&canvas);

    // A visual whose offset follows the scrolling and the zoom.
    let sprite = compositor.create_sprite_visual();
    sprite.set_size(Vector::new(10.0, 10.0));
    let follow = compositor.create_expression_animation_with("Vector3(-scroller.Translation.X, scroller.Scale.X * 10, 0)");
    follow.set_reference_parameter("scroller", set.clone());
    sprite.start_animation("Offset", &*follow);
    ElementCompositionPreview::set_element_child_visual(&canvas, Some((*sprite).clone()));
    services.run_jobs();
    assert_eq!(server(&sprite).offset(), ferroui_base::Vector3D::new(0.0, 10.0, 0.0));

    scroll_viewer.change_view(Some(30.0), None, Some(3.0));
    services.run_jobs();
    services.run_jobs();
    assert_eq!(server(&sprite).offset(), ferroui_base::Vector3D::new(30.0, 30.0, 0.0));
}

#[test]
fn the_pointer_position_property_set_has_a_position() {
    let (services, canvas) = scene();
    let element = border();
    canvas.children().add(element.clone());
    services.run_jobs();
    let set = ElementCompositionPreview::get_pointer_position_property_set(&element).expect("a compositor renders the window");
    assert_eq!(set.try_get_vector3("Position"), (CompositionGetValueStatus::Succeeded, Vector3::new(0.0, 0.0, 0.0)));
    assert!(set.is_live());
}

#[test]
fn translation_is_always_enabled() {
    let (services, canvas) = scene();
    let element = border();
    canvas.children().add(element.clone());
    services.run_jobs();
    ElementCompositionPreview::set_is_translation_enabled(&element, true);
    element.set_translation(ferroui_base::Vector3D::new(5.0, 6.0, 0.0));
    services.run_jobs();
    assert_eq!(element_visual(&element).translation(), ferroui_base::Vector3D::new(5.0, 6.0, 0.0));
}

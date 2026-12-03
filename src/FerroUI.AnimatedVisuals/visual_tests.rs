//! Tests of the composition side of the crate: the ported animated visuals build their trees on a
//! compositor, `AnimatedIcon` looks up its transitions as WinUI does, and the player and the icon
//! show a source's tree as the child composition visual of the element.

use crate::*;
use ferroui_base::data::TemplateBinding;
use ferroui_base::media::Color;
use ferroui_base::rendering::composition::{CompositionVisual, Compositor, ElementComposition};
use ferroui_base::{FerroObject, Ref, Size};
use ferroui_controls::embedding::EmbeddableControlRoot;
use ferroui_controls::presenters::ContentPresenter;
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::templates::FuncControlTemplate;
use ferroui_controls::testing::{CompositorTestServices, MockImplKind, MockWindowImpl, TestServices};
use ferroui_controls::{Button, ContentControl, Control, IconSource, SymbolIconSource};
use std::rc::Rc;

/// A window rendered through the compositing renderer of a test compositor.
pub(crate) struct Fixture {
    pub(crate) root: Ref<EmbeddableControlRoot>,
    pub(crate) services: CompositorTestServices,
}

impl Fixture {
    pub(crate) fn new() -> Fixture {
        crate::register_types();
        let services = CompositorTestServices::start(TestServices::mock_platform_render_interface());
        let platform_impl = MockWindowImpl::bare(MockImplKind::TopLevel);
        platform_impl.client_size.set(Size::new(400.0, 300.0));
        services.setup(&platform_impl);
        let root = EmbeddableControlRoot::with_impl(platform_impl);
        root.set_template(Some(FuncControlTemplate::new(|_, scope| {
            let presenter = ContentPresenter::new();
            presenter.bind_binding(
                ContentPresenter::content_property().as_property(),
                &TemplateBinding::new(ContentControl::content_property().as_property()),
            );
            scope.register("PART_ContentPresenter", presenter.clone().upcast::<FerroObject>());
            presenter.upcast()
        })));
        root.prepare();
        root.start_rendering();
        services.run_jobs();
        Fixture { root, services }
    }

    pub(crate) fn show(&self, content: &Control) {
        self.root.set_content(Some(Control::boxed(content.to_ref())));
        self.services.run_jobs();
        self.services.run_jobs();
    }

    pub(crate) fn compositor(&self) -> &Rc<Compositor> {
        self.services.compositor()
    }
}

fn icon_sources() -> Vec<(&'static str, Rc<dyn IAnimatedVisualSource>)> {
    vec![
        ("AnimatedAcceptVisualSource", AnimatedAcceptVisualSource::new()),
        ("AnimatedBackVisualSource", AnimatedBackVisualSource::new()),
        ("AnimatedChevronDownSmallVisualSource", AnimatedChevronDownSmallVisualSource::new()),
        ("AnimatedChevronRightDownSmallVisualSource", AnimatedChevronRightDownSmallVisualSource::new()),
        ("AnimatedChevronUpDownSmallVisualSource", AnimatedChevronUpDownSmallVisualSource::new()),
        ("AnimatedFindVisualSource", AnimatedFindVisualSource::new()),
        ("AnimatedGlobalNavigationButtonVisualSource", AnimatedGlobalNavigationButtonVisualSource::new()),
        ("AnimatedSettingsVisualSource", AnimatedSettingsVisualSource::new()),
    ]
}

pub(crate) fn count_visuals(visual: &Rc<CompositionVisual>) -> usize {
    1 + visual.children().items().iter().map(count_visuals).sum::<usize>()
}

#[test]
fn every_ported_icon_builds_its_tree_once_on_a_compositor() {
    let fixture = Fixture::new();
    for (name, source) in icon_sources() {
        assert!(source.size().width > 0.0 && source.size().height > 0.0, "{name}");
        assert!(source.duration() > std::time::Duration::ZERO, "{name}");
        let visual = source
            .try_create_animated_visual(fixture.compositor())
            .unwrap_or_else(|| panic!("{name} builds a visual"));
        assert_eq!(visual.size(), source.size(), "{name}");
        assert_eq!(visual.duration(), source.duration(), "{name}");
        let root = visual.root_visual();
        assert!(count_visuals(&root) > 1, "{name} has a tree of visuals");
        let markers = source.as_markers().expect("the icons have markers").markers();
        assert!(markers.iter().all(|(_, p)| (0.0..=1.0).contains(p)), "{name}");
        assert!(markers.iter().any(|(m, _)| m.ends_with("_Start")), "{name}");
    }
    fixture.services.run_jobs();
}

#[test]
fn the_markers_of_the_back_icon_are_the_ones_winui_ships() {
    let markers = AnimatedBackVisualSource::new().markers();
    assert_eq!(12, markers.len());
    let at = |name: &str| markers.iter().find(|(m, _)| m == name).map(|(_, p)| *p);
    assert_eq!(Some(0.0), at("NormalToPointerOver_Start"));
    assert_eq!(Some(0.113125), at("NormalToPointerOver_End"));
    assert_eq!(Some(0.988125), at("PressedToPointerOver_End"));
    let back = AnimatedBackVisualSource::new();
    assert_eq!(80.0, back.frame_count());
    assert_eq!(60.0, back.framerate());
    assert_eq!(0.5, back.frame_to_progress(40.0));
}

#[test]
fn a_source_takes_its_foreground_and_no_other_colour() {
    let source = AnimatedFindVisualSource::new();
    assert_eq!(Color::from_argb(255, 0, 0, 0), source.foreground());
    assert!(source.set_color_property("Foreground", Color::from_argb(255, 1, 2, 3)));
    assert_eq!(Color::from_argb(255, 1, 2, 3), source.foreground());
    assert!(!source.set_color_property("Background", Color::from_argb(255, 1, 2, 3)));
    // The colour reaches the property set the visuals read.
    let fixture = Fixture::new();
    let set = source.theme_properties(fixture.compositor());
    assert!(Rc::ptr_eq(&set, &source.theme_properties(fixture.compositor())));
}

#[test]
fn a_state_change_plays_the_segment_between_the_markers_of_its_transition() {
    let icon = AnimatedIcon::new();
    icon.set_source(Some(AnimatedBackVisualSource::new()));
    AnimatedIcon::set_state(&icon, "Normal");
    AnimatedIcon::set_state(&icon, "PointerOver");
    let (segment, start, end) = icon.last_animation_segment();
    assert_eq!("NormalToPointerOver", segment);
    assert_eq!("NormalToPointerOver_Start", start);
    assert_eq!("NormalToPointerOver_End", end);
    // Without a compositor the segment ends at once.
    assert!((icon.progress() - 0.113125).abs() < 1e-6, "{}", icon.progress());
    assert_eq!("PointerOver", icon.current_state());
    assert!(!icon.is_playing());

    AnimatedIcon::set_state(&icon, "Pressed");
    assert_eq!("PointerOverToPressed", icon.last_animation_segment().0);
    assert!((icon.progress() - 0.488125).abs() < 1e-6);
}

#[test]
fn a_state_without_a_transition_cuts_to_a_marker_a_number_or_the_start() {
    let icon = AnimatedIcon::new();
    icon.set_source(Some(AnimatedBackVisualSource::new()));
    // No transition from no state: the end of a transition into the state.
    AnimatedIcon::set_state(&icon, "Normal");
    let (_, start, end) = icon.last_animation_segment();
    assert_eq!("", start);
    assert!(end.ends_with("ToNormal_End"), "{end}");
    // A number plays to that progress.
    AnimatedIcon::set_state(&icon, "0.25");
    assert!((icon.progress() - 0.25).abs() < 1e-6);
    // Anything else shows the start.
    AnimatedIcon::set_state(&icon, "Unknown");
    assert_eq!(0.0, icon.progress());
    assert_eq!("0.0", icon.last_animation_segment().2);
}

#[test]
fn an_icon_without_a_visual_shows_its_fallback_icon() {
    let icon = AnimatedIcon::new();
    let fallback = SymbolIconSource::new();
    icon.set_fallback_icon_source(Some(fallback.upcast::<IconSource>()));
    assert_eq!(1, icon.visual_children().count());
    icon.set_fallback_icon_source(None);
    assert_eq!(0, icon.visual_children().count());
}

#[test]
fn an_animated_icon_source_creates_icons_with_its_values() {
    let source = AnimatedIconSource::new();
    let visual: Rc<dyn IAnimatedVisualSource> = AnimatedSettingsVisualSource::new();
    source.set_source(Some(visual.clone()));
    source.set_mirrored_when_right_to_left(true);
    let element = source.clone().upcast::<IconSource>().create_icon_element().expect("an icon");
    let icon = element.downcast::<AnimatedIcon>().ok().expect("an animated icon");
    assert!(icon.source().is_some_and(|s| Rc::ptr_eq(&s, &visual)));
    assert!(icon.mirrored_when_right_to_left());
    // A later change of the source reaches the icon.
    source.set_mirrored_when_right_to_left(false);
    assert!(!icon.mirrored_when_right_to_left());
}

#[test]
fn an_icon_in_a_window_shows_the_tree_of_its_source_and_follows_its_button() {
    let fixture = Fixture::new();
    let icon = AnimatedIcon::new();
    icon.set_source(Some(AnimatedFindVisualSource::new()));
    let button = Button::new();
    button.set_content(Some(Control::boxed(icon.clone())));
    fixture.show(&button.clone().upcast());
    assert!(ElementComposition::get_element_child_visual(&icon).is_some());
    assert_eq!(0, icon.visual_children().count(), "no fallback while the visual shows");
    // The icon follows the states of its button.
    assert_eq!("Normal", AnimatedIcon::get_state(&icon));
    let toggle = ToggleButton::new();
    let checked = AnimatedIcon::new();
    checked.set_source(Some(AnimatedAcceptVisualSource::new()));
    toggle.set_content(Some(Control::boxed(checked.clone())));
    toggle.set_is_checked(Some(true));
    fixture.show(&toggle.clone().upcast());
    assert_eq!("NormalOn", AnimatedIcon::get_state(&checked));
    // Out of the window, the tree is released.
    fixture.root.set_content(None);
    fixture.services.run_jobs();
    assert!(ElementComposition::get_element_child_visual(&checked).is_none());
}

#[test]
fn a_player_in_a_window_shows_the_tree_of_its_source_and_drives_its_progress() {
    let fixture = Fixture::new();
    let player = AnimatedVisualPlayer::new();
    player.set_auto_play(false);
    player.set_source(Some(AnimatedBackVisualSource::new()));
    fixture.show(&player.clone().upcast());
    assert!(player.is_animated_visual_loaded());
    assert!(ElementComposition::get_element_child_visual(&player).is_some());
    player.set_progress(0.5);
    assert_eq!(0.5, player.progress());
    let future = player.play_async(0.0, 1.0, false);
    assert!(player.is_playing());
    player.pause();
    assert!(player.is_paused());
    assert!(!future.is_completed(), "pausing does not complete a play");
    player.stop();
    assert!(future.is_completed());
    assert!(!player.is_playing());
    assert_eq!(0.0, player.progress());
}

#[test]
fn a_progress_ring_shows_the_animated_visuals_of_winui_when_the_runtime_is_registered() {
    let fixture = Fixture::new();
    let ring = ferroui_controls::ProgressRing::new();
    fixture.show(&ring.clone().upcast());
    assert!(ring.shows_animated_visual(), "the indeterminate visual replaces the arc");
    let indeterminate = ElementComposition::get_element_child_visual(&ring).expect("a visual");
    // A determinate ring shows the other visual.
    ring.set_is_indeterminate(false);
    ring.set_range_value(40.0);
    fixture.services.run_jobs();
    let determinate = ElementComposition::get_element_child_visual(&ring).expect("a visual");
    assert!(!Rc::ptr_eq(&indeterminate, &determinate));
    assert!(ring.shows_animated_visual());
    // Out of the window the visual is released and the ring draws its arc again when shown.
    fixture.root.set_content(None);
    fixture.services.run_jobs();
    assert!(ElementComposition::get_element_child_visual(&ring).is_none());
    assert!(!ring.shows_animated_visual());
}

#[test]
fn the_progress_ring_visuals_have_the_colours_of_winui() {
    let indeterminate = ProgressRingIndeterminate::new();
    assert_eq!(Color::from_argb(255, 0, 120, 215), indeterminate.foreground());
    assert_eq!(Color::from_argb(255, 211, 211, 211), indeterminate.background());
    indeterminate.set_background(Color::from_argb(255, 1, 1, 1));
    assert_eq!(Color::from_argb(255, 1, 1, 1), indeterminate.background());
    let determinate = ProgressRingDeterminate::new();
    assert_eq!(std::time::Duration::from_secs(2), determinate.duration());
    assert_eq!(ferroui_base::Size::new(32.0, 32.0), determinate.size());
}

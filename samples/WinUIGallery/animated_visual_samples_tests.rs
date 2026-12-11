//! Acceptance of the AnimatedIcon and AnimatedVisualPlayer pages: the source's handlers on the
//! native controls of ferroui-animated-visuals.

use crate::animated_visual_samples::animation_source_from_string;
use crate::{examples, tests::start};
use ferroui_animated_visuals::{
    AnimatedBackVisualSource, AnimatedFindVisualSource, AnimatedIcon, AnimatedSettingsVisualSource,
    AnimatedVisualPlayer,
};
use ferroui_base::interactivity::RoutedEventArgs;
use ferroui_base::{Ref, Size};
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::{Button, ComboBox, Control};

fn page(id: &str) -> Ref<Control> {
    examples::create(examples::find(id).unwrap()).unwrap()
}

fn click(root: &Ref<Control>, name: &str) {
    root.get_control::<Button>(name)
        .raise_event(&RoutedEventArgs::with_event(&Button::click_event()));
}

#[test]
fn animated_icon_page_follows_the_kind_option_and_creates_the_settings_icon_in_markup() {
    let _application = start();
    let root = page("AnimatedIcon");
    let icon = root.get_control::<AnimatedIcon>("SearchAnimatedIcon");
    // The ComboBox starts at AnimatedFindVisualSource (SelectedIndex 4).
    assert!(icon.source().is_some_and(|s| s.as_any().is::<AnimatedFindVisualSource>()));
    root.get_control::<ComboBox>("AnimatedVisualSourceSelection").set_selected_index(0);
    assert!(icon.source().is_some_and(|s| s.as_any().is::<AnimatedBackVisualSource>()));
    assert!(icon.fallback_icon_source().is_some());
    // The NavigationViewItem's icon is created with its source by markup.
    let settings = root.get_control::<AnimatedIcon>("GameSettingsIcon");
    assert!(settings.source().is_some_and(|s| s.as_any().is::<AnimatedSettingsVisualSource>()));
    assert!(settings.fallback_icon_source().is_some());
    // Every name of the option has its source, and an unknown name none.
    for name in [
        "AnimatedBackVisualSource",
        "AnimatedChevronDownSmallVisualSource",
        "AnimatedChevronRightDownSmallVisualSource",
        "AnimatedChevronUpDownSmallVisualSource",
        "AnimatedFindVisualSource",
        "AnimatedGlobalNavigationButtonVisualSource",
        "AnimatedSettingsVisualSource",
    ] {
        assert!(animation_source_from_string(name).is_some(), "{name}");
    }
    assert!(animation_source_from_string("Unknown").is_none());
    // The state the pointer handlers set plays the transition of the source.
    AnimatedIcon::set_state(&icon, "Normal");
    AnimatedIcon::set_state(&icon, "PointerOver");
    assert_eq!("NormalToPointerOver", icon.last_animation_segment().0);
}

#[test]
fn animated_visual_player_page_plays_pauses_stops_and_reverses_the_lottie_logo() {
    let _application = start();
    let root = page("AnimatedVisualPlayer");
    let player = root.get_control::<AnimatedVisualPlayer>("Player");
    let source = player.source().expect("the LottieLogo1 source");
    assert_eq!(Size::new(375.0, 667.0), source.size());
    assert!(!player.auto_play());
    assert!(!player.is_playing());

    click(&root, "PlayButton");
    assert!(player.is_playing());
    assert_eq!(1.0, player.playback_rate());

    let pause = root.get_control::<ToggleButton>("PauseButton");
    pause.set_is_checked(Some(true));
    assert!(player.is_paused());
    pause.set_is_checked(Some(false));
    assert!(player.is_playing() && !player.is_paused());

    click(&root, "StopButton");
    assert!(!player.is_playing());
    assert_eq!(Some(false), pause.is_checked());

    click(&root, "ReverseButton");
    assert_eq!(-1.0, player.playback_rate());
    assert!(player.is_playing());
    // Play while paused resumes instead of starting again.
    pause.set_is_checked(Some(true));
    click(&root, "PlayButton");
    assert_eq!(Some(false), pause.is_checked());
    assert!(player.is_playing() && !player.is_paused());
}

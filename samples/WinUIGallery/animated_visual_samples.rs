//! The AnimatedIcon and AnimatedVisualPlayer pages of the pinned WinUI Gallery in Rust: the code
//! behind of `AnimatedIconPage.xaml.cs` and `AnimatedVisualPlayerPage.xaml.cs`, and the
//! `LottieLogo1` the player plays (`lottie_logo1.rs`, the composition tree of the Gallery's
//! LottieGen output).

use ferroui_animated_visuals::{
    AnimatedBackVisualSource, AnimatedChevronDownSmallVisualSource,
    AnimatedChevronRightDownSmallVisualSource, AnimatedChevronUpDownSmallVisualSource,
    AnimatedFindVisualSource, AnimatedGlobalNavigationButtonVisualSource, AnimatedIcon,
    AnimatedSettingsVisualSource, AnimatedVisual, AnimatedVisualPlayer, IAnimatedVisual,
    IAnimatedVisualSource,
};
use ferroui_base::input::InputElement;
use ferroui_base::rendering::composition::Compositor;
use ferroui_base::{ObjectType, Ref, Size};
use ferroui_controls::primitives::{SelectingItemsControl, ToggleButton};
use ferroui_controls::{Button, ComboBox, Control};
use std::any::Any;
use std::rc::Rc;
use std::time::Duration;

pub(crate) fn wire(page_id: &str, root: &Ref<Control>) {
    match page_id {
        "AnimatedIcon" => wire_animated_icon(root),
        "AnimatedVisualPlayer" => wire_animated_visual_player(root),
        _ => {}
    }
}

fn find<T: ObjectType>(root: &Ref<Control>, name: &str) -> Option<Ref<T>> {
    root.find_control::<Control>(name).and_then(|control| control.cast())
}

/// `AnimatedIconPage.GetAnimationSourceFromString`: the source of a name of the ComboBox.
pub(crate) fn animation_source_from_string(name: &str) -> Option<Rc<dyn IAnimatedVisualSource>> {
    Some(match name {
        "AnimatedBackVisualSource" => AnimatedBackVisualSource::new(),
        "AnimatedChevronDownSmallVisualSource" => AnimatedChevronDownSmallVisualSource::new(),
        "AnimatedChevronRightDownSmallVisualSource" => AnimatedChevronRightDownSmallVisualSource::new(),
        "AnimatedChevronUpDownSmallVisualSource" => AnimatedChevronUpDownSmallVisualSource::new(),
        "AnimatedFindVisualSource" => AnimatedFindVisualSource::new(),
        "AnimatedGlobalNavigationButtonVisualSource" => AnimatedGlobalNavigationButtonVisualSource::new(),
        "AnimatedSettingsVisualSource" => AnimatedSettingsVisualSource::new(),
        // The source throws for a name it does not know.
        _ => return None,
    })
}

fn wire_animated_icon(root: &Ref<Control>) {
    let Some(icon) = find::<AnimatedIcon>(root, "SearchAnimatedIcon") else {
        return;
    };
    let selection = root.get_control::<ComboBox>("AnimatedVisualSourceSelection");
    // Source="{x:Bind GetAnimationSourceFromString(AnimatedVisualSourceSelection.SelectedItem), Mode=OneWay}".
    let update = {
        let icon = icon.downgrade();
        let selection = selection.downgrade();
        move || {
            if let (Some(icon), Some(selection)) = (icon.upgrade(), selection.upgrade()) {
                let name = selection
                    .selected_item()
                    .and_then(|item| item.downcast_ref::<String>().cloned())
                    .unwrap_or_default();
                icon.set_source(animation_source_from_string(&name));
            }
        }
    };
    update();
    selection.property_changed(move |change| {
        if change.property() == SelectingItemsControl::selected_index_property().as_property() {
            update();
        }
    }).detach();
    // Button_PointerEntered and Button_PointerExited.
    let button = root.get_control::<Button>("AnimatedIconButton");
    let weak = icon.downgrade();
    button.add_handler(InputElement::pointer_entered_event(), move |_, _| {
        if let Some(icon) = weak.upgrade() {
            AnimatedIcon::set_state(&icon, "PointerOver");
        }
    });
    let weak = icon.downgrade();
    button.add_handler(InputElement::pointer_exited_event(), move |_, _| {
        if let Some(icon) = weak.upgrade() {
            AnimatedIcon::set_state(&icon, "Normal");
        }
    });
}

fn wire_animated_visual_player(root: &Ref<Control>) {
    let Some(player) = find::<AnimatedVisualPlayer>(root, "Player") else {
        return;
    };
    player.set_source(Some(LottieLogo1::new()));
    let pause = root.get_control::<ToggleButton>("PauseButton");

    // EnsurePlaying: resume a paused play, or play from the start at the current rate.
    let ensure_playing = {
        let player = player.downgrade();
        let pause = pause.downgrade();
        move || {
            let (Some(player), Some(pause)) = (player.upgrade(), pause.upgrade()) else {
                return;
            };
            if pause.is_checked() == Some(true) {
                pause.set_is_checked(Some(false));
            } else if !player.is_playing() {
                let _ = player.play_async(0.0, 1.0, false);
            }
        }
    };

    // PlayButton_Click: the forward rate, live in a play in progress.
    let weak = player.downgrade();
    let play = ensure_playing.clone();
    root.get_control::<Button>("PlayButton").click(move |_, _| {
        if let Some(player) = weak.upgrade() {
            player.set_playback_rate(1.0);
        }
        play();
    });

    // PauseButton_Checked and PauseButton_Unchecked: pausing does not complete PlayAsync.
    let weak = player.downgrade();
    let weak_pause = pause.downgrade();
    pause.is_checked_changed(move |_, _| {
        if let (Some(player), Some(pause)) = (weak.upgrade(), weak_pause.upgrade()) {
            if pause.is_checked() == Some(true) {
                player.pause();
            } else {
                player.resume();
            }
        }
    });

    // StopButton_Click: stop completes PlayAsync and shows the start.
    let weak = player.downgrade();
    let weak_pause = pause.downgrade();
    root.get_control::<Button>("StopButton").click(move |_, _| {
        if let Some(player) = weak.upgrade() {
            player.stop();
        }
        if let Some(pause) = weak_pause.upgrade() {
            pause.set_is_checked(Some(false));
        }
    });

    // ReverseButton_Click: the reverse rate, live in a play in progress.
    let weak = player.downgrade();
    root.get_control::<Button>("ReverseButton").click(move |_, _| {
        if let Some(player) = weak.upgrade() {
            player.set_playback_rate(-1.0);
        }
        ensure_playing();
    });
}

/// The Gallery's `LottieLogo1`: the animated Lottie logo, built as the composition tree LottieGen
/// generated for it.
pub(crate) struct LottieLogo1;

impl LottieLogo1 {
    pub(crate) fn new() -> Rc<LottieLogo1> {
        Rc::new(LottieLogo1)
    }
}

impl IAnimatedVisualSource for LottieLogo1 {
    fn size(&self) -> Size {
        Size::new(crate::lottie_logo1::SIZE.0, crate::lottie_logo1::SIZE.1)
    }

    fn duration(&self) -> Duration {
        Duration::from_nanos(crate::lottie_logo1::DURATION_TICKS as u64 * 100)
    }

    fn try_create_animated_visual(&self, compositor: &Rc<Compositor>) -> Option<Box<dyn IAnimatedVisual>> {
        let theme = compositor.create_property_set();
        let root = crate::lottie_logo1::root(compositor, &theme);
        Some(Box::new(AnimatedVisual::new(root, self.size(), self.duration())))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

//! Not from upstream: the page of WinUI's AnimatedVisualPlayer of `ferroui-animated-visuals`
//! (#557), the class of `Pages/AnimatedVisualPlayerPage.xaml`: a Lottie document written for the
//! page, played on demand at a rate, an animated visual of WinUI played in a loop, and the fallback
//! content of a document that cannot be loaded.

use crate::markup::{content_page_class, xaml_class};
use ferroui_animated_visuals::{AnimatedVisualPlayer, IAnimatedVisualSource, LottieVisualSource};
use ferroui_base::{ferro_class_info, instantiate, Ref};
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::{Button, CheckBox, ContentPage, Slider};
use ferroui_controls::primitives::RangeBase;
use std::rc::Rc;

/// A Lottie document of two seconds at 60 frames a second, 200 by 200: a blue circle that grows
/// and shrinks, and an orange rounded square that turns once while a trim path draws its outline
/// and erases it.
pub const PULSE_AND_TURN: &str = r#"{
  "v": "5.7.0", "fr": 60, "ip": 0, "op": 120, "w": 200, "h": 200, "nm": "Pulse and turn",
  "layers": [
    {
      "ty": 4, "ind": 1, "nm": "Square", "ip": 0, "op": 120, "st": 0,
      "ks": {
        "a": {"a": 0, "k": [0, 0]},
        "p": {"a": 0, "k": [100, 100]},
        "s": {"a": 0, "k": [100, 100]},
        "r": {"a": 1, "k": [
          {"t": 0, "s": [0], "o": {"x": [0.4], "y": [0]}, "i": {"x": [0.2], "y": [1]}},
          {"t": 120, "s": [360]}
        ]},
        "o": {"a": 0, "k": 100}
      },
      "shapes": [
        {"ty": "gr", "it": [
          {"ty": "rc", "p": {"a": 0, "k": [0, 0]}, "s": {"a": 0, "k": [140, 140]}, "r": {"a": 0, "k": 24}},
          {"ty": "tm", "s": {"a": 0, "k": 0}, "o": {"a": 0, "k": 0}, "m": 1, "e": {"a": 1, "k": [
            {"t": 0, "s": [0], "o": {"x": [0.4], "y": [0]}, "i": {"x": [0.6], "y": [1]}},
            {"t": 60, "s": [100], "o": {"x": [0.4], "y": [0]}, "i": {"x": [0.6], "y": [1]}},
            {"t": 120, "s": [0]}
          ]}},
          {"ty": "st", "c": {"a": 0, "k": [1, 0.55, 0, 1]}, "o": {"a": 0, "k": 100},
           "w": {"a": 0, "k": 8}, "lc": 2, "lj": 2},
          {"ty": "tr", "p": {"a": 0, "k": [0, 0]}, "a": {"a": 0, "k": [0, 0]},
           "s": {"a": 0, "k": [100, 100]}, "r": {"a": 0, "k": 0}, "o": {"a": 0, "k": 100}}
        ]}
      ]
    },
    {
      "ty": 4, "ind": 2, "nm": "Circle", "ip": 0, "op": 120, "st": 0,
      "ks": {
        "a": {"a": 0, "k": [0, 0]},
        "p": {"a": 0, "k": [100, 100]},
        "s": {"a": 1, "k": [
          {"t": 0, "s": [100, 100], "o": {"x": [0.4, 0.4], "y": [0, 0]}, "i": {"x": [0.6, 0.6], "y": [1, 1]}},
          {"t": 60, "s": [130, 130], "o": {"x": [0.4, 0.4], "y": [0, 0]}, "i": {"x": [0.6, 0.6], "y": [1, 1]}},
          {"t": 120, "s": [100, 100]}
        ]},
        "r": {"a": 0, "k": 0},
        "o": {"a": 0, "k": 100}
      },
      "shapes": [
        {"ty": "gr", "it": [
          {"ty": "el", "p": {"a": 0, "k": [0, 0]}, "s": {"a": 0, "k": [70, 70]}},
          {"ty": "fl", "c": {"a": 0, "k": [0, 0.47, 0.84, 1]}, "o": {"a": 0, "k": 100}},
          {"ty": "tr", "p": {"a": 0, "k": [0, 0]}, "a": {"a": 0, "k": [0, 0]},
           "s": {"a": 0, "k": [100, 100]}, "r": {"a": 0, "k": 0}, "o": {"a": 0, "k": 100}}
        ]}
      ]
    }
  ]
}"#;

#[repr(C)]
pub struct AnimatedVisualPlayerPage {
    base: ContentPage,
}

content_page_class!(AnimatedVisualPlayerPage);
ferro_class_info!(AnimatedVisualPlayerPage { new: AnimatedVisualPlayerPage::new });
xaml_class!(AnimatedVisualPlayerPage, "/Pages/AnimatedVisualPlayerPage.xaml");

impl AnimatedVisualPlayerPage {
    pub fn construct() -> Self {
        Self { base: ContentPage::construct() }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate(Self::construct());
        this.initialize_component();
        let player = this.find_control::<AnimatedVisualPlayer>("LottiePlayer").expect("AnimatedVisualPlayerPage LottiePlayer");
        let source: Rc<dyn IAnimatedVisualSource> =
            LottieVisualSource::from_json(PULSE_AND_TURN).expect("the document of the page is valid");
        player.set_source(Some(source));
        let pause = this.find_control::<ToggleButton>("PauseButton").expect("AnimatedVisualPlayerPage PauseButton");
        let looped = this.find_control::<CheckBox>("LoopCheck").expect("AnimatedVisualPlayerPage LoopCheck");
        let rate = this.find_control::<Slider>("RateSlider").expect("AnimatedVisualPlayerPage RateSlider");

        // Play forwards (or backwards) at the rate of the slider; a paused play resumes.
        let play = {
            let player = player.downgrade();
            let pause = pause.downgrade();
            let looped = looped.downgrade();
            let rate = rate.downgrade();
            move |direction: f64| {
                let (Some(player), Some(pause), Some(looped), Some(rate)) =
                    (player.upgrade(), pause.upgrade(), looped.upgrade(), rate.upgrade())
                else {
                    return;
                };
                player.set_playback_rate(direction * rate.value());
                if pause.is_checked() == Some(true) {
                    pause.set_is_checked(Some(false));
                } else if !player.is_playing() {
                    let _ = player.play_async(0.0, 1.0, looped.is_checked() == Some(true));
                }
            }
        };
        let forward = play.clone();
        this.find_control::<Button>("PlayButton").expect("PlayButton").click(move |_, _| forward(1.0));
        this.find_control::<Button>("ReverseButton").expect("ReverseButton").click(move |_, _| play(-1.0));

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

        let weak = player.downgrade();
        let weak_pause = pause.downgrade();
        this.find_control::<Button>("StopButton").expect("StopButton").click(move |_, _| {
            if let Some(player) = weak.upgrade() {
                player.stop();
            }
            if let Some(pause) = weak_pause.upgrade() {
                pause.set_is_checked(Some(false));
            }
        });

        // The rate is live in a play in progress, in the direction of the play.
        let weak = player.downgrade();
        let weak_rate = rate.downgrade();
        rate.property_changed(move |change| {
            if change.property() == RangeBase::value_property().as_property() {
                if let (Some(player), Some(rate)) = (weak.upgrade(), weak_rate.upgrade()) {
                    let direction = if player.playback_rate() < 0.0 { -1.0 } else { 1.0 };
                    player.set_playback_rate(direction * rate.value());
                }
            }
        }).detach();

        // A document that is not there: the player shows its fallback content.
        let broken = this.find_control::<AnimatedVisualPlayer>("BrokenPlayer").expect("AnimatedVisualPlayerPage BrokenPlayer");
        let missing: Rc<dyn IAnimatedVisualSource> = LottieVisualSource::create_from_uri("ferres://ControlCatalog/Assets/missing.json");
        broken.set_source(Some(missing));
        this
    }
}

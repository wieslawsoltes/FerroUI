//! The text size and bold text settings of the system, applied to the text FerroUI draws (#1829,
//! docs/porting/native-os-integration.md, section 3.3).
//!
//! The platform reports the settings through its accessibility settings
//! ([`IPlatformAccessibilitySettings::get_accessibility_values`], whose text scale factor and bold
//! text this module reads, and [`IPlatformAccessibilitySettings::text_scale`]), a service apart
//! from the settings object of the start-up, and raises
//! [`IPlatformSettings::accessibility_settings_changed`] when they change. Each top level reads
//! them when it is made and on each change into the text settings of the UI thread, and lays its
//! text out again when the factor or bold text changed: nothing re-creates the tree. The text
//! elements apply them where they make the run properties of their text, as WinUI applies
//! `TextFormatting::GetScaledFontSize`: the size of the text through the curve of the platform,
//! and bold text one weight heavier, both where `IsTextScaleFactorEnabled` is `true` (the
//! default, inherited).
//!
//! An application turns it on with [`AppBuilder::with_controls_text_scaling`](crate::AppBuilder::with_controls_text_scaling)
//! ([`enable`]); the iOS and Android platforms turn it on for every application, as users of a
//! phone expect, and a desktop application chooses it. Enabling states the two functions the
//! common paths call ([`Stated`]): the subscription of a top level and the scaling of a size and
//! a weight. The top levels and the text elements reach the module only through them, so an
//! application that does not enable text scaling links none of it (docs/binary-size.md,
//! section 10, rule 10, and the pattern of section 4.21).
//!
//! Text at the normal size without bold text costs one load of a process-wide flag: the flag is
//! raised the first time a thread of the process has text scaling or bold text on, and until
//! then the text paths ask nothing else (no thread-local read, no property read, no call to the
//! platform).

use crate::documents::TextElement;
use crate::presenters::TextPresenter;
use crate::{RichTextBlock, TextBlock, TextBox};
use ferroui_base::media::FontWeight;
use ferroui_base::platform::{IPlatformAccessibilitySettings, IPlatformSettings};
use ferroui_base::reactive::Subscription;
use ferroui_base::{FerroObject, Ref, Visual};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

/// Raised the first time a thread of the process has text scaling or bold text on, and never
/// lowered: until then text is drawn at its own size and weight without asking more.
static EVER_ACTIVE: AtomicBool = AtomicBool::new(false);

/// What enabling text scaling states for the common paths of the process: set once by
/// [`enable`], read by the top levels ([`subscribe_if_enabled`]) and by the text elements
/// ([`apply`]). The common paths name only this table, never the functions it holds.
struct Stated {
    /// Reads the settings for a top level and follows their changes ([`subscribe`]).
    subscribe: fn(&Visual, &Rc<dyn IPlatformSettings>) -> Subscription,
    /// The size and weight text of an element is drawn with ([`apply_active`]).
    apply: fn(&FerroObject, f64, FontWeight) -> (f64, FontWeight),
}

static STATED: OnceLock<Stated> = OnceLock::new();

/// Turns text scaling on for the process: the top levels made from now on read the text size
/// and bold text settings of the system and follow their changes, and text is drawn with them
/// where `IsTextScaleFactorEnabled` is `true`. Idempotent. Top levels made before keep the text
/// at its own size, so an application enables it before it makes its first window
/// ([`AppBuilder::with_controls_text_scaling`](crate::AppBuilder::with_controls_text_scaling) does so while the
/// application is set up).
pub(crate) fn enable() {
    STATED.get_or_init(|| Stated { subscribe, apply: apply_active });
}

ferroui_base::ferro_thread_local! {
    /// Whether the class handlers of `IsTextScaleFactorEnabled` were added on this thread
    /// ([`follow_text_scale_factor_enabled`]).
    static FOLLOWS_TEXT_SCALE_FACTOR_ENABLED: Cell<bool> = const { Cell::new(false) };
}

/// A change of `IsTextScaleFactorEnabled` lays out again the text of a text block, a text presenter
/// or a text element while text is scaled or made bolder. The class handlers are added by the
/// first top level of a thread that follows the text settings ([`subscribe`]), so the change
/// handlers of the text classes, which every application links, do not name the property
/// (docs/binary-size.md, section 10, rule 10). They are added once per thread, not once per
/// process: a property and its class handlers belong to the thread that uses them, and text is
/// scaled only on a thread whose top levels follow the settings. A class handler hears the
/// changes that reach an element from an ancestor too.
fn follow_text_scale_factor_enabled() {
    if FOLLOWS_TEXT_SCALE_FACTOR_ENABLED.with(|follows| follows.replace(true)) {
        return;
    }
    let changed = TextElement::is_text_scale_factor_enabled_property().changed();
    changed
        .add_class_handler::<TextBlock>(|text_block, _| {
            if is_active() {
                text_block.invalidate_text_layout();
            }
        })
        .detach();
    changed
        .add_class_handler::<TextPresenter>(|presenter, _| {
            if is_active() {
                presenter.invalidate_text_layout();
            }
        })
        .detach();
    changed
        .add_class_handler::<TextElement>(|element, change| {
            if is_active() {
                element.invalidate_format_change(change);
            }
        })
        .detach();
}

/// The subscription of a top level to the text settings ([`subscribe`]), when the application
/// enabled text scaling; `None`, reading nothing, when it did not.
#[inline]
pub(crate) fn subscribe_if_enabled(top_level: &Visual, settings: &Rc<dyn IPlatformSettings>) -> Option<Subscription> {
    STATED.get().map(|stated| (stated.subscribe)(top_level, settings))
}

/// The text settings of the UI thread, as the top levels of the thread last read them.
struct TextSettings {
    /// Whether text is scaled or made bolder: a factor other than 1, or bold text.
    active: Cell<bool>,
    /// The text scale factor, 1 for the normal size.
    factor: Cell<f64>,
    /// Whether bold text is on.
    bold: Cell<bool>,
    /// The settings that scale text, while the factor is not 1.
    settings: RefCell<Option<Rc<dyn IPlatformAccessibilitySettings>>>,
}

ferroui_base::ferro_thread_local! {
    static TEXT_SETTINGS: TextSettings = const {
        TextSettings {
            active: Cell::new(false),
            factor: Cell::new(1.0),
            bold: Cell::new(false),
            settings: RefCell::new(None),
        }
    };
}

/// Whether text was ever scaled or made bolder in the process: until then nothing the text
/// elements keep can be stale.
#[inline]
pub(crate) fn was_ever_active() -> bool {
    EVER_ACTIVE.load(Ordering::Relaxed)
}

/// Whether text of this thread is scaled or made bolder now.
#[inline]
pub(crate) fn is_active() -> bool {
    EVER_ACTIVE.load(Ordering::Relaxed) && TEXT_SETTINGS.with(|settings| settings.active.get())
}

/// The font size and weight text of `element` is drawn with, for the `font_size` and
/// `font_weight` it has: scaled by the text size of the system and one weight heavier with
/// bold text, where the element has `IsTextScaleFactorEnabled`. The size and weight themselves
/// at the normal text size without bold text.
#[inline]
pub(crate) fn apply(element: &FerroObject, font_size: f64, font_weight: FontWeight) -> (f64, FontWeight) {
    if !EVER_ACTIVE.load(Ordering::Relaxed) {
        return (font_size, font_weight);
    }
    apply_stated(element, font_size, font_weight)
}

/// The font size text of `element` is drawn with ([`apply`] without the weight).
#[inline]
pub(crate) fn font_size(element: &FerroObject, font_size: f64) -> f64 {
    if !EVER_ACTIVE.load(Ordering::Relaxed) {
        return font_size;
    }
    apply_stated(element, font_size, FontWeight::Normal).0
}

/// [`apply_active`] through what enabling stated: the flag is raised only by the settings of a
/// top level that enabling subscribed, so the table is set whenever this is reached.
#[inline(never)]
fn apply_stated(element: &FerroObject, font_size: f64, font_weight: FontWeight) -> (f64, FontWeight) {
    match STATED.get() {
        Some(stated) => (stated.apply)(element, font_size, font_weight),
        None => (font_size, font_weight),
    }
}

fn apply_active(element: &FerroObject, font_size: f64, font_weight: FontWeight) -> (f64, FontWeight) {
    let (factor, bold, settings) = TEXT_SETTINGS.with(|settings| {
        if !settings.active.get() {
            return (1.0, false, None);
        }
        let factor = settings.factor.get();
        (factor, settings.bold.get(), (factor != 1.0).then(|| settings.settings.borrow().clone()).flatten())
    });
    if factor == 1.0 && !bold {
        return (font_size, font_weight);
    }
    if !element.get_value(TextElement::is_text_scale_factor_enabled_property()) {
        return (font_size, font_weight);
    }
    let font_size = match settings {
        Some(settings) => {
            let scaled = settings.text_scale(font_size);
            // A size the platform cannot scale is drawn as it is.
            if scaled.is_finite() && scaled > 0.0 {
                scaled
            } else {
                font_size
            }
        }
        None => font_size,
    };
    (font_size, if bold { bolder(font_weight) } else { font_weight })
}

/// The weight one step heavier than `weight`, for bold text: the next of the weights 100, 200,
/// 300, 400, 600, 700, 800, 900 and 950 (a FerroUI choice, DEVIATIONS.md, WinUI additions to
/// upstream controls: normal text becomes semibold, as the bold text setting of iOS draws it,
/// and a weight between two of them takes the next). The heaviest weights stay.
pub(crate) fn bolder(weight: FontWeight) -> FontWeight {
    const STEPS: [i32; 9] = [100, 200, 300, 400, 600, 700, 800, 900, 950];
    STEPS.iter().copied().find(|step| *step > weight.0).map_or(weight, FontWeight)
}

/// Reads the text settings of `settings` into the text settings of the thread and answers the
/// text scale factor and bold text they have now.
fn refresh(settings: Option<Rc<dyn IPlatformAccessibilitySettings>>) -> (f64, bool) {
    let (factor, bold) = settings.as_ref().map_or((1.0, false), |settings| {
        let values = settings.get_accessibility_values();
        let factor = values.text_scale_factor;
        // A factor the platform cannot report is the normal size.
        (if factor.is_finite() && factor > 0.0 { factor } else { 1.0 }, values.bold_text_enabled)
    });
    let active = factor != 1.0 || bold;
    if !active && !EVER_ACTIVE.load(Ordering::Relaxed) {
        return (factor, bold);
    }
    EVER_ACTIVE.store(true, Ordering::Relaxed);
    TEXT_SETTINGS.with(|state| {
        state.active.set(active);
        state.factor.set(factor);
        state.bold.set(bold);
        *state.settings.borrow_mut() = if factor != 1.0 { settings } else { None };
    });
    (factor, bold)
}

/// Reads the text settings for a top level that is being made and follows their changes: on
/// each [`accessibility_settings_changed`](IPlatformSettings::accessibility_settings_changed)
/// that changed the text scale factor or bold text, the top level lays its text out again
/// (WinUI's `CCoreServices::UpdateFontScale`, which invalidates the font size of the whole tree);
/// a change of another accessibility setting (motion, contrast, scroll bars) lays nothing out.
/// The subscription holds the top level weakly. The values are those of the accessibility
/// settings of the platform ([`IPlatformAccessibilitySettings::current`]); a platform without them
/// has the normal text size and no bold text. Reached through [`subscribe_if_enabled`].
fn subscribe(top_level: &Visual, settings: &Rc<dyn IPlatformSettings>) -> Subscription {
    follow_text_scale_factor_enabled();
    let accessibility = <dyn IPlatformAccessibilitySettings>::current();
    let applied = Cell::new(refresh(accessibility.clone()));
    let top_level = top_level.to_ref().downgrade();
    let weak_accessibility: Option<Weak<dyn IPlatformAccessibilitySettings>> = accessibility.as_ref().map(Rc::downgrade);
    Subscription::new(settings.accessibility_settings_changed(Rc::new(move || {
        let Some(top_level) = top_level.upgrade() else { return };
        let now = refresh(weak_accessibility.as_ref().and_then(Weak::upgrade));
        if applied.replace(now) != now {
            invalidate_text(&top_level);
        }
    })))
}

/// Lays out again the text of `root` and of the visuals under it, for new text settings.
pub(crate) fn invalidate_text(root: &Visual) {
    for visual in root.get_self_and_visual_descendants() {
        invalidate_visual_text(&visual);
    }
}

fn invalidate_visual_text(visual: &Ref<Visual>) {
    if let Some(text_block) = visual.clone().cast::<TextBlock>() {
        text_block.invalidate_text_layout();
    } else if let Some(presenter) = visual.clone().cast::<TextPresenter>() {
        presenter.invalidate_text_layout();
    } else if let Some(rich_text_block) = visual.clone().cast::<RichTextBlock>() {
        rich_text_block.invalidate_document_layout();
    } else if let Some(text_box) = visual.clone().cast::<TextBox>() {
        // The height of its lines (`MinLines`, `MaxLines`) is measured in its font.
        text_box.invalidate_measure();
    }
}

#[cfg(test)]
#[path = "text_scaling_tests.rs"]
mod tests;

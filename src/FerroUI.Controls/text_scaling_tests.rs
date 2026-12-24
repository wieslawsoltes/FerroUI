//! The text size and bold text settings of the system (#1829), with a fake platform settings
//! implementation. The test fonts advance every glyph half an em and make a line 1.1 em high,
//! so "Hello" at a size of 10 is 25 wide.

use super::*;
use crate::documents::{Paragraph, Run};
use crate::icon_test_support::{apply_text_template, text_part};
use crate::testing::{TestServices, UnitTestApplication, UnitTestApplicationScope};
use crate::text_box_tests::templated_text_box;
use crate::{Control, FontIcon, FontIconSource, StackPanel, Window};
use ferroui_base::input::platform::PlatformHotkeyConfiguration;
use ferroui_base::input::PointerType;
use ferroui_base::platform::{DefaultPlatformSettings, PlatformAccessibilityValues, PlatformColorValues};
use ferroui_base::reactive::IDisposable;
use ferroui_base::Size;
use std::time::Duration;

/// Platform settings whose text scale factor and bold text a test sets, raising
/// `accessibility_settings_changed` as a platform does. The curve is linear unless `winui_curve`
/// is set.
struct FakeTextSettings {
    base: DefaultPlatformSettings,
    factor: Cell<f64>,
    bold: Cell<bool>,
    winui_curve: Cell<bool>,
    text_scale_calls: Cell<usize>,
}

impl FakeTextSettings {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            base: DefaultPlatformSettings::new(),
            factor: Cell::new(1.0),
            bold: Cell::new(false),
            winui_curve: Cell::new(false),
            text_scale_calls: Cell::new(0),
        })
    }

    fn set(&self, factor: f64, bold: bool) {
        self.factor.set(factor);
        self.bold.set(bold);
        self.base.on_accessibility_settings_changed();
    }
}

impl IPlatformSettings for FakeTextSettings {
    fn get_tap_size(&self, type_: PointerType) -> Size {
        self.base.get_tap_size(type_)
    }
    fn get_double_tap_size(&self, type_: PointerType) -> Size {
        self.base.get_double_tap_size(type_)
    }
    fn get_double_tap_time(&self, type_: PointerType) -> Duration {
        self.base.get_double_tap_time(type_)
    }
    fn hold_wait_duration(&self) -> Duration {
        self.base.hold_wait_duration()
    }
    fn hotkey_configuration(&self) -> Rc<PlatformHotkeyConfiguration> {
        self.base.hotkey_configuration()
    }
    fn preferred_application_language(&self) -> String {
        self.base.preferred_application_language()
    }
    fn get_color_values(&self) -> PlatformColorValues {
        self.base.get_color_values()
    }
    fn color_values_changed(&self, handler: Rc<dyn Fn(&PlatformColorValues)>) -> Rc<dyn IDisposable> {
        self.base.color_values_changed(handler)
    }
    fn preferred_application_language_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.base.preferred_application_language_changed(handler)
    }
    fn accessibility_settings_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.base.accessibility_settings_changed(handler)
    }
}

impl IPlatformAccessibilitySettings for FakeTextSettings {
    fn get_accessibility_values(&self) -> PlatformAccessibilityValues {
        PlatformAccessibilityValues {
            text_scale_factor: self.factor.get(),
            bold_text_enabled: self.bold.get(),
            ..PlatformAccessibilityValues::DEFAULT
        }
    }
    fn text_scale(&self, font_size: f64) -> f64 {
        self.text_scale_calls.set(self.text_scale_calls.get() + 1);
        if self.winui_curve.get() {
            ferroui_base::platform::scaled_font_size(font_size, self.factor.get())
        } else {
            font_size * self.factor.get()
        }
    }
}

fn start(settings: &Rc<FakeTextSettings>) -> UnitTestApplicationScope {
    // What `AppBuilder::with_controls_text_scaling` does: the windows of the test follow the settings.
    enable();
    let app = UnitTestApplication::start(TestServices::styled_window().with_platform_settings(settings.clone()));
    // A platform that reports the settings registers its settings as its accessibility settings.
    ferroui_base::FerroLocator::current_mutable()
        .bind::<dyn IPlatformAccessibilitySettings>()
        .to_constant(settings.clone());
    app
}

fn show(content: impl ferroui_base::IntoRef<Control>) -> Ref<Window> {
    let window = Window::new();
    window.set_content(Some(Control::boxed(content)));
    window.show();
    window.update_layout();
    window
}

fn text_block(text: &str, font_size: f64) -> Ref<TextBlock> {
    let text_block = TextBlock::new();
    text_block.set_text(Some(text));
    text_block.set_font_size(font_size);
    text_block
}

fn drawn(text_block: &TextBlock) -> (f64, FontWeight) {
    let properties = text_block.default_run_properties();
    (properties.font_rendering_em_size(), properties.typeface().weight())
}

#[test]
fn bold_text_raises_a_weight_one_step() {
    assert_eq!(bolder(FontWeight::Thin), FontWeight::ExtraLight);
    assert_eq!(bolder(FontWeight::Light), FontWeight::Normal);
    assert_eq!(bolder(FontWeight::SemiLight), FontWeight::Normal);
    assert_eq!(bolder(FontWeight::Normal), FontWeight::SemiBold);
    assert_eq!(bolder(FontWeight::Medium), FontWeight::SemiBold);
    assert_eq!(bolder(FontWeight::SemiBold), FontWeight::Bold);
    assert_eq!(bolder(FontWeight::Bold), FontWeight::ExtraBold);
    assert_eq!(bolder(FontWeight::Black), FontWeight::ExtraBlack);
    assert_eq!(bolder(FontWeight::ExtraBlack), FontWeight::ExtraBlack);
    assert_eq!(bolder(FontWeight(1000)), FontWeight(1000));
}

#[test]
fn text_at_the_normal_size_asks_the_platform_nothing() {
    let settings = FakeTextSettings::new();
    let _app = start(&settings);
    let target = text_block("Hello", 10.0);
    let _window = show(target.clone());
    assert!(!is_active());
    assert_eq!(drawn(&target), (10.0, FontWeight::Normal));
    assert_eq!(target.text_layout().width(), 25.0);
    assert_eq!(settings.text_scale_calls.get(), 0);
    // A change event that changes nothing lays nothing out again.
    let layout = target.text_layout();
    settings.set(1.0, false);
    assert!(Rc::ptr_eq(&layout, &target.text_layout()));
}

#[test]
fn a_text_block_follows_the_text_size_and_bold_text_while_it_runs() {
    let settings = FakeTextSettings::new();
    let _app = start(&settings);
    let target = text_block("Hello", 10.0);
    let window = show(target.clone());

    settings.set(2.0, false);
    window.update_layout();
    assert!(is_active());
    assert_eq!(drawn(&target), (20.0, FontWeight::Normal));
    assert_eq!(target.text_layout().width(), 50.0);
    assert_eq!(target.desired_size().height, 22.0);

    settings.set(2.0, true);
    window.update_layout();
    assert_eq!(drawn(&target), (20.0, FontWeight::SemiBold));

    let calls = settings.text_scale_calls.get();
    settings.set(1.0, true);
    window.update_layout();
    assert_eq!(drawn(&target), (10.0, FontWeight::SemiBold));
    assert_eq!(settings.text_scale_calls.get(), calls, "the curve is asked only while the factor is not 1");

    settings.set(1.0, false);
    window.update_layout();
    assert!(!is_active());
    assert_eq!(drawn(&target), (10.0, FontWeight::Normal));
    assert_eq!(target.desired_size().height, 11.0);
    window.close();
}

#[test]
fn a_platform_that_reports_only_a_factor_scales_on_the_winui_curve() {
    let settings = FakeTextSettings::new();
    settings.winui_curve.set(true);
    settings.factor.set(1.5);
    let _app = start(&settings);
    // Read when the window is made, before its first layout.
    let small = text_block("Hello", 12.0);
    let large = text_block("Hello", 48.0);
    let panel = StackPanel::new();
    panel.children().add(&small);
    panel.children().add(&large);
    let _window = show(panel);
    let scaled = |size| ferroui_base::platform::scaled_font_size(size, 1.5);
    assert_eq!(drawn(&small).0, scaled(12.0));
    assert_eq!(drawn(&large).0, scaled(48.0));
    assert!(drawn(&small).0 / 12.0 > drawn(&large).0 / 48.0, "small text grows more");
}

#[test]
fn is_text_scale_factor_enabled_is_inherited_and_keeps_sizes_and_weights() {
    let settings = FakeTextSettings::new();
    let _app = start(&settings);
    let target = text_block("Hello", 10.0);
    let panel = StackPanel::new();
    panel.children().add(&target);
    assert!(target.is_text_scale_factor_enabled());
    panel.set_value(TextElement::is_text_scale_factor_enabled_property(), false);
    let window = show(panel.clone());

    settings.set(2.0, true);
    window.update_layout();
    assert!(!target.is_text_scale_factor_enabled());
    assert_eq!(drawn(&target), (10.0, FontWeight::Normal));

    // The value changes for the block: its text is laid out again.
    panel.set_value(TextElement::is_text_scale_factor_enabled_property(), true);
    window.update_layout();
    assert_eq!(drawn(&target), (20.0, FontWeight::SemiBold));
    assert_eq!(target.text_layout().width(), 50.0);

    target.set_is_text_scale_factor_enabled(false);
    window.update_layout();
    assert_eq!(drawn(&target), (10.0, FontWeight::Normal));
    assert_eq!(target.text_layout().width(), 25.0);
    window.close();
}

#[test]
fn inlines_follow_the_settings_with_their_own_sizes_and_weights() {
    let settings = FakeTextSettings::new();
    let _app = start(&settings);
    let target = TextBlock::new();
    let run = Run::with_text(Some("Hi"));
    run.set_font_size(30.0);
    run.set_font_weight(FontWeight::Bold);
    target.inlines().expect("inlines").add(run.clone());
    let window = show(target.clone());

    settings.set(2.0, true);
    window.update_layout();
    let properties = run.create_text_run_properties();
    assert_eq!(properties.font_rendering_em_size(), 60.0);
    assert_eq!(properties.typeface().weight(), FontWeight::ExtraBold);
    assert_eq!(target.text_layout().width(), 60.0);

    run.set_is_text_scale_factor_enabled(false);
    window.update_layout();
    assert_eq!(run.create_text_run_properties().font_rendering_em_size(), 30.0);
    assert_eq!(target.text_layout().width(), 30.0);
    window.close();
}

#[test]
fn text_boxes_and_rich_text_blocks_follow_the_text_size() {
    let settings = FakeTextSettings::new();
    let _app = start(&settings);
    let text_box = templated_text_box(Some("Hello"));
    text_box.set_font_size(10.0);
    let rich = RichTextBlock::new();
    rich.set_font_size(10.0);
    rich.blocks().add(Paragraph::with_text("Hello"));
    let panel = StackPanel::new();
    panel.children().add(&text_box);
    panel.children().add(&rich);
    let window = show(panel);
    let presenter = text_box.presenter().expect("the template has a presenter");
    assert_eq!(presenter.text_layout().width(), 25.0);
    let rich_height = rich.desired_size().height;

    settings.set(2.0, false);
    window.update_layout();
    assert_eq!(presenter.text_layout().width(), 50.0);
    assert_eq!(rich.desired_size().height, 2.0 * rich_height);

    text_box.set_is_text_scale_factor_enabled(false);
    rich.set_is_text_scale_factor_enabled(false);
    window.update_layout();
    assert_eq!(presenter.text_layout().width(), 25.0);
    assert_eq!(rich.desired_size().height, rich_height);
    window.close();
}

#[test]
fn a_font_icon_keeps_its_glyph_size_as_in_winui() {
    let settings = FakeTextSettings::new();
    let _app = start(&settings);
    let icon = FontIcon::new();
    apply_text_template(&icon);
    icon.set_glyph("\u{E700}");
    let window = show(icon.clone());
    let text = text_part(&icon);
    assert!(icon.is_text_scale_factor_enabled());
    assert!(!text.is_text_scale_factor_enabled());

    settings.set(2.0, true);
    window.update_layout();
    assert_eq!(drawn(&text), (20.0, FontWeight::Normal));
    window.close();

    // A font icon source gives its icons the value it has (FontIconSource::CreateIconElementCore).
    let source = FontIconSource::new();
    assert!(source.is_text_scale_factor_enabled());
    source.set_is_text_scale_factor_enabled(false);
    let made = source.create_icon_element().expect("an icon").cast::<FontIcon>().expect("a font icon");
    assert!(!made.is_text_scale_factor_enabled());
}

#[test]
fn a_text_block_out_of_the_tree_during_a_change_is_laid_out_again_when_it_returns() {
    let settings = FakeTextSettings::new();
    let _app = start(&settings);
    let target = text_block("Hello", 10.0);
    let panel = StackPanel::new();
    panel.children().add(&target);
    let window = show(panel.clone());
    // Bold text was on once, so that the check on attachment runs.
    settings.set(1.0, true);
    window.update_layout();
    settings.set(1.0, false);
    window.update_layout();
    assert_eq!(drawn(&target), (10.0, FontWeight::Normal));

    panel.children().remove(&target);
    settings.set(2.0, false);
    panel.children().add(&target);
    window.update_layout();
    assert_eq!(drawn(&target), (20.0, FontWeight::Normal));
    assert_eq!(target.text_layout().width(), 50.0);
    window.close();
}

#[test]
fn a_closed_window_no_longer_follows_the_settings() {
    let settings = FakeTextSettings::new();
    let _app = start(&settings);
    let target = text_block("Hello", 10.0);
    let window = show(target.clone());
    assert_eq!(drawn(&target), (10.0, FontWeight::Normal));
    window.close();
    // The closed window's text is not visited: the block keeps the run properties it made.
    settings.set(2.0, false);
    assert_eq!(drawn(&target), (10.0, FontWeight::Normal));
}

#[test]
fn another_accessibility_change_lays_no_text_out_again() {
    let settings = FakeTextSettings::new();
    let _app = start(&settings);
    let target = text_block("Hello", 10.0);
    let window = show(target.clone());
    settings.set(2.0, false);
    window.update_layout();
    let layout = target.text_layout();
    // Motion, contrast or the scroll bar setting changed: the text settings are the same.
    settings.base.on_accessibility_settings_changed();
    window.update_layout();
    assert!(Rc::ptr_eq(&layout, &target.text_layout()));
    assert_eq!(drawn(&target), (20.0, FontWeight::Normal));
    window.close();
}

#[test]
fn is_text_scale_factor_enabled_is_found_by_name_where_the_build_looks_names_up() {
    use crate::presenters::ContentPresenter;
    use crate::primitives::TemplatedControl;
    // The tests look properties up by name (`full-themes`): the classes register the property
    // with their other properties, as the markup compiler and the run-time loader find it.
    assert!(ferroui_base::TypeInfo::LOOKUP_BY_NAME);
    let registry = ferroui_base::FerroPropertyRegistry::instance();
    let id = TextElement::is_text_scale_factor_enabled_property().as_property().id();
    for type_ in [TextBlock::TYPE, RichTextBlock::TYPE, TemplatedControl::TYPE, ContentPresenter::TYPE] {
        let found = registry.find_registered(type_, "IsTextScaleFactorEnabled").expect("found by name");
        assert_eq!(found.id(), id, "{}", type_.name());
    }
    assert!(registry.get_registered_attached(TextElement::TYPE).iter().any(|property| property.id() == id));
}

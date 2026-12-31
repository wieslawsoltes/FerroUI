//! The reference implementation has no unit tests for `ProgressBar`; these
//! tests are specific to this port.

use crate::templates::{FuncControlTemplate, FuncTemplateNameScopeExtensions};
use crate::test_support::{test_scope, TestRoot};
use crate::{Border, Panel, ProgressBar};
use ferroui_base::layout::Orientation;
use ferroui_base::Ref;

fn progress_bar() -> Ref<ProgressBar> {
    let target = ProgressBar::new();
    target.set_template(Some(FuncControlTemplate::new(|_, scope| {
        let indicator = Border::new();
        indicator.set_name(Some("PART_Indicator".to_string()));
        let panel = Panel::new();
        panel.children().add(indicator.register_in_name_scope(&**scope));
        panel.upcast()
    })));
    target
}

#[test]
fn progress_bar_sizes_indicator_and_reports_percentage() {
    let _scope = test_scope();
    let target = progress_bar();
    target.set_width(200.0);
    target.set_height(10.0);
    target.set_minimum(0.0);
    target.set_maximum(200.0);
    target.set_range_value(50.0);

    let root = TestRoot::with_child(target.clone());
    root.execute_initial_layout_pass();

    let indicator = target.get_template_descendants().into_iter().find_map(|x| x.cast::<Border>()).unwrap();
    assert_eq!(50.0, indicator.width());
    assert!(indicator.height().is_nan());
    assert_eq!(25.0, target.percentage());
    assert!(target.classes().contains(":horizontal"));

    target.set_orientation(Orientation::Vertical);
    assert!(indicator.width().is_nan());
    assert_eq!(2.5, indicator.height());
    assert!(target.classes().contains(":vertical"));
}

#[test]
fn progress_bar_indeterminate_updates_template_settings() {
    let _scope = test_scope();
    let target = progress_bar();
    target.set_width(100.0);
    target.set_height(10.0);

    let root = TestRoot::with_child(target.clone());
    root.execute_initial_layout_pass();

    target.set_is_indeterminate(true);

    assert!(target.classes().contains(":indeterminate"));
    let settings = target.template_settings();
    assert_eq!(40.0, settings.container_width());
    assert_eq!(60.0, settings.container2_width());
    assert_eq!(40.0 * -1.8, settings.container_animation_start_position());
    assert_eq!(120.0, settings.container_animation_end_position());
    assert_eq!(-90.0, settings.container2_animation_start_position());
    assert_eq!(60.0 * 1.66, settings.container2_animation_end_position());
    assert_eq!(-100.0, settings.indeterminate_starting_offset());
    assert_eq!(100.0, settings.indeterminate_ending_offset());
}

#[test]
fn show_error_goes_before_show_paused_in_the_state_classes() {
    let _scope = test_scope();
    let target = progress_bar();
    let has = |class: &str| target.classes().contains(class);
    assert!(!has(":paused") && !has(":error"));

    target.set_show_paused(true);
    assert!(has(":paused") && !has(":error"));

    target.set_show_error(true);
    assert!(!has(":paused") && has(":error"));

    target.set_show_error(false);
    assert!(has(":paused") && !has(":error"));

    target.set_show_paused(false);
    assert!(!has(":paused") && !has(":error"));
}

#[test]
fn progress_bar_uses_default_length_when_auto_sized_and_respects_explicit_and_narrow_constraints() {
    use ferroui_base::Size;

    let _scope = test_scope();

    // Auto-sized horizontal bar in unconstrained space gets 200px default width.
    let horizontal = progress_bar();
    horizontal.set_min_height(3.0);
    horizontal.measure(Size::INFINITY);
    assert_eq!(200.0, horizontal.desired_size().width);
    assert_eq!(3.0, horizontal.desired_size().height);

    // Narrow available width clamps the default length without overflowing.
    horizontal.measure(Size::new(120.0, f64::INFINITY));
    assert_eq!(120.0, horizontal.desired_size().width);

    // Switching orientation invalidates measure and gives 200px default height.
    horizontal.set_min_height(0.0);
    horizontal.set_min_width(3.0);
    horizontal.set_orientation(Orientation::Vertical);
    assert!(!horizontal.is_measure_valid(), "Orientation change must invalidate measure");
    horizontal.measure(Size::INFINITY);
    assert_eq!(3.0, horizontal.desired_size().width);
    assert_eq!(200.0, horizontal.desired_size().height);

    // Explicit Width below 200 is honored verbatim (e.g., WinUIGallery Width="130").
    let explicit = progress_bar();
    explicit.set_width(130.0);
    explicit.set_min_height(3.0);
    explicit.measure(Size::INFINITY);
    assert_eq!(130.0, explicit.desired_size().width);

    // Explicit MinWidth/MinHeight (e.g., circular Material ProgressBar 40x40) is not stretched to 200.
    let circular = progress_bar();
    circular.set_min_width(40.0);
    circular.set_min_height(40.0);
    circular.measure(Size::INFINITY);
    assert_eq!(40.0, circular.desired_size().width);
    assert_eq!(40.0, circular.desired_size().height);
}
